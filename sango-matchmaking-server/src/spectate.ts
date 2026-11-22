// Live spectating relay (proto/spectate.proto, README "Live spectating").
//
// A host's Sango streams a match into a room (one `SpectateRoom` Durable
// Object per match): the replay header at start, then confirmed inputs,
// then now and then a snapshot. Viewers join the room and get the header,
// the latest finished snapshot, every input since that snapshot, and from
// then on the inputs live. A new snapshot is only announced; a viewer that
// is behind asks for it. One `LiveRegistry` object lists the rooms for
// `GET /live`.
//
// The server never decodes the header, the inputs or the snapshots. It
// only checks their sizes, that input chunks are contiguous and that
// snapshot pieces come in order. The password only decides which of the
// host's two presets a viewer is told it may see: it is cosmetic, the
// client is trusted (nothing here is designed against modded clients).

import { DurableObject } from "cloudflare:workers";
import { sango } from "./proto/spectate";

const ToServer = sango.spectate.ToServer;
const FromServer = sango.spectate.FromServer;
const EndReason = FromServer.Ended.Reason;
const RefuseReason = FromServer.Refused.Reason;
type EndReasonT = sango.spectate.FromServer.Ended.Reason;
type RefuseReasonT = sango.spectate.FromServer.Refused.Reason;

/// Match ids: 10 characters from an alphabet without look-alikes.
const ID_ALPHABET = "abcdefghijkmnpqrstuvwxyz23456789";
const ID_LENGTH = 10;
export const MATCH_ID_RE = /^[a-km-z2-9]{10}$/;

export function newMatchId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(ID_LENGTH));
  let id = "";
  for (const b of bytes) id += ID_ALPHABET[b % ID_ALPHABET.length];
  return id;
}

/// When replaying stored inputs to a joining viewer, adjacent chunks are
/// merged into messages of about this size.
const REPLAY_MERGE_BYTES = 256 * 1024;
/// A viewer sends only Join and Ping, both tiny.
const MAX_VIEWER_MESSAGE_BYTES = 4096;
/// A viewer must send Join this soon after connecting.
const JOIN_TIMEOUT_MS = 15_000;

function numberVar(value: string | undefined, fallback: number): number {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? n : fallback;
}

/// The limits from wrangler.toml `[vars]` (SPECTATE_*).
export interface Limits {
  maxViewers: number;
  maxMessageBytes: number;
  maxHeaderBytes: number;
  maxSnapshotBytes: number;
  maxInputBytes: number;
  maxStreamBytes: number;
  idleMs: number;
  maxMatchMs: number;
  maxMatches: number;
  matchesPerIp: number;
  /// How long a room waits for its host to come back after its socket
  /// closed without End.
  hostGraceMs: number;
  /// How often a room checks its timeouts and refreshes its list entry.
  tickMs: number;
  /// A list entry not refreshed for this long is dropped.
  listTtlMs: number;
}

export function spectateLimits(env: Env): Limits {
  const e = env as unknown as Record<string, string | undefined>;
  const KB = 1024;
  const MB = 1024 * 1024;
  const idleMs = numberVar(e.SPECTATE_IDLE_SECONDS, 120) * 1000;
  const tickMs = Math.min(30_000, Math.max(1000, idleMs / 2));
  return {
    maxViewers: numberVar(e.SPECTATE_MAX_VIEWERS, 100),
    maxMessageBytes: numberVar(e.SPECTATE_MAX_MESSAGE_KB, 1024) * KB,
    maxHeaderBytes: numberVar(e.SPECTATE_MAX_HEADER_KB, 768) * KB,
    maxSnapshotBytes: numberVar(e.SPECTATE_MAX_SNAPSHOT_MB, 16) * MB,
    maxInputBytes: numberVar(e.SPECTATE_MAX_INPUT_MB, 32) * MB,
    maxStreamBytes: numberVar(e.SPECTATE_MAX_STREAM_MB, 1024) * MB,
    idleMs,
    maxMatchMs: numberVar(e.SPECTATE_MAX_MATCH_MINUTES, 240) * 60_000,
    maxMatches: numberVar(e.SPECTATE_MAX_MATCHES, 200),
    matchesPerIp: numberVar(e.SPECTATE_MATCHES_PER_IP, 3),
    hostGraceMs: numberVar(e.SPECTATE_HOST_GRACE_SECONDS, 30) * 1000,
    tickMs,
    listTtlMs: tickMs * 3 + 5000,
  };
}

async function sha256(...parts: Uint8Array[]): Promise<Uint8Array> {
  let len = 0;
  for (const p of parts) len += p.length;
  const all = new Uint8Array(len);
  let at = 0;
  for (const p of parts) {
    all.set(p, at);
    at += p.length;
  }
  return new Uint8Array(await crypto.subtle.digest("SHA-256", all));
}

function equalBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
  return diff === 0;
}

function hex(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += b.toString(16).padStart(2, "0");
  return s;
}

// --- the live list -----------------------------------------------------------

export type RegisterResult = "ok" | "full" | "address";

/// The one object behind `GET /live`. Rooms add themselves when their host
/// starts, refresh their entry every tick and remove it when they end; an
/// entry whose room stopped refreshing it (a room that died without
/// cleaning up) drops out after `listTtlMs`.
export class LiveRegistry extends DurableObject<Env> {
  private sql: SqlStorage;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.sql.exec(`CREATE TABLE IF NOT EXISTS live (
      match_id TEXT PRIMARY KEY,
      ip_hash TEXT NOT NULL,
      info BLOB NOT NULL,
      started_at INTEGER NOT NULL,
      has_password INTEGER NOT NULL,
      viewers INTEGER NOT NULL,
      expires_at INTEGER NOT NULL
    )`);
  }

  private prune(now: number): void {
    this.sql.exec("DELETE FROM live WHERE expires_at < ?", now);
  }

  async register(
    matchId: string,
    ip: string | null,
    info: Uint8Array,
    hasPassword: boolean,
    startedAt: number,
  ): Promise<RegisterResult> {
    const limits = spectateLimits(this.env);
    const now = Date.now();
    this.prune(now);
    const total = this.sql.exec<{ n: number }>("SELECT COUNT(*) AS n FROM live").one().n;
    if (total >= limits.maxMatches) return "full";
    const ipHash = hex(await sha256(new TextEncoder().encode(`spectate:${ip ?? "unknown"}`)));
    const fromIp = this.sql
      .exec<{ n: number }>("SELECT COUNT(*) AS n FROM live WHERE ip_hash = ?", ipHash)
      .one().n;
    if (fromIp >= limits.matchesPerIp) return "address";
    this.sql.exec(
      "INSERT OR REPLACE INTO live (match_id, ip_hash, info, started_at, has_password, viewers, expires_at) VALUES (?, ?, ?, ?, ?, 0, ?)",
      matchId,
      ipHash,
      info,
      startedAt,
      hasPassword ? 1 : 0,
      now + limits.listTtlMs,
    );
    return "ok";
  }

  async touch(matchId: string, viewers: number): Promise<void> {
    const limits = spectateLimits(this.env);
    this.sql.exec(
      "UPDATE live SET viewers = ?, expires_at = ? WHERE match_id = ?",
      viewers,
      Date.now() + limits.listTtlMs,
      matchId,
    );
  }

  async remove(matchId: string): Promise<void> {
    this.sql.exec("DELETE FROM live WHERE match_id = ?", matchId);
  }

  /// The encoded `LiveList`, oldest match first.
  async list(): Promise<Uint8Array> {
    this.prune(Date.now());
    const rows = this.sql
      .exec<{ match_id: string; info: ArrayBuffer; started_at: number; has_password: number; viewers: number }>(
        "SELECT match_id, info, started_at, has_password, viewers FROM live ORDER BY started_at, match_id",
      )
      .toArray();
    return sango.spectate.LiveList.encode({
      matches: rows.map((r) => ({
        matchId: r.match_id,
        info: sango.spectate.MatchInfo.decode(new Uint8Array(r.info)),
        startedAtMs: r.started_at,
        hasPassword: r.has_password !== 0,
        viewers: r.viewers,
      })),
    }).finish();
  }
}

export function registry(env: Env): DurableObjectStub<LiveRegistry> {
  return env.LIVE_REGISTRY.get(env.LIVE_REGISTRY.idFromName("global"));
}

// --- a match room ------------------------------------------------------------

interface SocketAttachment {
  role: "host" | "viewer";
  /// Host: the address, for the per-address match limit.
  ip?: string | null;
  /// Host: the id the Worker picked for this match.
  matchId?: string;
  /// Host: connected to resume a match (`Resume`), not to start one.
  resuming?: boolean;
  /// Host: this socket is the match's host (after Start or Resume).
  active?: boolean;
  /// Host: replaced by a resumed socket; its close means nothing.
  replaced?: boolean;
  /// Viewer: set once its Join was accepted.
  joined?: boolean;
  /// Viewer: the frame of the latest snapshot it was sent.
  snapFrame?: number;
  connectedAt: number;
}

type RoomRow = {
  match_id: string;
  info: ArrayBuffer;
  header: ArrayBuffer;
  password_salt: ArrayBuffer | null;
  password_hash: ArrayBuffer | null;
  started_at: number;
  last_host_at: number;
  next_frame: number | null;
  input_bytes: number;
  stream_bytes: number;
  snap_frame: number | null;
  snap_size: number | null;
  pend_frame: number | null;
  pend_size: number | null;
  pend_received: number | null;
  resume_hash: ArrayBuffer;
  host_gone_at: number | null;
};

/// One match. Storage (SQLite, so it survives hibernation):
/// - `room`: one row, the match and its counters (created at the host's
///   Start; no table means no match).
/// - `inputs`: every input chunk from the start, as the host sent it.
/// - `snap`: the pieces of the latest finished snapshot.
/// - `pend`: the pieces of the snapshot being uploaded.
/// Everything is deleted when the match ends.
export class SpectateRoom extends DurableObject<Env> {
  private sql: SqlStorage;
  private limits: Limits;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.limits = spectateLimits(env);
  }

  // --- storage helpers ---

  private room(): RoomRow | null {
    const t = this.sql.exec("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'room'").toArray();
    if (t.length === 0) return null;
    return (this.sql.exec<RoomRow>("SELECT * FROM room").toArray()[0] as RoomRow | undefined) ?? null;
  }

  private createTables(): void {
    this.sql.exec(`CREATE TABLE room (
      match_id TEXT NOT NULL,
      info BLOB NOT NULL,
      header BLOB NOT NULL,
      password_salt BLOB,
      password_hash BLOB,
      started_at INTEGER NOT NULL,
      last_host_at INTEGER NOT NULL,
      next_frame INTEGER,
      input_bytes INTEGER NOT NULL,
      stream_bytes INTEGER NOT NULL,
      snap_frame INTEGER,
      snap_size INTEGER,
      pend_frame INTEGER,
      pend_size INTEGER,
      pend_received INTEGER,
      resume_hash BLOB NOT NULL,
      host_gone_at INTEGER
    )`);
    this.sql.exec("CREATE TABLE inputs (seq INTEGER PRIMARY KEY, first_frame INTEGER NOT NULL, frame_count INTEGER NOT NULL, data BLOB NOT NULL)");
    this.sql.exec("CREATE TABLE snap (seq INTEGER PRIMARY KEY, frame INTEGER NOT NULL, total_size INTEGER NOT NULL, offset INTEGER NOT NULL, data BLOB NOT NULL)");
    this.sql.exec("CREATE TABLE pend (seq INTEGER PRIMARY KEY, frame INTEGER NOT NULL, total_size INTEGER NOT NULL, offset INTEGER NOT NULL, data BLOB NOT NULL)");
  }

  private sockets(role: "host" | "viewer", except?: WebSocket): WebSocket[] {
    return this.ctx.getWebSockets(role).filter((ws) => ws !== except);
  }

  private joinedViewers(except?: WebSocket): WebSocket[] {
    return this.sockets("viewer", except).filter((ws) => attachment(ws)?.joined === true);
  }

  // --- connections ---

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const matchId = url.searchParams.get("match") ?? "";
    const [client, server] = Object.values(new WebSocketPair());
    const now = Date.now();

    if (url.pathname === "/spectate/host") {
      const resuming = url.searchParams.get("resume") === "1";
      this.ctx.acceptWebSocket(server, ["host"]);
      server.serializeAttachment({
        role: "host",
        ip: request.headers.get("CF-Connecting-IP"),
        matchId,
        resuming,
        connectedAt: now,
      } satisfies SocketAttachment);
      if (resuming) {
        // Checked when its Resume arrives.
      } else if (this.room() != null || this.sockets("host", server).length > 0) {
        refuse(server, RefuseReason.REASON_PROTOCOL_ERROR);
      } else {
        // Ends a host that never sends Start.
        await this.ctx.storage.setAlarm(now + this.limits.idleMs);
      }
      return new Response(null, { status: 101, webSocket: client });
    }

    // A viewer. Accepted either way, so a refusal can say why.
    this.ctx.acceptWebSocket(server, ["viewer"]);
    server.serializeAttachment({ role: "viewer", connectedAt: now } satisfies SocketAttachment);
    const room = this.room();
    if (room == null || room.match_id !== matchId) {
      refuse(server, RefuseReason.REASON_NOT_FOUND);
    } else if (this.sockets("viewer", server).length >= this.limits.maxViewers) {
      refuse(server, RefuseReason.REASON_ROOM_FULL);
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    const a = attachment(ws);
    if (a == null) {
      ws.close(1011, "missing attachment");
      return;
    }
    const isHost = a.role === "host";
    // Only the match's current host can end it by misbehaving; any other
    // socket is just refused.
    const activeHost = isHost && a.active === true && this.room() != null;
    if (typeof message === "string") {
      if (activeHost) await this.end(EndReason.REASON_PROTOCOL_ERROR);
      else refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
      return;
    }
    const maxBytes = isHost ? this.limits.maxMessageBytes : MAX_VIEWER_MESSAGE_BYTES;
    if (message.byteLength > maxBytes) {
      if (activeHost) await this.end(EndReason.REASON_TOO_MUCH_DATA);
      else refuse(ws, RefuseReason.REASON_TOO_LARGE);
      return;
    }
    let msg: sango.spectate.ToServer;
    try {
      msg = ToServer.decode(new Uint8Array(message));
    } catch {
      if (activeHost) await this.end(EndReason.REASON_PROTOCOL_ERROR);
      else refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
      return;
    }

    if (msg.which === "ping") {
      // A host's ping keeps its match from going idle.
      if (activeHost) this.sql.exec("UPDATE room SET last_host_at = ?", Date.now());
      safeSend(ws, FromServer.encode({ pong: {} }).finish());
      return;
    }

    if (isHost) {
      await this.hostMessage(ws, a, msg, message.byteLength);
    } else {
      await this.viewerMessage(ws, a, msg);
    }
  }

  async webSocketClose(ws: WebSocket, code: number, reason: string): Promise<void> {
    await this.socketGone(ws);
    try {
      ws.close(code, reason);
    } catch {}
  }

  async webSocketError(ws: WebSocket): Promise<void> {
    await this.socketGone(ws);
  }

  private async socketGone(ws: WebSocket): Promise<void> {
    const a = attachment(ws);
    if (a?.role === "host") {
      if (a.active && !a.replaced && this.room() != null) await this.hostGone();
      return;
    }
    if (a?.joined) this.sendViewerCount(ws);
  }

  // --- the host ---

  private async hostMessage(
    ws: WebSocket,
    a: SocketAttachment,
    msg: sango.spectate.ToServer,
    size: number,
  ): Promise<void> {
    if (msg.which === "start" && !a.resuming && !a.active) {
      await this.hostStart(ws, a, msg.start!);
      return;
    }
    if (msg.which === "resume" && a.resuming && !a.active) {
      await this.hostResume(ws, a, msg.resume!);
      return;
    }
    const room = this.room();
    if (room == null || !a.active) {
      // Anything but Start or Resume before Started or Resumed came back.
      refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
      return;
    }
    const now = Date.now();
    if (room.stream_bytes + size > this.limits.maxStreamBytes) {
      await this.end(EndReason.REASON_TOO_MUCH_DATA);
      return;
    }
    switch (msg.which) {
      case "inputs":
        await this.hostInputs(room, msg.inputs!, size, now);
        break;
      case "snapshot":
        await this.hostSnapshot(room, msg.snapshot!, size, now);
        break;
      case "end":
        await this.end(EndReason.REASON_HOST_ENDED);
        break;
      default:
        await this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
  }

  private async hostStart(ws: WebSocket, a: SocketAttachment, start: sango.spectate.ToServer.IStart): Promise<void> {
    // Nothing else may run until the match is set up and listed: the
    // registry call below is an await.
    await this.ctx.blockConcurrencyWhile(async () => {
      if (this.room() != null) {
        await this.end(EndReason.REASON_PROTOCOL_ERROR);
        return;
      }
      const header = start.header ?? new Uint8Array(0);
      if (header.length > this.limits.maxHeaderBytes) {
        refuse(ws, RefuseReason.REASON_TOO_LARGE);
        return;
      }
      const matchId = a.matchId ?? "";
      if (matchId === "") {
        refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
        return;
      }
      const info = sango.spectate.MatchInfo.encode(start.info ?? {}).finish();
      const password = start.password ?? "";
      const now = Date.now();

      const result = await registry(this.env).register(matchId, a.ip ?? null, info, password !== "", now);
      if (result !== "ok") {
        refuse(
          ws,
          result === "full" ? RefuseReason.REASON_SERVER_FULL : RefuseReason.REASON_TOO_MANY_FROM_ADDRESS,
        );
        return;
      }

      let salt: Uint8Array | null = null;
      let hash: Uint8Array | null = null;
      if (password !== "") {
        salt = crypto.getRandomValues(new Uint8Array(16));
        hash = await sha256(salt, new TextEncoder().encode(password));
      }
      // The host's secret for coming back after a dropped connection.
      // Only its hash is stored.
      const resumeToken = hex(crypto.getRandomValues(new Uint8Array(32)));
      const resumeHash = await sha256(new TextEncoder().encode(resumeToken));
      this.createTables();
      this.sql.exec(
        `INSERT INTO room (match_id, info, header, password_salt, password_hash, started_at, last_host_at,
           next_frame, input_bytes, stream_bytes, resume_hash) VALUES (?, ?, ?, ?, ?, ?, ?, NULL, 0, ?, ?)`,
        matchId,
        info,
        header,
        salt,
        hash,
        now,
        now,
        header.length,
        resumeHash,
      );
      ws.serializeAttachment({ ...a, active: true } satisfies SocketAttachment);
      safeSend(ws, FromServer.encode({ started: { matchId, resumeToken } }).finish());
      await this.ctx.storage.setAlarm(now + this.limits.tickMs);
    });
  }

  private async hostInputs(room: RoomRow, inputs: sango.spectate.IInputs, size: number, now: number): Promise<void> {
    const firstFrame = inputs.firstFrame ?? 0;
    const frameCount = inputs.frameCount ?? 0;
    const data = inputs.data ?? new Uint8Array(0);
    if (frameCount === 0 || (room.next_frame != null && firstFrame !== room.next_frame)) {
      await this.end(EndReason.REASON_PROTOCOL_ERROR);
      return;
    }
    if (room.input_bytes + data.length > this.limits.maxInputBytes) {
      await this.end(EndReason.REASON_TOO_MUCH_DATA);
      return;
    }
    this.sql.exec(
      "INSERT INTO inputs (first_frame, frame_count, data) VALUES (?, ?, ?)",
      firstFrame,
      frameCount,
      data,
    );
    this.sql.exec(
      "UPDATE room SET next_frame = ?, input_bytes = input_bytes + ?, stream_bytes = stream_bytes + ?, last_host_at = ?",
      firstFrame + frameCount,
      data.length,
      size,
      now,
    );
    this.fanOut(FromServer.encode({ inputs: { firstFrame, frameCount, data } }).finish());
  }

  private async hostSnapshot(
    room: RoomRow,
    piece: sango.spectate.ISnapshotChunk,
    size: number,
    now: number,
  ): Promise<void> {
    const frame = piece.frame ?? 0;
    const totalSize = piece.totalSize ?? 0;
    const offset = piece.offset ?? 0;
    const data = piece.data ?? new Uint8Array(0);
    if (totalSize > this.limits.maxSnapshotBytes) {
      await this.end(EndReason.REASON_TOO_MUCH_DATA);
      return;
    }
    let received: number;
    if (offset === 0) {
      if (totalSize === 0 || (room.snap_frame != null && frame < room.snap_frame)) {
        await this.end(EndReason.REASON_PROTOCOL_ERROR);
        return;
      }
      // A new snapshot; an unfinished one is dropped.
      this.sql.exec("DELETE FROM pend");
      received = 0;
    } else {
      if (room.pend_frame !== frame || room.pend_size !== totalSize || room.pend_received !== offset) {
        await this.end(EndReason.REASON_PROTOCOL_ERROR);
        return;
      }
      received = offset;
    }
    if (data.length === 0 || received + data.length > totalSize) {
      await this.end(EndReason.REASON_PROTOCOL_ERROR);
      return;
    }
    received += data.length;
    this.sql.exec(
      "INSERT INTO pend (frame, total_size, offset, data) VALUES (?, ?, ?, ?)",
      frame,
      totalSize,
      offset,
      data,
    );
    if (received === totalSize) {
      // Finished: it replaces the previous snapshot.
      this.ctx.storage.transactionSync(() => {
        this.sql.exec("DELETE FROM snap");
        this.sql.exec("INSERT INTO snap (frame, total_size, offset, data) SELECT frame, total_size, offset, data FROM pend ORDER BY seq");
        this.sql.exec("DELETE FROM pend");
        this.sql.exec(
          `UPDATE room SET snap_frame = ?, snap_size = ?, pend_frame = NULL, pend_size = NULL, pend_received = NULL,
             stream_bytes = stream_bytes + ?, last_host_at = ?`,
          frame,
          totalSize,
          size,
          now,
        );
      });
    } else {
      this.sql.exec(
        "UPDATE room SET pend_frame = ?, pend_size = ?, pend_received = ?, stream_bytes = stream_bytes + ?, last_host_at = ?",
        frame,
        totalSize,
        received,
        size,
        now,
      );
    }
    // Snapshots are never pushed: viewers are only told one exists.
    if (received === totalSize) {
      this.fanOut(FromServer.encode({ snapshotAvailable: { frame, totalSize } }).finish());
    }
  }

  private fanOut(bytes: Uint8Array): void {
    for (const v of this.joinedViewers()) safeSend(v, bytes);
  }

  private sendViewerCount(except?: WebSocket): void {
    const count = this.joinedViewers(except).length;
    const bytes = FromServer.encode({ viewers: { count } }).finish();
    for (const h of this.sockets("host")) safeSend(h, bytes);
  }

  // --- viewers ---

  private async viewerMessage(ws: WebSocket, a: SocketAttachment, msg: sango.spectate.ToServer): Promise<void> {
    if (msg.which === "requestSnapshot" && a.joined) {
      this.sendRequestedSnapshot(ws, a);
      return;
    }
    if (msg.which !== "join" || a.joined) {
      refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
      return;
    }
    const room = this.room();
    if (room == null) {
      refuse(ws, RefuseReason.REASON_NOT_FOUND);
      return;
    }
    if (this.joinedViewers(ws).length >= this.limits.maxViewers) {
      refuse(ws, RefuseReason.REASON_ROOM_FULL);
      return;
    }
    const join = msg.join!;
    const info = sango.spectate.MatchInfo.decode(new Uint8Array(room.info));
    let withPassword = false;
    const password = join.password ?? "";
    if (room.password_hash != null && password !== "") {
      const hash = await sha256(new Uint8Array(room.password_salt!), new TextEncoder().encode(password));
      if (!equalBytes(hash, new Uint8Array(room.password_hash))) {
        refuse(ws, RefuseReason.REASON_WRONG_PASSWORD);
        return;
      }
      withPassword = true;
    }
    this.sendCatchUp(ws, withPassword, info, join.fromStart === true);
  }

  /// Everything a joining viewer needs, then it is live. Synchronous, so
  /// no host message can land in between.
  private sendCatchUp(ws: WebSocket, withPassword: boolean, info: sango.spectate.MatchInfo, fromStart: boolean): void {
    const room = this.room();
    if (room == null) {
      refuse(ws, RefuseReason.REASON_NOT_FOUND);
      return;
    }
    const preset = withPassword ? info.passwordPreset : info.publicPreset;
    safeSend(
      ws,
      FromServer.encode({
        joined: {
          matchId: room.match_id,
          info,
          header: new Uint8Array(room.header),
          preset,
          withPassword,
          startedAtMs: room.started_at,
        },
      }).finish(),
    );

    let snapFrame: number | undefined;
    if (!fromStart && room.snap_frame != null) {
      snapFrame = room.snap_frame;
      this.sendSnapshot(ws);
    }
    this.sendInputsAfter(ws, snapFrame ?? -1);

    if (room.host_gone_at != null) safeSend(ws, FromServer.encode({ hostReconnecting: {} }).finish());

    ws.serializeAttachment({ ...attachment(ws)!, joined: true, snapFrame } satisfies SocketAttachment);
    this.sendViewerCount();
  }

  /// A joined viewer asked for the latest snapshot: `CatchUp`, its pieces,
  /// the inputs after it. Once per snapshot per viewer.
  private sendRequestedSnapshot(ws: WebSocket, a: SocketAttachment): void {
    const room = this.room();
    if (room == null || room.snap_frame == null || room.snap_size == null || a.snapFrame === room.snap_frame) {
      return;
    }
    safeSend(
      ws,
      FromServer.encode({
        catchUp: { frame: room.snap_frame, totalSize: room.snap_size, nextFrame: room.next_frame ?? room.snap_frame },
      }).finish(),
    );
    this.sendSnapshot(ws);
    this.sendInputsAfter(ws, room.snap_frame);
    ws.serializeAttachment({ ...a, snapFrame: room.snap_frame } satisfies SocketAttachment);
  }

  private sendSnapshot(ws: WebSocket): void {
    for (const p of this.sql.exec<PieceRow>("SELECT frame, total_size, offset, data FROM snap ORDER BY seq")) {
      safeSend(ws, encodePiece(p));
    }
  }

  private sendInputsAfter(ws: WebSocket, sinceFrame: number): void {
    // Inputs: every chunk that ends after the snapshot's frame (all of
    // them without a snapshot), merged into larger messages.
    let run: { first: number; count: number; parts: Uint8Array[]; bytes: number } | null = null;
    const flush = () => {
      if (run == null) return;
      const data = new Uint8Array(run.bytes);
      let at = 0;
      for (const p of run.parts) {
        data.set(p, at);
        at += p.length;
      }
      safeSend(ws, FromServer.encode({ inputs: { firstFrame: run.first, frameCount: run.count, data } }).finish());
      run = null;
    };
    for (const r of this.sql.exec<{ first_frame: number; frame_count: number; data: ArrayBuffer }>(
      "SELECT first_frame, frame_count, data FROM inputs WHERE first_frame + frame_count > ? ORDER BY seq",
      sinceFrame,
    )) {
      const data = new Uint8Array(r.data);
      if (run != null && run.bytes + data.length > REPLAY_MERGE_BYTES) flush();
      if (run == null) run = { first: r.first_frame, count: 0, parts: [], bytes: 0 };
      run.count += r.frame_count;
      run.parts.push(data);
      run.bytes += data.length;
    }
    flush();
  }

  // --- timeouts and the end ---

  async alarm(): Promise<void> {
    const now = Date.now();
    const room = this.room();
    if (room == null) {
      // A host that never started.
      for (const ws of this.ctx.getWebSockets()) sendEnded(ws, EndReason.REASON_IDLE);
      return;
    }
    if (room.host_gone_at != null) {
      if (now - room.host_gone_at >= this.limits.hostGraceMs) {
        await this.end(EndReason.REASON_HOST_LEFT);
        return;
      }
    } else if (now - room.last_host_at > this.limits.idleMs) {
      await this.end(EndReason.REASON_IDLE);
      return;
    }
    if (now - room.started_at > this.limits.maxMatchMs) {
      await this.end(EndReason.REASON_TOO_LONG);
      return;
    }
    for (const v of this.sockets("viewer")) {
      const a = attachment(v);
      if (a != null && !a.joined && now - a.connectedAt > JOIN_TIMEOUT_MS) {
        refuse(v, RefuseReason.REASON_PROTOCOL_ERROR);
      }
    }
    try {
      await registry(this.env).touch(room.match_id, this.joinedViewers().length);
    } catch (e) {
      console.error("failed to refresh the live list entry:", e);
    }
    await this.scheduleTick(now);
  }

  /// The next tick, or the end of the host's grace period if sooner.
  private async scheduleTick(now: number): Promise<void> {
    const room = this.room();
    let at = now + this.limits.tickMs;
    if (room?.host_gone_at != null) at = Math.min(at, room.host_gone_at + this.limits.hostGraceMs);
    await this.ctx.storage.setAlarm(Math.max(at, now + 1));
  }

  // --- the host dropping and coming back ---

  /// The host's socket closed without End: the room waits `hostGraceMs`
  /// for it to resume. Viewers are told.
  private async hostGone(): Promise<void> {
    const now = Date.now();
    this.sql.exec("UPDATE room SET host_gone_at = ?", now);
    this.fanOut(FromServer.encode({ hostReconnecting: {} }).finish());
    await this.scheduleTick(now);
  }

  private async hostResume(ws: WebSocket, a: SocketAttachment, resume: sango.spectate.ToServer.IResume): Promise<void> {
    const room = this.room();
    if (room == null || room.match_id !== a.matchId) {
      refuse(ws, RefuseReason.REASON_NOT_FOUND);
      return;
    }
    const hash = await sha256(new TextEncoder().encode(resume.resumeToken ?? ""));
    if (!equalBytes(hash, new Uint8Array(room.resume_hash))) {
      refuse(ws, RefuseReason.REASON_BAD_RESUME_TOKEN);
      return;
    }
    // The old socket may still look open (a half-dead connection): this
    // one replaces it.
    for (const old of this.sockets("host", ws)) {
      const oa = attachment(old);
      if (oa?.active) {
        old.serializeAttachment({ ...oa, active: false, replaced: true } satisfies SocketAttachment);
        sendEnded(old, EndReason.REASON_HOST_RESUMED);
      }
    }
    // An unfinished snapshot is dropped: the host sends it again.
    const now = Date.now();
    this.sql.exec("DELETE FROM pend");
    this.sql.exec(
      "UPDATE room SET host_gone_at = NULL, last_host_at = ?, pend_frame = NULL, pend_size = NULL, pend_received = NULL",
      now,
    );
    ws.serializeAttachment({ ...a, active: true } satisfies SocketAttachment);
    safeSend(
      ws,
      FromServer.encode({ resumed: { nextFrame: room.next_frame ?? 0, hasInputs: room.next_frame != null } }).finish(),
    );
    if (room.host_gone_at != null) this.fanOut(FromServer.encode({ hostBack: {} }).finish());
    this.sendViewerCount();
    await this.scheduleTick(now);
  }

  /// Ends the match: everyone is told why and closed, the list entry and
  /// all storage go.
  private async end(reason: EndReasonT, except?: WebSocket): Promise<void> {
    const room = this.room();
    for (const ws of this.ctx.getWebSockets()) {
      if (ws !== except) sendEnded(ws, reason);
    }
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
    if (room != null) {
      try {
        await registry(this.env).remove(room.match_id);
      } catch (e) {
        console.error("failed to remove the live list entry:", e);
      }
    }
  }
}

type PieceRow = {
  frame: number;
  total_size: number;
  offset: number;
  data: ArrayBuffer;
};

function encodePiece(p: PieceRow): Uint8Array {
  return FromServer.encode({
    snapshot: { frame: p.frame, totalSize: p.total_size, offset: p.offset, data: new Uint8Array(p.data) },
  }).finish();
}

function attachment(ws: WebSocket): SocketAttachment | null {
  return ws.deserializeAttachment() as SocketAttachment | null;
}

function safeSend(ws: WebSocket, bytes: Uint8Array): void {
  try {
    ws.send(bytes);
  } catch {}
}

function refuse(ws: WebSocket, reason: RefuseReasonT): void {
  safeSend(ws, FromServer.encode({ refused: { reason } }).finish());
  try {
    ws.close(1000, "refused");
  } catch {}
}

function sendEnded(ws: WebSocket, reason: EndReasonT): void {
  safeSend(ws, FromServer.encode({ ended: { reason } }).finish());
  try {
    ws.close(1000, "ended");
  } catch {}
}

// Sango's live spectating relay: a Node.js program on a server of our own
// behind a Cloudflare Tunnel (README.md). Protocol: proto/spectate.proto,
// paths /live, /spectate/host, /spectate/watch. (It began as a Durable
// Objects relay inside the matchmaking Worker, removed in favour of this.)
// Everything is kept in memory: a restart loses the live matches.
//
//   node server.mjs            (settings from the environment, see README)
//
// A host streams a match into a room under the match's code: the replay
// header at start, then confirmed inputs, then now and then a snapshot. A
// viewer joins with the code and gets the header, the latest finished
// snapshot and every input since, then the inputs live. Only listed
// matches show in the public list; any match can be watched with its
// code. Each player has a password that unlocks their own screens. A new snapshot is only announced; a viewer that is behind
// asks for it. A host whose socket drops can come back with its resume
// token within the grace period. The server never decodes the header, the
// inputs or the snapshots.

import { createHash, randomBytes, timingSafeEqual } from "node:crypto";
import { existsSync } from "node:fs";
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import protobuf from "protobufjs";
import { WebSocketServer } from "ws";

// --- protocol ----------------------------------------------------------------

const protoPath = process.env.SPECTATE_PROTO ?? fileURLToPath(new URL("./proto/spectate.proto", import.meta.url));
if (!existsSync(protoPath)) throw new Error(`${protoPath} not found`);
const root = await protobuf.load(protoPath);
const ToServer = root.lookupType("sango.spectate.ToServer");
const FromServer = root.lookupType("sango.spectate.FromServer");
const MatchInfo = root.lookupType("sango.spectate.MatchInfo");
const LiveList = root.lookupType("sango.spectate.LiveList");
const EndReason = root.lookupEnum("sango.spectate.FromServer.Ended.Reason").values;
const RefuseReason = root.lookupEnum("sango.spectate.FromServer.Refused.Reason").values;

const encode = (obj) => FromServer.encode(FromServer.fromObject(obj)).finish();

// --- settings ----------------------------------------------------------------

function numberVar(name, fallback) {
  const n = Number(process.env[name]);
  return Number.isFinite(n) && n > 0 ? n : fallback;
}

const KB = 1024;
const MB = 1024 * 1024;
const idleMs = numberVar("SPECTATE_IDLE_SECONDS", 120) * 1000;
const L = {
  port: numberVar("SPECTATE_PORT", 8790),
  host: process.env.SPECTATE_LISTEN ?? "127.0.0.1",
  maxViewers: numberVar("SPECTATE_MAX_VIEWERS", 100),
  maxMessageBytes: numberVar("SPECTATE_MAX_MESSAGE_KB", 1024) * KB,
  maxHeaderBytes: numberVar("SPECTATE_MAX_HEADER_KB", 768) * KB,
  maxSnapshotBytes: numberVar("SPECTATE_MAX_SNAPSHOT_MB", 16) * MB,
  maxInputBytes: numberVar("SPECTATE_MAX_INPUT_MB", 32) * MB,
  maxStreamBytes: numberVar("SPECTATE_MAX_STREAM_MB", 1024) * MB,
  idleMs,
  maxMatchMs: numberVar("SPECTATE_MAX_MATCH_MINUTES", 240) * 60_000,
  maxMatches: numberVar("SPECTATE_MAX_MATCHES", 200),
  matchesPerIp: numberVar("SPECTATE_MATCHES_PER_IP", 3),
  hostGraceMs: numberVar("SPECTATE_HOST_GRACE_SECONDS", 30) * 1000,
  /// All rooms' stored bytes together (inputs, snapshots, headers): the
  /// box's memory. A match whose data would pass it ends.
  maxTotalBytes: numberVar("SPECTATE_MAX_TOTAL_MB", 600) * MB,
  /// A viewer whose unsent backlog passes this is too slow and is closed,
  /// so one bad connection can't fill the memory.
  maxViewerBacklog: numberVar("SPECTATE_MAX_VIEWER_BACKLOG_MB", 32) * MB,
};
const JOIN_TIMEOUT_MS = 15_000;
const MAX_VIEWER_MESSAGE_BYTES = 4096;
const REPLAY_MERGE_BYTES = 256 * 1024;

// --- helpers -----------------------------------------------------------------

/// Match codes: 128 bits as 26 characters of lowercase base32, made by
/// the players' Sangos from the match's shared secret seed.
const MATCH_ID_RE = /^[a-z2-7]{26}$/;

const sha256 = (...parts) => {
  const h = createHash("sha256");
  for (const p of parts) h.update(p);
  return h.digest();
};
const sameBytes = (a, b) => a.length === b.length && timingSafeEqual(a, b);

function send(ws, bytes) {
  if (ws.readyState !== ws.OPEN) return;
  ws.send(bytes);
  if (ws.state?.role === "viewer" && ws.bufferedAmount > L.maxViewerBacklog) {
    refuse(ws, RefuseReason.REASON_TOO_SLOW);
  }
}
function refuse(ws, reason) {
  if (ws.readyState === ws.OPEN) ws.send(encode({ refused: { reason } }));
  ws.close(1000, "refused");
}
function sendEnded(ws, reason, completed = false) {
  if (ws.readyState === ws.OPEN) ws.send(encode({ ended: { reason, completed } }));
  ws.close(1000, "ended");
}

/// Behind the Cloudflare Tunnel every connection comes from localhost;
/// Cloudflare puts the client's address in CF-Connecting-IP.
function clientIp(req) {
  const cf = req.headers["cf-connecting-ip"];
  return typeof cf === "string" && cf !== "" ? cf : req.socket.remoteAddress ?? "unknown";
}

let totalBytes = 0;

const EndReasonName = Object.fromEntries(Object.entries(EndReason).map(([k, v]) => [v, k]));
/// One line per match event, for the service journal. Only the code's
/// first characters: enough to follow a match, not enough to watch it.
function log(room, what) {
  console.log(`match ${room.id.slice(0, 6)}: ${what}`);
}

// --- rooms -------------------------------------------------------------------

/** @type {Map<string, Room>} */
const rooms = new Map();

class Room {
  constructor(id, ip, info, header, listed, passwords) {
    const now = Date.now();
    this.id = id;
    this.ip = ip;
    this.info = info; // decoded MatchInfo
    this.header = header;
    this.listed = listed;
    /// Per player (P1, P2): {salt, hash} as Buffers, or null.
    this.passwords = [0, 1].map((i) => {
      const p = passwords[i];
      return p?.salt?.length && p?.hash?.length === 32 ? { salt: Buffer.from(p.salt), hash: Buffer.from(p.hash) } : null;
    });
    this.resumeToken = randomBytes(32).toString("hex");
    this.resumeHash = sha256(this.resumeToken);
    this.startedAt = now;
    this.lastHostAt = now;
    this.nextFrame = null;
    this.inputs = []; // {firstFrame, frameCount, data}
    this.inputBytes = 0;
    this.streamBytes = header.length;
    this.snap = null; // {frame, totalSize, pieces: [{offset, data}]}
    this.pend = null; // the same, plus received
    this.host = null;
    this.hostGoneAt = null;
    /** @type {Set<import("ws").WebSocket>} */
    this.viewers = new Set();
    this.stored = 0;
    this.store(header.length);
  }

  store(n) {
    this.stored += n;
    totalBytes += n;
  }

  joined() {
    return [...this.viewers].filter((v) => v.state.joined);
  }

  fanOut(bytes) {
    for (const v of this.joined()) send(v, bytes);
  }

  sendViewerCount() {
    if (this.host) send(this.host, encode({ viewers: { count: this.joined().length } }));
  }

  end(reason, completed = false) {
    if (!rooms.has(this.id)) return;
    log(this, `ended: ${EndReasonName[reason] ?? reason}${completed ? " (completed)" : ""}, ${this.nextFrame ?? 0} frames`);
    rooms.delete(this.id);
    totalBytes -= this.stored;
    this.stored = 0;
    for (const v of this.viewers) sendEnded(v, reason, completed);
    if (this.host) {
      this.host.state.active = false;
      sendEnded(this.host, reason, completed);
    }
    this.viewers.clear();
    this.inputs = [];
    this.snap = this.pend = null;
  }

  // --- the host ---

  hostMessage(ws, msg, size) {
    const now = Date.now();
    if (this.streamBytes + size > L.maxStreamBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    switch (msg.which) {
      case "inputs":
        return this.hostInputs(msg.inputs, size, now);
      case "snapshot":
        return this.hostSnapshot(msg.snapshot, size, now);
      case "end":
        return this.end(EndReason.REASON_HOST_ENDED, msg.end.completed === true);
      default:
        return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
  }

  hostInputs(inputs, size, now) {
    const firstFrame = inputs.firstFrame ?? 0;
    const frameCount = inputs.frameCount ?? 0;
    const data = inputs.data ?? new Uint8Array(0);
    if (frameCount === 0 || (this.nextFrame != null && firstFrame !== this.nextFrame)) {
      return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
    if (this.inputBytes + data.length > L.maxInputBytes || totalBytes + data.length > L.maxTotalBytes) {
      return this.end(EndReason.REASON_TOO_MUCH_DATA);
    }
    this.inputs.push({ firstFrame, frameCount, data });
    this.nextFrame = firstFrame + frameCount;
    this.inputBytes += data.length;
    this.streamBytes += size;
    this.lastHostAt = now;
    this.store(data.length);
    this.fanOut(encode({ inputs: { firstFrame, frameCount, data } }));
  }

  hostSnapshot(piece, size, now) {
    const frame = piece.frame ?? 0;
    const totalSize = piece.totalSize ?? 0;
    const offset = piece.offset ?? 0;
    const data = piece.data ?? new Uint8Array(0);
    if (totalSize > L.maxSnapshotBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    if (offset === 0) {
      if (totalSize === 0 || (this.snap != null && frame < this.snap.frame)) {
        return this.end(EndReason.REASON_PROTOCOL_ERROR);
      }
      // A new snapshot; an unfinished one is dropped.
      this.dropPending();
      this.pend = { frame, totalSize, received: 0, pieces: [] };
    } else if (this.pend == null || this.pend.frame !== frame || this.pend.totalSize !== totalSize || this.pend.received !== offset) {
      return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
    if (data.length === 0 || this.pend.received + data.length > totalSize) {
      return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
    if (totalBytes + data.length > L.maxTotalBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    this.pend.pieces.push({ offset, data });
    this.pend.received += data.length;
    this.store(data.length);
    this.streamBytes += size;
    this.lastHostAt = now;
    if (this.pend.received === totalSize) {
      // Finished: it replaces the previous snapshot. Viewers are only told.
      if (this.snap) this.store(-this.snap.totalSize);
      this.snap = { frame, totalSize, pieces: this.pend.pieces };
      this.pend = null;
      this.fanOut(encode({ snapshotAvailable: { frame, totalSize } }));
    }
  }

  dropPending() {
    if (this.pend) this.store(-this.pend.received);
    this.pend = null;
  }

  /// The host's socket closed without End: wait for a Resume.
  hostGone() {
    log(this, "host connection closed; waiting for it to resume");
    this.host = null;
    this.hostGoneAt = Date.now();
    this.fanOut(encode({ hostReconnecting: {} }));
  }

  resume(ws, token) {
    if (!sameBytes(sha256(token ?? ""), this.resumeHash)) return refuse(ws, RefuseReason.REASON_BAD_RESUME_TOKEN);
    const wasGone = this.hostGoneAt != null;
    log(this, wasGone ? "host resumed" : "host resumed on a new connection (old one replaced)");
    // The old socket may still look open (a half-dead connection): this
    // one replaces it.
    if (this.host) {
      const old = this.host;
      old.state.active = false;
      sendEnded(old, EndReason.REASON_HOST_RESUMED);
    }
    // An unfinished snapshot is dropped: the host sends it again.
    this.dropPending();
    this.host = ws;
    this.hostGoneAt = null;
    this.lastHostAt = Date.now();
    ws.state.active = true;
    ws.state.room = this;
    send(ws, encode({ resumed: { nextFrame: this.nextFrame ?? 0, hasInputs: this.nextFrame != null } }));
    if (wasGone) this.fanOut(encode({ hostBack: {} }));
    this.sendViewerCount();
  }

  // --- viewers ---

  join(ws, join) {
    if (this.joined().length >= L.maxViewers) return refuse(ws, RefuseReason.REASON_ROOM_FULL);
    // A password unlocks the screens of the player it belongs to.
    const password = join.password ?? "";
    const withPassword = this.passwords.map((p) => p != null && password !== "" && sameBytes(sha256(p.salt, password), p.hash));
    if (password !== "" && !withPassword.some((w) => w)) return refuse(ws, RefuseReason.REASON_WRONG_PASSWORD);
    const players = this.info.players ?? [];
    const access = [0, 1].map((i) => ({
      preset: (withPassword[i] ? players[i]?.passwordPreset : players[i]?.publicPreset) ?? 0,
      withPassword: withPassword[i],
    }));
    this.viewers.add(ws);
    send(
      ws,
      encode({
        joined: {
          matchId: this.id,
          info: this.info,
          header: this.header,
          startedAtMs: this.startedAt,
          access,
          listed: this.listed,
        },
      }),
    );
    let snapFrame;
    if (!join.fromStart && this.snap != null) {
      snapFrame = this.snap.frame;
      this.sendSnapshot(ws);
    }
    this.sendInputsAfter(ws, snapFrame ?? -1);
    if (this.hostGoneAt != null) send(ws, encode({ hostReconnecting: {} }));
    ws.state.joined = true;
    ws.state.snapFrame = snapFrame;
    this.sendViewerCount();
  }

  requestSnapshot(ws) {
    if (this.snap == null || ws.state.snapFrame === this.snap.frame) return;
    send(ws, encode({ catchUp: { frame: this.snap.frame, totalSize: this.snap.totalSize, nextFrame: this.nextFrame ?? this.snap.frame } }));
    this.sendSnapshot(ws);
    this.sendInputsAfter(ws, this.snap.frame);
    ws.state.snapFrame = this.snap.frame;
  }

  sendSnapshot(ws) {
    const { frame, totalSize, pieces } = this.snap;
    for (const p of pieces) send(ws, encode({ snapshot: { frame, totalSize, offset: p.offset, data: p.data } }));
  }

  /// Every stored chunk that ends after `sinceFrame`, merged into larger
  /// messages.
  sendInputsAfter(ws, sinceFrame) {
    let run = null;
    const flush = () => {
      if (run == null) return;
      send(ws, encode({ inputs: { firstFrame: run.first, frameCount: run.count, data: Buffer.concat(run.parts) } }));
      run = null;
    };
    for (const c of this.inputs) {
      if (c.firstFrame + c.frameCount <= sinceFrame) continue;
      if (run != null && run.bytes + c.data.length > REPLAY_MERGE_BYTES) flush();
      if (run == null) run = { first: c.firstFrame, count: 0, parts: [], bytes: 0 };
      run.count += c.frameCount;
      run.parts.push(c.data);
      run.bytes += c.data.length;
    }
    flush();
  }

  /// Timeouts, once a second.
  tick(now) {
    if (this.hostGoneAt != null) {
      if (now - this.hostGoneAt >= L.hostGraceMs) return this.end(EndReason.REASON_HOST_LEFT);
    } else if (now - this.lastHostAt > L.idleMs) {
      return this.end(EndReason.REASON_IDLE);
    }
    if (now - this.startedAt > L.maxMatchMs) return this.end(EndReason.REASON_TOO_LONG);
  }
}

// --- connections -------------------------------------------------------------

function startMatch(ws, start) {
  const header = start.header ?? new Uint8Array(0);
  if (header.length > L.maxHeaderBytes) return refuse(ws, RefuseReason.REASON_TOO_LARGE);
  if (rooms.size >= L.maxMatches || totalBytes + header.length > L.maxTotalBytes) {
    return refuse(ws, RefuseReason.REASON_SERVER_FULL);
  }
  let fromIp = 0;
  for (const r of rooms.values()) if (r.ip === ws.state.ip) fromIp++;
  if (fromIp >= L.matchesPerIp) return refuse(ws, RefuseReason.REASON_TOO_MANY_FROM_ADDRESS);
  const id = start.matchId ?? "";
  if (!MATCH_ID_RE.test(id)) return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
  if (rooms.has(id)) return refuse(ws, RefuseReason.REASON_MATCH_ID_TAKEN);
  const info = MatchInfo.toObject(MatchInfo.decode(MatchInfo.encode(start.info ?? {}).finish()), { defaults: false });
  const room = new Room(id, ws.state.ip, info, Buffer.from(header), start.listed === true, start.passwords ?? []);
  rooms.set(room.id, room);
  log(room, `started (${room.listed ? "listed" : "unlisted"})`);
  room.host = ws;
  ws.state.active = true;
  ws.state.room = room;
  send(ws, encode({ started: { matchId: room.id, resumeToken: room.resumeToken } }));
}

function hostMessage(ws, data) {
  const st = ws.state;
  const room = st.active ? st.room : null;
  const fail = (endReason, refuseReason) => (room ? room.end(endReason) : refuse(ws, refuseReason));
  if (data.length > L.maxMessageBytes) return fail(EndReason.REASON_TOO_MUCH_DATA, RefuseReason.REASON_TOO_LARGE);
  let msg;
  try {
    msg = ToServer.decode(data);
  } catch {
    return fail(EndReason.REASON_PROTOCOL_ERROR, RefuseReason.REASON_PROTOCOL_ERROR);
  }
  if (msg.which === "ping") {
    // A host's ping keeps its match from going idle.
    if (room) room.lastHostAt = Date.now();
    return send(ws, encode({ pong: {} }));
  }
  if (!st.active && !st.done) {
    if (msg.which === "start") {
      st.done = true;
      return startMatch(ws, msg.start);
    }
    if (msg.which === "resume") {
      st.done = true;
      const r = rooms.get(msg.resume.matchId ?? "");
      if (r == null) return refuse(ws, RefuseReason.REASON_NOT_FOUND);
      return r.resume(ws, msg.resume.resumeToken);
    }
  }
  if (room == null || !rooms.has(room.id)) return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
  room.hostMessage(ws, msg, data.length);
}

function viewerMessage(ws, data) {
  const st = ws.state;
  if (data.length > MAX_VIEWER_MESSAGE_BYTES) return refuse(ws, RefuseReason.REASON_TOO_LARGE);
  let msg;
  try {
    msg = ToServer.decode(data);
  } catch {
    return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
  }
  if (msg.which === "ping") return send(ws, encode({ pong: {} }));
  if (st.joined) {
    const room = rooms.get(st.matchId);
    if (room == null) return refuse(ws, RefuseReason.REASON_NOT_FOUND);
    if (msg.which === "requestSnapshot") return room.requestSnapshot(ws);
    return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
  }
  if (msg.which !== "join") return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
  // The code is the key: a wrong one reads as no such match, whether or
  // not the match is listed.
  const id = msg.join.matchId ?? "";
  const room = MATCH_ID_RE.test(id) ? rooms.get(id) : undefined;
  if (room == null) return refuse(ws, RefuseReason.REASON_NOT_FOUND);
  pendingViewers.delete(ws);
  st.matchId = id;
  room.join(ws, msg.join);
}

// A host's messages can be a whole snapshot piece; a viewer's are tiny.
// ws closes a socket outright past maxPayload, so the host's is set above
// the limit the code checks (which ends the match with a reason).
const hostWss = new WebSocketServer({ noServer: true, maxPayload: L.maxMessageBytes * 2 });
const viewerWss = new WebSocketServer({ noServer: true, maxPayload: 64 * KB });

hostWss.on("connection", (ws, req) => {
  ws.state = { role: "host", ip: clientIp(req), connectedAt: Date.now(), active: false, room: null };
  pendingHosts.add(ws);
  ws.on("message", (data, isBinary) => {
    if (!isBinary) {
      if (ws.state.active && ws.state.room) ws.state.room.end(EndReason.REASON_PROTOCOL_ERROR);
      else refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
      return;
    }
    if (ws.state.active) pendingHosts.delete(ws);
    hostMessage(ws, data);
    if (ws.state.active) pendingHosts.delete(ws);
  });
  ws.on("close", () => {
    pendingHosts.delete(ws);
    const room = ws.state.room;
    if (ws.state.active && room && room.host === ws && rooms.has(room.id)) room.hostGone();
  });
  ws.on("error", () => {});
});

viewerWss.on("connection", (ws) => {
  ws.state = { role: "viewer", matchId: null, connectedAt: Date.now(), joined: false };
  pendingViewers.add(ws);
  ws.on("message", (data, isBinary) => {
    if (!isBinary) return refuse(ws, RefuseReason.REASON_PROTOCOL_ERROR);
    viewerMessage(ws, data);
  });
  ws.on("close", () => {
    pendingViewers.delete(ws);
    const r = ws.state.matchId != null ? rooms.get(ws.state.matchId) : undefined;
    if (r && r.viewers.delete(ws) && ws.state.joined) r.sendViewerCount();
  });
  ws.on("error", () => {});
});

/// Host sockets that haven't sent Start or Resume yet, and viewer sockets
/// that haven't joined a match.
const pendingHosts = new Set();
const pendingViewers = new Set();

function liveList() {
  // Listed matches only: an unlisted match's code never shows here.
  const matches = [...rooms.values()]
    .filter((r) => r.listed)
    .sort((a, b) => a.startedAt - b.startedAt || (a.id < b.id ? -1 : 1))
    .map((r) => ({
      matchId: r.id,
      info: r.info,
      startedAtMs: r.startedAt,
      viewers: r.joined().length,
    }));
  return LiveList.encode(LiveList.fromObject({ matches })).finish();
}

const server = createServer((req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  if (req.method === "GET" && url.pathname === "/ok") {
    res.writeHead(200, { "Content-Type": "text/plain" }).end("ok");
  } else if (req.method === "GET" && url.pathname === "/live") {
    res.writeHead(200, { "Content-Type": "application/x-protobuf", "Cache-Control": "no-store" }).end(liveList());
  } else if (url.pathname === "/spectate/host" || url.pathname === "/spectate/watch") {
    res.writeHead(426, { "Content-Type": "text/plain" }).end("expected a websocket");
  } else {
    res.writeHead(404, { "Content-Type": "text/plain" }).end("not found");
  }
});

server.on("upgrade", (req, socket, head) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  const reject = (status, text) => {
    socket.end(`HTTP/1.1 ${status} ${text}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
  };
  // Match codes travel in the first message, never in the URL.
  if (url.pathname === "/spectate/host") {
    hostWss.handleUpgrade(req, socket, head, (ws) => hostWss.emit("connection", ws, req));
  } else if (url.pathname === "/spectate/watch") {
    viewerWss.handleUpgrade(req, socket, head, (ws) => viewerWss.emit("connection", ws, req));
  } else {
    reject(404, "Not Found");
  }
});

setInterval(() => {
  const now = Date.now();
  for (const r of [...rooms.values()]) r.tick(now);
  // A host that never sends Start (or Resume) goes after the idle time,
  // a viewer that never joins after JOIN_TIMEOUT_MS.
  for (const h of pendingHosts) {
    if (now - h.state.connectedAt > L.idleMs) {
      pendingHosts.delete(h);
      sendEnded(h, EndReason.REASON_IDLE);
    }
  }
  for (const v of pendingViewers) {
    if (now - v.state.connectedAt > JOIN_TIMEOUT_MS) {
      pendingViewers.delete(v);
      refuse(v, RefuseReason.REASON_PROTOCOL_ERROR);
    }
  }
}, 1000).unref();

server.listen(L.port, L.host, () => {
  console.log(`sango-spectate-server listening on ${L.host}:${L.port} (proto ${protoPath})`);
});

for (const sig of ["SIGINT", "SIGTERM"]) {
  process.on(sig, () => {
    for (const r of [...rooms.values()]) r.end(EndReason.REASON_HOST_LEFT);
    server.close();
    setTimeout(() => process.exit(0), 500).unref();
  });
}

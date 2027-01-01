// Sango's live spectating relay: a Node.js program on a server of our own
// behind a Cloudflare Tunnel (README.md). Protocol: proto/spectate.proto,
// paths /live, /spectate/host, /spectate/watch. (It began as a Durable
// Objects relay inside the matchmaking Worker, removed in favour of this.)
// Live matches are kept in memory: a restart drops them, and the players'
// Sangos bring them back. The ended ones still shown are kept in a file too.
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

import { createHash, createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import protobuf from "protobufjs";
import { WebSocketServer } from "ws";
import { isPagesHost, makePages } from "./pages.mjs";

// --- protocol ----------------------------------------------------------------

const protoPath = process.env.SPECTATE_PROTO ?? fileURLToPath(new URL("./proto/spectate.proto", import.meta.url));
if (!existsSync(protoPath)) throw new Error(`${protoPath} not found`);
const root = await protobuf.load(protoPath);
const ToServer = root.lookupType("sango.spectate.ToServer");
const FromServer = root.lookupType("sango.spectate.FromServer");
const MatchInfo = root.lookupType("sango.spectate.MatchInfo");
const LiveList = root.lookupType("sango.spectate.LiveList");
const EndReason = root.lookupEnum("sango.spectate.FromServer.Ended.Reason").values;
const {
  DISCONNECT_REASON_UNSPECIFIED: UNKNOWN_DISCONNECT,
  DISCONNECT_REASON_TIMEOUT: TIMEOUT,
  DISCONNECT_REASON_QUIT: QUIT,
} = root.lookupEnum("sango.spectate.DisconnectReason").values;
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
  /// How long an End blaming a player whose upload still looks up waits
  /// for that upload to go (inside the sender's 10 s wait for Ended).
  blameWaitMs: numberVar("SPECTATE_BLAME_WAIT_SECONDS", 5) * 1000,
  /// When every upload of a match closes, this is fetched to tell the
  /// relay's own network going from the players': unreachable, the
  /// match ended by an error here.
  reachUrl: process.env.SPECTATE_REACH_URL ?? "https://1.1.1.1/",
  /// A sender is asked for a fresh snapshot at most this often per match.
  freshEveryMs: numberVar("SPECTATE_FRESH_SNAPSHOT_SECONDS", 10) * 1000,
  /// All rooms' stored bytes together (inputs, snapshots, headers): the
  /// box's memory. A match whose data would pass it ends.
  maxTotalBytes: numberVar("SPECTATE_MAX_TOTAL_MB", 600) * MB,
  /// A viewer whose unsent backlog passes this is too slow and is closed,
  /// so one bad connection can't fill the memory.
  maxViewerBacklog: numberVar("SPECTATE_MAX_VIEWER_BACKLOG_MB", 32) * MB,
};
const JOIN_TIMEOUT_MS = 15_000;
/// A match's statistics in an End: a few KB; anything far past is junk.
const MAX_STATS_BYTES = 512 * KB;
/// A snapshot this close behind the newest input (2 s) is fresh enough.
const FRESH_ENOUGH_FRAMES = 120;
/// A snapshot this recent (10 s) is sent to a viewer that asks for a
/// fresh one while a fresher one is made: it catches up from there.
const RECENT_FRAMES = 600;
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

/// The service's state folder, kept across restarts (none: nothing is).
const STATE_DIR = process.env.SPECTATE_STATE_DIR ?? process.env.STATE_DIRECTORY;

/// The relay's own secret, kept across restarts: resume tokens are made
/// from it (`resumeTokenFor`), so a sender can bring a match back after a
/// restart and the relay can check its token without remembering the
/// match. In SPECTATE_SECRET (hex), else a file in the service's state
/// folder (made the first time), else one for this run only.
function loadSecret() {
  if (/^[0-9a-f]{64,}$/i.test(process.env.SPECTATE_SECRET ?? "")) return Buffer.from(process.env.SPECTATE_SECRET, "hex");
  if (STATE_DIR) {
    const file = join(STATE_DIR, "secret");
    try {
      const kept = Buffer.from(readFileSync(file, "utf8").trim(), "hex");
      if (kept.length >= 32) return kept;
    } catch {}
    const made = randomBytes(32);
    try {
      mkdirSync(STATE_DIR, { recursive: true });
      writeFileSync(file, made.toString("hex"), { mode: 0o600 });
      return made;
    } catch (e) {
      console.error(`relay secret ${file}: ${e.message}; matches won't survive a restart`);
    }
  }
  return randomBytes(32);
}
const SECRET = loadSecret();
/// The resume token of seat `slot` (0 = P1) of match `id` whose senders'
/// proof hashes to `proofHash` (null: none). Bound to the proof, so a
/// match opened under a public code by someone else gets other tokens.
const resumeTokenFor = (id, slot, proofHash) =>
  createHmac("sha256", SECRET).update(`resume:${id}:${slot}:${proofHash ? proofHash.toString("hex") : ""}`).digest("hex");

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
function sendEnded(ws, reason, completed = false, extra = {}) {
  if (ws.readyState === ws.OPEN) ws.send(encode({ ended: { reason, completed, ...extra } }));
  ws.close(1000, "ended");
}

/// Whether the outside answers within 4 s (any HTTP answer counts).
async function reachOutside() {
  try {
    await fetch(L.reachUrl, { method: "HEAD", signal: AbortSignal.timeout(4000) });
    return true;
  } catch {
    return false;
  }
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

/// One sender of a match: a player's Sango uploading it.
class Sender {
  constructor(slot, roomId, proofHash) {
    this.slot = slot;
    this.resumeToken = resumeTokenFor(roomId, slot, proofHash);
    this.resumeHash = sha256(this.resumeToken);
    /** @type {import("ws").WebSocket | null} */
    this.ws = null;
    /// Logged once: this sender's inputs differed from what was kept.
    this.disagreed = false;
  }
}

class Room {
  /// The latest readings stay private to the room. A visibility change
  /// can reveal the last reading before another one arrives.
  #live = [];

  constructor(id, ip, info, header, listed, passwords, proof, hidden) {
    const now = Date.now();
    this.id = id;
    this.ip = ip;
    this.info = info; // decoded MatchInfo
    this.header = header;
    this.listed = listed;
    /// Per player (P1, P2): "don't allow spectators" (an older Sango
    /// sends none: as `listed` says, for both).
    this.hidden = Array.isArray(hidden) && hidden.length === 2 ? hidden.map((h) => h === true) : [!listed, !listed];
    /// Rounds each player (P1, P2) has won, as the senders report them
    /// (null until a round ends).
    this.roundsWon = null;
    this.turn = 0;
    this.disconnected = 0;
    this.disconnectReason = UNKNOWN_DISCONNECT;
    /// An End blaming a player whose upload still looked up, waiting a
    /// little for that upload to go: { claimed, by, reason, results, timer }.
    this.pendingEnd = null;
    /// The match ended by the relay's doing (its limits, its errors, its
    /// network or its shutdown), not the players'.
    this.error = false;
    /// While every upload is gone: whether the outside was reachable
    /// then (null: not known yet).
    this.reachable = null;
    /// Per player (P1, P2): {salt, hash} as Buffers, or null.
    this.passwords = [0, 1].map((i) => {
      const p = passwords[i];
      return p?.salt?.length && p?.hash?.length === 32 ? { salt: Buffer.from(p.salt), hash: Buffer.from(p.hash) } : null;
    });
    /// What a second sender must show (see Start.sender_proof), hashed;
    /// null when the first sender brought none (it uploads alone).
    this.proofHash = proof?.length === 32 ? sha256(proof) : null;
    /** @type {Map<number, Sender>} by player slot */
    this.senders = new Map();
    this.startedAt = now;
    /// Brought back after the relay lost it (`Start.restore_token`).
    this.restored = false;
    this.lastHostAt = now;
    this.nextFrame = null;
    /// The input stream's length in bytes, as kept.
    this.streamLen = 0;
    this.inputs = []; // {firstFrame, frameCount, data, byteOffset}
    this.inputBytes = 0;
    this.streamBytes = header.length;
    this.snap = null; // {frame, totalSize, pieces: [{offset, data}]}
    /// When the last connected sender left (null while one is here).
    this.hostGoneAt = null;
    /// When a sender was last asked for a fresh snapshot, and which
    /// sender's snapshots came last (asked first).
    this.askedAt = -Infinity;
    this.snapSlot = null;
    this.askTimer = null;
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

  /// The senders' open sockets.
  hostSockets() {
    return [...this.senders.values()].map((s) => s.ws).filter((ws) => ws != null);
  }

  /// The joined viewers' nicknames (anonymous ones left out).
  viewerNames() {
    return this.joined()
      .map((v) => v.state.name)
      .filter((n) => n);
  }

  /// Tell the senders and every joined viewer how many are watching
  /// and who (older Sangos watching ignore it).
  sendViewerCount() {
    const msg = encode({ viewers: { count: this.joined().length, names: this.viewerNames() } });
    for (const ws of this.hostSockets()) send(ws, msg);
    this.fanOut(msg);
  }

  /// This match as the public list shows it.
  listEntry() {
    const live = this.#live.map(({ noise, ...player }, i) => {
      if (noise != null && this.showsNoise(i)) player.noise = noise;
      return player;
    });
    return {
      matchId: this.id,
      info: this.info,
      startedAtMs: this.startedAt,
      viewers: this.joined().length,
      roundsWon: this.roundsWon ?? [],
      live,
      turn: this.turn,
      disconnected: this.disconnected,
      disconnectReason: this.disconnectReason,
      error: this.error,
      viewerNames: this.viewerNames(),
    };
  }

  /// Seat `ws` as the sender for player `slot`, and tell it so.
  addSender(ws, slot) {
    const sender = new Sender(slot, this.id, this.proofHash);
    this.senders.set(slot, sender);
    this.attach(ws, sender, encode({ started: { matchId: this.id, resumeToken: sender.resumeToken, startedAtMs: this.startedAt } }));
  }

  /// Seat `ws` as `sender`'s socket, answer it with `first`, then tell
  /// the viewers (a sender is back) and the senders (the viewer count,
  /// after a resume or once there are viewers).
  attach(ws, sender, first, resumed = false) {
    sender.ws = ws;
    ws.state.active = true;
    ws.state.room = this;
    ws.state.sender = sender;
    ws.state.pend = null;
    this.lastHostAt = Date.now();
    send(ws, first);
    if (this.hostGoneAt != null) {
      this.hostGoneAt = null;
      this.fanOut(encode({ hostBack: {} }));
    }
    if (resumed || this.joined().length > 0) this.sendViewerCount();
  }

  /// A blamed disconnect waited on ([`pendingEnd`]): end it so.
  settlePending(disconnected) {
    const pending = this.pendingEnd;
    if (pending == null) return;
    clearTimeout(pending.timer);
    this.pendingEnd = null;
    this.disconnected = disconnected;
    this.disconnectReason = pending.reason;
    this.end(EndReason.REASON_HOST_ENDED, false, pending.results);
  }

  end(reason, completed = false, results = null) {
    if (!rooms.has(this.id)) return;
    if (this.pendingEnd != null) {
      clearTimeout(this.pendingEnd.timer);
      this.pendingEnd = null;
    }
    // The relay's own doing: an ERROR, not the players'.
    const relays = [EndReason.REASON_IDLE, EndReason.REASON_TOO_LONG, EndReason.REASON_TOO_MUCH_DATA, EndReason.REASON_PROTOCOL_ERROR];
    if (relays.includes(reason) || (reason === EndReason.REASON_HOST_LEFT && this.reachable === false)) {
      this.error = true;
    } else if (reason === EndReason.REASON_HOST_LEFT && !this.disconnected) {
      // Every upload went and none came back, the relay fine: the
      // players' doing, and either may have left first.
      this.disconnected = 3;
    }
    log(this, `ended: ${EndReasonName[reason] ?? reason}${completed ? " (completed)" : ""}, ${this.nextFrame ?? 0} frames`);
    rooms.delete(this.id);
    // An ended match stays a while, its page and embed showing how it
    // ended; a listed one in the list too.
    finished.push({ ...this.listEntry(), viewers: 0, viewerNames: [], endedAtMs: Date.now(), listed: this.listed });
    pruneFinished(Date.now());
    saveFinished();
    this.#live = [];
    if (this.askTimer != null) clearTimeout(this.askTimer);
    totalBytes -= this.stored;
    this.stored = 0;
    // Viewers get the match's statistics with it, for the results screen.
    const extra = results ? { stats: results.stats, statsPlayer: results.player } : {};
    if (this.disconnected) extra.disconnected = this.disconnected;
    for (const v of this.viewers) sendEnded(v, reason, completed, extra);
    for (const ws of this.hostSockets()) {
      ws.state.active = false;
      sendEnded(ws, reason, completed);
    }
    this.viewers.clear();
    this.inputs = [];
    this.snap = null;
  }

  // --- the host ---

  hostMessage(ws, msg, size) {
    const now = Date.now();
    if (this.streamBytes + size > L.maxStreamBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    switch (msg.which) {
      case "inputs":
        return this.hostInputs(ws, msg.inputs, size, now);
      case "snapshot":
        return this.hostSnapshot(ws, msg.snapshot, size, now);
      case "score": {
        // Small numbers for the list: a match is a handful of rounds.
        const won = (msg.score.roundsWon ?? []).slice(0, 2).map((n) => Math.min(n >>> 0, 99));
        if (won.length === 2) this.roundsWon = won;
        return;
      }
      case "live": {
        // Keep only the most recent pair. listEntry filters private Noise.
        const players = (msg.live.players ?? []).slice(0, 2).map((p) => {
          const out = {
            hp: Math.min(p.hp >>> 0, 99999),
            maxHp: Math.min(p.maxHp >>> 0, 99999),
            hpBug: Math.min(p.hpBug >>> 0, 4),
            hpBugCounter: Math.min(p.hpBugCounter >>> 0, 255),
            noiseBand: Math.min(p.noiseBand >>> 0, 2),
            customScreen: p.customScreen === true,
          };
          if (p.noise != null) out.noise = Math.min(p.noise >>> 0, 99999);
          return out;
        });
        if (players.length === 2) this.#live = players;
        this.turn = Math.min(msg.live.turn >>> 0, 99);
        return;
      }
      case "settings":
        return this.hostSettings(ws, msg.settings);
      case "end": {
        const stats = msg.end.stats?.length ? Buffer.from(msg.end.stats) : null;
        const results = stats && stats.length <= MAX_STATS_BYTES ? { stats, player: ws.state.sender?.slot ?? 0 } : null;
        // A disconnect, as this sender saw it: the other player left.
        const claimed = (msg.end.disconnected >>> 0) - 1;
        const by = ws.state.sender?.slot;
        const completed = msg.end.completed === true;
        const blamesOpponent = !completed && (claimed === 0 || claimed === 1) && claimed !== by;
        const ownQuit = !completed && claimed === -1 && msg.end.disconnectReason === QUIT;
        const reported = msg.end.disconnectReason;
        const reason = blamesOpponent && (reported === TIMEOUT || reported === QUIT) ? reported : UNKNOWN_DISCONNECT;
        const pending = this.pendingEnd;
        if (pending != null) {
          // A resumed sender can repeat its End. Wait for the other player.
          if (by === pending.by) return;
          clearTimeout(pending.timer);
          this.pendingEnd = null;
          this.disconnected = blamesOpponent ? 3 : pending.claimed + 1;
          // A self-reported quit takes precedence. If both blame the other
          // player, keep the known reason unless their reports conflict.
          this.disconnectReason = ownQuit ? QUIT : pending.reason || reason;
          if (reason && pending.reason && reason !== pending.reason) this.disconnectReason = UNKNOWN_DISCONNECT;
          return this.end(EndReason.REASON_HOST_ENDED, false, pending.results ?? results);
        }
        if (blamesOpponent) {
          if (this.senders.get(claimed)?.ws == null) {
            this.disconnected = claimed + 1;
            this.disconnectReason = reason;
          } else {
            // Their upload still looks up: a Sango that closed loses
            // its link to the other player and to the relay at once, but
            // the relay may hear of it last. Wait a little for it to go
            // (they left) or speak.
            this.pendingEnd = {
              claimed,
              by,
              reason,
              results,
              timer: setTimeout(() => this.settlePending(3), L.blameWaitMs),
            };
            log(this, `P${by + 1} says P${claimed + 1} left; waiting for P${claimed + 1}'s upload`);
            return;
          }
        } else if (!completed && by != null && (ownQuit || this.senders.size === 2)) {
          // A player said they quit, or one of two uploads ended the
          // match without blaming anyone (legacy attribution).
          this.disconnected = by + 1;
          if (ownQuit) this.disconnectReason = QUIT;
        }
        return this.end(EndReason.REASON_HOST_ENDED, completed, results);
      }
      default:
        return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
  }

  /// A sender's chunk. Both senders' streams are the same bytes, so the
  /// part of it already kept is only checked against what was kept, and
  /// the rest (from the kept stream's end, a frame boundary in both) is
  /// kept and sent on.
  hostInputs(ws, inputs, size, now) {
    const firstFrame = inputs.firstFrame ?? 0;
    const frameCount = inputs.frameCount ?? 0;
    const data = Buffer.from(inputs.data ?? new Uint8Array(0));
    const sender = ws.state.sender;
    if (frameCount === 0 || data.length === 0) return this.end(EndReason.REASON_PROTOCOL_ERROR);
    this.streamBytes += size;
    this.lastHostAt = now;
    const kept = this.nextFrame ?? 0;
    // A sender that gives no offset (one that uploads alone) sends each
    // chunk where the kept stream ends.
    const given = inputs.byteOffset;
    const givenNumber = typeof given === "number" ? given : (given?.toNumber?.() ?? 0);
    const offset = givenNumber === 0 && firstFrame === kept ? this.streamLen : givenNumber;
    const endFrame = firstFrame + frameCount;
    // A chunk past the kept end leaves a hole: a sender's own stream is
    // contiguous, and resumes where the kept one ends, so this is a
    // sender that went wrong. With another sender its chunks are dropped,
    // not the match; alone, the match ends.
    if (firstFrame > kept || offset > this.streamLen) {
      if (this.senders.size < 2) return this.end(EndReason.REASON_PROTOCOL_ERROR);
      return this.disagree(sender, `a chunk from frame ${firstFrame}, kept up to ${kept}`);
    }
    const overlap = Math.min(this.streamLen - offset, data.length);
    if (overlap > 0 && !this.keptEquals(offset, data.subarray(0, overlap))) {
      return this.disagree(sender, `frames from ${firstFrame}`);
    }
    if (endFrame <= kept) return; // all of it kept already
    if (overlap === data.length) return this.disagree(sender, `frames to ${endFrame} in no new bytes`);
    const fresh = data.subarray(overlap);
    if (this.inputBytes + fresh.length > L.maxInputBytes || totalBytes + fresh.length > L.maxTotalBytes) {
      return this.end(EndReason.REASON_TOO_MUCH_DATA);
    }
    const chunk = { firstFrame: kept, frameCount: endFrame - kept, data: fresh, byteOffset: this.streamLen };
    this.inputs.push(chunk);
    this.nextFrame = endFrame;
    this.streamLen += fresh.length;
    this.inputBytes += fresh.length;
    this.store(fresh.length);
    this.fanOut(encode({ inputs: { firstFrame: chunk.firstFrame, frameCount: chunk.frameCount, data: fresh } }));
  }

  /// Whether the kept stream's bytes from `offset` are `bytes`.
  keptEquals(offset, bytes) {
    let i = this.inputs.length - 1;
    while (i > 0 && this.inputs[i].byteOffset > offset) i--;
    let at = 0;
    for (; i < this.inputs.length && at < bytes.length; i++) {
      const c = this.inputs[i];
      const from = offset + at - c.byteOffset;
      if (from < 0 || from >= c.data.length) return false;
      const n = Math.min(c.data.length - from, bytes.length - at);
      if (!c.data.subarray(from, from + n).equals(bytes.subarray(at, at + n))) return false;
      at += n;
    }
    return at === bytes.length;
  }

  disagree(sender, what) {
    if (sender && !sender.disagreed) {
      sender.disagreed = true;
      log(this, `P${sender.slot + 1}'s upload differs from the kept stream (${what}); keeping the kept one`);
    }
  }

  /// A piece of a sender's snapshot. Each sender's pieces gather on its
  /// own socket; a finished one newer than the kept one replaces it.
  hostSnapshot(ws, piece, size, now) {
    const frame = piece.frame ?? 0;
    const totalSize = piece.totalSize ?? 0;
    const offset = piece.offset ?? 0;
    const data = piece.data ?? new Uint8Array(0);
    const st = ws.state;
    if (totalSize > L.maxSnapshotBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    if (offset === 0) {
      if (totalSize === 0) return this.end(EndReason.REASON_PROTOCOL_ERROR);
      // A new snapshot; this sender's unfinished one is dropped.
      this.dropPending(ws);
      st.pend = { frame, totalSize, received: 0, pieces: [] };
    } else if (st.pend == null || st.pend.frame !== frame || st.pend.totalSize !== totalSize || st.pend.received !== offset) {
      return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
    if (data.length === 0 || st.pend.received + data.length > totalSize) {
      return this.end(EndReason.REASON_PROTOCOL_ERROR);
    }
    if (totalBytes + data.length > L.maxTotalBytes) return this.end(EndReason.REASON_TOO_MUCH_DATA);
    st.pend.pieces.push({ offset, data });
    st.pend.received += data.length;
    this.store(data.length);
    this.streamBytes += size;
    this.lastHostAt = now;
    if (st.pend.received === totalSize) {
      const done = st.pend;
      st.pend = null;
      if (this.snap != null && done.frame <= this.snap.frame) {
        // The other sender's is as new: keep that one.
        this.store(-done.received);
        return;
      }
      // Finished: it replaces the previous snapshot. Viewers are only
      // told, except those waiting for a fresh one, who get it.
      if (this.snap) this.store(-this.snap.totalSize);
      this.snap = { frame, totalSize, pieces: done.pieces };
      this.snapSlot = st.sender?.slot ?? null;
      this.fanOut(encode({ snapshotAvailable: { frame, totalSize } }));
      for (const v of this.joined()) {
        if (v.state.wantsFresh) {
          v.state.wantsFresh = false;
          this.requestSnapshot(v);
        }
      }
    }
  }

  /// A viewer wants to be at the live edge: the latest snapshot if it is
  /// near the newest input, else the next one, asking a sender for it.
  requestFresh(ws) {
    const edge = this.nextFrame ?? 0;
    // A recent snapshot this viewer lacks goes at once (it catches up
    // from there); one within 2 s of the newest input is all it needs.
    if (this.snap != null && ws.state.snapFrame !== this.snap.frame && edge - this.snap.frame <= RECENT_FRAMES) {
      this.requestSnapshot(ws);
      if (edge - this.snap.frame <= FRESH_ENOUGH_FRAMES) return;
    }
    ws.state.wantsFresh = true;
    this.ask();
  }

  /// Ask a sender for a snapshot of now, at most once per
  /// SPECTATE_FRESH_SNAPSHOT_SECONDS: sooner, the ask waits for that.
  /// Asked again after that long while a viewer still waits (the asked
  /// sender may have gone; the other is asked then).
  ask() {
    if (this.askTimer != null) return;
    const wait = this.askedAt + L.freshEveryMs - Date.now();
    if (wait > 0) {
      this.askTimer = setTimeout(() => this.askAgain(), wait);
      return;
    }
    // The sender whose snapshots came last, else whoever is here.
    const senders = [...this.senders.values()].filter((s) => s.ws != null);
    const sender = senders.find((s) => s.slot === this.snapSlot && s.ws != null) ?? senders[0];
    if (sender == null) return;
    this.askedAt = Date.now();
    log(this, `asked P${sender.slot + 1} for a snapshot (frame ${this.nextFrame ?? 0})`);
    send(sender.ws, encode({ snapshotWanted: {} }));
    this.askTimer = setTimeout(() => this.askAgain(), L.freshEveryMs);
  }

  askAgain() {
    this.askTimer = null;
    if (!rooms.has(this.id)) return;
    if (this.joined().some((v) => v.state.wantsFresh)) this.ask();
  }

  dropPending(ws) {
    if (ws.state.pend) this.store(-ws.state.pend.received);
    ws.state.pend = null;
  }

  /// A sender's socket closed without End: wait for it to Resume. The
  /// match goes on for viewers while the other sender is still here.
  hostGone(ws) {
    const sender = ws.state.sender;
    this.dropPending(ws);
    if (sender && sender.ws === ws) sender.ws = null;
    // The blamed player's upload went: they left.
    if (this.pendingEnd != null && sender?.slot === this.pendingEnd.claimed) {
      return this.settlePending(this.pendingEnd.claimed + 1);
    }
    if (this.hostSockets().length > 0) {
      log(this, `P${(sender?.slot ?? 0) + 1}'s upload closed; the other goes on`);
      return;
    }
    log(this, "every upload closed; waiting for one to resume");
    this.hostGoneAt = Date.now();
    // The relay's network, or the players'? Ask the outside.
    this.reachable = null;
    const goneAt = this.hostGoneAt;
    reachOutside().then((ok) => {
      if (this.hostGoneAt !== goneAt) return;
      this.reachable = ok;
      if (!ok) log(this, "the outside isn't reachable from here: the relay's network");
    });
    this.fanOut(encode({ hostReconnecting: {} }));
  }

  resume(ws, token) {
    const hash = sha256(token ?? "");
    const sender = [...this.senders.values()].find((s) => sameBytes(hash, s.resumeHash));
    if (sender == null) return refuse(ws, RefuseReason.REASON_BAD_RESUME_TOKEN);
    log(this, sender.ws ? `P${sender.slot + 1} resumed on a new connection (old one replaced)` : `P${sender.slot + 1} resumed`);
    // The old socket may still look open (a half-dead connection): this
    // one replaces it.
    if (sender.ws) {
      const old = sender.ws;
      old.state.active = false;
      this.dropPending(old);
      sendEnded(old, EndReason.REASON_HOST_RESUMED);
    }
    // Inputs go on from where the kept stream ends (which the other
    // sender may have taken further meanwhile).
    this.attach(ws, sender, encode({ resumed: { nextFrame: this.nextFrame ?? 0, hasInputs: this.nextFrame != null } }), true);
  }

  // --- viewers ---

  /// Whether player `i` (0 = P1) shows their Noise number to everyone
  /// (its `shown`, bit 128; unset, from an older Sango, which leaves it
  /// out itself).
  showsNoise(i) {
    const shown = this.info.players?.[i]?.shown;
    return shown == null || (shown & 128) !== 0;
  }

  /// A sender's player changed their spectator settings mid-match.
  hostSettings(ws, s) {
    const slot = ws.state.sender?.slot;
    const player = this.info.players?.[slot];
    if (slot == null || player == null) return;
    player.shown = (s.shown ?? 0) & 0xffff;
    player.passwordShown = (s.passwordShown ?? 0) & 0xffff;
    this.hidden[slot] = s.hidden === true;
    const listed = !this.hidden[0] && !this.hidden[1];
    if (listed !== this.listed) {
      this.listed = listed;
      log(this, listed ? "listed" : "unlisted");
    }
    this.fanOut(encode({ settings: { player: slot, shown: player.shown, passwordShown: player.passwordShown, listed } }));
  }

  /// Which players' (P1, P2) password `password` is.
  passwordOf(password) {
    return this.passwords.map((p) => p != null && password !== "" && sameBytes(sha256(p.salt, password), p.hash));
  }

  /// What a viewer with `withPassword` (P1, P2) may be shown.
  access(withPassword) {
    const players = this.info.players ?? [];
    return [0, 1].map((i) => ({
      preset: (withPassword[i] ? players[i]?.passwordPreset : players[i]?.publicPreset) ?? 0,
      withPassword: withPassword[i],
    }));
  }

  /// A watching viewer's passwords: either player's (`password`), or
  /// per player (`passwords`, P1 then P2). Unlock what they match.
  unlock(ws, unlock) {
    const st = ws.state;
    const now = Date.now();
    st.unlocks = (st.unlocks ?? 0) + 1;
    const had = st.withPassword ?? [false, false];
    if (st.unlocks > 20 || now - (st.unlockedAt ?? 0) < 1000) {
      st.unlockedAt = now;
      return send(ws, encode({ unlocked: { access: this.access(had), wrong: true, wrongFor: [false, false], tooSoon: true } }));
    }
    st.unlockedAt = now;
    const any = this.passwordOf(unlock.password ?? "");
    const given = [0, 1].map((i) => unlock.passwords?.[i] ?? "");
    const each = given.map((p, i) => p !== "" && this.passwordOf(p)[i]);
    const wrongFor = given.map((p, i) => p !== "" && !each[i]);
    st.withPassword = had.map((h, i) => h || any[i] || each[i]);
    const wrong = (unlock.password ?? "") !== "" && !any.some((m) => m);
    send(ws, encode({ unlocked: { access: this.access(st.withPassword), wrong, wrongFor } }));
  }

  join(ws, join) {
    if (this.joined().length >= L.maxViewers) return refuse(ws, RefuseReason.REASON_ROOM_FULL);
    // A password unlocks the screens of the player it belongs to.
    const password = join.password ?? "";
    const withPassword = this.passwordOf(password);
    if (password !== "" && !withPassword.some((w) => w)) return refuse(ws, RefuseReason.REASON_WRONG_PASSWORD);
    ws.state.withPassword = withPassword;
    const access = this.access(withPassword);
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
          hasSnapshot: this.snap != null,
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
  const slot = start.sender === 1 ? 1 : 0;
  const proof = Buffer.from(start.senderProof ?? new Uint8Array(0));
  let existing = rooms.get(id);
  // Bringing back a match the relay lost: only with this seat's token
  // for this proof.
  const restoring = (start.restoreToken ?? "") !== "";
  if (restoring) {
    const proofHash = proof.length === 32 ? sha256(proof) : null;
    if (!sameBytes(Buffer.from(start.restoreToken), Buffer.from(resumeTokenFor(id, slot, proofHash)))) {
      return refuse(ws, RefuseReason.REASON_BAD_RESUME_TOKEN);
    }
    const sameMatch = existing && existing.proofHash != null && proofHash != null && sameBytes(proofHash, existing.proofHash);
    // Still here (the relay didn't lose it): this sender resumes.
    if (sameMatch && existing.senders.has(slot)) return existing.resume(ws, start.restoreToken);
    // Another match under the code. One brought back first keeps it;
    // one opened afresh meanwhile (the code is public once a match is
    // listed) goes.
    if (existing && !sameMatch && existing.restored) return refuse(ws, RefuseReason.REASON_MATCH_ID_TAKEN);
    if (existing && !sameMatch) {
      log(existing, "taken over by a restored match");
      existing.error = true;
      existing.end(EndReason.REASON_PROTOCOL_ERROR);
      // Not kept as an ended match either.
      const gone = finished.lastIndexOf(finished.findLast((m) => m.matchId === id));
      if (gone >= 0) {
        finished.splice(gone, 1);
        saveFinished();
      }
      existing = null;
    }
  }
  if (existing) {
    // The other player's Sango: one more sender, if it shows the proof
    // the first one brought and its seat is free.
    if (existing.proofHash == null || proof.length !== 32 || !sameBytes(sha256(proof), existing.proofHash) || existing.senders.has(slot)) {
      return refuse(ws, RefuseReason.REASON_MATCH_ID_TAKEN);
    }
    log(existing, `P${slot + 1} uploads too`);
    // Viewers see the match from P1's side by default: P1's header,
    // when P1's Sango came second and nobody has joined yet.
    if (slot === 0 && existing.viewers.size === 0 && header.length > 0) {
      existing.store(header.length - existing.header.length);
      existing.header = Buffer.from(header);
    }
    return existing.addSender(ws, slot);
  }
  const info = MatchInfo.toObject(MatchInfo.decode(MatchInfo.encode(start.info ?? {}).finish()), { defaults: false });
  // Start's players are already in P1/P2 order, even when P2 uploads first.
  for (const player of info.players ?? []) {
    if (!Number.isInteger(player.firmwareColor) || player.firmwareColor < 0 || player.firmwareColor > 15) {
      delete player.firmwareColor;
    }
  }
  const room = new Room(id, ws.state.ip, info, Buffer.from(header), start.listed === true, start.passwords ?? [], proof, start.hidden);
  if (restoring) {
    room.restored = true;
    // Its first start, as the sender kept it (never in the future, and
    // never more than the time limit back).
    const at = Number(start.startedAtMs ?? 0);
    if (at > 0) room.startedAt = Math.min(Date.now(), Math.max(Date.now() - L.maxMatchMs, at));
  }
  rooms.set(room.id, room);
  log(room, `${restoring ? "restored" : "started"} by P${slot + 1} (${room.listed ? "listed" : "unlisted"})`);
  room.addSender(ws, slot);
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
    if (msg.which === "requestSnapshot") {
      return msg.requestSnapshot.fresh ? room.requestFresh(ws) : room.requestSnapshot(ws);
    }
    if (msg.which === "unlock") return room.unlock(ws, msg.unlock);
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
  st.name = viewerName(msg.join.name);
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
    if (ws.state.active && room && ws.state.sender?.ws === ws && rooms.has(room.id)) room.hostGone(ws);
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

/// A viewer's nickname as shown to players and in the list: printable,
/// trimmed, at most 32 characters; empty when it has none.
function viewerName(name) {
  return [...String(name ?? "").replace(/[\u0000-\u001f\u007f]/g, "").trim()].slice(0, 32).join("");
}

/// Matches that ended, newest last ({...LiveMatch, endedAtMs, listed}).
/// Each stays at least FINISHED_KEEP_MS, and a listed one until
/// FINISHED_KEEP_NEWER newer listed ones have ended (the list shows at
/// least that many). Kept in a file too, so a restart doesn't clear them.
const FINISHED_FILE = STATE_DIR ? join(STATE_DIR, "finished.json") : null;
const finished = loadFinished();
const FINISHED_KEEP_MS = 15 * 60_000;
const FINISHED_KEEP_NEWER = 4;
const FINISHED_MAX = 50;

/// The ended matches a run before this one kept (none, or a file that
/// can't be read: an empty list). An entry the list couldn't send is left
/// out.
function loadFinished() {
  if (FINISHED_FILE == null || !existsSync(FINISHED_FILE)) return [];
  try {
    const kept = JSON.parse(readFileSync(FINISHED_FILE, "utf8")).filter((m) => {
      try {
        LiveList.encode(LiveList.fromObject({ matches: [m] })).finish();
        return MATCH_ID_RE.test(m.matchId) && m.endedAtMs > 0 && m.info != null;
      } catch {
        return false;
      }
    });
    console.log(`${kept.length} ended matches kept from before`);
    return kept;
  } catch (e) {
    console.error(`ended matches ${FINISHED_FILE}: ${e.message}; starting with none`);
    return [];
  }
}

/// Written whole under another name, then renamed: a stop halfway leaves
/// the old file.
function saveFinished() {
  if (FINISHED_FILE == null) return;
  try {
    mkdirSync(STATE_DIR, { recursive: true });
    writeFileSync(`${FINISHED_FILE}.new`, JSON.stringify(finished), { mode: 0o600 });
    renameSync(`${FINISHED_FILE}.new`, FINISHED_FILE);
  } catch (e) {
    console.error(`ended matches ${FINISHED_FILE}: ${e.message}; a restart will clear them`);
  }
}

function pruneFinished(now) {
  // A burst of ends can't grow it without bound.
  if (finished.length > FINISHED_MAX) finished.splice(0, finished.length - FINISHED_MAX);
  let newer = 0;
  for (let i = finished.length - 1; i >= 0; i--) {
    const { listed, endedAtMs } = finished[i];
    if (now - endedAtMs >= FINISHED_KEEP_MS && (!listed || newer >= FINISHED_KEEP_NEWER)) finished.splice(i, 1);
    else if (listed) newer++;
  }
}

function publicEntries() {
  // Listed matches only: an unlisted match's code never shows here.
  const live = [...rooms.values()]
    .filter((r) => r.listed)
    .sort((a, b) => a.startedAt - b.startedAt || (a.id < b.id ? -1 : 1))
    .map((r) => r.listEntry());
  pruneFinished(Date.now());
  return [...live, ...finished.filter((m) => m.listed).reverse().map(({ listed, ...m }) => m)];
}

function liveList() {
  return LiveList.encode(LiveList.fromObject({ matches: publicEntries() })).finish();
}

/// A live match as its web page shows it: any match, listed or not (an
/// unlisted one is only left out of the list; its link shows it as
/// Sango would).
function publicMatch(code) {
  const r = rooms.get(code);
  if (r == null) return null;
  // The banner's HP boxes: each player's max HP (their save's, the same
  // all match long), never the HP now; unknown until the first update.
  const entry = r.listEntry();
  return { ...entry, maxHps: [0, 1].map((i) => entry.live[i]?.maxHp || null) };
}

function finishedMatch(code) {
  if (rooms.has(code)) return null;
  pruneFinished(Date.now());
  const match = finished.findLast((m) => m.matchId === code);
  if (match == null) return null;
  const { listed, ...rest } = match;
  return rest;
}

// The pages behind https://sango.f-00.xyz links (pages.mjs): the same
// process, told apart by the Host header the tunnel passes on.
const PAGES_HOST = process.env.SPECTATE_PAGES_HOST ?? "sango.f-00.xyz";
const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const pages = makePages({
  baseUrl: process.env.SPECTATE_PAGES_URL ?? `https://${PAGES_HOST}`,
  // The Noise portraits, made from the user's own ROM (tools/portraits.sh)
  // and copied by `deploy.sh --portraits`; none there: text-only embeds.
  portraitsDir: process.env.SPECTATE_PORTRAITS ?? here("./portraits"),
  // Screenshots of the app for the main page (game art in them: never
  // committed), copied by `deploy.sh --shots`; none there: placeholders.
  shotsDir: process.env.SPECTATE_SHOTS ?? here("./shots"),
  // Sango's main mod list (index.json) and its packages, copied by
  // `deploy.sh --mods`; none there: /mods/ answers 404.
  modsDir: process.env.SPECTATE_MODS ?? here("./mods"),
  // The main page's link preview picture (tools/og-card.mjs; deploy.sh
  // makes it). None: the preview shows the logo instead.
  ogCardPath: here("./og-card.png"),
  // Deployed next to server.mjs; in the repo, Sango's own.
  iconPath: process.env.SPECTATE_ICON ?? (existsSync(here("./icon.png")) ? here("./icon.png") : here("../../crates/sango/src/icon.png")),
  lookup: publicMatch,
  lookupFinished: finishedMatch,
  lookupList: publicEntries,
});

const server = createServer((req, res) => {
  if (isPagesHost(req, PAGES_HOST)) return pages(req, res);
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
  if (isPagesHost(req, PAGES_HOST)) {
    reject(404, "Not Found");
  } else if (url.pathname === "/spectate/host") {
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
  // One whose time is up leaves the file too.
  const kept = finished.length;
  pruneFinished(now);
  if (finished.length !== kept) saveFinished();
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

// A restart (a deploy) or a stop: every connection just closes, with no
// Ended, so players' Sangos bring their matches back once the relay is up
// again (`Start.restore_token`) and viewers' Sangos rejoin them.
for (const sig of ["SIGINT", "SIGTERM"]) {
  process.on(sig, () => {
    for (const r of rooms.values()) {
      for (const s of r.senders.values()) s.ws?.close(1012, "restarting");
      for (const v of r.viewers) v.close(1012, "restarting");
    }
    server.close();
    setTimeout(() => process.exit(0), 500).unref();
  });
}

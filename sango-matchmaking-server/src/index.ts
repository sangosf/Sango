// Sango's matchmaking (signaling) server: a Cloudflare Worker that pairs two
// players who typed the same link code and passes their WebRTC setup between
// them. Once the two are connected peer to peer, the server is out of the
// picture.
//
// Based on Tango's tango-signaling-server (GPL-3.0, removed from the Tango
// repo in 72d768145), speaking the same protocol as the `tango-signaling`
// client crate (proto/signaling.proto). Changes from that copy:
//
// - Trickle ICE: after the answer, both sockets stay open and each
//   `IceCandidate` is forwarded to the paired peer. The current client sends
//   its candidates after the answer and closes its own socket once its peer
//   connection is up, so a server that closed both sockets at the answer
//   left every candidate undelivered.
// - One Durable Object per link code instead of one global hub.
// - An offer handed to an answerer is claimed, so a third arrival with the
//   same code becomes a new offerer instead of answering the same offer.
// - The mTLS client-certificate logging is gone (the client dropped it).
//
// Flow, per link code:
//   1. Each socket gets a `Hello` with the ICE servers (STUN, and TURN when
//      configured and within its spending cap, see turn.ts).
//   2. Each client sends `Start` with its offer. The first one waits as the
//      offerer. The second is sent the offerer's SDP as an `Offer`.
//   3. The second client sends an `Answer`, which goes to the offerer. The
//      two sockets are now a pair.
//   4. Each `IceCandidate` from one side of a pair goes to the other side.

import { DurableObject } from "cloudflare:workers";
import { tango } from "./proto/signaling";
import { STUN_ONLY, turnConfigured, type TurnSecrets } from "./turn";

import { MATCH_ID_RE, newMatchId, registry } from "./spectate";

export { TurnBudget } from "./turn";
export { LiveRegistry, SpectateRoom } from "./spectate";

const Packet = tango.signaling.Packet;
const AbortReason = Packet.Abort.Reason;

type IICEServer = tango.signaling.Packet.Hello.IICEServer;

type ServerEnv = Env & TurnSecrets;

interface Attachment {
  sessionId: string;
  /// Hex `connection_id` from this socket's `Start`. It survives a client's
  /// transparent reconnects, which is how a re-dialing offerer is told apart
  /// from the answering peer.
  connectionId?: string;
  /// The offer this socket is waiting with, while it has no answerer.
  offerSdp?: string;
  /// Set on an offerer once its offer was handed to an answerer, so nobody
  /// else is handed the same offer.
  claimedBy?: string;
  /// The `connectionId` of the socket this one is paired with: the offerer
  /// for an answerer (from the moment it was handed the offer), and the
  /// answerer for an offerer (from the moment the answer arrived).
  peer?: string;
}

/// STUN always; TURN only through the budget (see turn.ts).
async function getICEServers(env: ServerEnv, clientIp: string | null): Promise<IICEServer[]> {
  if (!turnConfigured(env)) {
    return STUN_ONLY;
  }
  try {
    const budget = env.TURN_BUDGET.get(env.TURN_BUDGET.idFromName("global"));
    return await budget.iceServers(clientIp);
  } catch (e) {
    console.error("failed to get ICE servers from the TURN budget:", e);
    return STUN_ONLY;
  }
}

/// Hex-encode a `connection_id`; empty or absent is "none", so it never
/// matches a real id.
function encodeConnectionId(connectionId: Uint8Array | null | undefined): string | undefined {
  if (connectionId == null || connectionId.length === 0) {
    return undefined;
  }
  let hex = "";
  for (const byte of connectionId) {
    hex += byte.toString(16).padStart(2, "0");
  }
  return hex;
}

function abortResponse(reason: tango.signaling.Packet.Abort.Reason): Response {
  return new Response(Packet.encode({ abort: { reason } }).finish(), { status: 400 });
}

export default {
  async fetch(request, env): Promise<Response> {
    const url = new URL(request.url);

    if (url.pathname === "/ok") {
      return new Response("ok");
    }
    if (url.pathname === "/live") {
      // The live spectating list (proto/spectate.proto `LiveList`).
      const list = await registry(env).list();
      return new Response(list, {
        headers: { "Content-Type": "application/x-protobuf", "Cache-Control": "no-store" },
      });
    }
    if (url.pathname === "/spectate/host" || url.pathname === "/spectate/watch") {
      return spectate(request, url, env);
    }
    if (url.pathname !== "/") {
      return new Response("not found", { status: 404 });
    }

    const sessionId = url.searchParams.get("session_id");
    if (!sessionId) {
      return abortResponse(AbortReason.REASON_MISSING_SESSION_ID);
    }
    if (request.headers.get("Upgrade") !== "websocket") {
      return abortResponse(AbortReason.REASON_NOT_UPGRADE);
    }

    // Every link code gets its own object: players with different codes
    // never share state or wait on each other.
    const stub = env.MATCHMAKING.get(env.MATCHMAKING.idFromName(sessionId));
    return stub.fetch(request);
  },
} satisfies ExportedHandler<Env>;

/// Live spectating (src/spectate.ts): a host gets a new room under a fresh
/// match id (or, resuming, the room its `match` names), a viewer goes to
/// the room its `match` names.
async function spectate(request: Request, url: URL, env: Env): Promise<Response> {
  if (request.headers.get("Upgrade") !== "websocket") {
    return new Response("expected a websocket", { status: 426 });
  }
  const resuming = url.pathname === "/spectate/host" && url.searchParams.has("match");
  let matchId: string;
  if (url.pathname === "/spectate/host" && !resuming) {
    matchId = newMatchId();
  } else {
    matchId = url.searchParams.get("match") ?? "";
    if (!MATCH_ID_RE.test(matchId)) {
      return new Response("bad match id", { status: 400 });
    }
  }
  const forward = new URL(url);
  forward.search = "";
  forward.searchParams.set("match", matchId);
  // A host naming its match is coming back (`Resume`).
  if (resuming) forward.searchParams.set("resume", "1");
  const stub = env.SPECTATE_ROOM.get(env.SPECTATE_ROOM.idFromName(matchId));
  return stub.fetch(new Request(forward, request));
}

export class MatchmakingSession extends DurableObject<ServerEnv> {
  async fetch(request: Request): Promise<Response> {
    const sessionId = new URL(request.url).searchParams.get("session_id");
    if (sessionId == null) {
      throw new Error("missing session_id in url");
    }

    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server);
    server.serializeAttachment({ sessionId } satisfies Attachment);

    const iceServers = await getICEServers(this.env, request.headers.get("CF-Connecting-IP"));
    server.send(Packet.encode({ hello: { iceServers } }).finish());

    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    if (typeof message === "string") {
      ws.close(1003, "unexpected text message");
      return;
    }

    let packet: tango.signaling.Packet;
    try {
      packet = Packet.decode(new Uint8Array(message));
    } catch {
      ws.close(1008, "invalid packet");
      return;
    }

    const attachment = readAttachment(ws);
    if (!attachment) {
      ws.close(1011, "missing session attachment");
      return;
    }

    switch (packet.which) {
      case "start":
        this.handleStart(ws, attachment, packet.start!);
        break;
      case "answer":
        this.handleAnswer(ws, attachment, packet.answer!);
        break;
      case "iceCandidate":
        this.handleIceCandidate(ws, attachment, packet.iceCandidate!);
        break;
      case "ping":
        ws.send(Packet.encode({ ping: {} }).finish());
        break;
    }
  }

  async webSocketClose(ws: WebSocket, code: number, reason: string): Promise<void> {
    this.release(ws);
    try {
      ws.close(code, reason);
    } catch {}
  }

  async webSocketError(ws: WebSocket): Promise<void> {
    this.release(ws);
  }

  /// A socket went away. If it was an answerer that never answered, the
  /// offer it claimed goes back up for the next arrival. A socket that is
  /// already paired needs nothing: each client closes its own socket once
  /// its peer connection is up.
  private release(ws: WebSocket): void {
    const gone = readAttachment(ws);
    if (gone?.connectionId == null || gone.peer == null) {
      return;
    }
    for (const other of this.ctx.getWebSockets()) {
      if (other === ws) {
        continue;
      }
      const a = readAttachment(other);
      if (a?.connectionId === gone.peer && a.claimedBy === gone.connectionId && a.peer == null) {
        other.serializeAttachment({ ...a, claimedBy: undefined } satisfies Attachment);
      }
    }
  }

  private findOfferer(except: WebSocket): { ws: WebSocket; attachment: Attachment } | null {
    for (const ws of this.ctx.getWebSockets()) {
      if (ws === except) {
        continue;
      }
      const attachment = readAttachment(ws);
      if (attachment?.offerSdp != null && attachment.claimedBy == null && attachment.peer == null) {
        return { ws, attachment };
      }
    }
    return null;
  }

  private findByConnectionId(connectionId: string, except: WebSocket): { ws: WebSocket; attachment: Attachment } | null {
    for (const ws of this.ctx.getWebSockets()) {
      if (ws === except) {
        continue;
      }
      const attachment = readAttachment(ws);
      if (attachment?.connectionId === connectionId) {
        return { ws, attachment };
      }
    }
    return null;
  }

  private handleStart(ws: WebSocket, attachment: Attachment, start: tango.signaling.Packet.IStart): void {
    const connectionId = encodeConnectionId(start.connectionId);
    if (connectionId == null) {
      ws.close(1008, "missing connection id");
      return;
    }

    // The same client re-dialing (its socket dropped before anyone answered):
    // its fresh offer replaces the stale one, and the stale socket goes.
    const stale = this.findByConnectionId(connectionId, ws);
    if (stale != null && stale.attachment.offerSdp != null && stale.attachment.peer == null) {
      ws.serializeAttachment({
        ...attachment,
        connectionId,
        offerSdp: start.offerSdp ?? "",
      } satisfies Attachment);
      stale.ws.serializeAttachment({ sessionId: stale.attachment.sessionId } satisfies Attachment);
      try {
        stale.ws.close(1000);
      } catch {}
      // An answerer already holding the stale offer can't finish with it
      // (it has committed to that SDP), so its attempt fails and the player
      // retries. Closing it now says so at once instead of at its timeout.
      if (stale.attachment.claimedBy != null) {
        const answerer = this.findByConnectionId(stale.attachment.claimedBy, ws);
        if (answerer != null) {
          answerer.ws.serializeAttachment({ sessionId: answerer.attachment.sessionId } satisfies Attachment);
          try {
            answerer.ws.close(1000);
          } catch {}
        }
      }
      return;
    }

    const offerer = this.findOfferer(ws);
    if (offerer == null) {
      // Nobody is waiting: this socket waits with its offer.
      ws.serializeAttachment({
        ...attachment,
        connectionId,
        offerSdp: start.offerSdp ?? "",
      } satisfies Attachment);
      return;
    }

    // Someone is waiting: claim their offer for this socket and hand it over.
    offerer.ws.serializeAttachment({ ...offerer.attachment, claimedBy: connectionId } satisfies Attachment);
    ws.serializeAttachment({
      ...attachment,
      connectionId,
      peer: offerer.attachment.connectionId,
    } satisfies Attachment);
    ws.send(Packet.encode({ offer: { sdp: offerer.attachment.offerSdp! } }).finish());
  }

  private handleAnswer(ws: WebSocket, attachment: Attachment, answer: tango.signaling.Packet.IAnswer): void {
    const offerer =
      attachment.peer != null && attachment.connectionId != null
        ? this.findByConnectionId(attachment.peer, ws)
        : null;
    if (offerer == null || offerer.attachment.claimedBy !== attachment.connectionId) {
      ws.close(1008, "unexpected answer");
      return;
    }

    // Pair the two. Neither socket is closed here: both still have ICE
    // candidates to trade, and each client closes its own socket when its
    // connection is up.
    offerer.ws.serializeAttachment({
      ...offerer.attachment,
      offerSdp: undefined,
      peer: attachment.connectionId,
    } satisfies Attachment);
    try {
      offerer.ws.send(Packet.encode({ answer: { sdp: answer.sdp } }).finish());
    } catch {}
  }

  private handleIceCandidate(
    ws: WebSocket,
    attachment: Attachment,
    candidate: tango.signaling.Packet.IIceCandidate,
  ): void {
    if (attachment.peer == null) {
      // Clients only trickle after the SDP exchange; before it there is
      // nobody to send this to.
      return;
    }
    const peer = this.findByConnectionId(attachment.peer, ws);
    if (peer == null || peer.attachment.peer !== attachment.connectionId) {
      return;
    }
    try {
      peer.ws.send(Packet.encode({ iceCandidate: { candidate: candidate.candidate } }).finish());
    } catch {}
  }
}

function readAttachment(ws: WebSocket): Attachment | null {
  return ws.deserializeAttachment() as Attachment | null;
}

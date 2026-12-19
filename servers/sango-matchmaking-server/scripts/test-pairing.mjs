// Protocol test against a running server (`npm run dev` in another
// terminal). Plays fake clients that speak the signaling protocol with
// made-up SDP and candidate strings, and checks what the server relays.
//
//   node scripts/test-pairing.mjs [ws://localhost:8787]
//
// Needs Node 22 or newer (built-in WebSocket).
import { fileURLToPath } from "node:url";
import protobuf from "protobufjs";

const root = await protobuf.load(fileURLToPath(new URL("../proto/signaling.proto", import.meta.url)));
const Packet = root.lookupType("tango.signaling.Packet");
Packet.Abort = { Reason: root.lookupEnum("tango.signaling.Packet.Abort.Reason").values };
const ENDPOINT = process.argv[2] ?? "ws://localhost:8787";
const PROTOCOL_VERSION = 0x57;

let failures = 0;
function check(ok, what) {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
}

class Client {
  constructor(name, sessionId) {
    this.name = name;
    this.connectionId = crypto.getRandomValues(new Uint8Array(16));
    this.inbox = [];
    this.waiters = [];
    this.closed = false;
    const url = new URL(ENDPOINT);
    url.searchParams.set("session_id", sessionId);
    url.searchParams.set("protocol_version", PROTOCOL_VERSION.toString(16));
    this.ws = new WebSocket(url);
    this.ws.binaryType = "arraybuffer";
    this.ws.onmessage = (ev) => {
      const p = Packet.decode(new Uint8Array(ev.data));
      const w = this.waiters.shift();
      if (w) w(p);
      else this.inbox.push(p);
    };
    this.ws.onclose = () => {
      this.closed = true;
    };
    this.opened = new Promise((res, rej) => {
      this.ws.onopen = res;
      this.ws.onerror = rej;
    });
  }
  send(obj) {
    this.ws.send(Packet.encode(obj).finish());
  }
  /// Next packet, or null after `ms`.
  next(ms = 2000) {
    if (this.inbox.length) return Promise.resolve(this.inbox.shift());
    return new Promise((res) => {
      const w = (p) => {
        clearTimeout(t);
        res(p);
      };
      const t = setTimeout(() => {
        this.waiters = this.waiters.filter((x) => x !== w);
        res(null);
      }, ms);
      this.waiters.push(w);
    });
  }
  start(sdp) {
    this.send({ start: { protocolVersion: PROTOCOL_VERSION, offerSdp: sdp, connectionId: this.connectionId } });
  }
  close() {
    this.ws.close();
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function hello(c) {
  await c.opened;
  const p = await c.next();
  check(p?.which === "hello" && p.hello.iceServers.length > 0, `${c.name} gets a Hello with ICE servers`);
}

async function pairing() {
  const code = `test-${Date.now()}-${Math.random()}`;
  const a = new Client("A", code);
  await hello(a);
  a.start("sdp-offer-A");
  await sleep(200);

  const b = new Client("B", code);
  await hello(b);
  b.start("sdp-offer-B");
  const offer = await b.next();
  check(offer?.which === "offer" && offer.offer.sdp === "sdp-offer-A", "B is handed A's offer");

  // A third client with the same code must not get A's offer.
  const c = new Client("C", code);
  await hello(c);
  c.start("sdp-offer-C");
  check((await c.next(800)) === null, "C is not handed A's claimed offer");

  b.send({ answer: { sdp: "sdp-answer-B" } });
  const answer = await a.next();
  check(answer?.which === "answer" && answer.answer.sdp === "sdp-answer-B", "A gets B's answer");

  await sleep(100);
  check(!a.closed && !b.closed, "both sockets stay open after the answer");

  b.send({ iceCandidate: { candidate: "candidate:B1" } });
  b.send({ iceCandidate: { candidate: "candidate:B2" } });
  a.send({ iceCandidate: { candidate: "candidate:A1" } });
  const a1 = await a.next();
  const a2 = await a.next();
  const b1 = await b.next();
  check(a1?.iceCandidate?.candidate === "candidate:B1" && a2?.iceCandidate?.candidate === "candidate:B2", "A gets B's candidates in order");
  check(b1?.iceCandidate?.candidate === "candidate:A1", "B gets A's candidate");
  check((await c.next(500)) === null, "C hears none of the pair's candidates");

  // C is now the waiting offerer for the code; a fourth arrival answers it.
  const d = new Client("D", code);
  await hello(d);
  d.start("sdp-offer-D");
  const offerC = await d.next();
  check(offerC?.offer?.sdp === "sdp-offer-C", "a later arrival is handed C's offer");

  const ping = new Client("P", `ping-${Date.now()}`);
  await hello(ping);
  ping.send({ ping: {} });
  check((await ping.next())?.which === "ping", "Ping is answered");

  for (const x of [a, b, c, d, ping]) x.close();
}

async function claimReleased() {
  const code = `release-${Date.now()}`;
  const a = new Client("A", code);
  await hello(a);
  a.start("sdp-offer-A");
  await sleep(200);
  const b = new Client("B", code);
  await hello(b);
  b.start("sdp-offer-B");
  await b.next();
  b.close(); // leaves without answering
  await sleep(300);
  const c = new Client("C", code);
  await hello(c);
  c.start("sdp-offer-C");
  const offer = await c.next();
  check(offer?.offer?.sdp === "sdp-offer-A", "an offer whose answerer left goes to the next arrival");
  a.close();
  c.close();
}

async function offererRedial() {
  const code = `redial-${Date.now()}`;
  const a1 = new Client("A", code);
  await hello(a1);
  a1.start("sdp-offer-A-old");
  await sleep(200);
  // A's socket drops and A re-dials with the same connection id.
  const a2 = new Client("A'", code);
  a2.connectionId = a1.connectionId;
  await hello(a2);
  a2.start("sdp-offer-A-new");
  await sleep(300);
  check(a1.closed, "the stale offerer socket is closed");
  const b = new Client("B", code);
  await hello(b);
  b.start("sdp-offer-B");
  const offer = await b.next();
  check(offer?.offer?.sdp === "sdp-offer-A-new", "the answerer gets the re-dialed offer");
  a2.close();
  b.close();
}

async function badRequests() {
  const r1 = await fetch(ENDPOINT.replace(/^ws/, "http") + "/ok");
  check(r1.ok && (await r1.text()) === "ok", "/ok answers");
  const r2 = await fetch(ENDPOINT.replace(/^ws/, "http") + "/?session_id=x");
  const abort = Packet.decode(new Uint8Array(await r2.arrayBuffer()));
  check(r2.status === 400 && abort.abort?.reason === Packet.Abort.Reason.REASON_NOT_UPGRADE, "non-websocket request gets an Abort");
}

await badRequests();
await pairing();
await claimReleased();
await offererRedial();
console.log(failures === 0 ? "\nall passed" : `\n${failures} failed`);
process.exit(failures === 0 ? 0 : 1);

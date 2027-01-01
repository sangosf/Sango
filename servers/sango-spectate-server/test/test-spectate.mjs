// Tests the spectating relay (../server.mjs) end to end: starts it on this
// PC with small limits, plays a fake host and fake viewers, and checks what
// it relays. Touches nothing online.
//
//   node test/test-spectate.mjs
//
// With an address, it runs only the match and resume tests (no limit
// tests, which need the small limits) against that server instead, e.g.
// the live one:
//
//   node test/test-spectate.mjs wss://spectate.f-00.xyz
//
// `--full` with an address also runs the limit tests: the server there
// must have been started with the LIMITS below (see the README).
import { spawn, spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { request as httpRequest } from "node:http";
import { tmpdir } from "node:os";
import { inflateSync } from "node:zlib";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import protobuf from "protobufjs";

const root = await protobuf.load(fileURLToPath(new URL("../proto/spectate.proto", import.meta.url)));
const ToServer = root.lookupType("sango.spectate.ToServer");
const FromServer = root.lookupType("sango.spectate.FromServer");
const LiveList = root.lookupType("sango.spectate.LiveList");
const Preset = root.lookupEnum("sango.spectate.Preset").values;
const Ended = root.lookupEnum("sango.spectate.FromServer.Ended.Reason").values;
const DisconnectReason = root.lookupEnum("sango.spectate.DisconnectReason").values;
const Refused = root.lookupEnum("sango.spectate.FromServer.Refused.Reason").values;
const ModKind = root.lookupEnum("sango.spectate.ModEntry.Kind").values;

const DEV_PORT = 8795;
const ARGS = process.argv.slice(2);
const FULL = ARGS.includes("--full");
const target = ARGS.find((a) => !a.startsWith("--"));
const REMOTE = target ? new URL(target) : null;
/// Cloudflare refuses a client-sent CF-Connecting-IP; anywhere else the
/// tests use it to play several client addresses.
const SET_IP = REMOTE?.protocol !== "wss:";
const BASE = REMOTE ? REMOTE.host : `127.0.0.1:${DEV_PORT}`;
const WS = REMOTE?.protocol === "wss:" ? "wss" : "ws";
const HTTP = REMOTE?.protocol === "wss:" ? "https" : "http";
/// Waits stretch over the internet (multi-MB uploads and downloads).
// (Not with --full: its small time limits need the local pace, so run
// it on a fast network.)
const SLOW = REMOTE && !FULL ? 6 : 1;
const LIMITS = {
  SPECTATE_MAX_VIEWERS: "4",
  SPECTATE_MAX_MESSAGE_KB: "1024",
  SPECTATE_MAX_HEADER_KB: "768",
  SPECTATE_MAX_SNAPSHOT_MB: "8",
  SPECTATE_MAX_INPUT_MB: "1",
  SPECTATE_MAX_STREAM_MB: "40",
  SPECTATE_IDLE_SECONDS: "4",
  SPECTATE_MAX_MATCH_MINUTES: "0.4", // 24 s
  SPECTATE_MAX_MATCHES: "200",
  SPECTATE_MATCHES_PER_IP: "2",
  SPECTATE_HOST_GRACE_SECONDS: "3",
  SPECTATE_FRESH_SNAPSHOT_SECONDS: "2",
  // Nothing answers here: every upload gone reads as the relay's network.
  SPECTATE_REACH_URL: "http://127.0.0.1:9/",
};
const PIECE = 256 * 1024;
/// Stands in for a portrait PNG (the server never looks inside).
const PNG_BYTES = Buffer.from("89504e470d0a1a0a0000000d4948445200000001000000010806000000", "hex");

let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const random = (n) => {
  const b = new Uint8Array(n);
  for (let i = 0; i < n; i += 65536) crypto.getRandomValues(b.subarray(i, Math.min(n, i + 65536)));
  return b;
};
const concat = (parts) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
};
const same = (a, b) => a != null && b != null && a.length === b.length && Buffer.from(a).equals(Buffer.from(b));

/// A match code as the players' Sangos make one: 26 characters of
/// lowercase base32 (here random rather than from a seed).
const B32 = "abcdefghijklmnopqrstuvwxyz234567";
const newCode = () => [...randomBytes(26)].map((b) => B32[b % 32]).join("");
/// A player's password as its Sango sends it: salt and SHA-256(salt || password).
const passwordHash = (password) => {
  const salt = randomBytes(16);
  return { salt, hash: createHash("sha256").update(salt).update(password).digest() };
};

/// A websocket that decodes every `FromServer` and keeps them in order.
class Socket {
  constructor(path, ip = "10.0.0.1") {
    this.inbox = [];
    this.waiters = [];
    this.closed = false;
    this.ws = new WebSocket(`${WS}://${BASE}${path}`, SET_IP ? { headers: { "CF-Connecting-IP": ip } } : undefined);
    this.ws.binaryType = "arraybuffer";
    this.ws.onmessage = (ev) => {
      this.inbox.push(FromServer.decode(new Uint8Array(ev.data)));
      this.wake();
    };
    this.ws.onclose = () => {
      this.closed = true;
      this.wake();
    };
    this.opened = new Promise((res, rej) => {
      this.ws.onopen = res;
      this.ws.onerror = rej;
    });
  }
  wake() {
    const ws = this.waiters;
    this.waiters = [];
    for (const w of ws) w();
  }
  send(obj) {
    this.ws.send(ToServer.encode(ToServer.fromObject(obj)).finish());
  }
  /// Next message, or null after `ms` (or once closed with nothing left).
  async next(ms = 5000) {
    const deadline = Date.now() + ms;
    while (this.inbox.length === 0) {
      if (this.closed || Date.now() >= deadline) return null;
      await new Promise((r) => {
        this.waiters.push(r);
        setTimeout(r, Math.max(0, deadline - Date.now()));
      });
    }
    return this.inbox.shift();
  }
  /// Next message of this kind, skipping others (they are returned too).
  async until(which, ms = 5000) {
    const skipped = [];
    const deadline = Date.now() + ms;
    for (;;) {
      const m = await this.next(Math.max(1, deadline - Date.now()));
      if (m == null) return { msg: null, skipped };
      if (m.which === which) return { msg: m, skipped };
      skipped.push(m);
    }
  }
  /// Waits until the socket closes; returns every message before that.
  async drain(ms = 10000) {
    const all = [];
    const deadline = Date.now() + ms;
    for (;;) {
      const m = await this.next(Math.max(1, deadline - Date.now()));
      if (m == null) return all;
      all.push(m);
    }
  }
  close() {
    this.ws.close();
  }
}

/// What a viewer has received, put back together.
class Viewer extends Socket {
  constructor(matchId, ip) {
    super("/spectate/watch", ip);
    this.matchId = matchId;
    this.inputs = []; // {firstFrame, frameCount, data}
    this.snapshots = []; // finished: {frame, data}
    this.pieces = null;
    this.ended = null;
    this.refused = null;
    this.joined = null;
    this.pieceBytes = 0; // snapshot bytes received, all told
    this.notices = []; // SnapshotAvailable
    this.catchUps = []; // CatchUp
    this.reconnecting = 0; // HostReconnecting notices
    this.back = 0; // HostBack notices
    this.viewers = null; // the latest Viewers
  }
  take(m) {
    switch (m.which) {
      case "snapshotAvailable":
        this.notices.push(m.snapshotAvailable);
        break;
      case "catchUp":
        this.catchUps.push(m.catchUp);
        break;
      case "hostReconnecting":
        this.reconnecting++;
        break;
      case "hostBack":
        this.back++;
        break;
      case "joined":
        this.joined = m.joined;
        break;
      case "viewers":
        this.viewers = m.viewers;
        break;
      case "inputs":
        this.inputs.push(m.inputs);
        break;
      case "snapshot": {
        const s = m.snapshot;
        this.pieceBytes += s.data.length;
        if (s.offset === 0) this.pieces = { frame: s.frame, total: s.totalSize, parts: [] };
        if (this.pieces == null || this.pieces.frame !== s.frame) break;
        this.pieces.parts.push(s.data);
        const got = this.pieces.parts.reduce((n, p) => n + p.length, 0);
        if (got === s.totalSize) {
          this.snapshots.push({ frame: s.frame, data: concat(this.pieces.parts) });
          this.pieces = null;
        }
        break;
      }
      case "ended":
        this.ended = m.ended.reason;
        break;
      case "refused":
        this.refused = m.refused.reason;
        break;
    }
  }
  async join(password = "", fromStart = false, name = "") {
    await this.opened;
    this.send({ join: { password, fromStart, matchId: this.matchId, name } });
    const m = await this.next();
    if (m) this.take(m);
    return m;
  }
  /// Takes every message for `ms`.
  async pump(ms = 1500) {
    const deadline = Date.now() + ms * SLOW;
    for (;;) {
      const m = await this.next(Math.max(1, deadline - Date.now()));
      if (m == null) return;
      this.take(m);
    }
  }
  inputBytes() {
    return concat(this.inputs.map((i) => i.data));
  }
  contiguous() {
    for (let i = 1; i < this.inputs.length; i++) {
      if (this.inputs[i].firstFrame !== this.inputs[i - 1].firstFrame + this.inputs[i - 1].frameCount) return false;
    }
    return true;
  }
}

/// A fake host's Sango.
class Host extends Socket {
  constructor(ip, path = "/spectate/host") {
    super(path, ip);
    this.ip = ip;
    this.chunks = []; // what it sent: {firstFrame, frameCount, data}
    this.nextFrame = 0;
  }
  /// `passwords`: P1's and P2's ("" for none).
  async start({
    passwords = ["p1-secret", "p2-secret"],
    header = random(200 * 1024),
    names = ["Alpha", "Beta"],
    listed = true,
    code = newCode(),
    sender = 0,
    proof = undefined,
    noiseForms = [undefined, undefined],
    firmwareColors = [undefined, undefined],
    rounds = 0,
    restoreToken = undefined,
    startedAtMs = undefined,
  } = {}) {
    await this.opened;
    this.header = header;
    this.info = {
      game: "sf3",
      version: "1",
      // P1 hides everything from the public and shows all with its
      // password; P2 shows its hand to everyone, everything with its.
      players: [
        { name: names[0], publicPreset: Preset.PRESET_SHOW_NOTHING, passwordPreset: Preset.PRESET_SHOW_EVERYTHING, noiseForm: noiseForms[0], firmwareColor: firmwareColors[0] },
        { name: names[1], publicPreset: Preset.PRESET_SHOW_HAND, passwordPreset: Preset.PRESET_SHOW_EVERYTHING, noiseForm: noiseForms[1], firmwareColor: firmwareColors[1] },
      ],
      rounds,
      mods: [
        { kind: ModKind.KIND_MOD, name: "test_mod", version: "1.2.0", title: "Test Mod" },
        { kind: ModKind.KIND_PATCH, name: "Dimmed cards", version: "1.0.0" },
      ],
      simVersion: 6,
    };
    this.send({
      start: {
        info: this.info,
        header,
        matchId: code,
        listed,
        passwords: passwords.map((pw) => (pw ? passwordHash(pw) : {})),
        sender,
        senderProof: proof,
        restoreToken,
        startedAtMs,
      },
    });
    const m = await this.next();
    this.matchId = m?.started?.matchId;
    this.token = m?.started?.resumeToken;
    return m;
  }
  /// `n` chunks of 1 to 20 frames, 16 bytes a frame.
  inputs(n) {
    for (let i = 0; i < n; i++) {
      const frameCount = 1 + Math.floor(Math.random() * 20);
      const chunk = { firstFrame: this.nextFrame, frameCount, data: random(frameCount * 16) };
      this.send({ inputs: chunk });
      this.chunks.push(chunk);
      this.nextFrame += frameCount;
    }
  }
  /// Sends a snapshot taken at the current frame; `upTo` bytes of it only.
  snapshot(data, upTo = data.length, from = 0, frame = this.nextFrame) {
    for (let off = from; off < upTo; off += PIECE) {
      this.send({ snapshot: { frame, totalSize: data.length, offset: off, data: data.subarray(off, Math.min(upTo, off + PIECE)) } });
    }
    return frame;
  }
  inputBytesFrom(frame) {
    const from = this.chunks.filter((c) => c.firstFrame + c.frameCount > frame);
    return { first: from[0]?.firstFrame, data: concat(from.map((c) => c.data)) };
  }
}

/// The public list's live matches (ended ones stay listed a while;
/// see `listed()`).
async function live() {
  return (await listed()).filter((m) => !(Number(m.endedAtMs) > 0));
}

/// The whole public list, ended matches too.
async function listed() {
  const r = await fetch(`${HTTP}://${BASE}/live`);
  return LiveList.decode(new Uint8Array(await r.arrayBuffer())).matches;
}

/// What the server answers a viewer socket's first message (`send`:
/// a `ToServer` object, or null to send nothing and wait).
async function refusedReason(send, ip, path = "/spectate/watch") {
  const s = new Socket(path, ip);
  try {
    await s.opened;
  } catch {
    return "http-error";
  }
  if (send) s.send(send);
  const m = await s.next();
  return m?.refused?.reason ?? m?.which ?? null;
}

/// The banner's parts, fake: every portrait one colour (by form), the HP
/// box's cells each a colour that says which cell it is, VS green.
const fakeColour = (form) => `${form * 20},10,200,255`;
function fakeBannerParts() {
  const solid = (w, h, rgba) => ({ w, h, rgba: Buffer.alloc(w * h * 4, Buffer.from(rgba)).toString("hex") });
  return {
    portraits: Array.from({ length: 12 }, (_, f) => solid(40, 48, [f * 20, 10, 200, 255])),
    hp: {
      left: solid(8, 16, [200, 0, 0, 255]),
      right: solid(8, 16, [201, 0, 0, 255]),
      blank: solid(8, 16, [0, 0, 90, 255]),
      digits: Array.from({ length: 10 }, (_, d) => solid(8, 16, [0, d, 0, 255])),
      shadow: [0, 1, 2].map((i) => solid(8, 2, [9, 9, i, 255])),
      question: solid(8, 16, [0, 0, 91, 255]),
    },
    vs: solid(48, 17, [0, 200, 0, 255]),
  };
}

/// A PNG as the relay writes it (8-bit RGBA, filter 0) back to pixels.
function decodePng(buf) {
  if (!buf.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))) return null;
  let at = 8;
  let w = 0;
  let h = 0;
  const idat = [];
  while (at < buf.length) {
    const len = buf.readUInt32BE(at);
    const type = buf.toString("ascii", at + 4, at + 8);
    const data = buf.subarray(at + 8, at + 8 + len);
    if (type === "IHDR") [w, h] = [data.readUInt32BE(0), data.readUInt32BE(4)];
    if (type === "IDAT") idat.push(data);
    at += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const px = Buffer.alloc(w * h * 4);
  for (let y = 0; y < h; y++) {
    if (raw[y * (w * 4 + 1)] !== 0) return null;
    raw.copy(px, y * w * 4, y * (w * 4 + 1) + 1, (y + 1) * (w * 4 + 1));
  }
  return { w, h, px };
}

/// GET `path` on the pages host (https://sango.f-00.xyz behind the
/// tunnel; here the relay itself with that Host header).
function pagesGet(path, method = "GET") {
  return new Promise((resolve, reject) => {
    const [host, port] = BASE.split(":");
    const req = httpRequest({ host, port, path, method, headers: { Host: "sango.f-00.xyz" } }, (res) => {
      const parts = [];
      res.on("data", (d) => parts.push(d));
      res.on("end", () => {
        const raw = Buffer.concat(parts);
        resolve({ status: res.statusCode, headers: res.headers, body: raw.toString("utf8"), raw });
      });
    });
    req.on("error", reject);
    req.end();
  });
}

async function webPages() {
  console.log("\n-- web pages for links (sango.f-00.xyz)");
  const UNAVAILABLE = "This match doesn’t exist or has expired.";
  const evil = `<b>"Eve'</b>&`;
  const pub = new Host("10.7.0.1");
  const pubCode = newCode();
  await pub.start({ code: pubCode, names: [evil, "Beta 2029"], noiseForms: [1, 11], firmwareColors: [0, 15], rounds: 3 });
  const hid = new Host("10.7.0.2");
  const hidCode = newCode();
  await hid.start({ code: hidCode, names: ["Secretname", "Otherhidden"], listed: false, noiseForms: [2, 3] });

  const page = await pagesGet(`/spectate/${pubCode}`);
  check(page.status === 200 && /^text\/html/.test(page.headers["content-type"]), "a listed match's page answers HTML");
  check(page.body.includes(`sango://spectate/${pubCode}`), "the page opens the sango:// link");
  check(page.body.includes('id="match-heading-text">Match ongoing</span>') && page.body.includes(`value="sango://spectate/${pubCode}"`), "the web heading and visible link use the new labels");
  check(page.body.includes("Watch &lt;b&gt;&quot;Eve&#39;&lt;/b&gt;&amp; vs Beta 2029 in Sango"), "the title has both names, escaped");
  check(!page.body.includes(evil) && !page.body.includes("<b>\"Eve"), "a name's HTML never gets into the page raw");
  check(page.body.includes("Libra") && page.body.includes("Rogue"), "the page shows both Noise forms");
  check(page.body.includes('class="match-mods">Test Mod 1.2.0</span>') && page.body.includes('data-tip="Patches:\nDimmed cards 1.0.0"'), "the page shows mods and keeps patches in the tooltip");
  // Which version each plays is theirs to keep: never on a page or embed.
  const versionLeak = /Red Joker|Black Ace|\(JP\)/;
  check(!versionLeak.test(page.body) && !versionLeak.test((await pagesGet(`/spectate/${pubCode}.json`)).body), "no game version on the page or in the embed");
  const statusPath = /href="https:\/\/sango\.f-00\.xyz(\/users\/sango\/statuses\/1\d+)" rel="alternate" type="application\/activity\+json"/.exec(page.body)?.[1];
  check(statusPath != null, "the page links its Mastodon status the way Discord reads it");
  const component = /<script id="discord:component-embed" type="application\/json">([^<]*)<\/script>/.exec(page.body)?.[1];
  let comp = null;
  try {
    comp = JSON.parse(component);
  } catch {}
  check(comp?.component?.type === 17 && comp.component.components[0].type === 9 &&
    /^# 🌠 Match ongoing!\n\*\*.+ vs .+\*\*\nCurrently being played on Sango!$/.test(comp.component.components[0].components[0].content) &&
    /^https:\/\/sango\.f-00\.xyz\/(embed-logo|icon)\.png/.test(comp.component.components[0].accessory?.media?.url ?? "") &&
    Buffer.byteLength(component) <= 3000, "the page carries a Discord component embed under 3000 bytes");
  check(comp?.component?.components?.at(-1)?.components?.[0]?.url === `https://sango.f-00.xyz/spectate/${pubCode}`, "its Watch on Sango button opens the page");
  check(!component.includes("Dimmed"), "the component embed never names Patches");
  const deco = (await pagesGet(`/spectate/${pubCode}?embed=deco`)).body;
  const decoRow = JSON.parse(/<script id="discord:component-embed" type="application\/json">([^<]*)<\/script>/.exec(deco)?.[1] ?? "{}")?.component?.components?.at(-1)?.components ?? [];
  check(decoRow.length === 3 && decoRow[0].style === 2 && decoRow[1].style === 5 && !page.body.includes("sango-deco"), "?embed=deco adds the sample's grey buttons, only there");
  check(/max-age=\d+/.test(page.headers["cache-control"] ?? ""), "a short Cache-Control");
  const markup = page.body.replace(/<(style|script)\b[^>]*>[\s\S]*?<\/\1>/g, "");
  check(!/\b(LIVE|viewers?|HP)\b/.test(markup), "cacheable page markup does not include live readings");

  const json = await pagesGet(`/spectate/${pubCode}.json`);
  check(/^application\/json/.test(json.headers["content-type"] ?? ""), "the embed JSON is application/json");
  let doc = null;
  try {
    doc = JSON.parse(json.body);
  } catch {}
  check(doc?.url === `https://sango.f-00.xyz/spectate/${pubCode}` && doc?.account?.display_name === "Match ongoing" &&
    doc?.account?.acct === "sango.f-00.xyz", "the embed is a Mastodon status: \"Match ongoing (@sango.f-00.xyz)\"");
  check(doc?.content?.includes("&lt;b&gt;") && !doc?.content?.includes(evil), "the embed's content escapes the name");
  check(doc?.content?.includes("Mod: Test Mod 1.2.0") && !doc?.content?.includes("Dimmed") && !doc?.content?.includes("Watch "),
    "the embed names the Mod, no Patches, no Watch title");
  for (const prefix of ["/api/v1/statuses/", "/users/sango/statuses/"]) {
    const st = await pagesGet(`${prefix}${statusPath?.split("/").at(-1)}`);
    check(st.status === 200 && JSON.parse(st.body).id === doc?.id, `${prefix}ID answers the same status`);
  }
  for (const bad of ["/api/v1/statuses/3000", "/api/v1/statuses/199", "/api/v1/statuses/1abc"]) {
    check((await pagesGet(bad)).status === 404, `${bad}: not found`);
  }

  // Without the art on the server: a text-only embed.
  check(doc?.media_attachments?.length === 0 && !page.body.includes("og:image"), "no banner art: text only");
  const png = await pagesGet("/portraits/libra.png");
  check(png.status === 200 && png.headers["content-type"] === "image/png", "a portrait is served as image/png");
  for (const bad of ["/portraits/nothing.png", "/portraits/..%2Fserver.mjs", "/portraits/corvus.png"]) {
    check((await pagesGet(bad)).status === 404, `${bad}: not found`);
  }

  // The banner: once the art is there (read again when it changes), one
  // 400x108 picture with both portraits, each player's max HP and VS.
  const parts = fakeBannerParts();
  writeFileSync(join(portraitsDir, "banner-parts.json"), JSON.stringify(parts));
  writeFileSync(join(portraitsDir, "live-hud.json"), JSON.stringify({
    hp: Array(3).fill(parts.hp),
    turns: Array(100).fill(parts.vs),
    hidden: Array(3).fill([parts.vs]),
    noiseBoxes: Array(3).fill(parts.vs),
    noiseDigits: parts.hp.digits,
    noiseDecimals: parts.hp.digits,
    noisePercent: parts.hp.blank,
    ongoing: parts.vs,
  }));
  pub.send({ settings: { shown: 128, hidden: false } });
  pub.send({ score: { roundsWon: [1, 0] } });
  const customLive = { players: [{ hp: 1111, maxHp: 1500, noiseBand: 0, noise: 345, hpBug: 2, customScreen: true },
    { hp: 640, maxHp: 2000, noiseBand: 0 }], turn: 2 };
  pub.send({ live: customLive });
  await sleep(300);
  const bdoc = JSON.parse((await pagesGet(`/spectate/${pubCode}.json`)).body);
  const B = bdoc.media_attachments[0]?.url ?? "";
  const bq = new URL(B || "https://x/").searchParams;
  const htmlB = B.replace(/&/g, "&amp;");
  check(
    bdoc.media_attachments.length === 1 &&
      B.startsWith("https://sango.f-00.xyz/banner/1-11-1500-2000.png?") &&
      bq.get("p1") === evil && bq.get("p2") === "Beta 2029" && bq.get("s") === "8" && bq.get("m") === "Test Mod 1.2.0" &&
      bdoc.media_attachments[0].type === "image" &&
      bdoc.media_attachments[0].meta.original.width === 350 &&
      bdoc.media_attachments[0].meta.original.height === 146,
    "the embed attaches one 350x146 banner (forms 1 and 11, max HP 1500 and 2000, both names)",
  );
  const bpage = await pagesGet(`/spectate/${pubCode}`);
  check(bpage.body.includes(`<meta property="og:image" content="${htmlB}&amp;c=1">`) && bpage.body.includes('content="350"'), "og:image is the banner, the solid one");
  {
    const local = (u) => u.replace("https://sango.f-00.xyz", "");
    const soft = await pagesGet(local(B));
    const solid = await pagesGet(local(`${B}&c=1`));
    const alphas = (r) => new Set(decodePng(r.raw).px.filter((_, i) => i % 4 === 3));
    const corner = [...decodePng(solid.raw).px.subarray(0, 4)];
    check(soft.status === 200 && solid.status === 200 && [...alphas(soft)].some((a) => a < 255) &&
      [...alphas(solid)].every((a) => a === 255) && corner.join() === "27,29,28,255",
      "the Open Graph banner is solid, its corners the card's colour (WhatsApp); the embed's stays rounded");
    check((await pagesGet(local(`${B}&c=2`))).status === 404, "a bad corner option is not found");
  }
  // (The embed's status id is the code in digits: it can hold 1111.)
  check(!bpage.body.replace(/statuses\/\d+/g, "").includes("1111") && !bdoc.content.includes("1111"), "live HP is absent from both cacheable HTML and the embed");
  check(!bpage.body.includes(`<img class="banner"`) && !bpage.body.includes(`src="${htmlB}"`), "the web card does not display the embed banner");
  const cardPath = `/spectate/${pubCode}/live`;
  const listPath = "/spectate/matches.json";
  const listPage = await pagesGet("/spectate/");
  check(listPage.body.includes('<meta property="og:title" content="🌐 Live matches list!">') &&
    listPage.body.includes('"label":"Explore the list"') && /# 🌐 Live matches list!\\n\*\*Matches being played right now:\*\* `\d+`\\nExplore the list of matches on Sango!/.test(listPage.body),
    "the public list has its own embed with the live count (Discord and elsewhere)");
  check(listPage.status === 200 && listPage.body.includes("Public live matches") && listPage.body.includes('id="refresh-matches"') &&
    listPage.body.includes(`href="sango://spectate/${pubCode}"`) && listPage.body.includes(">Open Sango</a>") &&
    !listPage.body.includes(hidCode) &&
    !listPage.body.includes('location.href=document.getElementById("open").href'), "the public list page shows only listed matches and opens Sango on click");
  const currentList = await pagesGet(listPath);
  const currentRow = JSON.parse(currentList.body).cards.find(({ key }) => key.startsWith(pubCode));
  check(currentList.headers["cache-control"] === "no-store" && currentRow.startedAtMs > 0 && currentRow.players[0].noise === 345 &&
    currentRow.players[1].noise == null && currentRow.card.includes(`data-copy-link="https://sango.f-00.xyz/spectate/${pubCode}"`) &&
    currentRow.card.includes(">Open Sango</a>"), "the web list shares public readings and keeps the copy link and action label on refresh");
  const { headers: liveHeaders, body: liveBody } = await pagesGet(cardPath);
  const { card: publicCard, heading } = JSON.parse(liveBody);
  const hasNeutralPlayerNames = (html) =>
    !html.includes("data-firmware-color") &&
    html.includes('class="player-name" title="&lt;b&gt;') &&
    html.includes('class="player-name" title="Beta 2029"');
  check([page.body, listPage.body, currentRow.card, publicCard].every(hasNeutralPlayerNames),
    "initial and refreshed web matchup cards keep neutral names when firmware colors are supplied");
  check(heading === "Match ongoing" && publicCard.includes('data-tip="HP Bug level 2: loses 1 HP every 0.67 s"'), "the live card exposes the desktop HP Bug tooltip");
  check(liveHeaders["cache-control"] === "no-store" && publicCard.includes('alt="HP: 1111"') && publicCard.includes('alt="Turn 2"'), "the uncached card shows live HP and the turn");
  check(publicCard.includes('alt="Noise: 34.5%"') && publicCard.includes('alt="Noise: ?.?%"'), "the card shows visible Noise and masks hidden Noise");
  check(publicCard.includes("0 spectators") && publicCard.includes(">1 - 0<"), "the card shows the spectator count and round score");
  check(publicCard.includes("&lt;b&gt;") && !publicCard.includes(evil) && !versionLeak.test(publicCard), "the card escapes names and keeps the game version private");
  const animatedPath = `${cardPath}?animated=1`;
  const animated = JSON.parse((await pagesGet(animatedPath)).body);
  check(animated.startedAtMs > 0 && animated.card.includes('<time class="match-elapsed"></time>') &&
    animated.players[0].hp === 1111 && animated.players[0].noise === 345 && animated.players[1].noise == null,
    "the animated card supplies a start time and only public HUD readings");
  const atlas = JSON.parse((await pagesGet("/spectate-hud.json")).body);
  check(atlas.hp.length === 3 && atlas.noise.hidden.every((frames) => frames.length === 3) &&
    decodePng(Buffer.from(atlas.src.split(",")[1], "base64")) != null, "the animated HUD serves the palette and question-mark frames");
  async function syncPublicHost() {
    pub.send({ ping: {} });
    if (!(await pub.until("pong", 2000)).msg?.pong) throw new Error("public host did not answer the relay sync ping");
  }
  pub.send({ settings: { shown: 0, passwordShown: 128, hidden: false } });
  await syncPublicHost();
  check(!JSON.parse((await pagesGet(cardPath)).body).card.includes("34.5%"), "hiding Noise removes the exact value from the next refresh");
  const masked = JSON.parse((await pagesGet(animatedPath)).body);
  check(masked.card === animated.card && masked.players[0].noise == null, "a HUD change leaves layout stable and clears a newly hidden value");

  // The host may send no new HUD reading when only a setting changes.
  // A reading received while hidden is still the latest one on reveal.
  pub.send({ live: { ...customLive, players: [{ ...customLive.players[0], noise: 678, noiseBand: 1 }, customLive.players[1]] } });
  await syncPublicHost();
  const hiddenReading = (await live()).find((match) => match.matchId === pubCode)?.live[0];
  check(hiddenReading?.customScreen === true && hiddenReading.noiseBand === 1 && hiddenReading.noise == null &&
    JSON.parse((await pagesGet(animatedPath)).body).players[0].noise == null, "password-only Noise stays hidden on the public list and web card");
  pub.send({ settings: { shown: 128, passwordShown: 128, hidden: false } });
  await syncPublicHost();
  const revealed = (await live()).find((match) => match.matchId === pubCode)?.live[0];
  const revealedCard = JSON.parse((await pagesGet(animatedPath)).body).players[0];
  check(revealed?.customScreen === true && revealed.noise === 678 && revealedCard.customScreen && revealedCard.noise === 678 &&
    JSON.parse((await pagesGet(cardPath)).body).card.includes('alt="Noise: 67.8%"'),
    "showing Noise updates both cards during the Custom Screen without another live reading");

  const banner = await pagesGet("/banner/1-11-1500-2000.png");
  const decoded = banner.status === 200 ? decodePng(banner.raw) : null;
  check(banner.headers["content-type"] === "image/png" && decoded?.w === 350 && decoded?.h === 146, "the banner is a 350x146 PNG");
  // A Spectate card at 1x: portraits at (74, 10) and (235, 10), HP boxes
  // centred on them at (21, 25) and (280, 25), ONGOING at (131, 10).
  const BG = "27,29,28,255";
  const at = (d, x, y) => [...d.px.subarray((y * 350 + x) * 4, (y * 350 + x) * 4 + 4)].join(",");
  if (decoded) {
    check(at(decoded, 0, 0) === "0,0,0,0" && at(decoded, 175, 0) !== BG && at(decoded, 175, 0).endsWith(",255") && at(decoded, 175, 5) === BG,
      "a card: clear rounded corners, a hairline edge, the pane colour inside");
    check(at(decoded, 74, 10) === fakeColour(1) && at(decoded, 113, 57) === fakeColour(1) && at(decoded, 73, 10) === BG, "P1's portrait at (74, 10) on the pane colour");
    check(at(decoded, 235, 10) === fakeColour(11) && at(decoded, 274, 57) === fakeColour(11), "P2's portrait at (235, 10)");
    check(at(decoded, 21, 25) === "200,0,0,255" && at(decoded, 280, 25) === "200,0,0,255" && at(decoded, 20, 25) === BG, "the HP boxes at (21, 25) and (280, 25)");
    // 1500: the left cap, then the digits 1, 5, 0, 0, then the right cap.
    check(at(decoded, 29, 25) === "0,1,0,255" && at(decoded, 37, 25) === "0,5,0,255" && at(decoded, 45, 25) === "0,0,0,255" && at(decoded, 61, 25) === "201,0,0,255", "the HP number in the box's cells");
    check(at(decoded, 131, 10) === "0,200,0,255" && at(decoded, 130, 10) === BG, "ONGOING at (131, 10)");
    const ink = (d, y0, y1, x0, x1) => { let n = 0; for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (d.px[(y * 350 + x) * 4] !== 27) n++; return n; };
    check(ink(decoded, 64, 86, 15, 335) === 0, "no names asked: an empty name row");
    check(ink(decoded, 30, 54, 160, 190) > 20, "VS under ONGOING");
    check(ink(decoded, 98, 118, 15, 270) > 50, "the game's name");
    check(ink(decoded, 104, 128, 297, 321) === 0, "no logo where Copy link is");
    const named = decodePng((await pagesGet("/banner/1-11-1500-2000.png?p1=Alpha&p2=Beta&m=Some%20Mod%201.0.0")).raw);
    check(named && ink(named, 64, 86, 15, 121) > 30 && ink(named, 64, 86, 229, 335) > 30, "the names drawn under the portraits");
    check(named && ink(named, 127, 136, 15, 270) > 30 && ink(decoded, 127, 136, 15, 270) === 0, "the Mod line only when given");
    // No Mod: the game's name centred on the row (top 105.1), lower than
    // above a Mod line (top 97.6).
    check(named && ink(named, 98, 104, 15, 270) > 20 && ink(decoded, 98, 104, 15, 270) === 0, "with no Mod the game's name sits centred, not over an empty line");
  }
  const small = decodePng((await pagesGet("/banner/0-0-640-x.png")).raw);
  check(small && at(small, 29, 25) === "0,0,90,255" && at(small, 37, 25) === "0,6,0,255", "a shorter HP number is right-aligned after blank cells");
  check(small && [288, 296, 304, 312].every((x) => at(small, x, 25) === "0,0,91,255"), "no HP known: \"????\" in the box");
  for (const bad of ["/banner/12-0-1-1.png", "/banner/0-0-10000-1.png", "/banner/a-0-1-1.png", "/banner/0-0-1-1.PNG", "/banner/0-0-1.png", "/banner/0-0--1-1.png"]) {
    check((await pagesGet(bad)).status === 404, `${bad}: not found`);
  }

  // An unlisted match's link shows it like any other (owner, 2026-12-11):
  // it is only left out of the list.
  {
    const p = await pagesGet(`/spectate/${hidCode}`);
    check(p.status === 200 && !p.body.includes(UNAVAILABLE) && p.body.includes("Secretname"), "an unlisted match: its page shows it");
    check(JSON.parse((await pagesGet(`/spectate/${hidCode}/live`)).body).card !== "", "an unlisted match: its live card");
    check(!(await pagesGet("/spectate/")).body.includes(hidCode), "an unlisted match: not on the list page");
  }
  for (const [what, code] of [
    ["an unknown code", newCode()],
  ]) {
    const p = await pagesGet(`/spectate/${code}`);
    const j = await pagesGet(`/spectate/${code}.json`);
    check(p.status === 200 && p.body.includes(UNAVAILABLE) && p.body.includes(`sango://spectate/${code}`) &&
      !p.body.includes('location.href=document.getElementById("open").href'), `${what}: the unavailable page keeps the manual Sango action`);
    const liveResponse = JSON.parse((await pagesGet(`/spectate/${code}/live`)).body);
    check(liveResponse.heading === UNAVAILABLE && liveResponse.card === "", `${what}: an empty live card`);
    check(p.body.includes("# 🕓 Match unavailable\\n**Expired or doesn’t exist**\\nThis match has expired or never existed.") && p.body.includes('"label":"Watch on Sango","emoji":{"name":"📡"},"disabled":true') &&
      JSON.parse(j.body).content.includes("<b>Expired or doesn’t exist</b><br>This match has expired or never existed."), `${what}: the embed says so, its button greyed out`);
    const leaks = ["Secretname", "Otherhidden", "Corvus", "Cancer", "Test Mod", "Dimmed", "Red Joker", "Black Ace"];
    check(!leaks.some((l) => p.body.includes(l) || j.body.includes(l)), `${what}: no names, versions, Noise or Mods in page or embed`);
    check(!p.body.includes("og:image") && !p.body.includes("/banner/") && !p.body.includes("/portraits/") && JSON.parse(j.body).media_attachments.length === 0, `${what}: no banner or portraits`);
    const norm = (body, c) => body.replaceAll(c, "CODE").replace(/nonce="[^"]*"/g, "").replace(/statuses\/\d+/g, "statuses/ID");
    const other = newCode();
    check(norm(p.body, code) === norm((await pagesGet(`/spectate/${other}`)).body, other), `${what}: the same page as any unknown code`);
  }
  // Taken out of the list mid-match: its page still shows it.
  pub.send({ settings: { shown: 0, passwordShown: 0x7ff, hidden: true } });
  await sleep(300);
  check(!(await pagesGet(`/spectate/${pubCode}`)).body.includes(UNAVAILABLE), "a match taken out of the list: its page still shows it");
  check(JSON.parse((await pagesGet(cardPath)).body).card !== "", "a match taken out of the list: the card stays");
  check(!(await pagesGet("/spectate/")).body.includes(pubCode), "a match taken out of the list: off the list page");
  pub.send({ settings: { shown: 0, passwordShown: 0x7ff, hidden: false } });
  await sleep(300);
  check((await pagesGet("/spectate/")).body.includes(pubCode), "back in the list: listed again");
  // The result stays visible for as long as it stays in the public list.
  pub.send({ end: { completed: true } });
  await pub.drain(3000);
  const endedPage = await pagesGet(`/spectate/${pubCode}`);
  check(endedPage.body.includes('id="match-heading-text">Match ended</span>') &&
    endedPage.body.includes('aria-disabled="true"') && endedPage.headers["cache-control"] === "no-store" &&
    !endedPage.body.includes('location.href=document.getElementById("open").href'), "an ended match opens its results without launching Sango");
  const endedCard = JSON.parse((await pagesGet(animatedPath)).body);
  check(endedCard.endedAtMs > 0 && endedCard.players == null && endedCard.card.includes("WON!") &&
    endedCard.card.includes("LOST") && endedCard.card.includes('alt="HP: 1500"') && endedCard.card.includes("just now"),
    "an ended match refreshes to the final score, max HP, result banners and stopped clock");
  const archivedRow = JSON.parse((await pagesGet(listPath)).body).cards.find(({ key }) => key.startsWith(pubCode));
  check(archivedRow.endedAtMs === endedCard.endedAtMs && archivedRow.players == null &&
    archivedRow.card.includes('aria-disabled="true"') && archivedRow.card.includes(">Open Sango</a>"),
    "the web list keeps the same recently ended entry with disabled actions");
  check([endedPage.body, endedCard.card, archivedRow.card].every(hasNeutralPlayerNames), "ended web cards keep neutral names");
  const endedEmbed = JSON.parse((await pagesGet(`/spectate/${pubCode}.json`)).body);
  check(endedEmbed.account.display_name === "Match ended" && endedEmbed.media_attachments.length === 1 &&
    endedEmbed.media_attachments[0].url.includes("e=") && endedPage.body.includes('property="og:image"') && /won|draw|disconnected/i.test(endedEmbed.content),
    "an ended match's embed shows how it ended, with the ended banner");
  const finishedReading = (await listed()).find((match) => match.matchId === pubCode)?.live[0];
  check(finishedReading?.customScreen === true && finishedReading.noise == null, "an ended match's public entry also masks private Noise");
  hid.send({ end: { completed: true } });
  await hid.drain(3000);

  // Codes are checked strictly.
  for (const bad of ["/spectate/abc", `/spectate/${"a".repeat(25)}1`, `/spectate/${"a".repeat(27)}`, "/spectate/%3Cscript%3E", "/nothing"]) {
    check((await pagesGet(bad)).status === 404, `${bad}: not found`);
  }
  check((await pagesGet(`/spectate/${pubCode.toUpperCase()}`)).status === 200, "a code in capitals still works");
  check((await pagesGet("/spectate/abc/live")).status === 404, "the live card validates the match code");
  check((await pagesGet("/spectate/" + pubCode, "HEAD")).status === 200, "HEAD answers");
  // The relay's own paths stay off the pages host, and the relay host
  // never answers pages.
  check((await pagesGet("/live")).status === 404, "/live isn't on the pages host");

  // The play page shows the code directly without looking up a game.
  const play = await pagesGet("/play/Brave-Blue-Wolf");
  const playBody = play.body.split("<body>")[1]?.split("<script")[0] ?? "";
  check(play.status === 200 && play.body.includes("<title>Match code</title>") && playBody.includes('id="match-heading-text">Match code</span>'), "the play page is titled Match code");
  check(!playBody.includes("Match search") && !playBody.includes("Mega Man Star Force 3"), "the play page shows neither invite copy nor a game name");
  check(playBody.includes('class="top-bar"') && playBody.includes('id="backdrop"') && playBody.includes('id="code-plate"'), "the play page uses the shared Sango page styling");
  check(playBody.includes('class="open" id="open"') && !playBody.includes("play-action"), "the play link's Open button is the match card's");
  check(playBody.includes('href="sango://play/brave-blue-wolf" data-auto-open') && playBody.includes(">Open Sango</span>"), "the play page opens sango://play/CODE");
  check(playBody.includes('readonly aria-label="Match code" value="brave-blue-wolf" data-code="brave-blue-wolf"') && playBody.includes('class="copy-code" type="button" data-tip="Copy code"'), "the play page displays and copies the normalized code");
  check(!playBody.includes("data-live="), "the play page needs no live match lookup");
  check(play.body.includes('<meta property="og:title" content="🔍 Match search!">') &&
    play.body.includes('<meta property="og:description" content="Link code: brave-blue-wolf - Start searching for a match on Sango!">'),
    "the play link's preview elsewhere has the Discord embed's words");
  const playDoc = JSON.parse((await pagesGet("/play/brave-blue-wolf.json")).body);
  check(playDoc.account.display_name === "Match search" && playDoc.content.includes("<b>Link code:</b> <code>brave-blue-wolf</code>") && playDoc.content.includes("Start searching for a match on Sango!"), "a play link's embed invites with the code");
  check(play.body.includes("# 🔍 Match search!\\n**Link code:** `brave-blue-wolf`\\nStart searching for a match on Sango!") && play.body.includes('"label":"Search on Sango","emoji":{"name":"🔍"}'), "a play link's component embed: Match search, the code on its own line, a Search button");
  for (const bad of ["/play/", "/play/a.b", "/play/a%20b", "/play/%2Fhost", `/play/${"a".repeat(101)}`]) {
    check((await pagesGet(bad)).status === 404, `${bad}: not found`);
  }
  check((await pagesGet(`/play/${"a".repeat(24)}`)).status === 200, "a 24-character link code works");
  const lic = await pagesGet("/licenses");
  check(lic.status === 200 && lic.body.includes("</html>") && !/<script/i.test(lic.body), "the licenses page is served (static, no script)");
  check((await pagesGet(`/play/${"a".repeat(25)}`)).status === 404, "a 25-character link code doesn't");
  check((await fetch(`${HTTP}://${BASE}/spectate/${pubCode}`)).status === 404, "the relay host doesn't answer pages");
}

/// The relay restarts mid-match (it forgets every match): both players'
/// Sangos bring it back with their resume tokens, under its code and
/// first start time, and send every input again; a viewer joins it as
/// before. A token for another seat or code is refused, and a match
/// opened under the code by someone without the players' proof makes
/// way for the restored one.
async function restore() {
  console.log("\n-- the relay restarts: the match comes back");
  const code = newCode();
  const proof = randomBytes(32);
  const p1 = new Host("10.9.0.1");
  const s1 = await p1.start({ code, proof });
  const p2 = new Host("10.9.0.2");
  await p2.start({ code, proof, sender: 1, header: p1.header });
  check(typeof s1?.started?.resumeToken === "string" && Number(s1?.started?.startedAtMs) > 0, "Started gives the start time with the token");
  const startedAt = Number(s1.started.startedAtMs);
  p1.inputs(30);
  await sleep(300);
  stopDev(dev);
  await sleep(500);
  dev = startDev();
  check(await waitReady(), "the relay is up again");
  check(!(await live()).some((m) => m.matchId === code), "after the restart the match is gone");
  // Someone who read the public code opens it first, without the proof.
  const squatter = new Host("10.9.0.3");
  const sq = await squatter.start({ code, proof: randomBytes(32) });
  check(sq?.started != null, "an unproven Start under the code opens it meanwhile");
  check(await refusedReason({ start: { info: p1.info, header: p1.header, matchId: code, sender: 0, senderProof: proof, restoreToken: p2.token } }, "10.9.0.4", "/spectate/host") === Refused.REASON_BAD_RESUME_TOKEN,
    "another seat's token is refused");
  const back1 = new Host("10.9.0.1");
  const r1 = await back1.start({ code, proof, header: p1.header, restoreToken: p1.token, startedAtMs: startedAt });
  check(r1?.started?.matchId === code && r1.started.resumeToken === p1.token, `P1 brings the match back under its code, with the same token (${r1?.which} ${r1?.refused?.reason ?? ""})`);
  check(Number(r1?.started?.startedAtMs) === startedAt, "the match keeps its first start time");
  const sqEnd = await squatter.drain(3000);
  check(sqEnd.some((m) => m.which === "ended") || squatter.closed, "the unproven match makes way");
  for (const c of p1.chunks) back1.send({ inputs: c });
  back1.chunks = p1.chunks;
  back1.nextFrame = p1.nextFrame;
  const back2 = new Host("10.9.0.2");
  const r2 = await back2.start({ code, proof, sender: 1, header: p1.header, restoreToken: p2.token, startedAtMs: startedAt });
  check(r2?.started?.matchId === code, "P2 brings it back too (one more sender)");
  const entry = (await live()).find((m) => m.matchId === code);
  check(entry != null && Number(entry.startedAtMs) === startedAt, "listed again with its first start time");
  const v = new Viewer(code, "10.9.0.5");
  await v.join("", true);
  await v.pump(1000);
  check(v.joined != null && same(v.inputBytes(), concat(p1.chunks.map((c) => c.data))) && v.contiguous(), "a viewer gets every input from the start again");
  // A restore Start while the match is still there: a resume.
  const again = new Host("10.9.0.1");
  const r3 = await again.start({ code, proof, header: p1.header, restoreToken: p1.token, startedAtMs: startedAt });
  check(r3?.resumed != null, "a restore while the match is still there resumes it");
  // The squatter's own token is for its own proof: the restored match
  // stays.
  check(await refusedReason({ start: { info: p1.info, header: p1.header, matchId: code, sender: 0, senderProof: randomBytes(32), restoreToken: sq.started.resumeToken } }, "10.9.0.6", "/spectate/host") !== undefined &&
    (await live()).some((m) => m.matchId === code), "a token from a match opened afresh can't take the restored one");
  again.send({ end: { completed: true } });
  await v.pump(1500);
  check(v.ended === Ended.REASON_HOST_ENDED, "the restored match ends as any other");
  for (const s of [p1, p2, back1, back2, again, v, squatter]) s.close();
}

// --- the server under test ------------------------------------------------
if (REMOTE) {
  try {
    await mainMatch();
    await resume();
    if (FULL) {
      await limits();
      await sleep(500);
      check((await live()).length === 0, "\nat the end the live list is empty again");
    }
  } catch (e) {
    check(false, `test crashed: ${e?.stack ?? e}`);
  }
  console.log(failures === 0 ? "\nall passed" : `\n${failures} failed`);
  process.exit(failures === 0 ? 0 : 1);
}
// The relay, with the small limits as environment.
// Two fake Noise portraits (Libra, Rogue) for the link pages' embeds.
const portraitsDir = mkdtempSync(join(tmpdir(), "sango-portraits-"));
for (const f of ["libra.png", "rogue.png"]) writeFileSync(join(portraitsDir, f), PNG_BYTES);
/// The relay's state folder: the ended matches, across a restart.
const stateDir = mkdtempSync(join(tmpdir(), "sango-relay-state-"));
// The relay's secret: the same across a restart (restore()).
const DEV_SECRET = randomBytes(32).toString("hex");
let devLog = "";
function startDev() {
  const p = spawn(process.execPath, [fileURLToPath(new URL("../server.mjs", import.meta.url))], {
    env: { ...process.env, ...LIMITS, SPECTATE_PORT: String(DEV_PORT), SPECTATE_PORTRAITS: portraitsDir, SPECTATE_SECRET: DEV_SECRET, SPECTATE_STATE_DIR: stateDir },
    stdio: ["ignore", "pipe", "pipe"],
  });
  p.stdout.on("data", (d) => (devLog += d));
  p.stderr.on("data", (d) => (devLog += d));
  return p;
}
function stopDev(p) {
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(p.pid), "/T", "/F"]);
  else p.kill("SIGKILL");
}
let dev = startDev();

async function portFree() {
  try {
    await fetch(`http://${BASE}/ok`);
    return false;
  } catch {
    return true;
  }
}
async function waitReady() {
  for (let i = 0; i < 60; i++) {
    try {
      if ((await fetch(`http://${BASE}/ok`)).ok) return true;
    } catch {}
    await sleep(1000);
  }
  return false;
}

async function mainMatch() {
  console.log("\n-- a match with early, late and mid-upload viewers");
  if (!REMOTE || FULL) check((await live()).length === 0, "the live list starts empty");

  const host = new Host("10.1.0.1");
  const code = newCode();
  const started = await host.start({ code });
  check(host.matchId === code, `host gets Started under its own match code (${host.matchId})`);
  if (!started?.started) return;
  // A real host streams inputs every frame; this one pings between steps
  // so the match doesn't go idle (4 s here) while the test waits.
  const keepAlive = setInterval(() => {
    try {
      host.send({ ping: {} });
    } catch {}
  }, 1000);
  const t0 = Date.now();

  let list = await live();
  const entry = list.find((m) => m.matchId === host.matchId);
  check(entry != null, "the match is in the live list");
  check(
    entry?.info?.game === "sf3" &&
      entry.info.version === "1" &&
      entry.info.players.map((p) => p.name).join(",") === "Alpha,Beta" &&
      entry.info.mods.length === 2 &&
      entry.info.mods[1].name === "Dimmed cards" &&
      entry.info.simVersion === 6 &&
      entry.info.players[0].publicPreset === Preset.PRESET_SHOW_NOTHING &&
      entry.info.players[1].publicPreset === Preset.PRESET_SHOW_HAND,
    "list entry has game, version, players with their presets, Mods and Patches, sim version",
  );
  check(Number(entry?.startedAtMs) > 0, "list entry has the start time");

  // Early viewer, no password.
  const early = new Viewer(host.matchId);
  await early.join();
  check(early.joined != null, "early viewer joins");
  check(same(early.joined?.header, host.header), "early viewer: header byte-identical");
  const acc = (v) => (v.joined?.access ?? []).map((a) => `${a.preset}/${a.withPassword ? "pw" : "-"}`).join(" ");
  check(
    acc(early) === `${Preset.PRESET_SHOW_NOTHING}/- ${Preset.PRESET_SHOW_HAND}/-`,
    `no password: each player's public preset (${acc(early)})`,
  );
  const vc = await host.until("viewers");
  check(vc.msg?.viewers?.count === 1, "host is told 1 viewer");

  host.inputs(200);
  const snap1 = random(5 * 1024 * 1024 + 12345);
  const snap1Frame = host.snapshot(snap1);
  host.inputs(150);
  await early.pump(2000);
  check(early.pieceBytes === 0 && early.notices.length === 1 && early.notices[0].frame === snap1Frame && early.notices[0].totalSize === snap1.length, "early viewer: told snapshot 1 exists (frame, size), sent no snapshot bytes");

  // Late viewer, right password.
  const late = new Viewer(host.matchId);
  await late.join("p1-secret");
  check(
    acc(late) === `${Preset.PRESET_SHOW_EVERYTHING}/pw ${Preset.PRESET_SHOW_HAND}/-`,
    `P1's password: P1's password preset, P2's public one (${acc(late)})`,
  );
  check(same(late.joined?.header, host.header), "late viewer: header byte-identical");
  await late.pump(2000);
  check(late.snapshots.length === 1 && late.snapshots[0].frame === snap1Frame && same(late.snapshots[0].data, snap1), "late viewer: latest snapshot byte-identical (5 MB)");
  const since = host.inputBytesFrom(snap1Frame);
  check(late.inputs[0]?.firstFrame === since.first && late.contiguous() && same(late.inputBytes(), since.data), "late viewer: every input since the snapshot, byte-identical");
  check(late.inputs.length < host.chunks.length, `late viewer: stored inputs merged (${late.inputs.length} messages)`);

  // A viewer replaying from the start.
  const fromStart = new Viewer(host.matchId);
  await fromStart.join("", true);
  await fromStart.pump(1500);
  check(fromStart.snapshots.length === 0, "from_start viewer: no stored snapshot");
  check(fromStart.inputs[0]?.firstFrame === 0 && fromStart.contiguous() && same(fromStart.inputBytes(), host.inputBytesFrom(0).data), "from_start viewer: every input from frame 0, byte-identical");

  check((await refusedReason({ join: { matchId: code, password: "wrong" } })) === Refused.REASON_WRONG_PASSWORD, "a password of neither player is refused");

  // A snapshot half uploaded when a viewer joins.
  const snap2 = random(3 * 1024 * 1024 + 7);
  const half = 6 * PIECE;
  const snap2Frame = host.snapshot(snap2, half);
  await sleep(500);
  const mid = new Viewer(host.matchId);
  await mid.join("p2-secret");
  check(
    acc(mid) === `${Preset.PRESET_SHOW_NOTHING}/- ${Preset.PRESET_SHOW_EVERYTHING}/pw`,
    `P2's password: P2's password preset, P1's public one (${acc(mid)})`,
  );
  await mid.pump(1500);
  check(mid.snapshots.length === 1 && same(mid.snapshots[0].data, snap1), "mid-upload viewer: gets the finished snapshot 1");
  host.snapshot(snap2, snap2.length, half, snap2Frame);
  host.inputs(100);
  await Promise.all([early.pump(2000), late.pump(2000), fromStart.pump(2000), mid.pump(2000)]);
  check(same(mid.inputBytes(), host.inputBytesFrom(snap1Frame).data) && mid.contiguous(), "mid-upload viewer: inputs byte-identical");
  const noticed = (v) => v.notices.some((n) => n.frame === snap2Frame && n.totalSize === snap2.length);
  check([early, late, fromStart, mid].every(noticed), "every viewer is told snapshot 2 exists (frame, size)");
  check(early.pieceBytes === 0 && fromStart.pieceBytes === 0, "early and from_start viewers: no snapshot bytes they didn't ask for");
  check(late.pieceBytes === snap1.length && mid.pieceBytes === snap1.length, "late and mid viewers: only snapshot 1's bytes, from their join");

  // A viewer that is behind asks for snapshot 2.
  const before = mid.inputs.length;
  mid.send({ requestSnapshot: {} });
  await mid.pump(2000);
  const cu = mid.catchUps[0];
  check(mid.catchUps.length === 1 && cu.frame === snap2Frame && cu.totalSize === snap2.length && cu.nextFrame === host.nextFrame, "asking viewer gets CatchUp (frame, size, next frame)");
  check(mid.snapshots.length === 2 && mid.snapshots[1].frame === snap2Frame && same(mid.snapshots[1].data, snap2), "asking viewer: snapshot 2 byte-identical");
  const after = concat(mid.inputs.slice(before).map((i) => i.data));
  const since2 = host.inputBytesFrom(snap2Frame);
  check(mid.inputs[before]?.firstFrame === since2.first && same(after, since2.data), "asking viewer: the inputs after snapshot 2 again, byte-identical");
  const pb = mid.pieceBytes;
  mid.send({ requestSnapshot: {} });
  await mid.pump(1000);
  check(mid.pieceBytes === pb && mid.catchUps.length === 1, "asking again for the same snapshot is ignored");
  check(late.snapshots.length === 1 && early.snapshots.length === 0, "the others still have only what they were sent");
  check(early.inputs[0]?.firstFrame === 0 && early.contiguous() && same(early.inputBytes(), host.inputBytesFrom(0).data), "early viewer: every input live, byte-identical");
  check(same(late.inputBytes(), host.inputBytesFrom(snap1Frame).data), "late viewer: live inputs byte-identical");
  check(same(fromStart.inputBytes(), host.inputBytesFrom(0).data), "from_start viewer: live inputs byte-identical");

  if (!REMOTE || FULL) {
    check((await refusedReason({ join: { matchId: code } })) === Refused.REASON_ROOM_FULL, "a 5th viewer is refused: room full (limit 4)");
  }

  // The list's viewer count is refreshed every tick (2 s here, 30 s live).
  for (let i = 0; i < (REMOTE ? 40 : 4); i++) {
    await sleep(1000);
    list = await live();
    if (list.find((m) => m.matchId === host.matchId)?.viewers === 4) break;
  }
  check(list.find((m) => m.matchId === host.matchId)?.viewers === 4, "the list shows 4 viewers after a tick");

  // The host leaves.
  clearInterval(keepAlive);
  console.log(`     (match ran ${((Date.now() - t0) / 1000).toFixed(1)} s${REMOTE && !FULL ? "" : " of its 24 s limit"})`);
  host.close();
  const ends = await Promise.all([early, late, fromStart, mid].map(async (v) => {
    const all = await v.drain(45000);
    for (const m of all) v.take(m);
    return v.ended === Ended.REASON_HOST_LEFT && all.some((m) => m.which === "hostReconnecting");
  }));
  check(ends.every((ok) => ok), "host leaves: every viewer is told it's reconnecting, then after the grace period gets Ended (host left)");
  await sleep(300);
  check(!(await live()).some((m) => m.matchId === host.matchId), "host leaves: the match is gone from the list");
  check((await refusedReason({ join: { matchId: code } })) === Refused.REASON_NOT_FOUND, "the ended match: a new viewer gets not found");
}

/// The relay restarts: the ended matches it showed are still there, as
/// they were, in the list and on their pages; a file it can't read only
/// costs the history.
async function keepEnded() {
  console.log("\n-- the relay restarts: ended matches stay");
  const play = async (ip, options) => {
    const h = new Host(ip);
    await h.start({ noiseForms: [3, 0], rounds: 3, ...options });
    h.send({ score: { roundsWon: [2, 1] } });
    h.send({ live: { players: [{ hp: 0, maxHp: 1500, noiseBand: 1 }, { hp: 640, maxHp: 2000, noise: 2345, noiseBand: 2 }], turn: 3 } });
    await sleep(200);
    h.send({ end: { completed: true } });
    await h.until("ended", 3000);
    return h.matchId;
  };
  const first = await play("10.8.0.1");
  const second = await play("10.8.0.2");
  const unlisted = await play("10.8.0.3", { listed: false });
  const ended = async () => (await listed()).filter((m) => Number(m.endedAtMs) > 0);
  const card = async (code) => JSON.parse((await pagesGet(`/spectate/${code}/live?animated=1`)).body).endedAtMs > 0;
  const restart = async (between = () => {}) => {
    stopDev(dev);
    await sleep(500);
    between();
    dev = startDev();
    return waitReady();
  };
  const before = await ended();
  check(before[0]?.matchId === second && before[1]?.matchId === first, "both are in the list, newest first");
  check(await restart(), "the relay is up again");
  const after = await ended();
  check(JSON.stringify(after) === JSON.stringify(before), `the ended matches are the same after the restart (${after.length} of ${before.length})`);
  check((await card(first)) && (await card(unlisted)), "their pages still show how they ended, an unlisted one's too");
  check(!after.some((m) => m.matchId === unlisted), "the unlisted one still isn't in the list");
  const third = await play("10.8.0.4");
  check((await ended())[0]?.matchId === third && (await ended()).some((m) => m.matchId === first), "a new one goes on top of them");
  // Long over: an unlisted one goes, from the file too; listed ones stay
  // until enough newer ones have ended.
  const file = join(stateDir, "finished.json");
  await restart(() => writeFileSync(file, JSON.stringify(JSON.parse(readFileSync(file, "utf8")).map((m) => ({ ...m, endedAtMs: m.endedAtMs - 3600_000 })))));
  await sleep(1500);
  const kept = JSON.parse(readFileSync(file, "utf8"));
  check(!kept.some((m) => m.matchId === unlisted) && kept.some((m) => m.matchId === third), "an unlisted one past its time leaves the file; the newest listed ones stay");
  check(await restart(() => writeFileSync(file, "{broken")), "a broken file doesn't stop the relay");
  check((await ended()).length === 0, "it starts with none then");
  const fourth = await play("10.8.0.5");
  await restart();
  check((await ended()).map((m) => m.matchId).join() === fourth, "and keeps the next ones again");
}

/// The list's details: each player's Noise form, the match length, the
/// score as rounds end, who is watching (to the players too), and an
/// ended match staying listed, as ended.
async function listDetails() {
  console.log("\n-- the list's details: Noise forms, score, who watches, ended matches");
  const host = new Host("10.1.0.9");
  await host.start({ noiseForms: [3, 0], firmwareColors: [undefined, 256], rounds: 3 });
  const keepAlive = setInterval(() => {
    try {
      host.send({ ping: {} });
    } catch {}
  }, 1000);
  let entry = (await live()).find((m) => m.matchId === host.matchId);
  check(entry?.info?.players?.[0]?.noiseForm === 3 && entry.info.players[1].noiseForm === 0 && entry.info.rounds === 3, "list entry has each player's Noise form and the match length");
  check(entry?.info?.players?.length === 2 && entry.info.players.every((player) => player.firmwareColor == null),
    "legacy and out-of-range palette indices are absent from the public list");
  check((entry?.roundsWon ?? []).length === 0 && !(Number(entry?.endedAtMs) > 0), "no score before a round ends; not ended");

  const named = new Viewer(host.matchId);
  await named.join("", false, "  Watcher\u0007One  ");
  check(named.joined?.info?.players?.length === 2 && named.joined.info.players.every((player) => player.firmwareColor == null),
    "legacy and out-of-range palette indices are absent for viewers");
  const anonymous = new Viewer(host.matchId);
  await anonymous.join();
  let names = [];
  for (let i = 0; i < 4; i++) {
    const v = await host.until("viewers", 2000);
    if (v.msg) names = v.msg.viewers.names ?? [];
    if (v.msg?.viewers?.count === 2) break;
  }
  check(names.join(",") === "WatcherOne", `the players are told who watches, anonymous left out (${names.join(",")})`);
  await named.pump(500);
  await anonymous.pump(500);
  check([named, anonymous].every((v) => v.viewers?.count === 2 && (v.viewers.names ?? []).join(",") === "WatcherOne"),
    "the viewers are told how many watch and who, anonymous left out");

  host.send({ score: { roundsWon: [1, 0] } });
  await sleep(300);
  entry = (await live()).find((m) => m.matchId === host.matchId);
  check((entry?.roundsWon ?? []).join("-") === "1-0", `the list has the score (${(entry?.roundsWon ?? []).join("-")})`);
  check((entry?.viewerNames ?? []).join(",") === "WatcherOne", "the list has who watches");

  // HP and Noise: P1's Noise number hidden (only its colour band).
  host.send({ live: { players: [{ hp: 1200, maxHp: 1500, hpBug: 3, hpBugCounter: 7, noiseBand: 1, customScreen: true }, { hp: 640, maxHp: 2000, noise: 2345, noiseBand: 2 }], turn: 3 } });
  await sleep(300);
  entry = (await live()).find((m) => m.matchId === host.matchId);
  const lv = entry?.live ?? [];
  check(entry?.turn === 3, `the list has the turn (${entry?.turn})`);
  check(
    lv.length === 2 && lv[0].hp === 1200 && lv[0].maxHp === 1500 && lv[0].hpBug === 3 && lv[0].hpBugCounter === 7 && lv[0].customScreen === true && !lv[1].customScreen && lv[1].maxHp === 2000 && lv[0].noise == null && lv[0].noiseBand === 1 && lv[1].hp === 640 && lv[1].noise === 2345,
    `the list has HP, max HP, HP Bug and Noise, a hidden number left out (${JSON.stringify(lv)})`,
  );

  // A player's spectator settings, changed mid-match: viewers are told,
  // "don't allow spectators" takes the match out of the list, a hidden
  // Noise number leaves it.
  host.send({ settings: { shown: 0, passwordShown: 0x7ff, hidden: true } });
  const told = await named.until("settings", 2000);
  const s = told.msg?.settings;
  check(s?.player === 0 && s.shown === 0 && s.passwordShown === 0x7ff && s.listed === false, `viewers are told a player's new settings (${JSON.stringify(s)})`);
  check(!(await live()).some((m) => m.matchId === host.matchId), "don't allow spectators mid-match: out of the list");
  host.send({ settings: { shown: 0, passwordShown: 0x7ff, hidden: false } });
  await sleep(300);
  host.send({ live: { players: [{ hp: 1200, noise: 999, noiseBand: 1 }, { hp: 640, maxHp: 2000, noise: 2345, noiseBand: 2 }], turn: 3 } });
  await sleep(300);
  entry = (await live()).find((m) => m.matchId === host.matchId);
  check(entry != null && entry.live?.[0]?.noise == null && entry.live?.[1]?.noise === 2345, `allowed again: back in the list; P1's hidden Noise number left out (${JSON.stringify(entry?.live)})`);
  host.send({ live: { players: [{ hp: 1200, maxHp: 1500, hpBug: 3, hpBugCounter: 7, noiseBand: 1, customScreen: true }, { hp: 640, maxHp: 2000, noise: 2345, noiseBand: 2 }], turn: 3 } });

  clearInterval(keepAlive);
  host.send({ end: { completed: true } });
  await host.until("ended", 3000);
  await sleep(300);
  const ended = (await listed()).find((m) => m.matchId === host.matchId);
  check(Number(ended?.endedAtMs) > 0 && (ended?.roundsWon ?? []).join("-") === "1-0", "the ended match stays listed, as ended, with its score");
  check((ended?.live ?? [])[1]?.hp === 640, "and its last HP and Noise");
  check(!(await live()).some((m) => m.matchId === host.matchId), "it isn't among the live ones");
  check((await refusedReason({ join: { matchId: host.matchId } })) === Refused.REASON_NOT_FOUND, "it can't be watched any more");
  named.close();
  anonymous.close();
}

async function firmwareColors() {
  console.log("\n-- firmware colors in match order");
  const code = newCode();
  const proof = random(32);
  const p2 = new Host("10.6.4.2");
  const p1 = new Host("10.6.4.1");
  await p2.start({ code, proof, sender: 1, firmwareColors: [0, 15] });
  await p1.start({ code, proof, sender: 0, firmwareColors: [0, 15] });
  const viewer = new Viewer(code);
  await viewer.join();
  const isMatchOrder = (info) => info?.players?.[0]?.firmwareColor === 0 && info.players[1]?.firmwareColor === 15;
  check(isMatchOrder(viewer.joined?.info), "viewer receives P1/P2 colors when P2 uploaded first, including palette index zero");
  check(isMatchOrder((await live()).find((match) => match.matchId === code)?.info), "public list uses the same P1/P2 colors");
  p1.send({ end: { completed: true } });
  await p1.until("ended");
  const ended = (await listed()).find((match) => match.matchId === code);
  check(Number(ended?.endedAtMs) > 0 && isMatchOrder(ended.info), "retained result keeps the P1/P2 colors");
}

/// A host's Sango coming back: a new socket on the same match, sending
/// Resume, continuing the old host's bookkeeping.
async function resumeHost(old, token = old.token) {
  const h = new Host(old.ip);
  await h.opened;
  h.matchId = old.matchId;
  h.token = old.token;
  h.chunks = old.chunks;
  h.nextFrame = old.nextFrame;
  h.send({ resume: { resumeToken: token, matchId: old.matchId } });
  const m = await h.next();
  return { h, m };
}

/// A match's input stream as both players' Sangos have it: `frames`
/// records of 1 to 6 bytes. Returns the bytes and where each frame starts.
function stream(frames) {
  const sizes = Array.from({ length: frames }, () => 1 + Math.floor(Math.random() * 6));
  const starts = [];
  let n = 0;
  for (const s of sizes) {
    starts.push(n);
    n += s;
  }
  starts.push(n);
  return { data: random(n), starts };
}

/// Send frames `from..to` of `s` as one sender would: chunks of 1 to 12
/// frames, each with its byte offset.
function upload(host, s, from, to) {
  for (let f = from; f < to; ) {
    const n = Math.min(to - f, 1 + Math.floor(Math.random() * 12));
    const a = s.starts[f];
    const b = s.starts[f + n];
    host.send({ inputs: { firstFrame: f, frameCount: n, data: s.data.subarray(a, b), byteOffset: a } });
    f += n;
  }
}

async function twoSenders() {
  console.log("\n-- both players upload");
  const code = newCode();
  const proof = random(32);
  const a = new Host("10.6.0.1");
  await a.start({ code, proof, sender: 0 });
  check(a.matchId === code, "P1's Sango starts the match");
  const wrong = new Host("10.6.0.2");
  await wrong.start({ code, proof: random(32), sender: 1 });
  check(wrong.closed || wrong.matchId == null, "another Sango with the wrong proof is refused (the code is taken)");
  const same1 = new Host("10.6.0.2");
  await same1.start({ code, proof, sender: 0 });
  check(same1.matchId == null, "a second sender for the same player is refused");
  let b = new Host("10.6.0.2");
  await b.start({ code, proof, sender: 1 });
  check(b.matchId === code && typeof b.token === "string" && b.token !== a.token, "P2's Sango joins as the second sender, with its own resume token");

  const v = new Viewer(code);
  await v.join();
  const s = stream(3000);
  // Each sends the whole stream in its own chunks, B a little behind A,
  // then A ahead again: the viewer gets every frame once, in order.
  upload(a, s, 0, 800);
  upload(b, s, 0, 1200);
  upload(a, s, 800, 1500);
  upload(b, s, 1200, 1400);
  await v.pump(1500);
  const upTo = (f) => s.data.subarray(0, s.starts[f]);
  check(v.contiguous() && same(v.inputBytes(), upTo(1500)), "the viewer gets each frame once, whichever sender sent it first");

  // B sends something else for frames it hasn't been kept for: dropped,
  // the kept stream stays A's.
  const bad = random(s.starts[1520] - s.starts[1400]);
  b.send({ inputs: { firstFrame: 1400, frameCount: 120, data: bad, byteOffset: s.starts[1400] } });
  await v.pump(500);
  check(same(v.inputBytes(), upTo(1500)), "a sender whose bytes differ from the kept ones is ignored");

  // A's upload drops: B carries on, and viewers aren't told anything.
  a.close();
  await sleep(300);
  upload(b, s, 1500, 2200);
  await v.pump(1500);
  check(v.reconnecting === 0 && same(v.inputBytes(), upTo(2200)), "one sender gone: the other keeps the match going, no reconnecting notice");

  // A resumes: told where the kept stream ends (B's progress).
  const { h: a2, m } = await resumeHost(a);
  check(m?.resumed?.nextFrame === 2200, `the resumed sender is told the kept end, which the other took further (${m?.resumed?.nextFrame})`);
  upload(a2, s, 2200, 2600);
  upload(b, s, 2200, 3000);
  await v.pump(1500);
  check(v.contiguous() && same(v.inputBytes(), upTo(3000)), "both again: still each frame once");

  // Snapshots from either; one as new as the kept one is kept out.
  b.snapshot(random(600 * 1024), 600 * 1024, 0, 2000);
  await v.pump(800);
  a2.snapshot(random(500 * 1024), 500 * 1024, 0, 2000);
  await v.pump(800);
  check(v.notices.length === 1 && v.notices[0].frame === 2000, "a snapshot from one sender is announced, the other's for the same frame is not");

  // Go live: the kept snapshot (frame 2000) is far behind the newest
  // input (3000), so the sender whose snapshots came last (B) is asked
  // for a fresh one; asking again soon asks nobody; when it comes the
  // viewer gets it without asking again.
  const freshS = REMOTE && !FULL ? 10 : 2;
  const fv = new Viewer(code);
  await fv.join();
  await fv.pump(300);
  fv.send({ requestSnapshot: { fresh: true } });
  const askedB = await b.until("snapshotWanted", 2000);
  check(askedB.msg != null, "a fresh snapshot is asked of the sender whose snapshots came last");
  fv.send({ requestSnapshot: { fresh: true } });
  v.send({ requestSnapshot: { fresh: true } });
  const again = await Promise.all([a2.until("snapshotWanted", 700), b.until("snapshotWanted", 700)]);
  check(again.every((r) => r.msg == null), `asked again within ${freshS} s: nobody is asked`);
  const freshData = random(700 * 1024);
  b.snapshot(freshData, freshData.length, 0, 2990);
  await Promise.all([fv.pump(1200), v.pump(1200)]);
  check(
    fv.catchUps.some((c) => c.frame === 2990) && fv.snapshots.some((sn) => sn.frame === 2990 && same(sn.data, freshData)),
    "the viewers waiting get the fresh snapshot (CatchUp and its pieces) without asking again",
  );
  check(v.snapshots.some((sn) => sn.frame === 2990), "so does the other viewer that asked");
  // Fresh enough already: served at once, nobody asked.
  const nv = new Viewer(code);
  await nv.join();
  await nv.pump(300);
  nv.send({ requestSnapshot: { fresh: true } });
  await nv.pump(900);
  check(nv.snapshots.some((sn) => sn.frame === 2990), "a fresh-enough snapshot is sent at once");
  // Fallback: the sender of the last snapshot is gone, so the other is
  // asked (after the rate limit).
  b.close();
  await sleep(freshS * 1000 + 300);
  upload(a2, s, 2600, 3000);
  // Push the edge on so the kept one (2990) is stale again.
  const s2 = { data: Buffer.concat([s.data, random(3000)]), starts: [...s.starts] };
  for (let f = 3000; f < 3300; f++) s2.starts[f + 1] = s2.starts[f] + 10;
  upload(a2, s2, 3000, 3300);
  await sleep(300);
  nv.send({ requestSnapshot: { fresh: true } });
  const askedA = await a2.until("snapshotWanted", 2000);
  check(askedA.msg != null, "with that sender gone, the other one is asked");
  // Unanswered: asked again once the limit allows, while a viewer waits.
  // Keep the host alive while deliberately withholding the snapshot.
  a2.send({ ping: {} });
  const askedAgain = await a2.until("snapshotWanted", freshS * 1000 + 1500);
  check(askedAgain.msg != null, "a snapshot not sent is asked for again once the limit allows");
  const lateSnap = random(400 * 1024);
  a2.snapshot(lateSnap, lateSnap.length, 0, 3290);
  await nv.pump(900);
  check(nv.snapshots.some((sn) => sn.frame === 3290), "the waiting viewer gets it when it comes");
  nv.close();
  fv.close();
  const { h: bBack } = await resumeHost(b);
  b = bBack;

  // Viewers count reaches both.
  const late = new Viewer(code);
  await late.join();
  const lastCount = (msgs) => msgs.filter((mm) => mm.which === "viewers").at(-1)?.viewers?.count;
  const [ca, cb] = await Promise.all([a2.drain(800), b.drain(800)]);
  check(lastCount(ca) === 2 && lastCount(cb) === 2, `both senders are told the viewer count (${lastCount(ca)}, ${lastCount(cb)})`);

  // Both gone: viewers told; one back: viewers told it's back.
  a2.close();
  b.close();
  await v.pump(800);
  check(v.reconnecting === 1, "both senders gone: the viewer is told it's reconnecting");
  const { h: b2 } = await resumeHost(b);
  await v.pump(800);
  check(v.back === 1, "one back: the viewer is told");

  // Either's End ends the match. P2's says P1 disconnected, and P1's
  // upload is gone: P1 left.
  const stats = random(3000);
  b2.send({ end: { completed: false, stats, disconnected: 1 } });
  let endedMsg = null;
  for (const mm of await v.drain(3000)) {
    v.take(mm);
    if (mm.which === "ended") endedMsg = mm.ended;
  }
  check(v.ended === Ended.REASON_HOST_ENDED, "a sender's End ends the match for viewers");
  check(same(endedMsg?.stats, stats) && endedMsg?.statsPlayer === 1, "viewers get the ending sender's statistics and which player it is");
  check(endedMsg?.disconnected === 1, `viewers are told P1 disconnected (${endedMsg?.disconnected})`);
  late.close();
}

/// A player who leaves a match their Sango ends (no one blamed) left it.
async function leaverEnds() {
  console.log("\n-- a player leaves");
  async function checkReason(code, expectedReason, label, player) {
    const row = (await listed()).find((match) => match.matchId === code);
    check(row?.disconnectReason === expectedReason, `desktop list retains ${label}`);
    const page = await pagesGet(`/spectate/${code}`);
    const { card } = JSON.parse((await pagesGet(`/spectate/${code}/live`)).body);
    const { cards } = JSON.parse((await pagesGet("/spectate/matches.json")).body);
    const listCard = cards.find(({ key }) => key.startsWith(code));
    const bannerTip = `match-disconnect" tabindex="0" data-tip="${label}"`;
    const playerTip = `match-disconnect-${player}" tabindex="0" data-tip="${label}"`;
    check([page.body, card, listCard?.card].every((html) => html?.includes(bannerTip) && html.includes(playerTip)),
      `web detail, detail refresh, and public list label both D/C graphics: ${label}`);
  }
  const code = newCode();
  const proof = random(32);
  const a = new Host("10.6.1.1");
  await a.start({ code, proof, sender: 0 });
  const b = new Host("10.6.1.2");
  await b.start({ code, proof, sender: 1 });
  const v = new Viewer(code);
  await v.join();
  const s = stream(200);
  upload(a, s, 0, 200);
  upload(b, s, 0, 200);
  await v.pump(500);
  b.send({ end: { completed: false } });
  let endedMsg = null;
  for (const mm of await v.drain(3000)) {
    v.take(mm);
    if (mm.which === "ended") endedMsg = mm.ended;
  }
  check(endedMsg?.disconnected === 2, `P2 ending an unfinished match with both uploading: P2 left (${endedMsg?.disconnected})`);
  await checkReason(code, DisconnectReason.DISCONNECT_REASON_UNSPECIFIED, "Disconnect reason unavailable", "right");
  a.close();

  // P2 blames P1 while P1's upload still looks up; it goes a moment
  // later: P1 left.
  const code2 = newCode();
  const c = new Host("10.6.1.3");
  await c.start({ code: code2, proof, sender: 0 });
  const d = new Host("10.6.1.4");
  await d.start({ code: code2, proof, sender: 1 });
  const w = new Viewer(code2);
  await w.join();
  upload(c, s, 0, 200);
  upload(d, s, 0, 200);
  await w.pump(500);
  d.send({ end: { disconnected: 1, disconnectReason: DisconnectReason.DISCONNECT_REASON_TIMEOUT } });
  await sleep(500);
  c.close();
  let ended2 = null;
  for (const mm of await w.drain(4000)) {
    w.take(mm);
    if (mm.which === "ended") ended2 = mm.ended;
  }
  check(ended2?.disconnected === 1, `blamed while still up, then gone: P1 left (${ended2?.disconnected})`);
  await checkReason(code2, DisconnectReason.DISCONNECT_REASON_TIMEOUT, "Connection timed out", "left");

  const solo = new Host("10.6.1.5");
  await solo.start();
  solo.send({ end: { disconnectReason: DisconnectReason.DISCONNECT_REASON_QUIT } });
  await solo.until("ended", 2000);
  await checkReason(solo.matchId, DisconnectReason.DISCONNECT_REASON_QUIT, "Manual disconnection", "left");

  const code3 = newCode();
  const e = new Host("10.6.1.6");
  await e.start({ code: code3, proof, sender: 0 });
  const f = new Host("10.6.1.7");
  await f.start({ code: code3, proof, sender: 1 });
  e.send({ end: { disconnected: 2, disconnectReason: DisconnectReason.DISCONNECT_REASON_TIMEOUT } });
  await sleep(100);
  f.send({ end: { disconnectReason: DisconnectReason.DISCONNECT_REASON_QUIT } });
  await f.until("ended", 2000);
  await checkReason(code3, DisconnectReason.DISCONNECT_REASON_QUIT, "Manual disconnection", "right");
}

/// A viewer gives a player's password while watching.
async function unlockWhileWatching() {
  console.log("\n-- unlocking while watching");
  const code = newCode();
  const h = new Host("10.6.2.1");
  const pass = "p2-secret";
  await h.start({ code });
  const v = new Viewer(code);
  await v.join();
  await v.pump(300);
  v.send({ unlock: { password: "nope" } });
  let got = (await v.until("unlocked", 2000)).msg?.unlocked;
  check(got?.wrong === true && !(got?.access ?? []).some((a) => a.withPassword), "a wrong password unlocks nothing");
  await sleep(1100);
  v.send({ unlock: { password: pass } });
  got = (await v.until("unlocked", 2000)).msg?.unlocked;
  check(!got?.wrong && got?.access?.[1]?.withPassword === true && !got?.access?.[0]?.withPassword, "P2's password unlocks P2's screens");
  v.send({ unlock: { password: pass } });
  got = (await v.until("unlocked", 2000)).msg?.unlocked;
  check(got?.tooSoon === true && got?.access?.[1]?.withPassword === true, "again within a second: refused, what was unlocked stays");
  await sleep(1100);
  v.send({ unlock: { passwords: ["wrong-for-p1", "p2-secret"] } });
  got = (await v.until("unlocked", 2000)).msg?.unlocked;
  check(got?.wrongFor?.[0] === true && !got?.wrongFor?.[1] && got?.access?.[1]?.withPassword === true, "per player: P1's wrong one is named, P2's right one unlocks");
  await sleep(1100);
  v.send({ unlock: { passwords: ["p2-secret", ""] } });
  got = (await v.until("unlocked", 2000)).msg?.unlocked;
  check(got?.wrongFor?.[0] === true && !got?.access?.[0]?.withPassword, "a player's password given for the other unlocks nothing");
  v.close();
  h.close();
}

async function resume() {
  console.log("\n-- host reconnecting");
  const host = new Host("10.5.0.1");
  await host.start();
  check(typeof host.token === "string" && host.token.length === 64, "Started carries a resume token");
  const v = new Viewer(host.matchId);
  await v.join();
  host.inputs(50);
  host.snapshot(random(2 * 1024 * 1024), 3 * PIECE); // left unfinished
  await v.pump(800);

  host.close();
  await v.pump(800);
  check(v.reconnecting === 1 && v.ended == null && !v.closed, "host drops: the viewer is told it's reconnecting and stays connected");
  const vv = new Viewer(host.matchId);
  await vv.join();
  await vv.pump(800);
  check(vv.reconnecting === 1, "a viewer joining during the grace period is told the host is reconnecting");
  vv.close();
  check((await live()).some((m) => m.matchId === host.matchId), "during the grace period the match stays listed");

  const bad = await resumeHost(host, "0".repeat(64));
  check(bad.m?.refused?.reason === Refused.REASON_BAD_RESUME_TOKEN, "a wrong resume token is refused");

  const { h, m } = await resumeHost(host);
  check(m?.resumed != null && m.resumed.nextFrame === host.nextFrame && m.resumed.hasInputs === true, `the right token resumes the match at the next frame (${m?.resumed?.nextFrame})`);
  h.inputs(40);
  const snap = random(1024 * 1024 + 3);
  // The unfinished snapshot was dropped: a piece continuing it is an error,
  // so the host starts over at offset 0.
  const snapFrame = h.snapshot(snap);
  await v.pump(1500);
  check(v.back === 1, "the viewer is told the host is back");
  check(v.contiguous() && same(v.inputBytes(), h.inputBytesFrom(0).data), "the viewer's inputs before and after the drop are byte-identical and contiguous");
  check(v.notices.some((n) => n.frame === snapFrame && n.totalSize === snap.length), "a snapshot sent again from offset 0 after resuming finishes");

  // A resume while the old socket still looks open replaces it.
  const { h: h2, m: m2 } = await resumeHost(h);
  check(m2?.resumed?.nextFrame === h.nextFrame, "resuming while the old socket is still open works");
  const oldEnd = await h.until("ended", 3000);
  check(oldEnd.msg?.ended?.reason === Ended.REASON_HOST_RESUMED, "the old socket is told a new one took over, and closed");
  h2.inputs(10);
  await v.pump(1000);
  check(v.reconnecting === 1 && v.back === 1, "a takeover is not a drop: no reconnecting notice for viewers");
  check(same(v.inputBytes(), h2.inputBytesFrom(0).data), "inputs from the new socket reach the viewer");

  // Expiry.
  h2.close();
  const t = Date.now();
  const graceS = REMOTE && !FULL ? 30 : 3;
  for (const mm of await v.drain((graceS + 12) * 1000)) v.take(mm);
  check(v.ended === Ended.REASON_HOST_LEFT, `host doesn't come back: the match ends (host left) after ${((Date.now() - t) / 1000).toFixed(1)} s (grace ${graceS} s)`);
  if (!REMOTE) {
    const gone = (await listed()).find((mm) => mm.matchId === h.matchId);
    if (gone) check(gone.error === true && !gone.disconnected, "with the outside unreachable, the list shows it as the relay's error");
  }
  await sleep(300);
  check(!(await live()).some((mm) => mm.matchId === host.matchId), "after the grace period the match is gone from the list");
  const late = await resumeHost(h2);
  check(late.m?.refused?.reason === Refused.REASON_NOT_FOUND, "resuming after the grace period: not found");
}

async function limits() {
  console.log("\n-- limits");
  check((await refusedReason({ join: { matchId: newCode() } })) === Refused.REASON_NOT_FOUND, "unknown match code: not found");
  check((await refusedReason({ join: { matchId: "NOPE" } })) === Refused.REASON_NOT_FOUND, "malformed match code: not found");

  // Unlisted: watchable with the code, never in the list.
  const hidden = new Host("10.6.0.1");
  const hiddenCode = newCode();
  await hidden.start({ code: hiddenCode, listed: false });
  check(!(await live()).some((m) => m.matchId === hiddenCode), "an unlisted match is not in the public list");
  const hv = new Viewer(hiddenCode);
  await hv.join();
  check(hv.joined?.matchId === hiddenCode && hv.joined?.listed === false, "an unlisted match can be watched with its code");
  hv.close();
  const dup = new Host("10.6.0.2");
  check((await dup.start({ code: hiddenCode }))?.refused?.reason === Refused.REASON_MATCH_ID_TAKEN, "a second match with a code in use is refused");
  check((await new Host("10.6.0.3").start({ code: "short" }))?.refused?.reason === Refused.REASON_PROTOCOL_ERROR, "a malformed match code is refused");
  hidden.send({ end: {} });
  await hidden.until("ended");

  // Matches from one address.
  const a = new Host("10.2.0.1");
  const b = new Host("10.2.0.1");
  await a.start();
  await b.start();
  const c = new Host("10.2.0.1");
  const cm = await c.start();
  check(a.matchId && b.matchId && cm?.refused?.reason === Refused.REASON_TOO_MANY_FROM_ADDRESS, "a 3rd match from one address is refused (limit 2)");
  const d = new Host("10.2.0.2");
  check((await d.start())?.started != null, "another address can still start one");

  // A host that ends its match, completed; and one that ends it
  // abandoned.
  const av = new Viewer(a.matchId);
  await av.join();
  a.send({ end: { completed: true } });
  const ae = await a.until("ended");
  check(ae.msg?.ended?.reason === Ended.REASON_HOST_ENDED, "host sends End: it gets Ended (host ended)");
  const ave = (await av.until("ended")).msg?.ended;
  check(ave?.reason === Ended.REASON_HOST_ENDED && ave.completed === true, "End completed: the viewer is told the match completed");
  const bv = new Viewer(b.matchId);
  await bv.join();
  b.send({ end: {} });
  const bve = (await bv.until("ended")).msg?.ended;
  check(bve?.reason === Ended.REASON_HOST_ENDED && !bve.completed, "End without completed: the viewer is told it didn't");
  await sleep(300);
  check(!(await live()).some((m) => m.matchId === a.matchId), "after End the match is gone from the list");
  b.close();
  d.close();

  // Header too large.
  const big = new Host("10.3.0.1");
  check((await big.start({ header: random(800 * 1024) }))?.refused?.reason === Refused.REASON_TOO_LARGE, "header over the limit (768 KB) is refused");

  // Snapshot too large.
  const s = new Host("10.3.0.2");
  await s.start();
  const sv = new Viewer(s.matchId);
  await sv.join();
  s.send({ snapshot: { frame: 0, totalSize: 9 * 1024 * 1024, offset: 0, data: random(1000) } });
  await sv.pump(1500);
  check(sv.ended === Ended.REASON_TOO_MUCH_DATA, "snapshot over the limit (8 MB): the match ends (too much data)");

  // Inputs over the limit.
  const i = new Host("10.3.0.3");
  await i.start();
  for (let n = 0; n < 18; n++) i.send({ inputs: { firstFrame: n * 1000, frameCount: 1000, data: random(64 * 1024) } });
  check((await i.until("ended")).msg?.ended?.reason === Ended.REASON_TOO_MUCH_DATA, "inputs over the limit (1 MB): the match ends (too much data)");

  // The whole stream over its limit, by repeated snapshots.
  const r = new Host("10.3.0.4");
  await r.start();
  const seven = random(7 * 1024 * 1024);
  let rr = null;
  for (let n = 0; n < 7 && rr == null; n++) {
    r.snapshot(seven, seven.length, 0, n);
    const m = await r.until("ended", 1500);
    rr = m.msg?.ended?.reason ?? null;
  }
  check(rr === Ended.REASON_TOO_MUCH_DATA, "stream over the limit (40 MB of snapshots): the match ends (too much data)");

  // Message too large.
  const ml = new Host("10.3.0.5");
  await ml.start();
  ml.send({ snapshot: { frame: 0, totalSize: 2 * 1024 * 1024, offset: 0, data: random(1100 * 1024) } });
  check((await ml.until("ended")).msg?.ended?.reason === Ended.REASON_TOO_MUCH_DATA, "a message over 1 MB: the match ends");

  // Inputs out of order.
  const p = new Host("10.3.0.6");
  await p.start();
  p.send({ inputs: { firstFrame: 0, frameCount: 5, data: random(80) } });
  p.send({ inputs: { firstFrame: 7, frameCount: 5, data: random(80) } });
  check((await p.until("ended")).msg?.ended?.reason === Ended.REASON_PROTOCOL_ERROR, "inputs with a gap: the match ends (protocol error)");

  // Snapshot pieces out of order.
  const q = new Host("10.3.0.7");
  await q.start();
  q.send({ snapshot: { frame: 0, totalSize: 1000, offset: 0, data: random(100) } });
  q.send({ snapshot: { frame: 0, totalSize: 1000, offset: 300, data: random(100) } });
  check((await q.until("ended")).msg?.ended?.reason === Ended.REASON_PROTOCOL_ERROR, "snapshot piece out of order: the match ends (protocol error)");

  // Viewer must Join first; a viewer can't send host messages.
  const h = new Host("10.3.0.8");
  await h.start();
  check((await refusedReason({ inputs: { firstFrame: 0, frameCount: 1, data: random(16) } })) === Refused.REASON_PROTOCOL_ERROR, "a viewer sending inputs is refused");
  h.send({ ping: {} });
  check((await h.next())?.which === "pong", "ping gets pong");
  h.close();

  // Idle and too long.
  const idle = new Host("10.4.0.1");
  await idle.start();
  const iv = new Viewer(idle.matchId);
  await iv.join();
  const t0 = Date.now();
  for (const m of await iv.drain(12000)) iv.take(m);
  check(iv.ended === Ended.REASON_IDLE, `host silent: the match ends (idle) after ${((Date.now() - t0) / 1000).toFixed(1)} s (limit 4 s)`);
  await sleep(300);
  check(!(await live()).some((m) => m.matchId === idle.matchId), "idle match is gone from the list");

  const lng = new Host("10.4.0.2");
  await lng.start();
  const lv = new Viewer(lng.matchId);
  await lv.join();
  const t1 = Date.now();
  const pinger = setInterval(() => {
    try {
      lng.send({ ping: {} });
    } catch {}
  }, 1000);
  for (const m of await lv.drain(40000)) lv.take(m);
  clearInterval(pinger);
  check(lv.ended === Ended.REASON_TOO_LONG, `a pinging host: the match ends (too long) after ${((Date.now() - t1) / 1000).toFixed(1)} s (limit 24 s)`);
}

try {
  if (!(await portFree())) throw new Error(`port ${DEV_PORT} is taken (a server left running?)`);
  check(await waitReady(), "the relay is up");
  await mainMatch();
  await listDetails();
  await firmwareColors();
  await resume();
  await twoSenders();
  await leaverEnds();
  await unlockWhileWatching();
  await webPages();
  await restore();
  await keepEnded();
  await limits();
  await sleep(500);
  check((await live()).length === 0, "\nat the end the live list is empty again");
} catch (e) {
  check(false, `test crashed: ${e?.stack ?? e}`);
} finally {
  stopDev(dev);
  await sleep(500);
  rmSync(portraitsDir, { recursive: true, force: true });
  rmSync(stateDir, { recursive: true, force: true });
}

if (failures > 0) console.log("\n--- relay log ---\n" + devLog.slice(-4000));
console.log(failures === 0 ? "\nall passed" : `\n${failures} failed`);
process.exit(failures === 0 ? 0 : 1);

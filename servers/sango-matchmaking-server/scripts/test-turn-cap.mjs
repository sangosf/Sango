// Tests the TURN spending cap (src/turn.ts) end to end on this PC: starts a
// stand-in for Cloudflare's TURN and analytics APIs, runs `wrangler dev`
// pointed at it with fresh local state, and checks what the server hands
// out as the reported usage changes. Touches nothing online.
//
//   node scripts/test-turn-cap.mjs
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import protobuf from "protobufjs";

const root = await protobuf.load(fileURLToPath(new URL("../proto/signaling.proto", import.meta.url)));
const Packet = root.lookupType("tango.signaling.Packet");

const MOCK_PORT = 8791;
const DEV_PORT = 8792;
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- stand-in Cloudflare --------------------------------------------------
const mock = { egressBytes: 0, analyticsError: false, issued: 0, revoked: [], analyticsCalls: 0 };
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (c) => (body += c));
  req.on("end", () => {
    const json = (status, obj) => {
      res.writeHead(status, { "Content-Type": "application/json" });
      res.end(JSON.stringify(obj));
    };
    if (req.url === "/graphql") {
      mock.analyticsCalls++;
      if (mock.analyticsError) return json(200, { data: null, errors: [{ message: "nope" }] });
      return json(200, {
        data: { viewer: { accounts: [{ callsTurnUsageAdaptiveGroups: [{ sum: { egressBytes: mock.egressBytes } }] }] } },
        errors: null,
      });
    }
    let m = req.url.match(/^\/keys\/([^/]+)\/credentials\/generate$/);
    if (m) {
      mock.issued++;
      return json(201, {
        iceServers: {
          urls: ["stun:stun.cloudflare.com:3478", "turn:turn.cloudflare.com:3478?transport=udp"],
          username: `user${mock.issued}`,
          credential: "secret",
        },
      });
    }
    m = req.url.match(/^\/keys\/([^/]+)\/credentials\/([^/]+)\/revoke$/);
    if (m) {
      mock.revoked.push(decodeURIComponent(m[2]));
      res.writeHead(204);
      return res.end();
    }
    json(404, {});
  });
});
await new Promise((r) => server.listen(MOCK_PORT, "127.0.0.1", r));

// --- the server under test ------------------------------------------------
const persist = mkdtempSync(join(tmpdir(), "sango-mm-turn-"));
const vars = {
  CLOUDFLARE_TURN_SERVICE_ID: "testkey",
  CLOUDFLARE_TURN_SERVICE_API_TOKEN: "x",
  CLOUDFLARE_ACCOUNT_ID: "acct",
  CLOUDFLARE_ANALYTICS_API_TOKEN: "y",
  TEST_TURN_API: `http://127.0.0.1:${MOCK_PORT}/keys`,
  TEST_ANALYTICS_API: `http://127.0.0.1:${MOCK_PORT}/graphql`,
  TEST_CHECK_MINUTES: "0.05", // 3 s
  TURN_LIMIT_GB: "900",
  TURN_PER_IP_PER_HOUR: "3",
};
const args = ["wrangler", "dev", "--port", String(DEV_PORT), "--ip", "127.0.0.1", "--persist-to", persist];
for (const [k, v] of Object.entries(vars)) args.push("--var", `${k}:${v}`);
// One command string: every argument above is ours, with no spaces or
// quotes (the persist folder is quoted).
const command = ["npx", ...args.map((a) => (a === persist ? `"${a}"` : a))].join(" ");
const dev = spawn(command, { shell: true, stdio: ["ignore", "pipe", "pipe"] });
let devLog = "";
dev.stdout.on("data", (d) => (devLog += d));
dev.stderr.on("data", (d) => (devLog += d));

async function portFree() {
  try {
    await fetch(`http://127.0.0.1:${DEV_PORT}/ok`);
    return false;
  } catch {
    return true;
  }
}

async function waitReady() {
  for (let i = 0; i < 60; i++) {
    try {
      if ((await fetch(`http://127.0.0.1:${DEV_PORT}/ok`)).ok) return true;
    } catch {}
    await sleep(1000);
  }
  return false;
}

/// Open a socket, return the ICE server URLs from its Hello.
async function hello(ip) {
  const url = `ws://127.0.0.1:${DEV_PORT}/?session_id=turn-${Math.random()}&protocol_version=57`;
  const ws = new WebSocket(url, { headers: { "CF-Connecting-IP": ip } });
  ws.binaryType = "arraybuffer";
  const p = await new Promise((res, rej) => {
    ws.onmessage = (ev) => res(Packet.decode(new Uint8Array(ev.data)));
    ws.onerror = rej;
    setTimeout(() => rej(new Error("no hello")), 5000);
  });
  ws.close();
  return p.hello.iceServers.flatMap((s) => s.urls);
}
const hasTurn = (urls) => urls.some((u) => u.startsWith("turn"));

try {
  if (!(await portFree())) throw new Error(`port ${DEV_PORT} is taken (a server left running?)`);
  check(await waitReady(), "wrangler dev is up");

  check(hasTurn(await hello("10.0.0.1")), "under the limit: TURN is handed out");
  check(mock.analyticsCalls >= 1, "usage was checked before the first TURN credential");

  check(hasTurn(await hello("10.0.0.1")), "same address, 2nd credential: TURN");
  check(hasTurn(await hello("10.0.0.1")), "same address, 3rd credential: TURN");
  const fourth = await hello("10.0.0.1");
  check(!hasTurn(fourth) && fourth.length > 0, "same address, 4th in the hour: STUN only");
  check(hasTurn(await hello("10.0.0.2")), "another address still gets TURN");

  const issuedBefore = mock.issued;
  mock.egressBytes = 950e9;
  await sleep(5000);
  check(mock.revoked.length === issuedBefore, `over the limit: all ${issuedBefore} live credentials revoked (${mock.revoked.length})`);
  check(!hasTurn(await hello("10.0.0.3")), "over the limit: STUN only");
  check(mock.issued === issuedBefore, "over the limit: no new credential generated");

  mock.egressBytes = 100e9;
  await sleep(5000);
  check(hasTurn(await hello("10.0.0.3")), "back under the limit: TURN again");

  mock.analyticsError = true;
  await sleep(4000);
  check(hasTurn(await hello("10.0.0.4")), "a failed check with a recent good one keeps TURN on");
} catch (e) {
  check(false, `test crashed: ${e}`);
} finally {
  // The whole tree (npx, wrangler, workerd), and wait for it: a workerd
  // left behind keeps the port and its state for the next run.
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(dev.pid), "/T", "/F"]);
  else dev.kill();
  server.close();
  await sleep(1000);
  try {
    rmSync(persist, { recursive: true, force: true });
  } catch {}
}

if (failures > 0) console.log("\n--- wrangler log ---\n" + devLog.slice(-3000));
console.log(failures === 0 ? "\nall passed" : `\n${failures} failed`);
process.exit(failures === 0 ? 0 : 1);

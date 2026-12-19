// TURN relay credentials, behind a spending cap.
//
// Cloudflare bills TURN by the bytes it relays, with no cap of its own, and
// this server hands TURN credentials to anyone who opens a socket. So one
// Durable Object (`TurnBudget`, a single instance) owns every credential the
// server issues and keeps the relay inside a budget:
//
// - Usage: every 10 minutes it asks Cloudflare's analytics API how
//   many bytes TURN sent in the last USAGE_WINDOW_DAYS days (a rolling
//   window that covers any billing month, whatever day it starts on).
// - Cutoff: at or above TURN_LIMIT_GB it hands out no more TURN, and revokes
//   every credential still valid, so relayed connections stop at once.
//   Players then only get STUN, which costs nothing. The relay comes back by
//   itself once the window drops below the limit.
// - Fail safe: if the usage check is not configured, or has not succeeded
//   for STALE_AFTER_MS, no TURN is handed out either.
// - Per address: at most TURN_PER_IP_PER_HOUR credentials per client IP
//   address an hour (stored as a hash, never the address itself).
// - Credentials expire after TURN_TTL_SECONDS. A match that outlives them
//   reconnects transparently and gets new ones.

import { DurableObject } from "cloudflare:workers";
import type { tango } from "./proto/signaling";

type IICEServer = tango.signaling.Packet.Hello.IICEServer;

/// Set with `wrangler secret put`, or in `.dev.vars` locally. Without the
/// first two, no TURN at all; without the last two, the cap can't check
/// usage, so (fail safe) no TURN either.
export interface TurnSecrets {
  CLOUDFLARE_TURN_SERVICE_ID?: string;
  CLOUDFLARE_TURN_SERVICE_API_TOKEN?: string;
  CLOUDFLARE_ACCOUNT_ID?: string;
  CLOUDFLARE_ANALYTICS_API_TOKEN?: string;
}

/// Plain settings, in wrangler.toml `[vars]`.
interface TurnVars {
  TURN_LIMIT_GB?: string;
  /// Test only (scripts/test-turn-cap.mjs): stand-ins for Cloudflare's
  /// TURN and analytics APIs. Never set in wrangler.toml.
  TEST_TURN_API?: string;
  TEST_ANALYTICS_API?: string;
  /// Test only: minutes between usage checks (default 10).
  TEST_CHECK_MINUTES?: string;
  TURN_TTL_SECONDS?: string;
  TURN_PER_IP_PER_HOUR?: string;
}

type TurnEnv = TurnSecrets & TurnVars;

export const STUN_ONLY: IICEServer[] = [
  "stun:stun.l.google.com:19302",
  "stun:stun1.l.google.com:19302",
  "stun:stun2.l.google.com:19302",
  "stun:stun3.l.google.com:19302",
  "stun:stun4.l.google.com:19302",
].map((uri) => ({ credential: null, username: null, urls: [uri] }));

const STALE_AFTER_MS = 60 * 60 * 1000;
const USAGE_WINDOW_DAYS = 31;
const HOUR_MS = 60 * 60 * 1000;
const TURN_API = "https://rtc.live.cloudflare.com/v1/turn/keys";
const ANALYTICS_API = "https://api.cloudflare.com/client/v4/graphql";

export function turnConfigured(env: TurnSecrets): boolean {
  return !!env.CLOUDFLARE_TURN_SERVICE_ID && !!env.CLOUDFLARE_TURN_SERVICE_API_TOKEN;
}

function numberVar(value: string | undefined, fallback: number): number {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? n : fallback;
}

/// UTC `YYYY-MM-DD`, the analytics API's date filter format.
function utcDate(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10);
}

async function sha256Hex(text: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export class TurnBudget extends DurableObject<TurnEnv> {
  private sql: SqlStorage;

  constructor(ctx: DurableObjectState, env: TurnEnv) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS issued (username TEXT PRIMARY KEY, expires_ms INTEGER NOT NULL);
      CREATE TABLE IF NOT EXISTS per_ip (ip_hash TEXT NOT NULL, hour INTEGER NOT NULL, n INTEGER NOT NULL,
        PRIMARY KEY (ip_hash, hour));
      CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    `);
  }

  /// The ICE servers for one new socket: TURN when the budget allows it,
  /// STUN only otherwise.
  async iceServers(clientIp: string | null): Promise<IICEServer[]> {
    await this.ensureAlarm();
    const now = Date.now();

    if (this.getState("cutoff") === "1") {
      return STUN_ONLY;
    }
    const lastOk = Number(this.getState("last_ok_ms") ?? 0);
    if (now - lastOk > STALE_AFTER_MS) {
      // Never checked, or the check keeps failing: run one now, and only
      // hand out TURN if it succeeds and says there is budget left.
      await this.checkUsage();
      if (this.getState("cutoff") === "1" || Date.now() - Number(this.getState("last_ok_ms") ?? 0) > STALE_AFTER_MS) {
        return STUN_ONLY;
      }
    }

    const hour = Math.floor(now / HOUR_MS);
    const ipHash = await sha256Hex(clientIp ?? "unknown");
    const perIp = numberVar(this.env.TURN_PER_IP_PER_HOUR, 20);
    const row = this.sql
      .exec<{ n: number }>("SELECT n FROM per_ip WHERE ip_hash = ? AND hour = ?", ipHash, hour)
      .toArray()[0];
    if ((row?.n ?? 0) >= perIp) {
      return STUN_ONLY;
    }
    this.sql.exec(
      "INSERT INTO per_ip (ip_hash, hour, n) VALUES (?, ?, 1) ON CONFLICT (ip_hash, hour) DO UPDATE SET n = n + 1",
      ipHash,
      hour,
    );

    return this.generate(now);
  }

  async alarm(): Promise<void> {
    try {
      await this.checkUsage();
    } finally {
      const now = Date.now();
      this.sql.exec("DELETE FROM issued WHERE expires_ms < ?", now);
      this.sql.exec("DELETE FROM per_ip WHERE hour < ?", Math.floor(now / HOUR_MS) - 1);
      await this.ctx.storage.setAlarm(now + this.checkIntervalMs());
    }
  }

  private async ensureAlarm(): Promise<void> {
    if ((await this.ctx.storage.getAlarm()) == null) {
      await this.ctx.storage.setAlarm(Date.now() + this.checkIntervalMs());
    }
  }

  private checkIntervalMs(): number {
    return numberVar(this.env.TEST_CHECK_MINUTES, 10) * 60 * 1000;
  }

  private getState(key: string): string | undefined {
    return this.sql.exec<{ value: string }>("SELECT value FROM state WHERE key = ?", key).toArray()[0]?.value;
  }

  private setState(key: string, value: string): void {
    this.sql.exec(
      "INSERT INTO state (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
      key,
      value,
    );
  }

  /// Ask Cloudflare how much TURN sent in the window, and cut off (and
  /// revoke) at the limit. Leaves `last_ok_ms` alone on failure, so a
  /// check that keeps failing turns TURN off once it goes stale.
  private async checkUsage(): Promise<void> {
    const { CLOUDFLARE_ACCOUNT_ID: account, CLOUDFLARE_ANALYTICS_API_TOKEN: token } = this.env;
    if (!account || !token) {
      console.warn("turn: usage check not configured; handing out no TURN");
      return;
    }
    const now = Date.now();
    const query = `query turnEgress($accountId: string!, $dateFrom: Date!, $dateTo: Date!) {
      viewer {
        accounts(filter: { accountTag: $accountId }) {
          callsTurnUsageAdaptiveGroups(limit: 1, filter: { date_geq: $dateFrom, date_leq: $dateTo }) {
            sum { egressBytes }
          }
        }
      }
    }`;
    let egressBytes: number;
    try {
      const resp = await fetch(this.env.TEST_ANALYTICS_API ?? ANALYTICS_API, {
        method: "POST",
        headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
        body: JSON.stringify({
          query,
          variables: {
            accountId: account,
            dateFrom: utcDate(now - (USAGE_WINDOW_DAYS - 1) * 24 * HOUR_MS),
            dateTo: utcDate(now),
          },
        }),
      });
      const body = (await resp.json()) as {
        data?: { viewer?: { accounts?: { callsTurnUsageAdaptiveGroups?: { sum?: { egressBytes?: number } }[] }[] } };
        errors?: unknown[] | null;
      };
      if (!resp.ok || (body.errors != null && body.errors.length > 0)) {
        throw new Error(`analytics ${resp.status}: ${JSON.stringify(body.errors)}`);
      }
      const accounts = body.data?.viewer?.accounts;
      if (accounts == null || accounts.length === 0) {
        throw new Error("analytics: account not found");
      }
      // No rows at all just means no TURN traffic in the window.
      egressBytes = accounts[0].callsTurnUsageAdaptiveGroups?.[0]?.sum?.egressBytes ?? 0;
    } catch (e) {
      console.error("turn: usage check failed:", e);
      return;
    }

    const limitBytes = numberVar(this.env.TURN_LIMIT_GB, 900) * 1e9;
    const cut = egressBytes >= limitBytes;
    this.setState("last_ok_ms", String(now));
    this.setState("egress_bytes", String(egressBytes));
    this.setState("cutoff", cut ? "1" : "0");
    console.log(
      `turn: ${(egressBytes / 1e9).toFixed(2)} GB sent in the last ${USAGE_WINDOW_DAYS} days, limit ${limitBytes / 1e9} GB${cut ? " (CUT OFF)" : ""}`,
    );
    // Every check while cut off, not only the first: a revoke that failed
    // is retried, and once all are gone this is an empty query.
    if (cut) {
      await this.revokeAll();
    }
  }

  private async generate(now: number): Promise<IICEServer[]> {
    const ttl = numberVar(this.env.TURN_TTL_SECONDS, 4 * 60 * 60);
    try {
      const resp = await fetch(
        `${this.env.TEST_TURN_API ?? TURN_API}/${this.env.CLOUDFLARE_TURN_SERVICE_ID}/credentials/generate`,
        {
          method: "POST",
          headers: {
            Authorization: `Bearer ${this.env.CLOUDFLARE_TURN_SERVICE_API_TOKEN}`,
            "Content-Type": "application/json",
          },
          body: JSON.stringify({ ttl }),
        },
      );
      if (!resp.ok) {
        throw new Error(`TURN credentials generation error ${resp.status}: ${await resp.text()}`);
      }
      const data = (await resp.json()) as {
        iceServers: { urls: string[]; credential?: string; username?: string };
      };
      const username = data.iceServers.username;
      if (username) {
        this.sql.exec(
          "INSERT OR REPLACE INTO issued (username, expires_ms) VALUES (?, ?)",
          username,
          now + ttl * 1000,
        );
      }
      return data.iceServers.urls.map((url) => ({
        credential: url.startsWith("stun:") ? null : (data.iceServers.credential ?? null),
        username: url.startsWith("stun:") ? null : (username ?? null),
        urls: [url],
      }));
    } catch (e) {
      console.error("turn: failed to generate credentials:", e);
      return STUN_ONLY;
    }
  }

  /// Revoke every credential still valid. Each one that is revoked (or
  /// already gone) is dropped from the table; a failure stays and is
  /// retried on the next cutoff check.
  private async revokeAll(): Promise<void> {
    const rows = this.sql
      .exec<{ username: string }>("SELECT username FROM issued WHERE expires_ms >= ?", Date.now())
      .toArray();
    let revoked = 0;
    for (const { username } of rows) {
      try {
        const resp = await fetch(
          `${this.env.TEST_TURN_API ?? TURN_API}/${this.env.CLOUDFLARE_TURN_SERVICE_ID}/credentials/${encodeURIComponent(username)}/revoke`,
          { method: "POST", headers: { Authorization: `Bearer ${this.env.CLOUDFLARE_TURN_SERVICE_API_TOKEN}` } },
        );
        if (resp.ok || resp.status === 404) {
          this.sql.exec("DELETE FROM issued WHERE username = ?", username);
          revoked++;
        } else {
          console.error(`turn: revoking a credential failed: ${resp.status}`);
        }
      } catch (e) {
        console.error("turn: revoking a credential failed:", e);
      }
    }
    console.log(`turn: revoked ${revoked} of ${rows.length} live credentials`);
  }
}

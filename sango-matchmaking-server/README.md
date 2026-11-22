# Sango matchmaking server

Pairs two players who typed the same link code and passes their WebRTC
setup (offer, answer, ICE candidates) between them. After that the players
are connected directly and the server does nothing more. It is a Cloudflare
Worker with one Durable Object per link code. See the comment at the top of
`src/index.ts` for the protocol flow and what changed from Tango's server.

`proto/signaling.proto` is a copy of the file in the `tango-signaling`
client crate (MPL-2.0) at the revision in `Cargo.lock`. Keep the two the
same.

## Run it locally

Needs Node.js 22 or newer.

```bash
npm install
npm run dev
```

The server listens on `ws://localhost:8787`. To use it, set Sango's
matchmaking server in Settings to `ws://localhost:8787`.

With the server running, `npm test` in another terminal checks the
pairing and candidate relay with fake clients.

## TURN and its spending cap

Without secrets the server only offers Google's public STUN servers. TURN
(Cloudflare's relay, billed by traffic) needs four secrets, set once with
`npx wrangler secret put <NAME>` (or in a `.dev.vars` file locally, which
git ignores):

- `CLOUDFLARE_TURN_SERVICE_ID` and `CLOUDFLARE_TURN_SERVICE_API_TOKEN`: the
  TURN key from the dashboard (Realtime > TURN Server).
- `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_ANALYTICS_API_TOKEN`: the account
  and an API token with the Account Analytics (read) permission, so the
  server can check how much TURN has sent.

`src/turn.ts` keeps TURN inside a budget: it checks usage every 10 minutes,
and at `TURN_LIMIT_GB` (wrangler.toml, 900 GB in any 31 days) it stops
handing out TURN and revokes every credential still valid. It also hands
out no TURN when it can't check usage, and limits each client address to
`TURN_PER_IP_PER_HOUR` credentials an hour. `npm run test-turn-cap` checks
all of this locally against a stand-in for Cloudflare's APIs.

## Live spectating

Not here: it runs on a server of its own, see `../sango-spectate-server`.

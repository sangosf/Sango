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

## TURN

Without secrets the server only offers Google's public STUN servers, which
is enough on one PC or one network. For Cloudflare's TURN relay, put
`CLOUDFLARE_TURN_SERVICE_ID` and `CLOUDFLARE_TURN_SERVICE_API_TOKEN` in a
`.dev.vars` file (ignored by git) locally, or set them with
`wrangler secret put` once deployed.

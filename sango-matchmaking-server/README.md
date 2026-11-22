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

Viewers watch a live match by replaying the players' confirmed inputs on
their own Sango. The server relays; it never decodes the replay header,
the inputs or the snapshots. Code: `src/spectate.ts`. Messages:
`proto/spectate.proto` (package `sango.spectate`, protobuf like the
signaling protocol). Every websocket message is one binary `ToServer`
(client to server) or `FromServer` (server to client).

Each streamed match is a room, one `SpectateRoom` Durable Object per
match id (10 characters, `a-z` and `2-9` without look-alikes). One
`LiveRegistry` object holds the list.

### Endpoints

- `GET /live`: a `LiveList` (`Content-Type: application/x-protobuf`) of
  every match being streamed, oldest first: match id, `MatchInfo` (game,
  version, both players' names, Mods and Patches, sim version, the public
  and password presets), start time, whether a password is set, and the
  number of viewers (refreshed every tick, see below). A match leaves the
  list when it ends, or when its room stops refreshing its entry.
- `wss://.../spectate/host`: the host's Sango streams a match.
- `wss://.../spectate/watch?match=<id>`: a viewer.

### Host

1. Send `Start` (`MatchInfo`, the opaque replay header, and a password
   or empty). Wait for `Started` (the match id and a secret resume token)
   before sending anything else. The server stores only a salted SHA-256 of the
   password. A refusal (`Refused`: too many matches in all or from this
   address, header too large) closes the socket.
2. Send `Inputs` as frames are confirmed: `first_frame`, `frame_count`,
   and `data` = one record per frame, concatenated. Chunks must be
   contiguous (each starts where the last one ended). Every chunk is
   kept from the start of the match.
3. Send each snapshot (a savestate at the start of input frame `frame`)
   as `SnapshotChunk` pieces in order: `offset` = bytes sent before this
   piece, `total_size` the same on every piece, at most
   `SPECTATE_MAX_MESSAGE_KB` a message. A piece at offset 0 starts a new
   snapshot and drops an unfinished one. Only the latest finished
   snapshot is kept. Snapshots are never pushed to viewers (see below).
4. `Ping` gets `Pong` and counts as activity. `End` ends the match. The
   host is sent `Viewers` whenever the number of joined viewers changes.
5. If the host's socket closes without `End`, the room waits
   `SPECTATE_HOST_GRACE_SECONDS` (30 s) and viewers get
   `HostReconnecting`. The host comes back on
   `/spectate/host?match=<id>` and sends `Resume` with the token. It gets
   `Resumed` (`next_frame`: send inputs from there; an unfinished
   snapshot was dropped, so send it again from offset 0), and viewers
   get `HostBack`. A wrong token is refused. A resume while the old
   socket still looks open replaces it (the old one gets `Ended`, host
   resumed). Without a resume in time the match ends (host left).

### Viewer

1. Send `Join` (password or empty; `from_start` to get every input from
   the match start and no stored snapshot, for a client without snapshot
   support).
2. The server answers `Joined` (`MatchInfo`, the replay header, start
   time, and `preset`: the host's password preset with the right
   password, its public preset with none). A wrong password is refused
   (`Refused`, `REASON_WRONG_PASSWORD`), so the viewer can say so and
   retry without one. The password only picks the preset; it is
   cosmetic, the client is trusted.
3. Then, in this order: the latest finished snapshot's pieces (unless
   `from_start`), every input chunk that ends after that snapshot's frame
   (all of them without one; adjacent stored chunks may be merged into
   one message, about 256 KiB at most), and from then on every `Inputs`
   live, exactly as the host sent them. A viewer that was given a chunk
   starting before the snapshot's frame skips the frames it already has.
4. When the host finishes a snapshot, every viewer gets only a
   `SnapshotAvailable` (frame and size), never the bytes. A viewer that
   is behind sends `RequestSnapshot` and gets a `CatchUp` (frame, size,
   next frame), the snapshot's pieces, and the inputs from the
   snapshot's frame up to the next frame again, so it can restart from
   the snapshot; then live inputs as before. A request is ignored when
   there is no snapshot or the viewer already has the latest one.
5. When the match ends, every socket gets `Ended` with the reason (host
   ended, host left, idle, too long, too much data, protocol error) and is
   closed. Anything the server refuses gets `Refused` with the reason and
   is closed.

### Limits

`[vars]` in `wrangler.toml` (`SPECTATE_*`):

| Var | Default | What |
| --- | --- | --- |
| `SPECTATE_MAX_VIEWERS` | 100 | viewers in one match |
| `SPECTATE_MAX_MESSAGE_KB` | 1024 | largest message from a host |
| `SPECTATE_MAX_HEADER_KB` | 768 | largest replay header |
| `SPECTATE_MAX_SNAPSHOT_MB` | 16 | largest snapshot |
| `SPECTATE_MAX_INPUT_MB` | 32 | all stored inputs of one match |
| `SPECTATE_MAX_STREAM_MB` | 1024 | all a host may send in one match, every snapshot counted |
| `SPECTATE_IDLE_SECONDS` | 120 | a match ends after this long with nothing from its host |
| `SPECTATE_MAX_MATCH_MINUTES` | 240 | a match ends after this long |
| `SPECTATE_HOST_GRACE_SECONDS` | 30 | how long a match waits for its host to resume after a drop |
| `SPECTATE_MAX_MATCHES` | 200 | matches streamed at once |
| `SPECTATE_MATCHES_PER_IP` | 3 | matches streamed at once from one address |

A room checks its timeouts and refreshes its list entry every tick (half
the idle time, between 1 and 30 s). A viewer that doesn't `Join` within
15 s is closed. A message from a viewer over 4 KiB is refused. When a
match ends, all its storage is deleted.

`npm run test-spectate` runs `wrangler dev` with small limits on port 8793
and checks all of this with a fake host and fake viewers: early, late,
password and mid-snapshot viewers get byte-identical data, no viewer
gets snapshot bytes it didn't ask for (join or `RequestSnapshot`), a
dropped host resumes with its token (and the match ends when it doesn't), the list
shows and drops matches, every limit and timeout ends the match.

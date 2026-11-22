# Sango spectating relay

Viewers watch a live match by replaying the players' confirmed inputs on
their own Sango. This server is the relay between the host's Sango and the
viewers': one Node.js program (`server.mjs`), everything in memory (a
restart ends every live match). It never decodes the replay header, the
inputs or the snapshots.

It runs on a server of our own behind a Cloudflare Tunnel, at
`wss://spectate.f-00.xyz` (matchmaking stays on the Cloudflare Worker in
`../sango-matchmaking-server`). It began as Durable Objects inside that
Worker; it moved here because the Workers Free plan's daily limits could
be hit by a busy match.

Messages: `proto/spectate.proto` (package `sango.spectate`, protobuf like
the signaling protocol). Every websocket message is one binary `ToServer`
(client to server) or `FromServer` (server to client). Match ids are 10
characters, `a-z` and `2-9` without look-alikes.

## Endpoints

- `GET /live`: a `LiveList` (`Content-Type: application/x-protobuf`) of
  every match being streamed, oldest first: match id, `MatchInfo` (game,
  version, both players' names, Mods and Patches, sim version, the public
  and password presets), start time, whether a password is set, and the
  number of viewers. A match leaves the list when it ends.
- `wss://.../spectate/host`: the host's Sango streams a match.
- `wss://.../spectate/watch?match=<id>`: a viewer.
- `GET /ok`: answers `ok`.

## Host

1. Send `Start` (`MatchInfo`, the opaque replay header, and a password
   or empty). Wait for `Started` (the match id and a secret resume token)
   before sending anything else. The server keeps only a salted SHA-256
   of the password and a SHA-256 of the token. A refusal (`Refused`: too
   many matches in all or from this address, header too large) closes the
   socket.
2. Send `Inputs` as frames are confirmed: `first_frame`, `frame_count`,
   and `data` = one record per frame, concatenated. Chunks must be
   contiguous (each starts where the last one ended). Every chunk is
   kept from the start of the match. Send them in batches (about once a
   second), not one message per frame.
3. Send each snapshot (a savestate at the start of input frame `frame`)
   as `SnapshotChunk` pieces in order: `offset` = bytes sent before this
   piece, `total_size` the same on every piece, at most
   `SPECTATE_MAX_MESSAGE_KB` a message. A piece at offset 0 starts a new
   snapshot and drops an unfinished one. Only the latest finished
   snapshot is kept. Snapshots are never pushed to viewers (see below).
4. `Ping` gets `Pong` and counts as activity. `End` ends the match
   (`completed`: it ran to its end, so a viewer's rebuilt recording gets
   the end-of-stream sentinel; viewers get it in `Ended.completed`). The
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

## Viewer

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

## Settings and limits

Environment variables (on the server: `/etc/sango-spectate.env`, defaults
in `deploy/sango-spectate.env`):

| Var | Default | What |
| --- | --- | --- |
| `SPECTATE_LISTEN`, `SPECTATE_PORT` | 127.0.0.1, 8790 | where it listens (the tunnel connects locally) |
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
| `SPECTATE_MAX_TOTAL_MB` | 600 | all matches' stored data together (a match that would pass it ends, too much data; a new one is refused, server full) |
| `SPECTATE_MAX_VIEWER_BACKLOG_MB` | 32 | a viewer whose unsent backlog passes this is closed (`Refused`, `REASON_TOO_SLOW`) |

Per-address limits use `CF-Connecting-IP` (behind the tunnel every
connection comes from localhost), else the socket's address. Timeouts are
checked every second. A viewer that doesn't `Join` within 15 s is closed;
a message from a viewer over 4 KiB is refused.

## Run and test on this PC

```bash
npm install
npm start
```

`npm test` starts the relay with small limits on port 8795 and checks all
of the above with a fake host and fake viewers: early, late, password and
mid-snapshot viewers get byte-identical data, no viewer gets snapshot
bytes it didn't ask for, a dropped host resumes with its token (and the
match ends when it doesn't), the list shows and drops matches, every limit
and timeout ends the match.

## The server

Any Linux host with Node.js 24 and systemd. `deploy/deploy.sh` installs the\nrelay in `/opt/sango-spectate`, run by a system user `sango` as the systemd\nservice `sango-spectate` (restarts on failure, starts at boot). Put it behind\na TLS-terminating proxy or tunnel that forwards the public address to\n`localhost:8790`.

Install or update from a PC with ssh access as root:

```bash
sh deploy/deploy.sh root@<relay-host> -i ~/.ssh/<key>
```

Test the live relay (match and resume tests at the real limits):

```bash
node test/test-spectate.mjs wss://spectate.f-00.xyz
```

For the limit tests on the server, start a second copy there with the
test script's small `LIMITS` as environment (for example with
`systemd-run` on port 8796), forward that port with
`ssh -N -L 18796:127.0.0.1:8796 ...`, and run
`node test/test-spectate.mjs ws://127.0.0.1:18796 --full`.

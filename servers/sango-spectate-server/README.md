# Sango spectating relay

Viewers watch a live match by replaying the players' confirmed inputs on
their own Sango. This server is the relay between the players' Sangos and
the viewers': one Node.js program (`server.mjs`), live matches in memory (a
restart drops them, and the players' Sangos bring them back). The ended
matches still shown are also kept in `finished.json` in the state folder
(`SPECTATE_STATE_DIR`, or systemd's `STATE_DIRECTORY`), so a restart or a
deploy doesn't clear them. It never decodes the replay header, the
inputs or the snapshots.

It runs on a server of our own behind a Cloudflare Tunnel, at
`wss://spectate.f-00.xyz` (matchmaking stays on the Cloudflare Worker in
`../sango-matchmaking-server`). It began as Durable Objects inside that
Worker; it moved here because the Workers Free plan's daily limits could
be hit by a busy match.

Messages: `proto/spectate.proto` (package `sango.spectate`, protobuf like
the signaling protocol). Every websocket message is one binary `ToServer`
(client to server) or `FromServer` (server to client).

A match is known by its **code**: 26 characters of lowercase base32
(`a-z`, `2-7`, 128 bits) that both players' Sangos make from the match's
shared secret seed, so they agree on it without asking each other. The
code is the key to watch: any match can be watched with its code, and
only **listed** matches (neither player ticked "Don't allow spectators")
show in the public list. Codes travel in the first message, never in a
URL.

Each player sets what viewers may see of their **own** screens (a public
preset and a with-password preset), and each has their own password,
made fresh for every match by their own Sango. The server only gets each
password's salt and SHA-256.

## Endpoints

- `GET /live`: a `LiveList` (`Content-Type: application/x-protobuf`) of
  the listed matches, oldest first: code, `MatchInfo` (game, version,
  both players with their presets, Mods and Patches, sim version), start
  time, and the number of viewers. A match leaves the list when it ends.
- `wss://.../spectate/host`: a player's Sango uploading the match (a
  "sender"; both players' are).
- `wss://.../spectate/watch`: a viewer.
- `GET /ok`: answers `ok`.

## Senders

Both players' Sangos upload the match (both have both players' confirmed
inputs, as the same bytes). The server keeps one copy: whatever either
sends first, checking the other's against it. While one sender is gone,
the other keeps the match going for viewers.

1. Send `Start` (the code, `listed`, `MatchInfo`, the opaque replay
   header, both players' `PasswordHash`, `sender` = which player this is,
   and `sender_proof` = 32 bytes both Sangos derive from the match's
   secret seed). Wait for `Started` (a secret resume token, one per
   sender) before sending anything else. The first `Start` opens the
   match; the other player's joins it when its proof matches and its
   player's seat is free. A refusal (`Refused`: the code is in use, by
   another match or without the proof, or malformed; too many matches in
   all or from this address; header too large) closes the socket. A
   `Start` without a proof uploads alone. Viewers get P1's header (P1's
   replaces P2's while nobody has joined).
2. Send `Inputs` as frames are confirmed: `first_frame`, `frame_count`,
   `data` = one record per frame, concatenated, and `byte_offset` = where
   `data` starts in the stream. Each sender's chunks are contiguous (each
   starts where its last one ended). The server keeps what goes past the
   kept end (from its offset, a frame boundary in both streams) and sends
   that on; the rest only has to equal what was kept. A sender whose bytes
   differ, or that leaves a hole, is logged and its chunks dropped (a lone
   sender's hole ends the match, protocol error). Every kept chunk is kept
   from the start of the match. Send them in batches (Sango sends ten a
   second), not one message per frame.
3. Send each snapshot (a savestate at the start of input frame `frame`)
   as `SnapshotChunk` pieces in order: `offset` = bytes sent before this
   piece, `total_size` the same on every piece, at most
   `SPECTATE_MAX_MESSAGE_KB` a message. A piece at offset 0 starts a new
   snapshot and drops that sender's unfinished one. Only the latest
   finished snapshot is kept (one from either sender no newer than it is
   dropped). Snapshots are never pushed to viewers (see below). Sango
   makes them on one player's side only (the offerer's).
4. `Ping` gets `Pong` and counts as activity. Either sender's `End` ends
   the match (`completed`: it ran to its end, so a viewer's rebuilt
   recording gets the end-of-stream sentinel; viewers get it in
   `Ended.completed`), and both senders get `Ended`. Senders are sent
   `Viewers` whenever the number of joined viewers changes.
5. If a sender's socket closes without `End`, it may come back on a new
   `/spectate/host` socket with `Resume` (the code and its token). It gets
   `Resumed` (`next_frame`: the kept stream's end, which the other sender
   may have taken further; send inputs from there; its unfinished
   snapshot was dropped, so send it again from offset 0). A wrong token is
   refused. A resume while the old socket still looks open replaces it
   (the old one gets `Ended`, host resumed). Only when no sender is left
   do viewers get `HostReconnecting`, and the room waits
   `SPECTATE_HOST_GRACE_SECONDS` (30 s) for one to resume (viewers then
   get `HostBack`); without one in time the match ends (host left).

## Viewer

1. Send `Join` (the code; a player's password or empty; `from_start` to
   get every input from the match start and no stored snapshot, for a
   client without snapshot support). A wrong or unknown code is
   `REASON_NOT_FOUND`, listed or not.
2. The server answers `Joined` (`MatchInfo`, the replay header, start
   time, `listed`, and `access`: for P1 and P2, that player's password
   preset if the viewer gave that player's password, else their public
   one). A password of neither player is refused
   (`REASON_WRONG_PASSWORD`), so the viewer can say so and retry without
   one. The levels are cosmetic: the client is trusted.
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
   `RequestSnapshot { fresh: true }` (joining, or fallen far behind)
   wants one near the live edge: the latest is sent at once if the viewer
   lacks it and it is at most 10 s behind the newest input; unless it is
   within 2 s, the sender whose snapshots came last (or the other, when
   it is gone) is sent `SnapshotWanted`, at most once per
   `SPECTATE_FRESH_SNAPSHOT_SECONDS` a match (asked again after that long
   while a viewer still waits), and every viewer waiting gets the next
   snapshot that finishes (as a `CatchUp`) without asking again. Sango
   makes snapshots only when asked, from the netplay session's own
   settled (confirmed) state.
5. When the match ends, every socket gets `Ended` with the reason (host
   ended, host left, idle, too long, too much data, protocol error) and is
   closed. Anything the server refuses gets `Refused` with the reason and
   is closed.

## Web links

The same process answers the pages behind Sango's shareable links, for
requests whose `Host` is `sango.f-00.xyz` (`SPECTATE_PAGES_HOST`; the
Cloudflare Tunnel sends that host name here too, `http://localhost:8790`).
Every other host behaves as above; the pages host answers nothing else
(no `/live`, no websockets). The code is `pages.mjs`.

- `GET /spectate/CODE` opens `sango://spectate/CODE` for a listed live
  match after checking the current state. The GutsMan Yellow page has an
  **Open Sango** button, a read-only field showing the full link, and a
  button that copies the bare match code.
  Its head has Open Graph tags and a
  `<link rel="alternate" type="application/activity+json">` to
  `/spectate/CODE.json`, an ActivityStreams `Person` that Discord shows as
  a rich embed.
- `GET /spectate/CODE/live?animated=1` supplies the card markup, start
  time, and public HUD readings for a **live, listed** match. The browser
  polls every two seconds while visible, runs its clock every second,
  and animates HP and Noise at 30 steps per second. It loads the HUD
  sprite sheet from `/spectate-hud.json` and draws it at whole pixels.
  The live endpoint uses `Cache-Control: no-store`. Without the query
  parameter, it returns a card with the current readings rendered by the
  relay.
- The relay holds the last exact Noise reading for each player inside
  the room and checks current public visibility on every list or card
  response. A settings change updates the cards on the next refresh,
  including during the Custom Screen. Hidden and password-only numbers
  stay private when a match finishes. The relay discards the private
  readings when it closes the room.
- The card shows the players' names and saved Noise forms, the game,
  Mods, and the latest public match readings. Patches, HP Bug details,
  and spectator names appear in tooltips when available. Game versions
  stay private. The cached Discord preview contains stable metadata and
  the banner.
- A retained public result shows the final score or outcome, elapsed
  duration, and end time. The page uses the desktop list's retention and
  result graphics. Both D/C graphics show the reported disconnect reason
  on hover. Older uploads and unclassified disconnects show that the
  reason is unavailable. An expired, unknown, or unlisted code shares an
  unavailable view with a manual Open Sango action for private matches.
- `GET /spectate/` shows the Public live matches pane. It uses the same
  order and recently ended entries as the desktop relay list. The browser
  polls `GET /spectate/matches.json` and offers the desktop refresh,
  Watch, and copy-link controls.
- `GET /play/LINKCODE` shows the match code and opens `sango://play/LINKCODE`.
  Sango fills the code into the Play tab and searches at once. The page
  uses the Spectate theme and needs no lookup. Link previews, including
  `/play/LINKCODE.json`, show a generic invite ("Fight me in Sango").
  Play codes accept 1 to 100 characters from `a-z`, `0-9` and `-` and
  are normalized to lowercase.
- Codes are checked strictly (26 of `a-z`, `2-7`, any case); anything
  else is a 404. Every name is escaped; pages and JSON say
  `Cache-Control: public, max-age=60`.
- `GET /` redirects to https://f-00.xyz; `GET /icon.png` is Sango's icon
  (`SPECTATE_ICON`, deployed next to `server.mjs`).
- The banner: a public match's embed attaches one picture (also its
  `og:image`), 400x108, as the project owner's sketch lays it out at 1x
  (200x54, then 2x, whole pixels): P1's Noise portrait (40x48) at (0, 3),
  P1's HP box (48x18) at (45, 3), P2's at (107, 3), P2's portrait at
  (160, 3), and "VS" on the battle banners' bar (48x17) at (76, 26).
  `banner.mjs` puts it together from `banner-parts.json` with Node's zlib
  and keeps the last 512 in memory. It is served at
  `/banner/F1-F2-HP1-HP2.png` (forms 0-11; HP 1-9999, or `x` for an empty
  box), so the address says all it shows and never looks a match up. Each
  HP box shows that player's **max HP** (their save's, the same all match
  long, from the senders' live updates), never the HP now; unknown yet:
  an empty box. Nothing a player typed is ever drawn.
- `tools/portraits.sh` exports art from your own ROMs to the gitignored
  `portraits/` directory. It writes each form's PNG, served at
  `/portraits/<form>.png`, plus `banner-parts.json` for Discord previews
  and `live-hud.json` for the web HUD and result graphics.
  `deploy.sh --portraits` uploads these files to the production art
  directory without restarting the relay. Run both commands from the
  relay directory with the Sango build environment for the export.

  ```bash
  sh tools/portraits.sh            # Optional argument overrides Sango's ROM folder
  sh deploy/deploy.sh --portraits root@<relay-host> -i ~/.ssh/<key>
  ```

  If the art is unavailable, the page displays the HUD readings as text
  and the embed uses text when its banner parts are missing.

## Settings and limits

Environment variables (on the server: `/etc/sango-spectate.env`, defaults
in `deploy/sango-spectate.env`):

| Var | Default | What |
| --- | --- | --- |
| `SPECTATE_LISTEN`, `SPECTATE_PORT` | 127.0.0.1, 8790 | where it listens (the tunnel connects locally) |
| `SPECTATE_PAGES_HOST` | sango.f-00.xyz | the host name the link pages are answered for |
| `SPECTATE_PAGES_URL` | https://sango.f-00.xyz | the pages' own address, in their embeds |
| `SPECTATE_MAX_VIEWERS` | 100 | viewers in one match |
| `SPECTATE_MAX_MESSAGE_KB` | 1024 | largest message from a host |
| `SPECTATE_MAX_HEADER_KB` | 768 | largest replay header |
| `SPECTATE_MAX_SNAPSHOT_MB` | 16 | largest snapshot |
| `SPECTATE_MAX_INPUT_MB` | 32 | all stored inputs of one match |
| `SPECTATE_MAX_STREAM_MB` | 1024 | all a host may send in one match, every snapshot counted |
| `SPECTATE_IDLE_SECONDS` | 120 | a match ends after this long with nothing from its host |
| `SPECTATE_MAX_MATCH_MINUTES` | 240 | a match ends after this long |
| `SPECTATE_HOST_GRACE_SECONDS` | 30 | how long a match waits for its host to resume after a drop |
| `SPECTATE_FRESH_SNAPSHOT_SECONDS` | 10 | a sender is asked for a snapshot of now at most this often a match |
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
of the above with fake senders and fake viewers: early, late, password and
mid-snapshot viewers get byte-identical data, no viewer gets snapshot
bytes it didn't ask for, a dropped sender resumes with its token (and the
match ends when it doesn't), two senders' uploads become one stream (each
frame once, a differing sender ignored, either carrying the match while
the other is gone; fresh snapshots asked of the right sender, rate
limited, handed to every waiting viewer, the other sender asked when the
first is gone), the list shows and drops matches, every limit and
timeout ends the match.

## The server

Any Linux host with Node.js 24 and systemd. `deploy/deploy.sh` installs the
relay in `/opt/sango-spectate`, run by a system user `sango` as the systemd
service `sango-spectate` (restarts on failure, starts at boot). Put it behind
a TLS-terminating proxy or tunnel that forwards the public address to
`localhost:8790`.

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

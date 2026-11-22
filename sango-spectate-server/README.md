# Sango spectating relay (standalone)

Sango's live spectating relay as a plain Node.js program, for running on a
server of our own behind a Cloudflare Tunnel instead of on Cloudflare
Workers (whose Free plan limits a busy match could hit). Matchmaking stays
on the Worker in `../sango-matchmaking-server`.

It speaks exactly the Worker relay's protocol: the same
`proto/spectate.proto` (read from `../sango-matchmaking-server/proto`, the
one source; the deploy copies it next to `server.mjs`), the same paths
(`GET /live`, `/spectate/host`, `/spectate/watch`) and the same rules
(snapshots only on join or request, password presets, host resume with a
grace period, limits). See "Live spectating" in
`../sango-matchmaking-server/README.md` for the protocol. Differences:

- Everything is in memory. A restart ends every live match.
- Two extra limits for a small box: `SPECTATE_MAX_TOTAL_MB` (all matches'
  stored data together; a match that would pass it ends with "too much
  data", a new one is refused as "server full") and
  `SPECTATE_MAX_VIEWER_BACKLOG_MB` (a viewer whose unsent backlog passes
  it is closed with `Refused`, `REASON_TOO_SLOW`).
- Per-address limits use `CF-Connecting-IP` (behind the tunnel every
  connection comes from localhost), else the socket's address.
- It listens on `127.0.0.1:8790` only; the tunnel connects locally.

Settings are environment variables, the Worker's `SPECTATE_*` names plus
`SPECTATE_LISTEN`, `SPECTATE_PORT` and the two above. The defaults are in
`deploy/sango-spectate.env`.

## Run and test on this PC

```bash
npm install
npm start
```

`npm test` starts the relay with small limits on port 8795 and runs the
whole spectate test suite (`../sango-matchmaking-server/scripts/test-spectate.mjs --node`)
against it.

## The server

Any Linux host with Node.js 24 and systemd, the
relay in `/opt/sango-spectate` run by the system user `sango` as the
systemd service `sango-spectate` (restarts on failure, starts at boot).
Settings: `/etc/sango-spectate.env`.

Install or update from a PC with ssh access as root:

```bash
sh deploy/deploy.sh root@<relay-host> -i ~/.ssh/<key>
```

Test it through an ssh port forward:

```bash
ssh -i ~/.ssh/<key> -N -L 18790:127.0.0.1:8790 root@<relay-host> &
node ../sango-matchmaking-server/scripts/test-spectate.mjs ws://127.0.0.1:18790
```

That runs the match and resume tests at the real limits. For the limit
tests too, start a second copy on the server with the test script's small
`LIMITS` as environment (for example with `systemd-run` on port 8796),
forward that port, and add `--full`.

// Direction C, "desktop-app look": the page reads like Sango's own window.
// A centered logo-forward hero, then one pane with a tab strip in the
// app's style (Play, Spectate, Replays, Save editor, Mods and Patches) as
// real accessible tabs, then where to find opponents, then the credits.
// The save editor is not one of the app's tabs, so the copy does not
// claim the strip copies them.
// Metrics follow crates/sango-ui/src/style.rs and widgets.rs at 125%: pane
// padding 15 px, pane gap 10 px, pane stroke 1.25 px accent at 20%,
// TEXT_TITLE 22.5 / HEADING 18.75 / BODY 16.25 / CAPTION 13.75.

export default (kit) => {
  const { esc, icons, iconUrl, baseUrl } = kit;
  const shots = kit.shots ?? (() => []);
  // Where Sango is published: the repository, the newest release's
  // installer (win/build.sh names it the same in every release, so
  // GitHub's latest/download address always gets the newest one) and
  // that release's version, which pages.mjs reads from GitHub (without
  // the "v"); this one only until GitHub has answered once.
  const SOURCE_URL = "https://github.com/sangosf/sango";
  const DOWNLOAD_URL = `${SOURCE_URL}/releases/latest/download/sango-x86_64-windows.exe`;
  const VERSION = kit.version ?? "1.0.0";
  // When Sango comes out: until then the download button is grayed out,
  // its tooltip "Coming soon" while this is null, then "Releasing in
  // <time left>" once a date is set; from that moment it downloads. Set
  // it here, as an ISO time with its zone, e.g. "2027-01-31T18:00:00+01:00".
  const RELEASE_AT = "2026-12-31T00:00:00+01:00";
  const releaseMs = RELEASE_AT ? Date.parse(RELEASE_AT) : NaN;
  const released = Number.isFinite(releaseMs) && releaseMs <= Date.now();
  const download = released
    ? `<a class="open landing-download" href="${DOWNLOAD_URL}">`
    : `<a class="open landing-download" role="link" tabindex="0" aria-disabled="true" data-href="${DOWNLOAD_URL}" data-tip="Coming soon"${Number.isFinite(releaseMs) ? ` data-release-at="${releaseMs}"` : ""}>`;
  const make = icons.icon ?? ((paths) => `<svg class="lucide" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`);

  // Lucide (ISC) path data. The app's own icons for its tabs: Gamepad,
  // MonitorPlay, Film, PencilLine, Puzzle.
  const HOUSE = make(`<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>`);
  const DOWNLOAD = make(`<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>`);
  const CODE = make(`<path d="m16 18 6-6-6-6"/><path d="m8 6-6 6 6 6"/>`);
  const FILM = make(`<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 3v18"/><path d="M3 7.5h4"/><path d="M3 12h18"/><path d="M3 16.5h4"/><path d="M17 3v18"/><path d="M17 7.5h4"/><path d="M17 16.5h4"/>`);
  const PENCIL_LINE = make(`<path d="M13 21h8"/><path d="m15 5 4 4"/><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>`);
  const PUZZLE = make(`<path d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"/>`);
  const USERS = make(`<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>`);
  const MESSAGE = make(`<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/>`);
  const WAND_SPARKLES = make(`<path d="m21.64 3.64-1.28-1.28a1.21 1.21 0 0 0-1.72 0L2.36 18.64a1.21 1.21 0 0 0 0 1.72l1.28 1.28a1.2 1.2 0 0 0 1.72 0L21.64 5.36a1.2 1.2 0 0 0 0-1.72"/><path d="m14 7 3 3"/><path d="M5 6v4"/><path d="M19 14v4"/><path d="M10 2v2"/><path d="M7 8H3"/><path d="M21 16h-4"/><path d="M11 3H9"/>`);
  const CHEVRON_LEFT = make(`<path d="m15 18-6-6 6-6"/>`);
  const CHEVRON_RIGHT = make(`<path d="m9 18 6-6-6-6"/>`);
  const MAXIMIZE = make(`<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>`);
  const X_ICON = make(`<path d="M18 6 6 18"/><path d="m6 6 12 12"/>`);
  const GAMEPAD = icons.GAMEPAD_ICON ?? "";
  const MONITOR_PLAY = icons.MONITOR_PLAY_ICON ?? "";
  const RADIO_TOWER = icons.RADIO_TOWER_ICON ?? "";
  const LINK = icons.LINK_ICON ?? "";

  // The play link in full, so it works when copied and pasted.
  const site = String(baseUrl || "https://sango.f-00.xyz").replace(/\/+$/, "");

  const sections = [
    {
      id: "play", tab: "Play", icon: GAMEPAD, title: "Battle against opponents online",
      // The owner's match screenshots (2026-12-17).
      shots: shots("play"),
      shotNames: ["Online match", "Online match", "Online match", "Online match"],
      points: [
        "Rollback netcode provides a seamless experience with a low frame delay even at high latencies.",
        "Start searching for an opponent, or share a link code or URL that opens Sango and starts automatically searching.",
        // Hidden by the owner (2026-12-16): "i think this part should be
        // revisited later, Discord RPC shouldn't really be a selling point,
        // nobody really cares".
        // "Discord shows what you are playing thanks to the Rich Presence integration, friends can join from an invite.",
      ],
    },
    {
      id: "editor", tab: "Save editor", icon: PENCIL_LINE, title: "Edit your save",
      // The owner's screenshots (2026-12-16), one per editor tab in order.
      shots: shots("editor"),
      shotNames: ["Overview", "Folder", "Abilities", "Noise Cards", "Brothers", "Purpose Card", "White Cards", "Brother Folders"],
      points: [
        "Directly edit Folders, Abilities, Noise Cards, Brother Bands, Purpose Card, White Cards, and more, all from a convenient and intuitive UI.",
        "Community sample saves are provided to be used, built upon, and to give an idea of what full builds look like.",
      ],
    },
    {
      id: "spectate", tab: "Spectate", icon: MONITOR_PLAY, title: "Watch matches live",
      // The owner's spectating screenshots (2026-12-17).
      shots: shots("spectate"),
      shotNames: ["Watching both players", "Spectator settings", "Unlocking details with a password"],
      points: [
        "Every match gets a spectate link. Public matches are listed live on the Spectate page.",
        "Each player chooses what spectators see: Hand, Custom Screen, Noise Gauge and more (or less).",
        "Spectator passwords are automatically generated and can be shared to reveal additional details on the console's screens as set in the settings.",
      ],
    },
    {
      id: "replays", tab: "Replays", icon: FILM, title: "Watch previous matches",
      // The owner's replay screenshots (2026-12-17).
      shots: shots("replays"),
      shotNames: ["Replay list", "Watching a replay"],
      points: [
        "Sango automatically keeps a replay of every match played.",
        "Play it back any time, or export it as a video with various options to make the format exactly as desired.",
      ],
    },
    {
      id: "mods", tab: "Mods and Patches", icon: PUZZLE, title: "Mods and Patches",
      // The owner's mods and patches screenshots (2026-12-17).
      shots: shots("mods"),
      shotNames: ["Picking patches", "Patches shown before a match"],
      points: [
        "Pick one Mod plus any Patches for a match.",
        "Both players get them automatically.",
        "Extensive Save Editor support for a seamless experience.",
      ],
    },
  ];

  const tabList = sections.map((s, i) => `<button class="landing-tab" type="button" role="tab" id="tour-tab-${s.id}" aria-controls="tour-${s.id}" aria-selected="${i === 0}" tabindex="${i === 0 ? 0 : -1}">${s.icon}<span>${esc(s.tab)}</span></button>`).join("");

  // A panel's screenshots: one picture, or a slider that moves through
  // them on its own (dots to pick one); none yet: the placeholder.
  const shotBlock = (s) => {
    const list = s.shots ?? [];
    if (list.length === 0) {
      return `<div class="landing-shot" role="img" aria-label="Screenshot of the ${esc(s.tab)} tab (placeholder)" data-todo="screenshot">${s.icon}<span>Screenshot</span></div>`;
    }
    const alt = (i) => `${s.tab}: ${s.shotNames?.[i] ?? `screenshot ${i + 1}`}`;
    // The width the slider shows at (575 px at most, the panel's column;
    // the whole pane under 760 px): the browser takes the copy that fits.
    const SIZES = "(max-width: 760px) calc(100vw - 68px), min(575px, 52vw)";
    const img = (shot, i, extra = "") => `<img src="${esc(shot.src)}" srcset="${esc(shot.srcset)}" sizes="${SIZES}" alt="${esc(alt(i))}" width="1920" height="1080" decoding="async" draggable="false" data-full="${esc(shot.full)}"${i > 0 ? ' loading="lazy"' : ""}${extra}>`;
    // Shown over the picture while the pointer is on it: back, on, and
    // full size (bottom right).
    const full = `<button type="button" class="landing-slide-button landing-slide-full" aria-label="View full size">${MAXIMIZE}</button>`;
    if (list.length === 1) return `<div class="landing-slides"><div class="landing-slide-view">${img(list[0], 0)}${full}</div></div>`;
    const dots = list.map((_, i) => `<button type="button" class="landing-slide-dot" aria-label="${esc(alt(i))}"${i === 0 ? ' aria-current="true"' : ""}></button>`).join("");
    // The first picture again at the end, so the last slides on into the
    // first instead of rushing back across all of them.
    return `<div class="landing-slides" role="group" aria-roledescription="carousel" aria-label="${esc(`${s.tab} screenshots`)}">
<div class="landing-slide-view"><div class="landing-slide-track">${list.map((src, i) => img(src, i)).join("")}${img(list[0], 0, ' aria-hidden="true"')}</div><button type="button" class="landing-slide-button landing-slide-prev" aria-label="Previous screenshot">${CHEVRON_LEFT}</button><button type="button" class="landing-slide-button landing-slide-next" aria-label="Next screenshot">${CHEVRON_RIGHT}</button>${full}</div>
<div class="landing-slide-dots">${dots}</div>
</div>`;
  };

  const panels = sections.map((s) => `<section class="landing-panel" id="tour-${s.id}" aria-labelledby="tour-${s.id}-title">
${shotBlock(s)}
<div class="landing-panel-text">
<h3 id="tour-${s.id}-title">${s.icon}<span>${esc(s.title)}</span></h3>
<ul class="landing-points">${s.points.map((p) => `<li>${esc(p)}</li>`).join("")}</ul>
</div>
</section>`).join("\n");

  // The site's text weights (pages.mjs SPECTATE_TEXT_FILTERS): the landing
  // shell does not carry them, so the page brings its own copy.
  const inkFilters = `<svg class="spectate-text-filters" width="0" height="0" aria-hidden="true" focusable="false">
<filter id="landing-body-ink" color-interpolation-filters="sRGB"><feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="2.2" offset="0"/></feComponentTransfer></filter>
<filter id="landing-caption-ink" color-interpolation-filters="sRGB"><feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="1.5" offset="0"/></feComponentTransfer></filter>
</svg>`;

  const html = `${inkFilters}
<section class="landing-pane landing-hero" aria-labelledby="landing-title">
${iconUrl ? `<div class="landing-logo"><img src="${esc(iconUrl)}" width="512" height="512" alt=""></div>` : ""}
<h1 id="landing-title"><span class="landing-wordmark">Sango</span> <span class="landing-headline">A rollback netcode solution for the Mega Man Star Force series of games.</span></h1>
<p class="landing-sub">Free and open-source, based on <a href="https://tango.n1gp.net/" target="_blank" rel="noopener">Tango</a> and the <a href="https://github.com/tangobattle/getgud" target="_blank" rel="noopener">getgud</a> library.</p>
<div class="landing-actions">
${download}<canvas class="open-plate" aria-hidden="true" hidden></canvas>${DOWNLOAD}<span class="open-label">Download ${VERSION}</span></a>
<a class="copy-code landing-button" href="${SOURCE_URL}" data-tip="Free and open source under GPL-3.0">${CODE}<span>Source code</span></a>
</div>
<p class="landing-legal">To be able to play, you need your own copies of the games, dumped from your own cartridges. Sango ships none of the games' data.</p>
</section>

<section class="landing-pane landing-window" aria-labelledby="tour-title">
<div class="landing-window-head">
<h2 id="tour-title">${WAND_SPARKLES}<span>Sango's features</span></h2>
</div>
<div class="landing-tabbar" hidden><div class="landing-tabs-clip"><div class="landing-tabs" role="tablist" aria-label="Parts of Sango">${tabList}</div><button class="landing-tab-arrow" type="button" data-dir="-1" tabindex="-1" aria-label="Scroll tabs left" hidden>${CHEVRON_LEFT}</button><button class="landing-tab-arrow" type="button" data-dir="1" tabindex="-1" aria-label="Scroll tabs right" hidden>${CHEVRON_RIGHT}</button></div></div>
<div class="landing-panels">
${panels}
</div>
</section>

<section class="landing-pane landing-join" aria-labelledby="join-title">
<h2 id="join-title">${USERS}<span>Find opponents and start playing</span></h2>
<div class="landing-join-grid">
<div class="landing-join-item">
<h3>${MESSAGE}<span>Join the community</span></h3>
<p>Join the <b>Mega Man Star Force PvP Community</b> Discord server to find players, arrange matches, and explore resources to learn and improve at the games!</p>
<ul class="landing-communities">
<li><a class="copy-code landing-button" href="https://discord.gg/tW7dxYbgEP" rel="noopener">Join the Discord server!</a></li>
</ul>
</div>
<div class="landing-join-item">
<h3>${LINK}<span>Play with a link code</span></h3>
<p>Share a link code to match against an opponent or simply start searching to use the default code. You can also just send a play link that opens Sango and starts searching automatically:</p>
<p class="landing-code-sample"><code>${esc(site)}/play/CODE</code></p>
</div>
<div class="landing-join-item">
<h3>${RADIO_TOWER}<span>Watch live matches</span></h3>
<p>Every public match happening right now can be watched <b>live</b> within Sango. The Spectate page here lists all of the matches happening right now and shows details about the ongoing matches.</p>
<a class="copy-code landing-button" href="/spectate/">${MONITOR_PLAY}<span>Go to Spectate</span></a>
</div>
</div>
</section>

<footer class="landing-footer">
<p>Sango is free and open source under the <span class="landing-nowrap">GPL-3.0</span> license. <a href="${SOURCE_URL}">Read the source code on GitHub</a></p>
<p>Sango is a fork of <a href="https://tango.n1gp.net/" target="_blank" rel="noopener">Tango</a>, the rollback netplay program for the Mega Man Battle Network series of games, Sango runs the games on a DS core from <a href="https://melonds.kuribo64.net/" target="_blank" rel="noopener">melonDS</a>.</p>
<p>Mega Man Star Force and Ryuusei no Rockman are trademarks of Capcom. Sango is a fan project, not affiliated with or endorsed by Capcom.</p>
</footer>`;

  const css = String.raw`
/* The landing shell's main is a layout column of panes, not one pane. */
body.landing main.landing-main {
  place-self: start center;
  display: grid;
  gap: 10px;
  width: min(1100px, calc(100% - 20px));
  margin: 10px auto 24px;
  padding: 0;
  background: none;
  text-align: left;
  font-size: var(--body-size);
  line-height: 1.45;
}

body.landing main.landing-main::before {
  content: none;
}

body.landing .landing-main h1,
body.landing .landing-main h2,
body.landing .landing-main h3 {
  margin: 0;
  font-weight: normal;
  overflow-wrap: normal;
}

/* Top bar as Sango's own (option A's): Home is the current tab; other
   tabs are the desktop's idle pill_tab (no plate, slightly muted text, a
   faint accent wash on hover). */
body.landing .top-bar .home {
  display: flex;
  flex: none;
  border-radius: 5px;
}

body.landing .spectate-tab + .spectate-tab {
  margin-inline-start: -10px;
}

body.landing a.spectate-tab:not([aria-current]) {
  background: none;
  color: color-mix(in srgb, var(--text) 82%, var(--surface));
}

body.landing a.spectate-tab:not([aria-current]):hover {
  background: #e6b4222e;
  color: color-mix(in srgb, var(--text) 55%, var(--accent));
}

/* The page's own tab strip reads the same way. */
body.landing .landing-tab:not([aria-selected="true"]) {
  background: none;
  color: color-mix(in srgb, var(--text) 82%, var(--surface));
}

body.landing .landing-tab:not([aria-selected="true"]):hover {
  background: #e6b4222e;
  color: color-mix(in srgb, var(--text) 55%, var(--accent));
}

/* The app's pane: tinted plate, 1.25 px accent hairline, 5 px corners. */
body.landing .landing-pane {
  position: relative;
  isolation: isolate;
  box-sizing: border-box;
  min-width: 0;
  border-radius: 5px;
  background: #e6b42233;
  padding: clamp(15px, 3vw, 25px);
}

body.landing .landing-pane::before {
  content: "";
  position: absolute;
  z-index: -1;
  inset: 0;
  clip-path: inset(1.25px round 3.75px);
  background: var(--pane);
}

/* Hero */
body.landing .landing-hero {
  display: grid;
  justify-items: center;
  gap: 12.5px;
  padding-block: clamp(25px, 6vw, 50px);
  text-align: center;
}

body.landing .landing-logo {
  position: relative;
  display: grid;
  place-items: center;
  width: clamp(88px, 16vw, 128px);
  aspect-ratio: 1;
  margin-bottom: -8.75px;
}

body.landing .landing-logo img {
  width: 100%;
  height: 100%;
}

body.landing .landing-hero h1 {
  display: grid;
  gap: 12.5px;
  justify-items: center;
}

body.landing .landing-wordmark {
  color: var(--accent);
  font-size: clamp(36px, 8vw, 56px);
  line-height: 1.05;
  letter-spacing: 0.02em;
}

body.landing .landing-headline {
  max-width: 30ch;
  font-size: clamp(20px, 3.6vw, 28px);
  line-height: 1.3;
  text-wrap: balance;
}

body.landing .landing-sub {
  max-width: 46ch;
  margin: 0;
  color: var(--muted);
  font-size: var(--body-size);
  text-wrap: balance;
}

body.landing .landing-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 10px;
  margin-top: 7.5px;
}

/* The two hero buttons share one size: same height, padding and text. */
body.landing .landing-actions > .open,
body.landing .landing-actions > .landing-button {
  min-height: var(--bar-control-height);
  padding-inline: 22.5px;
  font-size: 18.75px;
}

body.landing .landing-button {
  gap: 7.5px;
  min-height: var(--control-height);
  padding: 7.5px 17.5px;
  font-size: var(--body-size);
  line-height: 1.3;
  text-decoration: none;
}

body.landing .landing-legal {
  max-width: 52ch;
  margin: 2.5px 0 0;
  color: var(--muted);
  font-size: var(--caption-size);
  text-wrap: balance;
}

/* Section headings: TEXT_TITLE with the icon to the left, like the
   spectate list's "Public live matches". */
body.landing .landing-main h2 {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 22.5px;
  line-height: 1.3;
}

body.landing .landing-main h3 {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 18.75px;
  line-height: 1.3;
}

body.landing .landing-main h2 .lucide,
body.landing .landing-main h3 .lucide {
  color: var(--accent);
}

body.landing .landing-caption {
  margin: 0;
  color: var(--muted);
  font-size: var(--caption-size);
}

/* The window: a head row, the app's tab strip (its top bar, divider and
   all), then the open tab's body. */
body.landing .landing-window {
  padding: 1.25px;
}

body.landing .landing-window-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 5px 15px;
  padding: clamp(15px, 3vw, 20px) clamp(15px, 3vw, 25px) 15px;
}

/* The tab strip as Sango's editor tabs: one line that scrolls instead of
   wrapping or shrinking. While the tabs overflow, a chevron at each end
   scrolls it (idle pill_tab look), shown only when it can go that way,
   and a 30 px fade marks the side with hidden tabs. */
body.landing .landing-tabbar {
  padding: 10px clamp(10px, 2vw, 20px) 13.75px;
  background: linear-gradient(#060607, #0a0b0c);
  box-shadow: inset 0 -3.75px var(--accent);
}

/* The chevrons float over the strip's ends, so showing or hiding one
   never changes the strip's width: the tabs scroll under them. */
body.landing .landing-tabs-clip {
  position: relative;
}

body.landing .landing-tabs {
  display: flex;
  gap: 8px;
  overflow-x: auto;
  scrollbar-width: none;
}

body.landing .landing-tabs::-webkit-scrollbar {
  display: none;
}

body.landing .landing-tab-arrow {
  position: absolute;
  inset-block: 0;
  z-index: 1;
  display: grid;
  place-items: center;
  padding: 0 7.5px;
  border: 0;
  /* Square and solid, so nothing under it shows at its corners; the
     hover plate inside (::before) has the pill_tab corners. */
  border-radius: 0;
  background: #08090a;
  color: color-mix(in srgb, var(--text) 82%, var(--surface));
  cursor: pointer;
}

body.landing .landing-tab-arrow::before {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: 15px 3.75px;
  pointer-events: none;
}

body.landing .landing-tab-arrow:hover::before {
  background: #e6b4222e;
}

body.landing .landing-tab-arrow .lucide {
  position: relative;
}

body.landing .landing-tab-arrow[data-dir="-1"] {
  inset-inline-start: 0;
}

body.landing .landing-tab-arrow[data-dir="1"] {
  inset-inline-end: 0;
}

/* The fade on the strip side of each chevron. */
body.landing .landing-tab-arrow::after {
  content: "";
  position: absolute;
  inset-block: 0;
  width: 30px;
  pointer-events: none;
}

body.landing .landing-tab-arrow[data-dir="-1"]::after {
  inset-inline-start: 100%;
  background: linear-gradient(to right, #08090a, #08090a00);
}

body.landing .landing-tab-arrow[data-dir="1"]::after {
  inset-inline-end: 100%;
  background: linear-gradient(to left, #08090a, #08090a00);
}

body.landing .landing-tab-arrow:hover {
  color: color-mix(in srgb, var(--text) 55%, var(--accent));
}

body.landing .landing-tab-arrow .lucide {
  width: 18.75px;
  height: 18.75px;
}

body.landing .landing-tabbar[hidden],
body.landing .landing-tab-arrow[hidden],
body.landing .landing-panel[hidden] {
  display: none;
}

/* pill_tab_style at 125%: TEXT_HEADING label, tech-frame corners. */
body.landing .landing-tab {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: var(--control-height);
  padding: 7.5px 20px;
  border: 0;
  border-radius: 15px 3.75px;
  background: linear-gradient(color-mix(in srgb, var(--accent), black 18%),
    color-mix(in srgb, var(--accent), white 22%));
  color: var(--ink);
  font: inherit;
  font-size: 18.75px;
  line-height: 24px;
  white-space: nowrap;
  cursor: pointer;
}

body.landing .landing-tab .lucide {
  width: 18.75px;
  height: 18.75px;
}

body.landing .landing-panel {
  display: grid;
  grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
  align-items: center;
  gap: clamp(15px, 3vw, 30px);
  padding: clamp(15px, 3vw, 25px);
}

/* Without the script every panel shows, one under another. */
body.landing .landing-panel + .landing-panel {
  border-top: 1.25px solid #e6b42233;
}

body.landing .landing-window[data-tabbed] .landing-panel {
  border-top: 0;
}

body.landing .landing-panel:focus-visible {
  outline: 2px solid var(--text);
  outline-offset: -6px;
  border-radius: 5px;
}

body.landing .landing-panel-text {
  display: grid;
  gap: 12.5px;
  min-width: 0;
}

body.landing .landing-points {
  display: grid;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

body.landing .landing-points li {
  position: relative;
  padding-inline-start: 22px;
}

/* A small lit diamond, the Brother Band chain's star at list size. */
body.landing .landing-points li::before {
  content: "";
  position: absolute;
  /* Centred on the first line (half a line down, less half the
     diamond's own height). */
  top: calc(0.5lh - 3.5px);
  left: 3px;
  width: 7px;
  height: 7px;
  background: var(--accent);
  box-shadow: 0 0 6px #e6b42299;
  transform: rotate(45deg);
}

/* Screenshot placeholders: the size of an app window shot (16:10). */
body.landing .landing-shot {
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 7.5px;
  box-sizing: border-box;
  width: 100%;
  aspect-ratio: 16 / 10;
  border-radius: 5px;
  background:
    linear-gradient(#e6b42214 1px, transparent 1px) 0 0 / 24px 24px,
    linear-gradient(90deg, #e6b42214 1px, transparent 1px) 0 0 / 24px 24px,
    linear-gradient(color-mix(in srgb, var(--lift) 7%, var(--surface)), var(--surface));
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
  color: var(--muted);
  font-size: var(--caption-size);
}

/* Screenshot slider: the pictures side by side, the track sliding one
   width at a time. */
body.landing .landing-slides,
body.landing .landing-lightbox {
  -webkit-user-select: none;
  user-select: none;
}

body.landing .landing-slides img,
body.landing .landing-lightbox img {
  -webkit-user-drag: none;
}

body.landing .landing-slides {
  display: grid;
  gap: 8px;
  width: 100%;
}

body.landing .landing-slide-view {
  position: relative;
  overflow: hidden;
  aspect-ratio: 16 / 9;
  max-width: 100%;
  border-radius: 5px;
  background: var(--surface);
}

body.landing .landing-slide-view::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
  pointer-events: none;
}

body.landing .landing-slides img {
  display: block;
  flex: none;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

body.landing .landing-slide-track {
  display: flex;
  height: 100%;
  transition: transform 600ms cubic-bezier(0.4, 0, 0.2, 1);
}

/* Buttons over the picture, shown while the pointer or focus is on it
   (always on touch screens, which have no hover). */
body.landing .landing-slide-button {
  position: absolute;
  z-index: 1;
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: 7.5px;
  background: #08090acc;
  color: var(--text);
  cursor: pointer;
  opacity: 0;
  transition: opacity 150ms ease, color 150ms ease, background 150ms ease;
}

body.landing .landing-slide-button[hidden] {
  display: none;
}

body.landing .landing-slide-button .lucide {
  width: 20px;
  height: 20px;
}

body.landing .landing-slide-button:hover {
  background: #08090a;
  color: var(--accent);
}

body.landing .landing-slide-view:hover .landing-slide-button,
body.landing .landing-slide-view:has(:focus-visible) .landing-slide-button {
  opacity: 1;
}

@media (hover: none) {
  body.landing .landing-slide-button {
    opacity: 0.85;
  }
}

body.landing .landing-slide-prev,
body.landing .landing-slide-next {
  top: calc(50% - 18px);
}

body.landing .landing-slide-prev {
  left: 8px;
}

body.landing .landing-slide-next {
  right: 8px;
}

body.landing .landing-slide-full {
  right: 8px;
  bottom: 8px;
}

/* Full size view: the picture as big as the window allows, with the
   same back / on buttons and a close button. */
body.landing .landing-lightbox {
  width: 100vw;
  height: 100vh;
  max-width: none;
  max-height: none;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text);
}

body.landing .landing-lightbox::backdrop {
  background: #000000e0;
}

body.landing .landing-lightbox[open] {
  display: grid;
  place-items: center;
}

body.landing .landing-lightbox img {
  max-width: calc(100vw - 32px);
  max-height: calc(100vh - 32px);
  width: auto;
  height: auto;
}

body.landing .landing-lightbox .landing-slide-button {
  opacity: 1;
}

body.landing .landing-lightbox .landing-slide-prev {
  left: 16px;
}

body.landing .landing-lightbox .landing-slide-next {
  right: 16px;
}

body.landing .landing-lightbox .landing-slide-close {
  top: 16px;
  right: 16px;
}

body.landing .landing-lightbox-caption {
  position: absolute;
  bottom: 16px;
  inset-inline: 0;
  text-align: center;
  font-size: 13.75px;
  color: var(--text-dim, var(--text));
  pointer-events: none;
}

body.landing .landing-slide-dots {
  display: flex;
  justify-content: center;
  gap: 6px;
}

body.landing .landing-slide-dot {
  width: 8px;
  height: 8px;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: color-mix(in srgb, var(--text) 30%, var(--surface));
  cursor: pointer;
  transition: width 300ms ease, background 300ms ease;
}

body.landing .landing-slide-dot[aria-current="true"] {
  width: 20px;
  background: var(--accent);
}

@media (prefers-reduced-motion: reduce) {
  body.landing .landing-slide-track,
  body.landing .landing-slide-dot {
    transition: none;
  }
}

body.landing .landing-shot .lucide {
  width: 28px;
  height: 28px;
  opacity: 0.6;
}

/* Find opponents */
body.landing .landing-join {
  display: grid;
  gap: 15px;
}

body.landing .landing-join-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr));
  gap: 10px;
}

body.landing .landing-join-item {
  display: grid;
  align-content: start;
  justify-items: start;
  gap: 10px;
  min-width: 0;
  padding: 15px;
  border-radius: 5px;
  background: color-mix(in srgb, var(--lift) 4%, var(--pane));
  box-shadow: inset 0 0 0 1.25px #e6b4221f;
}

body.landing .landing-join-item p {
  margin: 0;
  color: var(--muted);
}

body.landing .landing-communities {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

/* The play link in the app's text-field recipe. */
body.landing .landing-code-sample code {
  display: inline-block;
  max-width: 100%;
  box-sizing: border-box;
  padding: 5px 12.5px;
  border-radius: var(--button-corners);
  background: linear-gradient(color-mix(in srgb, var(--lift) 15%, var(--surface)),
    color-mix(in srgb, var(--lift) 9%, var(--surface)));
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
  color: var(--text);
  font: inherit;
  overflow-wrap: anywhere;
}

body.landing .landing-nowrap {
  white-space: nowrap;
}

/* Footer: caption text straight on the backdrop. */
body.landing .landing-footer {
  display: grid;
  gap: 5px;
  justify-items: center;
  padding: 10px 10px 0;
  color: var(--muted);
  font-size: var(--caption-size);
  text-align: center;
}

body.landing .landing-footer p {
  max-width: 70ch;
  margin: 0;
  text-wrap: balance;
}

body.landing .landing-footer a,
body.landing .landing-legal a,
body.landing .landing-sub a {
  color: var(--accent);
  text-decoration: none;
}

body.landing .landing-footer a:hover,
body.landing .landing-sub a:hover {
  text-decoration: underline;
}

/* The site's ink weights, as on the spectate pages. */
@media (forced-colors: none) {
  body.landing .landing-main h1,
  body.landing .landing-main h2,
  body.landing .landing-main h3,
  body.landing .landing-tab,
  body.landing .landing-points li {
    filter: url(#landing-body-ink);
  }

  body.landing .landing-caption,
  body.landing .landing-legal,
  body.landing .landing-footer,
  body.landing .landing-shot > span,
  body.landing .match-tooltip > span {
    filter: url(#landing-caption-ink);
  }
}

@media (max-width: 760px) {
  body.landing .landing-panel {
    grid-template-columns: minmax(0, 1fr);
  }

}

@media (max-width: 480px) {
  body.landing main.landing-main {
    width: calc(100% - 12px);
    margin-top: 6px;
    gap: 6px;
  }

  body.landing .spectate-tab {
    gap: 7.5px;
    padding: 8px 12px;
    font-size: var(--body-size);
  }

  body.landing .spectate-tab + .spectate-tab {
    margin-inline-start: -6px;
  }

  body.landing .landing-actions > .open,
  body.landing .landing-actions > .landing-button {
    padding-inline: 17.5px;
    font-size: var(--body-size);
  }
}
`;

  // Tabs: roving tabindex, automatic activation, arrows/Home/End. Kept in
  // a block so nothing clashes with the site script's top-level names.
  const script = String.raw`
{
  // The download button before the release: the time left in its tooltip,
  // counted down live, and the button turns on when it reaches zero.
  const download = document.querySelector(".landing-download[aria-disabled]");
  const releaseAt = Number(download?.dataset.releaseAt);
  if (download) download.addEventListener("click", (event) => {
    if (download.hasAttribute("aria-disabled")) event.preventDefault();
  });
  if (download && Number.isFinite(releaseAt)) {
    const left = (ms) => {
      const s = Math.ceil(ms / 1000);
      const parts = [[Math.floor(s / 86400), "d"], [Math.floor(s / 3600) % 24, "h"], [Math.floor(s / 60) % 60, "m"], [s % 60, "s"]];
      const first = parts.findIndex(([n]) => n > 0);
      return parts.slice(Math.max(0, Math.min(first, 3))).map(([n, u]) => n + u).join(" ");
    };
    const tick = () => {
      const ms = releaseAt - Date.now();
      if (ms <= 0) {
        clearInterval(timer);
        download.href = download.dataset.href;
        for (const name of ["aria-disabled", "role", "tabindex", "data-tip", "data-release-at", "data-href"]) download.removeAttribute(name);
        if (tipAnchor === download) showTooltip(null);
        paintOpenButton(download);
        return;
      }
      download.dataset.tip = "Releasing in " + left(ms);
      if (tipAnchor === download) { tipText.textContent = download.dataset.tip; placeTooltip(); }
    };
    const timer = setInterval(tick, 1000);
    tick();
  }
  const tourWindow = document.querySelector(".landing-window");
  const tourList = tourWindow?.querySelector('[role="tablist"]');
  const tourTabs = [...(tourList?.querySelectorAll('[role="tab"]') ?? [])];
  const tourPanels = tourTabs.map((tab) => document.getElementById(tab.getAttribute("aria-controls") ?? ""));
  // Every tab needs its panel; otherwise leave the panels stacked.
  if (tourList && tourTabs.length && tourPanels.every(Boolean)) {
    const selectTourTab = (index, focus) => {
      tourTabs.forEach((tab, i) => {
        const on = i === index;
        tab.setAttribute("aria-selected", String(on));
        tab.tabIndex = on ? 0 : -1;
        tourPanels[i].hidden = !on;
      });
      if (focus) tourTabs[index].focus();
    };
    tourPanels.forEach((panel, i) => {
      panel.setAttribute("role", "tabpanel");
      panel.setAttribute("aria-labelledby", tourTabs[i].id);
      panel.tabIndex = 0;
    });
    tourList.addEventListener("click", (event) => {
      const tab = event.target.closest('[role="tab"]');
      if (tab) selectTourTab(tourTabs.indexOf(tab), false);
    });
    tourList.addEventListener("keydown", (event) => {
      const at = tourTabs.indexOf(document.activeElement);
      if (at < 0) return;
      const last = tourTabs.length - 1;
      const next = { ArrowRight: at === last ? 0 : at + 1, ArrowLeft: at === 0 ? last : at - 1, Home: 0, End: last }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      selectTourTab(next, true);
    });
    // Edge chevrons, as Sango's editor tab strip.
    const tourBar = tourList.closest(".landing-tabbar");
    const [tourPrev, tourNext] = tourBar.querySelectorAll(".landing-tab-arrow");
    // A chevron shows while the strip can scroll its way. They float
    // over the strip, so the strip's width never changes with them.
    const tourEdges = () => {
      const max = tourList.scrollWidth - tourList.clientWidth;
      tourPrev.hidden = !(max > 0.5 && tourList.scrollLeft > 0.5);
      tourNext.hidden = !(max > 0.5 && tourList.scrollLeft < max - 0.5);
    };
    // Most of the strip's width a click, so a tab cut at the edge comes
    // fully into view without skipping the next one.
    for (const arrow of [tourPrev, tourNext]) {
      arrow.addEventListener("click", () => {
        const step = Math.max(tourList.clientWidth * 0.6, 120);
        tourList.scrollBy({ left: step * Number(arrow.dataset.dir), behavior: "smooth" });
      });
    }
    tourList.addEventListener("scroll", tourEdges, { passive: true });
    new ResizeObserver(tourEdges).observe(tourList);
    tourList.addEventListener("focusin", (event) => {
      event.target.closest('[role="tab"]')?.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    });
    tourWindow.dataset.tabbed = "";
    tourBar.hidden = false;
    tourEdges();
    selectTourTab(0, false);
  }

  // Screenshots drawn pixel for pixel: the slider's box starts on a whole
  // screen pixel and is a whole number of them wide and high, or the
  // browser resamples the picture to a fractional spot and softens it.
  const snapViews = () => {
    const dpr = window.devicePixelRatio || 1;
    for (const view of document.querySelectorAll(".landing-slide-view")) {
      view.style.margin = view.style.width = view.style.height = "";
      const r = view.getBoundingClientRect();
      if (r.width === 0) continue;
      const left = r.left + scrollX, top = r.top + scrollY;
      const dx = (Math.ceil(left * dpr - 0.001) - left * dpr) / dpr;
      const dy = (Math.ceil(top * dpr - 0.001) - top * dpr) / dpr;
      const w = Math.round(r.width * dpr);
      view.style.margin = dy + "px 0 0 " + dx + "px";
      view.style.width = w / dpr + "px";
      view.style.height = Math.round((w * 9) / 16) / dpr + "px";
    }
  };
  let snapQueued = false;
  const queueSnap = () => {
    if (snapQueued) return;
    snapQueued = true;
    requestAnimationFrame(() => { snapQueued = false; snapViews(); });
  };
  new ResizeObserver(queueSnap).observe(document.body);
  for (const panel of document.querySelectorAll(".landing-panel")) {
    new MutationObserver(queueSnap).observe(panel, { attributes: true, attributeFilter: ["hidden"] });
  }
  addEventListener("load", queueSnap);
  queueSnap();

  // Full size view, one for the page: opened from a slider's button,
  // back and on with the buttons or the arrow keys, Esc or a click
  // beside the picture closes it.
  let lightbox = null;
  const openFull = (pictures, start, onMove) => {
    if (!lightbox) {
      lightbox = document.createElement("dialog");
      lightbox.className = "landing-lightbox";
      lightbox.setAttribute("aria-label", "Screenshot, full size");
      lightbox.innerHTML = '<img alt="" draggable="false">'
        + '<button type="button" class="landing-slide-button landing-slide-prev" aria-label="Previous screenshot">${CHEVRON_LEFT}</button>'
        + '<button type="button" class="landing-slide-button landing-slide-next" aria-label="Next screenshot">${CHEVRON_RIGHT}</button>'
        + '<button type="button" class="landing-slide-button landing-slide-close" aria-label="Close">${X_ICON}</button>'
        + '<div class="landing-lightbox-caption"></div>';
      document.body.append(lightbox);
      lightbox.addEventListener("click", (event) => {
        if (event.target === lightbox) lightbox.close();
      });
      lightbox.querySelector(".landing-slide-close").addEventListener("click", () => lightbox.close());
      lightbox.querySelector(".landing-slide-prev").addEventListener("click", () => lightbox.step(-1));
      lightbox.querySelector(".landing-slide-next").addEventListener("click", () => lightbox.step(1));
      lightbox.addEventListener("keydown", (event) => {
        if (event.key === "ArrowLeft") lightbox.step(-1);
        if (event.key === "ArrowRight") lightbox.step(1);
      });
    }
    const picture = lightbox.querySelector("img");
    const caption = lightbox.querySelector(".landing-lightbox-caption");
    let at = start;
    const show = () => {
      picture.src = pictures[at].dataset.full;
      picture.alt = pictures[at].alt;
      caption.textContent = pictures[at].alt + " (" + (at + 1) + " / " + pictures.length + ")";
    };
    lightbox.step = (dir) => {
      at = (at + dir + pictures.length) % pictures.length;
      show();
      onMove?.(at);
    };
    for (const button of lightbox.querySelectorAll(".landing-slide-prev, .landing-slide-next")) button.hidden = pictures.length < 2;
    show();
    lightbox.showModal();
  };
  for (const slides of document.querySelectorAll(".landing-slides:not([role=group])")) {
    slides.querySelector(".landing-slide-full")?.addEventListener("click", () => openFull([slides.querySelector("img")], 0));
  }

  // Screenshot sliders: on to the next every few seconds while the panel
  // shows and the pointer or focus isn't on it; a dot or the back / on
  // buttons pick one.
  for (const slides of document.querySelectorAll(".landing-slides[role=group]")) {
    const track = slides.querySelector(".landing-slide-track");
    const dots = [...slides.querySelectorAll(".landing-slide-dot")];
    const pictures = [...track.querySelectorAll("img:not([aria-hidden])")];
    const count = dots.length;
    let at = 0;
    let held = false;
    let viewing = false;
    const place = (i, animate) => {
      track.style.transition = animate ? "" : "none";
      track.style.transform = "translateX(" + (-100 * i) + "%)";
      if (!animate) void track.offsetWidth;
      at = i;
      dots.forEach((dot, k) => (k === i % count ? dot.setAttribute("aria-current", "true") : dot.removeAttribute("aria-current")));
    };
    // After sliding onto the copy of the first, jump back to the real one.
    track.addEventListener("transitionend", (event) => {
      if (event.target === track && at === count) place(0, false);
    });
    dots.forEach((dot, k) => dot.addEventListener("click", () => place(k, true)));
    slides.querySelector(".landing-slide-next").addEventListener("click", () => {
      if (at === count) place(0, false);
      place(at + 1, true);
    });
    // Back from the first: from the copy at the end, so it slides the
    // short way round too.
    slides.querySelector(".landing-slide-prev").addEventListener("click", () => {
      if (at === 0) place(count, false);
      place(at - 1, true);
    });
    slides.querySelector(".landing-slide-full").addEventListener("click", () => {
      viewing = true;
      openFull(pictures, at % count, (k) => place(k, false));
      lightbox.addEventListener("close", () => { viewing = false; }, { once: true });
    });
    slides.addEventListener("pointerenter", () => { held = true; });
    slides.addEventListener("pointerleave", () => { held = false; });
    // Keyboard focus only: a clicked button keeps focus, and that
    // shouldn't stop the slider until the next click elsewhere.
    slides.addEventListener("focusin", (event) => { if (event.target.matches(":focus-visible")) held = true; });
    slides.addEventListener("focusout", () => { held = false; });
    // Each move (a button, a dot, or its own) starts the wait again, and
    // so does the pointer leaving, so it never slides right after one.
    const WAIT = 4500;
    let lastMove = performance.now();
    const moved = () => { lastMove = performance.now(); };
    track.addEventListener("transitionstart", moved);
    slides.addEventListener("click", moved);
    slides.addEventListener("pointerleave", moved);
    setInterval(() => {
      if (held || viewing || document.hidden || slides.closest(".landing-panel")?.hidden) { moved(); return; }
      if (performance.now() - lastMove < WAIT) return;
      if (at === count) place(0, false);
      place(at + 1, true);
      moved();
    }, 250);
  }
}
`;

  const tabs = `<a class="spectate-tab" href="/" aria-current="page">${HOUSE}Home</a><a class="spectate-tab" href="/spectate/">${MONITOR_PLAY}Spectate</a>`;

  return {
    title: "Sango",
    description: "A rollback netcode solution for the Mega Man Star Force series of games. Free and open-source, based on Tango and the getgud library.",
    // The link preview, the owner's (2026-12-17): the other embeds'
    // layout, a header, a bold line and a plain one beside the logo (line
    // breaks where the owner put them), and a button to the site.
    embed: {
      emoji: "🌠",
      title: "Sango",
      bold: "A rollback netcode solution for the Mega Man Star Force\nseries of games.",
      line: "Free and open-source, based on Tango and the getgud library.",
      button: { label: "Open website", emoji: "🌐", url: baseUrl },
    },
    css,
    html,
    script,
    tabs,
  };
};

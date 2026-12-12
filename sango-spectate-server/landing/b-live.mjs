// Draft B, "live-first": a Tango-like main page whose hero shows what is
// happening on Sango right now (the public live matches) instead of a
// still picture. The live panel reads /spectate/matches.json, which the
// landing shell's CSP allows (connect-src 'self' in sendLanding). If that
// ever changes, the shell needs `connect-src 'self'` again; without it the
// fetch fails and the panel stays on its static "Watch live matches" link.

export default (kit) => {
  const { esc, icons } = kit;
  const icon = icons.icon;
  const game = kit.GAME_NAME || "Mega Man Star Force 3";

  // Lucide icons (ISC), path data copied from lucide-icons.
  const HOUSE = icon(`<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>`);
  const DOWNLOAD = icon(`<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>`);
  const CODE = icon(`<path d="m16 18 6-6-6-6"/><path d="m8 6-6 6 6 6"/>`);
  const INFO = icon(`<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>`);
  const ZAP = icon(`<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>`);
  const EYE = icon(`<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>`);
  const HISTORY = icon(`<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>`);
  const SAVE = icon(`<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/>`);
  const PACKAGE = icon(`<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><path d="m3.3 7 7.703 4.734a2 2 0 0 0 1.994 0L20.7 7"/><path d="m7.5 4.27 9 5.15"/>`);
  const LAYERS = icon(`<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z"/><path d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12"/><path d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"/>`);
  const MESSAGE = icon(`<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/>`);
  const USERS = icon(`<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>`);
  const CHEVRON = icon(`<path d="m9 18 6-6-6-6"/>`);
  const { RADIO_TOWER_ICON, MONITOR_PLAY_ICON, LINK_ICON, GAMEPAD_ICON } = icons;

  const features = [
    [ZAP, "Rollback netcode", "Your own inputs respond right away. When the other player's inputs arrive late, Sango rolls back and corrects the game."],
    [LINK_ICON, "Simple matchmaking", "Share a link code, or a play link that opens Sango and starts searching."],
    [EYE, "Live spectating", "Every match gets a spectate link, and public ones show in a live list. Each player chooses what spectators see and can set a password."],
    [HISTORY, "Automatic replays", "Every match is recorded as a replay. Watch it again or export it as a video."],
    [SAVE, "Full save editor", "Edit folders, Brothers, abilities, Noise, the Card Box and more. Sample saves included."],
    [PACKAGE, "Mods and Patches", "Pick one Mod and any Patches for a match. Both players get them automatically."],
    [LAYERS, "Both versions", "Black Ace and Red Joker, in English (US) and Japanese."],
    [MESSAGE, "Discord integration", "Show what you're playing and invite friends from Discord."],
  ];

  const steps = [
    ["Get Sango", "Download it for Windows and point it at your own legally dumped ROM."],
    ["Find an opponent", "Share a link code or a play link with your opponent. Sango searches for the match."],
    ["Play", "Every match gets a spectate link and a replay you can watch later."],
  ];

  const css = `
body.landing {
  --landing-width: 1200px;
}

/* The shell's tabs: the current one is the desktop's active pill, the
   others its inactive pill (transparent, brighter on hover). */
body.landing .top-bar .home {
  display: block;
  flex: none;
  border-radius: 5px;
}

body.landing .spectate-tab:not([aria-current]) {
  background: none;
  color: color-mix(in srgb, var(--text) 82%, var(--surface));
}

body.landing .spectate-tab:not([aria-current]):hover {
  background: #e6b4222e;
  box-shadow: 0 0 10px #e6b42240;
  color: color-mix(in srgb, var(--text) 55%, var(--accent));
}

body.landing .spectate-tab[aria-current] {
  box-shadow: 0 0 18px #e6b422a6;
}

/* The site styles a plain main as one small centered pane. Here it is
   only the page column; the panes are its sections. */
body.landing main.landing-main {
  place-self: start center;
  width: min(var(--landing-width), calc(100% - 32px));
  margin: clamp(16px, 4vw, 40px) auto 32px;
  padding: 0;
  background: none;
  text-align: left;
  font-size: var(--body-size);
  line-height: 1.5;
  display: grid;
  gap: clamp(16px, 3vw, 28px);
}

body.landing main.landing-main::before {
  content: none;
}

body.landing main h1 {
  filter: none;
}

body.landing main .lucide {
  width: 1.15em;
  height: 1.15em;
}

body.landing p {
  margin: 0;
}

/* The site's pane: a translucent GutsMan stroke around the pane fill. */
body.landing .landing-pane {
  position: relative;
  z-index: 0;
  box-sizing: border-box;
  border-radius: 5px;
  padding: clamp(16px, 3vw, 24px);
  background: #e6b42233;
}

body.landing .landing-pane::before {
  content: "";
  position: absolute;
  z-index: -1;
  inset: 0;
  clip-path: inset(1.25px round 3.75px);
  background: var(--pane);
}

body.landing h2 {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 0;
  font-size: 18.75px;
  font-weight: normal;
  line-height: 1.3;
}

body.landing h2 .lucide {
  color: var(--accent);
}

body.landing h3 {
  margin: 0;
  font-size: var(--body-size);
  font-weight: normal;
  line-height: 1.3;
}

/* Text links only: the buttons and tabs keep their own ink. */
body.landing a:not([class]) {
  color: var(--accent);
  text-decoration: none;
}

body.landing a:not([class]):hover {
  text-decoration: underline;
}

body.landing .landing-muted {
  color: var(--muted);
  font-size: var(--caption-size);
}

/* First time here? */
body.landing .landing-notice {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 15px;
  border-radius: var(--button-corners);
  background: color-mix(in srgb, var(--accent) 12%, var(--surface));
  box-shadow: inset 0 0 0 1.25px #e6b42259;
  font-size: var(--caption-size);
}

body.landing .landing-notice .lucide {
  color: var(--accent);
}

/* The hero: what Sango is on the left, live matches on the right. */
body.landing .landing-hero {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: clamp(16px, 3vw, 28px);
  align-items: start;
}

@media (min-width: 900px) {
  body.landing .landing-hero {
    grid-template-columns: minmax(0, 1.2fr) minmax(320px, 0.8fr);
  }
}

body.landing .landing-intro {
  display: grid;
  gap: 18px;
  align-content: start;
}

body.landing .landing-eyebrow {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--accent);
  font-size: var(--caption-size);
}

body.landing .landing-intro h1 {
  margin: 0;
  font-size: clamp(28px, 4.6vw, 46px);
  line-height: 1.15;
  overflow-wrap: normal;
  text-wrap: balance;
}

body.landing .landing-lede {
  max-width: 60ch;
  color: var(--muted);
  font-size: clamp(var(--body-size), 1.6vw, 18.75px);
}

body.landing .landing-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}

body.landing .landing-download {
  min-height: 50px;
  padding: 8px 20px;
  font-size: 18.75px;
}

body.landing .landing-version {
  margin-inline-start: 4px;
  padding-inline-start: 10px;
  border-inline-start: 1.25px solid #0a201259;
  font-size: var(--caption-size);
}

body.landing a.copy-code {
  min-height: 50px;
  padding-inline: 16px;
  text-decoration: none;
}

body.landing .landing-legal {
  max-width: 62ch;
  padding-inline-start: 12px;
  border-inline-start: 2.5px solid #e6b42259;
}

body.landing .landing-communities {
  display: grid;
  gap: 8px;
}

body.landing .landing-communities ul {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

body.landing .landing-community {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-height: 36.125px;
  padding: 4px 14px;
  border-radius: var(--button-corners);
  background: var(--neutral);
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
  color: var(--text);
  font-size: var(--caption-size);
  text-decoration: none;
}

body.landing .landing-community:hover {
  box-shadow: inset 0 0 0 1.25px #e6b422b3;
}

body.landing .landing-community .landing-lang {
  color: var(--muted);
}

/* Something the owner still has to fill in. */
body.landing .landing-community[data-todo] {
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
  outline: 1.25px dashed #e6b42259;
  outline-offset: -4px;
}

body.landing .landing-community[data-todo]:focus-visible {
  outline: 2px solid var(--text);
  outline-offset: 3px;
}

/* The live panel. */
body.landing .landing-live {
  display: grid;
  gap: 12px;
}

body.landing .landing-live-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

body.landing .landing-live-count {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-pip {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--muted);
}

body.landing .landing-live[data-state="live"] .landing-pip {
  background: var(--accent);
  box-shadow: 0 0 8px #e6b422cc;
  animation: landing-pulse 2s ease-in-out infinite;
}

@keyframes landing-pulse {
  50% { opacity: 0.45; }
}

@media (prefers-reduced-motion: reduce) {
  body.landing .landing-live[data-state="live"] .landing-pip {
    animation: none;
  }
}

body.landing .landing-live-list {
  display: grid;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

body.landing .landing-live-list:empty {
  display: none;
}

/* A match row: the match card's surface, the whole row a link. */
body.landing .landing-match {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 2px 10px;
  padding: 10px 15px;
  border-radius: 5px;
  background: var(--pane);
  box-shadow: inset 0 0 0 1.25px #e6b42233;
  color: var(--text);
  text-decoration: none;
}

body.landing .landing-match:hover {
  box-shadow: inset 0 0 0 1.25px #e6b422b3;
}

body.landing .landing-match-names {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

body.landing .landing-match-vs {
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-match-meta {
  grid-column: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-match > .lucide {
  grid-column: 2;
  grid-row: 1 / span 2;
  color: var(--accent);
}

body.landing .landing-live-note {
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-live-all {
  justify-self: start;
  min-height: var(--control-height);
}

body.landing .landing-sr {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

/* How it works, beside the screenshot. */
body.landing .landing-showcase {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: clamp(16px, 3vw, 28px);
  align-items: center;
}

@media (min-width: 900px) {
  body.landing .landing-showcase {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
}

body.landing .landing-shot {
  display: grid;
  place-items: center;
  aspect-ratio: 16 / 10;
  border-radius: 5px;
  background:
    linear-gradient(color-mix(in srgb, var(--lift) 6%, var(--surface)), var(--surface));
  box-shadow: inset 0 0 0 1.25px #e6b42233;
  outline: 1.25px dashed #e6b42240;
  outline-offset: -10px;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-steps {
  display: grid;
  gap: 14px;
  margin: 0;
  padding: 0;
  list-style: none;
  counter-reset: landing-step;
}

body.landing .landing-steps li {
  display: grid;
  grid-template-columns: 36px minmax(0, 1fr);
  gap: 2px 12px;
  counter-increment: landing-step;
}

body.landing .landing-steps li::before {
  content: counter(landing-step);
  grid-row: 1 / span 2;
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: var(--button-corners);
  background: linear-gradient(color-mix(in srgb, var(--accent), black 18%),
    color-mix(in srgb, var(--accent), white 22%));
  color: var(--ink);
  font-size: 18.75px;
}

body.landing .landing-steps p {
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-how {
  display: grid;
  gap: 16px;
}

/* Features: an icon, a title and one line, two columns when there's room. */
body.landing .landing-features {
  display: grid;
  gap: 16px;
}

body.landing .landing-feature-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (min-width: 700px) {
  body.landing .landing-feature-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

body.landing .landing-feature {
  display: grid;
  align-content: start;
  grid-template-columns: 44px minmax(0, 1fr);
  align-items: start;
  gap: 2px 14px;
  padding: 12px 15px;
  border-radius: 5px;
  background: var(--pane);
  box-shadow: inset 0 0 0 1.25px #e6b42233;
}

body.landing .landing-feature-icon {
  grid-row: 1 / span 2;
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: var(--button-corners);
  background: color-mix(in srgb, var(--accent) 14%, var(--surface));
  box-shadow: inset 0 0 0 1.25px #e6b42259;
  color: var(--accent);
}

body.landing .landing-feature-icon .lucide {
  width: 22px;
  height: 22px;
}

body.landing .landing-feature p {
  color: var(--muted);
  font-size: var(--caption-size);
}

/* Credits and the Capcom note. */
body.landing .landing-footer {
  display: grid;
  gap: 8px;
  padding: 4px 4px 0;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-footer a:not([class]) {
  color: var(--text);
}

@media (max-width: 480px) {
  body.landing main.landing-main {
    width: calc(100% - 20px);
  }

  body.landing .landing-actions > a {
    width: 100%;
    justify-content: center;
  }

  body.landing .landing-notice {
    align-items: flex-start;
  }
}
`;

  const featureItems = features.map(([svg, title, line]) => `<li class="landing-feature"><span class="landing-feature-icon">${svg}</span><h3>${esc(title)}</h3><p>${esc(line)}</p></li>`).join("\n");
  const stepItems = steps.map(([title, line]) => `<li><h3>${esc(title)}</h3><p>${esc(line)}</p></li>`).join("\n");

  const html = `
<p class="landing-notice">${INFO}<span>First time here? Join a <a href="#community" data-todo="community links">Sango community</a> for help and opponents.</span></p>

<section class="landing-hero" aria-labelledby="landing-title">
  <div class="landing-intro">
    <p class="landing-eyebrow">${GAMEPAD_ICON}<span>${esc(game)} netplay</span></p>
    <h1 id="landing-title">${esc(game)}, online with rollback netcode.</h1>
    <p class="landing-lede">Sango is a free desktop app for Windows. Play Black Ace and Red Joker online, watch live matches and keep a replay of every match.</p>
    <div class="landing-actions">
      <a class="open landing-download" href="#download" data-todo="download url"><canvas class="open-plate" aria-hidden="true" hidden></canvas>${DOWNLOAD}<span>Download Sango</span><span class="landing-version" data-todo="version">v0.0.0</span></a>
      <a class="copy-code" href="#github" data-todo="github url">${CODE}<span>Source code on GitHub</span></a>
    </div>
    <p class="landing-muted">Windows. Free and open source under the GPL-3.0.</p>
    <p class="landing-legal landing-muted">You need your own legally dumped ROM of ${esc(game)} Black Ace or Red Joker, from your own cartridge. Sango ships none of the game's data.</p>
    <div class="landing-communities">
      <p>Then join a community to find people to play with.</p>
      <ul>
        <li><a class="landing-community" href="#community" data-todo="community links">${USERS}<span>Community</span><span class="landing-lang">English</span></a></li>
        <li><a class="landing-community" href="#community" data-todo="community links">${USERS}<span>Community</span><span class="landing-lang">Japanese</span></a></li>
      </ul>
    </div>
  </div>

  <section id="landing-live" class="landing-pane landing-live" data-state="static" aria-labelledby="landing-live-title">
    <div class="landing-live-head">
      <h2 id="landing-live-title">${RADIO_TOWER_ICON}Live on Sango</h2>
      <p class="landing-live-count" role="status"><span class="landing-pip" aria-hidden="true"></span><span class="landing-live-count-text">Matches you can watch</span></p>
    </div>
    <ul class="landing-live-list"></ul>
    <p class="landing-live-note">Public matches show up here while they're played.</p>
    <a class="copy-code landing-live-all" href="/spectate/">${MONITOR_PLAY_ICON}<span class="landing-live-all-text">Watch live matches</span></a>
  </section>
</section>

<section class="landing-pane landing-showcase" aria-labelledby="landing-how-title">
  <div class="landing-shot" role="img" aria-label="Screenshot placeholder" data-todo="screenshot">Screenshot</div>
  <div class="landing-how">
    <h2 id="landing-how-title">${GAMEPAD_ICON}How it works</h2>
    <ol class="landing-steps">
${stepItems}
    </ol>
  </div>
</section>

<section class="landing-pane landing-features" aria-labelledby="landing-features-title">
  <h2 id="landing-features-title">${ZAP}What you get</h2>
  <ul class="landing-feature-grid">
${featureItems}
  </ul>
</section>

<footer class="landing-footer">
  <p>Sango is free and open-source software under the GPL-3.0 (<a href="#github" data-todo="github url">source code</a>). It is a fork of Tango, the rollback netplay frontend for the Mega Man Battle Network games, with a DS core from melonDS.</p>
  <p>Mega Man Star Force and Ryuusei no Rockman are trademarks of Capcom. Sango is a fan project, not affiliated with or endorsed by Capcom.</p>
</footer>
`;

  // Its own block scope: the shell puts this after spectate.js's code in
  // the same <script>, so no top-level names may clash with it.
  const script = `
{
  const panel = document.getElementById("landing-live");
  const list = panel?.querySelector(".landing-live-list");
  const countText = panel?.querySelector(".landing-live-count-text");
  const note = panel?.querySelector(".landing-live-note");
  const allText = panel?.querySelector(".landing-live-all-text");
  if (panel && list && countText && note && allText && typeof fetch === "function" && typeof DOMParser === "function") {
    const SHOWN = 3;
    const REFRESH_MS = 15000;
    // ?sample=1 on this page shows the made-up matches (local previews).
    const sample = new URLSearchParams(location.search).get("sample");
    const source = "/spectate/matches.json" + (sample ? "?sample=" + encodeURIComponent(sample) : "");
    const parser = new DOMParser();
    let rows = [];
    let loaded = false;
    let failures = 0;
    let busy = false;

    const elapsed = (startedAtMs) => {
      const s = Math.max(0, Math.floor((Date.now() - startedAtMs) / 1000));
      return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
    };

    // Each card of the public list: its HTML (read for the names and
    // spectators), its key ("CODE-startedAtMs") and startedAtMs while live.
    const read = (cards) => {
      const out = [];
      for (const c of Array.isArray(cards) ? cards : []) {
        if (!c || typeof c !== "object" || c.endedAtMs) continue;
        const started = Number(c.startedAtMs);
        const key = typeof c.key === "string" ? c.key : "";
        const tail = "-" + c.startedAtMs;
        if (!Number.isFinite(started) || !key.endsWith(tail)) continue;
        const code = key.slice(0, -tail.length);
        if (!/^[A-Za-z0-9-]{1,64}$/.test(code)) continue;
        let names = [];
        let viewers = null;
        let mod = "";
        try {
          const doc = parser.parseFromString(typeof c.card === "string" ? c.card : "", "text/html");
          names = [...doc.querySelectorAll(".player-name-text")].map((n) => n.textContent.trim()).filter(Boolean);
          const status = doc.querySelector(".match-status")?.textContent ?? "";
          const m = /(\\d+)\\s+spectators?/.exec(status);
          if (m) viewers = Number(m[1]);
          mod = doc.querySelector(".match-mods")?.textContent.trim() ?? "";
        } catch {}
        out.push({ code, started, names: [names[0] || "Player 1", names[1] || "Player 2"], viewers, mod });
      }
      return out;
    };

    const metaText = (r) => {
      const parts = [elapsed(r.started)];
      if (r.viewers != null) parts.push(r.viewers + (r.viewers === 1 ? " spectator" : " spectators"));
      if (r.mod) parts.push(r.mod);
      return parts.join(" · ");
    };

    const row = (r) => {
      const li = document.createElement("li");
      const a = document.createElement("a");
      a.className = "landing-match";
      a.href = "/spectate/" + encodeURIComponent(r.code);
      const names = document.createElement("span");
      names.className = "landing-match-names";
      const hidden = document.createElement("span");
      hidden.className = "landing-sr";
      hidden.textContent = "Watch ";
      const vs = document.createElement("span");
      vs.className = "landing-match-vs";
      vs.textContent = " vs ";
      names.append(hidden, r.names[0], vs, r.names[1]);
      const meta = document.createElement("span");
      meta.className = "landing-match-meta";
      meta.textContent = metaText(r);
      a.append(names, meta);
      a.insertAdjacentHTML("beforeend", ${JSON.stringify(CHEVRON)});
      li.append(a);
      li.dataset.code = r.code;
      return li;
    };

    const tick = () => {
      for (const li of list.children) {
        const r = rows.find((x) => x.code === li.dataset.code);
        const meta = li.querySelector(".landing-match-meta");
        if (r && meta) meta.textContent = metaText(r);
      }
    };

    const render = () => {
      const shown = rows.slice(0, SHOWN);
      const same = list.children.length === shown.length && shown.every((r, i) => list.children[i].dataset.code === r.code);
      // Rebuild only when the matches change, so a focused row keeps focus.
      if (!same) list.replaceChildren(...shown.map(row));
      else tick();
      const n = rows.length;
      panel.dataset.state = n ? "live" : "empty";
      const count = n ? n + (n === 1 ? " live match" : " live matches") : "No public matches right now";
      if (countText.textContent !== count) countText.textContent = count;
      note.textContent = n
        ? (n > SHOWN ? "Showing " + SHOWN + " of " + n + ". " : "") + "Pick one to open its spectate page."
        : "Hidden matches can still be watched with their link.";
      allText.textContent = n ? "See all matches" : "Go to Spectate";
    };

    // The fetch failed (or was blocked): back to the static link.
    const fallback = () => {
      rows = [];
      list.replaceChildren();
      panel.dataset.state = "static";
      countText.textContent = "Couldn't check right now";
      note.textContent = "See what's being played on the Spectate page.";
      allText.textContent = "Watch live matches";
    };

    const refresh = async () => {
      if (busy || document.hidden) return;
      busy = true;
      const abort = typeof AbortController === "function" ? new AbortController() : null;
      const timer = abort && setTimeout(() => abort.abort(), 8000);
      try {
        const res = await fetch(source, { cache: "no-store", credentials: "same-origin", signal: abort?.signal });
        if (!res.ok) throw new Error("HTTP " + res.status);
        const data = await res.json();
        rows = read(data?.cards);
        loaded = true;
        failures = 0;
        render();
      } catch {
        failures += 1;
        // Keep the last good list through a blip; give up after three.
        if (!loaded || failures >= 3) fallback();
      } finally {
        if (timer) clearTimeout(timer);
        busy = false;
      }
    };

    refresh();
    setInterval(refresh, REFRESH_MS);
    setInterval(() => { if (!document.hidden && rows.length) tick(); }, 1000);
    document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(); });
  }
}
`;

  const tabs = `<a class="spectate-tab" href="/" aria-current="page">${HOUSE}Home</a><a class="spectate-tab" href="/spectate/">${MONITOR_PLAY_ICON}Spectate</a>`;

  return {
    title: "Sango: Mega Man Star Force 3 rollback netplay",
    description: `Play ${game} online with rollback netcode. Free for Windows, with live spectating, automatic replays and a full save editor.`,
    css,
    html,
    script,
    tabs,
  };
};

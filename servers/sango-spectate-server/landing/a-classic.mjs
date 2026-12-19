// Draft A, "classic": tango.n1gp.net's layout (notice strip, hero with
// Download and communities, screenshot to the right, features grid,
// footer) in the spectate pages' look. Placeholders carry data-todo.

// Lucide (ISC) path data, copied from the lucide 1.8.0 package
// (https://github.com/lucide-icons/lucide/tree/main/icons).
const PATHS = {
  house: `<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>`,
  download: `<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>`,
  chevronDown: `<path d="m6 9 6 6 6-6"/>`,
  users: `<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><path d="M16 3.128a4 4 0 0 1 0 7.744"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><circle cx="9" cy="7" r="4"/>`,
  history: `<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>`,
  languages: `<path d="m5 8 6 6"/><path d="m4 14 6-6 2-3"/><path d="M2 5h12"/><path d="M7 2h1"/><path d="m22 22-5-10-5 10"/><path d="M14 18h6"/>`,
  film: `<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 3v18"/><path d="M3 7.5h4"/><path d="M3 12h18"/><path d="M3 16.5h4"/><path d="M17 3v18"/><path d="M17 7.5h4"/><path d="M17 16.5h4"/>`,
  save: `<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/>`,
  package: `<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><polyline points="3.29 7 12 12 20.71 7"/><path d="m7.5 4.27 9 5.15"/>`,
  messageCircle: `<path d="M2.992 16.342a2 2 0 0 1 .094 1.167l-1.065 3.29a1 1 0 0 0 1.236 1.168l3.413-.998a2 2 0 0 1 1.099.092 10 10 0 1 0-4.777-4.719"/>`,
  scale: `<path d="M12 3v18"/><path d="m19 8 3 8a5 5 0 0 1-6 0zV7"/><path d="M3 7h1a17 17 0 0 0 8-2 17 17 0 0 0 8 2h1"/><path d="m5 8 3 8a5 5 0 0 1-6 0zV7"/><path d="M7 21h10"/>`,
  image: `<rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>`,
  code: `<path d="m16 18 6-6-6-6"/><path d="m8 6-6 6 6 6"/>`,
  sparkles: `<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/><path d="M20 2v4"/><path d="M22 4h-4"/><circle cx="4" cy="20" r="2"/>`,
};

// The spectate page's text filters (pages.mjs SPECTATE_TEXT_FILTERS): the
// shared CSS points main h1 and the tooltip at them, so the shell needs them.
const TEXT_FILTERS = `<svg class="spectate-text-filters" width="0" height="0" aria-hidden="true" focusable="false">
  <filter id="spectate-body-ink" color-interpolation-filters="sRGB">
    <feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="2.2" offset="0"/></feComponentTransfer>
  </filter>
  <filter id="spectate-caption-ink" color-interpolation-filters="sRGB">
    <feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="1.5" offset="0"/></feComponentTransfer>
  </filter>
</svg>`;

const css = `
/* The page is a column of panes on the backdrop, not one centered pane. */
body.landing main.landing-main {
  place-self: start center;
  display: grid;
  gap: 16px;
  width: min(1160px, calc(100% - 32px));
  margin: 24px auto 32px;
  padding: 0;
  background: none;
  text-align: left;
  font-size: var(--body-size);
  line-height: 1.45;
}

body.landing main.landing-main::before {
  content: none;
}

/* main's pane: the accent-tinted stroke around the --pane plate. */
body.landing .landing-pane {
  position: relative;
  z-index: 0;
  border-radius: 5px;
  padding: clamp(15px, 3vw, 24px);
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

/* Top bar: Home is the current tab; other tabs are the desktop's idle
   pill_tab (no plate, slightly muted text, a faint accent wash on hover). */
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

/* Notice strip. */
body.landing .landing-notice {
  display: flex;
  align-items: flex-start;
  gap: 6px 10px;
  padding-block: 12px;
}

body.landing .landing-notice .lucide {
  margin-top: 1.5px;
  width: 20px;
  height: 20px;
  color: var(--accent);
}

body.landing .landing-notice p {
  margin: 0;
}

body.landing .landing-main a:not(.open, .spectate-tab) {
  color: var(--accent);
  text-decoration: none;
}

body.landing .landing-main a:not(.open, .spectate-tab):hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

/* Hero. */
/* Above the panes after it, so the Other downloads list is never covered. */
body.landing .landing-hero {
  z-index: 1;
  display: grid;
  gap: clamp(20px, 4vw, 36px);
  align-items: center;
}

@media (min-width: 880px) {
  body.landing .landing-hero {
    grid-template-columns: minmax(0, 1.12fr) minmax(0, 1fr);
  }
}

body.landing .landing-hero h1 {
  margin: 0 0 12px;
  font-size: clamp(26px, 4.2vw, 40px);
  line-height: 1.2;
  overflow-wrap: normal;
  text-wrap: balance;
}

body.landing .landing-lede {
  margin: 0 0 20px;
  color: var(--muted);
  font-size: clamp(var(--body-size), 1.6vw, 18.75px);
  text-wrap: pretty;
}

body.landing .landing-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: stretch;
  gap: 10px;
}

body.landing .landing-download {
  min-height: var(--bar-control-height);
  padding-inline: 20px;
  font-size: 18.75px;
}

body.landing .landing-download .lucide {
  width: 20px;
  height: 20px;
}

body.landing .landing-version {
  margin-inline-start: 4px;
  padding-inline-start: 11px;
  border-inline-start: 1.25px solid color-mix(in srgb, var(--ink) 35%, transparent);
  font-size: var(--caption-size);
}

/* Other downloads: a <details> whose summary is the neutral button and
   whose list opens below it in the tooltip's chrome. */
body.landing .landing-more {
  position: relative;
}

body.landing .landing-more summary {
  height: 100%;
  min-height: var(--bar-control-height);
  padding-inline: 16px;
  list-style: none;
  font-size: var(--body-size);
}

body.landing .landing-more summary::-webkit-details-marker {
  display: none;
}

body.landing .landing-more summary .lucide {
  transition: transform 120ms;
}

body.landing .landing-more[open] summary .lucide {
  transform: rotate(180deg);
}

body.landing summary:focus-visible {
  outline: 2px solid var(--text);
  outline-offset: 3px;
}

body.landing .landing-more-list {
  position: absolute;
  z-index: 3;
  top: calc(100% + 6px);
  left: 0;
  display: grid;
  min-width: min(260px, calc(100vw - 40px));
  margin: 0;
  padding: 5px;
  border-radius: 5px;
  background: var(--surface-strong);
  box-shadow: inset 0 0 0 1.25px #e6b42273, 0 6px 16px #0008;
  list-style: none;
}

/* .landing-main in the selector so it outranks the accent link color. */
body.landing .landing-main .landing-more-list a {
  display: block;
  padding: 7.5px 10px;
  border-radius: 3.75px;
  color: var(--text);
}

body.landing .landing-main .landing-more-list a:hover {
  background: #e6b4222e;
  text-decoration: none;
}

body.landing .landing-more-list small {
  display: block;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-legal {
  display: flex;
  gap: 10px;
  margin: 20px 0 0;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-legal .lucide {
  width: 18px;
  height: 18px;
  margin-top: 1px;
  color: var(--accent);
}

/* Communities. */
body.landing .landing-communities h2 {
  margin: 22px 0 10px;
  font-size: var(--body-size);
  font-weight: normal;
}

body.landing .landing-community-list {
  display: grid;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
}

body.landing .landing-community-list li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-height: 36.125px;
  padding: 4px 12.5px;
  border-radius: var(--button-corners);
  background: var(--neutral);
  box-shadow: inset 0 0 0 1.25px var(--surface-strong);
}

body.landing .landing-community-list span {
  color: var(--muted);
  font-size: var(--caption-size);
}

/* Screenshot placeholder: a 16:10 plate with a dashed accent hairline. */
body.landing .landing-shot {
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 8px;
  aspect-ratio: 16 / 10;
  border-radius: 5px;
  background: var(--surface);
  box-shadow: inset 0 0 0 1.25px #e6b42233;
  outline: 1.25px dashed #e6b42259;
  outline-offset: -8px;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-shot .lucide {
  width: 32px;
  height: 32px;
}

/* Features. */
body.landing .landing-section-heading {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 0 0 15px;
  font-size: 18.75px;
  font-weight: normal;
}

body.landing .landing-section-heading .lucide {
  color: var(--accent);
}

body.landing .landing-feature-grid {
  display: grid;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (min-width: 720px) {
  body.landing .landing-feature-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

/* Each feature is a match card's plate. */
body.landing .landing-feature {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: start;
  gap: 2px 15px;
  padding: 15px;
  border-radius: 5px;
  background: var(--pane);
  box-shadow: inset 0 0 0 1.25px #e6b42233;
}

body.landing .landing-feature-icon {
  grid-row: span 2;
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: var(--button-corners);
  background: #e6b4221f;
  box-shadow: inset 0 0 0 1.25px #e6b42240;
  color: var(--accent);
}

body.landing .landing-feature-icon .lucide {
  width: 22px;
  height: 22px;
}

body.landing .landing-feature h3 {
  margin: 0;
  font-size: 18.75px;
  font-weight: normal;
  line-height: 1.3;
}

body.landing .landing-feature p {
  margin: 0;
  color: var(--muted);
  font-size: var(--caption-size);
  text-wrap: pretty;
}

/* Footer. */
body.landing .landing-footer {
  display: grid;
  gap: 10px;
  color: var(--muted);
  font-size: var(--caption-size);
}

body.landing .landing-footer p {
  margin: 0;
}

body.landing .landing-footer-links {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 20px;
  margin: 0;
  padding: 0;
  list-style: none;
  font-size: var(--body-size);
}

body.landing .landing-footer-links a {
  display: inline-flex;
  align-items: center;
  gap: 7.5px;
}

@media (forced-colors: none) {
  body.landing .landing-main :is(h2, h3) {
    filter: url(#spectate-body-ink);
  }

  body.landing .landing-feature p, body.landing .landing-footer p {
    filter: url(#spectate-caption-ink);
  }
}

@media (max-width: 480px) {
  body.landing main.landing-main {
    width: calc(100% - 12px);
    margin-top: 12px;
    gap: 10px;
  }

  body.landing .landing-pane {
    padding: 15px 12px;
  }

  body.landing .spectate-tab {
    gap: 7.5px;
    padding: 8px 12px;
    font-size: var(--body-size);
  }

  body.landing .spectate-tab + .spectate-tab {
    margin-inline-start: -6px;
  }

  body.landing .landing-actions > * {
    flex: 1 1 100%;
  }

  body.landing .landing-download, body.landing .landing-more summary {
    width: 100%;
    justify-content: center;
  }

  body.landing .landing-more-list {
    right: 0;
  }

  body.landing .landing-feature {
    gap: 2px 12px;
    padding: 12px;
  }

  body.landing .landing-feature-icon {
    width: 40px;
    height: 40px;
  }
}
`;

// Closes Other downloads on a click elsewhere or Escape. A block, so its
// names stay out of the site script's scope.
const script = `{
  const more = document.querySelector(".landing-more");
  if (more) {
    document.addEventListener("click", (e) => {
      if (more.open && !more.contains(e.target)) more.open = false;
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && more.open) {
        more.open = false;
        more.querySelector("summary")?.focus();
      }
    });
  }
}`;

export default (kit) => {
  const { esc, icons } = kit;
  const icon = (name) => icons.icon(PATHS[name]);
  const game = esc(kit.GAME_NAME || "Mega Man Star Force 3");

  const features = [
    ["history", "Rollback netcode", "Online matches use rollback netcode, like Tango."],
    ["languages", "Black Ace and Red Joker", "Both versions, in English (US) and Japanese."],
    [null, "Link codes and play links", "Share a code, or a play link that opens Sango and starts the search.", icons.LINK_ICON],
    [null, "Live spectating", `Every match gets a spectate link. Each player picks what spectators see and can set a password. <a href="/spectate/">See live matches</a>`, icons.MONITOR_PLAY_ICON],
    ["film", "Automatic replays", "Every match is recorded as a replay. Watch it again, or export it as a video."],
    ["save", "Save editor", "Folders, Brothers, abilities, Noise, the Card Box and more. Sample saves included."],
    ["package", "Mods and Patches", "One Mod plus Patches per match. Both players get them automatically."],
    ["messageCircle", "Discord integration", "Show your match in your Discord status, and invite friends to play."],
  ];
  const featureItems = features.map(([name, title, line, svg]) => `<li class="landing-feature">
  <span class="landing-feature-icon">${svg ?? icon(name)}</span>
  <h3>${esc(title)}</h3>
  <p>${line}</p>
</li>`).join("\n");

  const html = `${TEXT_FILTERS}
<aside class="landing-pane landing-notice" aria-label="Community">
  ${icon("users")}
  <p>New here? For help and opponents, <a href="#community" data-todo="community links">join the community</a>.</p>
</aside>

<section class="landing-pane landing-hero">
  <div class="landing-hero-text">
    <h1>Play ${game} online.</h1>
    <p class="landing-lede">Rollback netplay for Black Ace and Red Joker, in English and Japanese. Free and open source, for Windows.</p>
    <div class="landing-actions">
      <a class="open landing-download" href="#download" data-todo="download url"><canvas class="open-plate" aria-hidden="true" hidden></canvas>${icon("download")}<span class="open-label">Download</span><span class="landing-version" data-todo="version">vX.Y.Z</span></a>
      <details class="landing-more">
        <summary class="copy-code">Other downloads${icon("chevronDown")}</summary>
        <ul class="landing-more-list">
          <li><a href="#github" data-todo="github url">All releases<small>Older versions on GitHub</small></a></li>
          <li><a href="#github" data-todo="github url">Source code<small>Build Sango yourself</small></a></li>
        </ul>
      </details>
    </div>
    <p class="landing-legal">${icon("scale")}<span>You need your own copy of ${game} to play. Sango ships none of the game's data: bring ROMs you dumped from your own cartridge.</span></p>
    <div class="landing-communities">
      <h2>Then join a community to start playing</h2>
      <ul class="landing-community-list" data-todo="community links">
        <li><a href="#community">Community name</a><span>Language</span></li>
        <li><a href="#community">Community name</a><span>Language</span></li>
      </ul>
    </div>
  </div>
  <div class="landing-shot" data-todo="screenshot" role="img" aria-label="Screenshot placeholder">${icon("image")}<span>Screenshot</span></div>
</section>

<section class="landing-pane" aria-labelledby="landing-features-heading">
  <h2 class="landing-section-heading" id="landing-features-heading">${icon("sparkles")}What Sango does</h2>
  <ul class="landing-feature-grid">
${featureItems}
  </ul>
</section>

<footer class="landing-pane landing-footer">
  <ul class="landing-footer-links">
    <li><a href="#github" data-todo="github url">${icon("code")}Source code on GitHub</a></li>
    <li><a href="#community" data-todo="community links">${icon("users")}Community</a></li>
    <li><a href="/spectate/">${icons.MONITOR_PLAY_ICON}Live matches</a></li>
  </ul>
  <p>Sango is free and open source under the GPL-3.0. It is a fork of Tango, the rollback netplay frontend for the Mega Man Battle Network games, with a DS core from melonDS.</p>
  <p>Mega Man Star Force and Ryuusei no Rockman are trademarks of Capcom. Sango is a fan project, not affiliated with or endorsed by Capcom.</p>
</footer>`;

  return {
    title: `Sango: ${kit.GAME_NAME || "Mega Man Star Force 3"} with rollback netplay`,
    description: "Play Mega Man Star Force 3 online with rollback netcode. Black Ace and Red Joker, English and Japanese. Free and open source, for Windows.",
    css,
    html,
    script,
    tabs: `<a class="spectate-tab" href="/" aria-current="page">${icon("house")}Home</a><a class="spectate-tab" href="/spectate/">${icons.MONITOR_PLAY_ICON}Spectate</a>`,
  };
};

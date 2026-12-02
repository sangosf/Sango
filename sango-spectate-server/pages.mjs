// The web pages behind Sango's shareable links (README.md, "Web links"):
// https://sango.f-00.xyz/spectate/CODE and /play/LINKCODE. The relay
// answers them for requests to that host name (the Cloudflare Tunnel sends
// both host names to the same process), so a link posted on Discord or
// anywhere else is clickable: the page opens the sango:// link, and its
// head carries an embed (Open Graph tags plus an ActivityStreams JSON,
// which Discord shows as a rich embed).
//
// Embeds are cached by whoever fetches them, so they only say what stays
// true for the whole match (names, Noise forms, Mod and Patches), never
// anything live. Never which version each player plays: that's each
// player's own business (Sango's Spectate list doesn't show it either).
// Public cards use the relay's live and retained list entries.

import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import { BANNER_H, BANNER_W, SCALE, makeBanners } from "./banner.mjs";
import { makeLiveCard } from "./live-card.mjs";
import { GAMEPAD_ICON, LINK_ICON, LUCIDE_NOTICE, MONITOR_PLAY_ICON, PLAY_ICON, RADIO_TOWER_ICON, REFRESH_ICON } from "./lucide.mjs";

/// Match codes (as server.mjs): 26 characters of lowercase base32.
const MATCH_ID_RE = /^[a-z2-7]{26}$/;
/// Link codes as the Play tab takes them: letters, digits and '-',
/// lowercased, at most 100 characters (no '/' direct commands).
const LINK_CODE_RE = /^[a-z0-9-]{1,100}$/;

/// The Noise forms by `Player.noise_form` (the same in every version),
/// with the portrait file each is served as.
export const NOISE_FORMS = [
  ["No Noise", "none"],
  ["Libra", "libra"],
  ["Corvus", "corvus"],
  ["Cancer", "cancer"],
  ["Gemini", "gemini"],
  ["Ophiuca", "ophiuca"],
  ["Cygnus", "cygnus"],
  ["Taurus", "taurus"],
  ["Virgo", "virgo"],
  ["Crown", "crown"],
  ["Wolf", "wolf"],
  ["Rogue", "rogue"],
];
const PORTRAIT_FILES = new Set(NOISE_FORMS.map(([, f]) => `${f}.png`));
/// The embed's banner (banner.mjs): 400x108.
const BANNER_SIZE = { width: BANNER_W * SCALE, height: BANNER_H * SCALE };

const GAME_NAME = "Mega Man Star Force 3";
const GENERIC_SPECTATE = "Sango match, click to watch";
const ONGOING_SPECTATE = "Ongoing match";
const ENDED_SPECTATE = "Match ended";
const UNAVAILABLE_SPECTATE = "This match doesn’t exist or has expired.";
const PUBLIC_LIST = "Public live matches";
const EMPTY_LIST = "No public matches right now. Hidden matches can still be watched with their link.";
const GENERIC_PLAY = "Fight me in Sango";
const GET_SANGO_URL = "https://f-00.xyz";
const THEME = "#fbd300";
const SPECTATE_STYLE = readFileSync(new URL("./spectate.css", import.meta.url), "utf8").trim();
const SPECTATE_SCRIPT = ["spectate-hud.js", "spectate.js"]
  .map((file) => readFileSync(new URL(file, import.meta.url), "utf8").trim()).join("\n");
const CONSTELLATIONS = readFileSync(new URL("./constellations.json", import.meta.url), "utf8").trim();
const SPECTATE_TEXT_FILTERS = `<svg class="spectate-text-filters" width="0" height="0" aria-hidden="true" focusable="false">
  <filter id="spectate-body-ink" color-interpolation-filters="sRGB">
    <feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="2.2" offset="0"/></feComponentTransfer>
  </filter>
  <filter id="spectate-caption-ink" color-interpolation-filters="sRGB">
    <feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="1.5" offset="0"/></feComponentTransfer>
  </filter>
  <filter id="spectate-input-ink" color-interpolation-filters="sRGB">
    <feComponentTransfer><feFuncA type="gamma" amplitude="1" exponent="2.3" offset="0"/></feComponentTransfer>
  </filter>
</svg>`;
const FONT_PATH = "/fonts/NotoSans-Regular.ttf";
const DEPLOYED_FONT = new URL(`.${FONT_PATH}`, import.meta.url);
const SPECTATE_FONT = existsSync(DEPLOYED_FONT) ? DEPLOYED_FONT : new URL(`../tango${FONT_PATH}`, import.meta.url);

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/// A player's name as a page shows it: printable, at most 32 characters.
/// (Control characters and the two Unicode line separators, which would
/// also break a JSON-in-script reader, go.)
const isPrintable = (n) => n >= 0x20 && !(n >= 0x7f && n <= 0x9f) && n !== 0x2028 && n !== 0x2029;
const cleanName = (s) => {
  const kept = [...String(s ?? "")].filter((c) => isPrintable(c.codePointAt(0))).join("").trim();
  return [...kept].slice(0, 32).join("") || "?";
};

/// Mod and Patches, as the Spectate tab's box shows them (`kind` as sent:
/// the relay has no library to look packages up in).
function matchPackages(info) {
  const label = (m) => `${cleanName(m.name)} ${String(m.version ?? "").slice(0, 32)}`.trim();
  const isMod = (m) => m.kind === 1 || m.kind === "KIND_MOD";
  const mods = (info.mods ?? []).filter(isMod).map(label);
  const players = info.players ?? [];
  const perPlayer = players.some((p) => (p.mods ?? []).length > 0);
  const patches = perPlayer
    ? players.flatMap((p) => {
        const names = (p.mods ?? []).filter((m) => !isMod(m)).map(label);
        return names.length ? [`${cleanName(p.name)}: ${names.join(", ")}`] : [];
      })
    : (info.mods ?? []).filter((m) => !isMod(m)).map(label);
  return { mods, patches };
}

/// Everything a public match's page and embed show, from its MatchInfo.
export function describeMatch(info, startedAtMs) {
  const players = [0, 1].map((i) => {
    const p = info.players?.[i] ?? {};
    const form = Number.isInteger(p.noiseForm) && p.noiseForm >= 0 && p.noiseForm < NOISE_FORMS.length ? p.noiseForm : null;
    return {
      name: cleanName(p.name),
      noise: form == null ? null : NOISE_FORMS[form][0],
      form,
      firmwareColor: p.firmwareColor,
    };
  });
  const packages = matchPackages(info);
  const summary = [];
  if (packages.mods.length) summary.push(`Mod: ${packages.mods.join(", ")}`);
  if (packages.patches.length) summary.push(`Patches: ${packages.patches.join("; ")}`);
  return {
    title: `Watch ${players[0].name} vs ${players[1].name} in Sango`,
    players,
    mods: summary.length ? summary.join(" · ") : null,
    packages,
    startedAt: new Date(Number(startedAtMs) || Date.now()).toISOString(),
  };
}

/// The request handler for the pages host. `lookup(code)` gives a match's
/// the public list entry and its max HPs only when it is live and listed, else null
/// (the relay decides what is public). `portraitsDir` holds the game art
/// (never in the repo: made from the user's own ROM): the Noise portraits
/// and the banner's parts; `iconPath` Sango's own icon.
export function makePages({ baseUrl, portraitsDir, iconPath, lookup, lookupFinished = () => null, lookupList = () => [] }) {
  baseUrl = baseUrl.replace(/\/+$/, "");
  const banners = makeBanners(join(portraitsDir, "banner-parts.json"));
  const { render: liveCard, hudAtlas } = makeLiveCard({ portraitsDir, noiseForms: NOISE_FORMS, gameName: GAME_NAME, esc });
  /// The banner's address: everything it shows is in it (Discord fetches
  /// images later, maybe after the match ended), so it never looks a
  /// match up. Each HP box shows its player's max HP (the save's, the
  /// same all match long); none known yet: an empty box.
  const bannerUrl = (forms, hps) => {
    if (!banners.available()) return null;
    const hp = (h) => (Number.isInteger(h) && h > 0 ? String(Math.min(h, 9999)) : "x");
    return `${baseUrl}/banner/${forms.join("-")}-${hps.map(hp).join("-")}.png`;
  };
  const iconUrl = existsSync(iconPath) ? `${baseUrl}/icon.png` : null;

  /// What one link's page and embed say.
  function spectateView(code, { includeEmbed = true, human = false } = {}) {
    const m = lookup(code) ?? (human ? lookupFinished(code) : null);
    const pageUrl = `${baseUrl}/spectate/${code}`;
    const base = { kind: "spectate", code, pageUrl, appLink: `sango://spectate/${code}` };
    if (m == null) return {
      ...base, title: human ? "Match unavailable" : GENERIC_SPECTATE, embedTitle: GENERIC_SPECTATE,
      heading: human ? UNAVAILABLE_SPECTATE : GENERIC_SPECTATE, lines: [], images: [], published: new Date().toISOString(),
    };
    const d = describeMatch(m.info, m.startedAtMs);
    if (m.endedAtMs) return {
      ...base, title: ENDED_SPECTATE, embedTitle: GENERIC_SPECTATE, heading: ENDED_SPECTATE,
      players: d.players, packages: d.packages, lines: [], images: [], match: m,
    };
    const lines = [GAME_NAME];
    for (const p of d.players) {
      lines.push(p.noise ? `${p.name}: Noise: ${p.noise}` : p.name);
    }
    if (d.mods) lines.push(d.mods);
    // One banner (both portraits, HP boxes, VS); without the art, none.
    const banner = includeEmbed && bannerUrl(
      d.players.map((p) => p.form ?? 0),
      [0, 1].map((i) => m.maxHps?.[i]),
    );
    const images = banner ? [banner] : [];
    return { ...base, title: d.title, heading: ONGOING_SPECTATE, players: d.players, packages: d.packages, lines, images, published: d.startedAt, match: m };
  }
  function playView(code) {
    return {
      kind: "play",
      code,
      pageUrl: `${baseUrl}/play/${code}`,
      appLink: `sango://play/${code}`,
      title: GENERIC_PLAY,
      lines: [GAME_NAME, `Link code: ${code}`],
      images: [],
      published: new Date().toISOString(),
    };
  }

  function cardData(v, animated, idPrefix = "") {
    const data = { card: "" };
    if (!v.match) return data;
    const { match } = v;
    const elapsed = Math.max(0, Math.floor((Date.now() - match.startedAtMs) / 1000));
    data.card = liveCard(v, { ...match, rounds: match.info.rounds }, elapsed, animated, idPrefix);
    if (match.endedAtMs) data.endedAtMs = match.endedAtMs;
    else if (animated) {
      data.startedAtMs = match.startedAtMs;
      data.players = (match.live ?? []).map(({ hp, maxHp, noise, noiseBand, customScreen }) => ({
        hp, maxHp, noise, noiseBand, customScreen,
      }));
    }
    return data;
  }

  function publicCards(animated) {
    return lookupList().map((match) => {
      const { matchId: code, startedAtMs, endedAtMs } = match;
      const key = `${code}-${startedAtMs}`;
      const v = { ...describeMatch(match.info, startedAtMs), match };
      const data = cardData(v, animated, `${key}-`);
      const watch = endedAtMs ? 'aria-disabled="true"' : `href="sango://spectate/${code}"`;
      const copy = endedAtMs ? "disabled" : `data-copy-link="${esc(`${baseUrl}/spectate/${code}`)}"`;
      const actions = `<button class="copy-code" id="${key}-copy" type="button" aria-label="Copy the spectate link" data-tip="Copy the spectate link" ${copy}>${LINK_ICON}</button>
<a class="open" id="${key}-watch" ${watch}><canvas class="open-plate" aria-hidden="true" hidden></canvas>${PLAY_ICON}Open Sango</a>`;
      return { ...data, key, card: `<article class="matchup" data-state="${endedAtMs ? "ended" : "live"}">${data.card}${actions}</article>` };
    });
  }

  function activityJson(v) {
    const p = (s) => `<p>${s}</p>`;
    let content = p(`<strong>${esc(v.title)}</strong>`);
    if (v.kind === "spectate" && v.players) {
      content += p(esc(GAME_NAME));
      for (const pl of v.players) {
        content += p(`<strong>${esc(pl.name)}</strong>${pl.noise ? ` <code>Noise: ${esc(pl.noise)}</code>` : ""}`);
      }
      const mods = v.lines.slice(3);
      if (mods.length) content += p(esc(mods.join(" ")));
    } else if (v.kind === "play") {
      content += p(esc(GAME_NAME));
      content += p(`Link code: <code>${esc(v.code)}</code>`);
    }
    const doc = {
      "@context": ["https://www.w3.org/ns/activitystreams"],
      type: "Person",
      id: `${v.pageUrl}.json`,
      published: v.published,
      name: "Sango",
      preferredUsername: "",
      url: v.pageUrl,
      content,
      attachment: v.images.map((url) => ({ type: "Document", mediaType: "image/png", url, ...BANNER_SIZE })),
    };
    if (iconUrl) doc.icon = { type: "Image", mediaType: "image/png", url: iconUrl };
    return JSON.stringify(doc);
  }

  function page(v) {
    const nonce = randomBytes(16).toString("base64");
    const isList = v.kind === "spectate-list";
    const isSpectate = v.kind !== "play";
    const ended = Boolean(v.match?.endedAtMs);
    const unavailable = isSpectate && !isList && !v.match;
    const description = v.lines.join(" • ");
    const og = [
      ["og:title", v.embedTitle ?? v.title],
      ["og:url", v.pageUrl],
      ["og:site_name", "Sango"],
      ["og:type", "website"],
    ];
    if (description) og.push(["og:description", description]);
    if (v.images[0]) og.push(["og:image", v.images[0]], ["og:image:width", BANNER_SIZE.width], ["og:image:height", BANNER_SIZE.height]);
    const meta = og.map(([k, val]) => `<meta property="${k}" content="${esc(val)}">`).join("\n");
    const header = isSpectate
      ? `<header class="top-bar">${iconUrl ? `<img src="${esc(iconUrl)}" width="35" height="35" alt="Sango">` : ""}<a class="spectate-tab" href="/spectate/"${isList ? ' aria-current="page"' : ""}>${MONITOR_PLAY_ICON}Spectate</a><canvas id="brother-band" aria-hidden="true"></canvas></header>\n<canvas id="backdrop" aria-hidden="true"></canvas>`
      : "";
    // The cacheable HTML can show stable match information. The browser
    // loads current readings from the uncached card route.
    const open = `<a class="open" id="open" ${ended ? 'aria-disabled="true"' : `href="${esc(v.appLink)}"`}${isSpectate && v.match && !ended ? " data-auto-open" : ""}>${isSpectate ? `<canvas id="open-plate" aria-hidden="true" hidden></canvas>${PLAY_ICON}<span class="open-label">${ended ? "Watch" : "Open Sango"}</span>` : "Open in Sango"}</a>`;
    const heading = isList ? `<div class="match-list-heading"><h1>${RADIO_TOWER_ICON}${PUBLIC_LIST}</h1><button id="refresh-matches" class="copy-code" type="button" data-tip="Refresh the list" aria-label="Refresh the list">${REFRESH_ICON}</button></div>`
      : isSpectate
      ? `<h1 class="match-heading${v.players ? " ongoing" : ""}">${GAMEPAD_ICON}<span id="match-heading-text">${esc(v.heading)}</span></h1>`
      : `<h1>${esc(v.title)}</h1>`;
    const code = `<code id="code">${esc(v.code)}</code>`;
    const details = isList
      ? `<p id="match-list-note" class="match-list-note" role="status"${v.cards.length ? " hidden" : ""}>${EMPTY_LIST}</p><div id="public-match-grid">${v.cards.map(({ card }) => card).join("")}</div>`
      : isSpectate
      ? `<p id="match-unavailable" class="match-unavailable"${unavailable ? "" : " hidden"}>Private match links can still be opened in Sango.</p>
<div class="matchup"${ended ? ' data-state="ended"' : ""}><div id="match-card" data-live="/spectate/${v.code}/live">${v.players ? liveCard(v, ended ? { ...v.match, rounds: v.match.info.rounds } : undefined) : ""}</div>
${open}
<button id="copy" class="copy-code" type="button" data-tip="Copy the spectate link" data-tip-position="bottom"${ended ? " disabled" : ""}>${LINK_ICON}<span id="copy-label" aria-live="polite">Copy code</span></button></div>
<div class="code"><canvas id="code-plate" aria-hidden="true" hidden></canvas><input id="code" type="text" readonly aria-label="Spectate link" value="${esc(v.appLink)}" data-code="${esc(v.code)}"></div>`
      : `<p class="sub">${GAME_NAME}</p>\n\n${open}\n<div class="code">${code}<button id="copy" type="button">Copy code</button></div>`;
    const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(v.title)}</title>
${meta}
<meta name="theme-color" content="${THEME}">
${isList ? "" : `<link rel="alternate" type="application/activity+json" href="${esc(v.pageUrl)}.json">`}
${iconUrl ? `<link rel="icon" href="${esc(iconUrl)}" type="image/png">` : ""}
<style nonce="${nonce}">
${isSpectate ? SPECTATE_STYLE : `:root{color-scheme:dark}
body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0e1220;color:#e6e8ef;font:16px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:460px;width:calc(100% - 32px);padding:28px 24px;background:#171c2e;border:1px solid #2a3150;border-radius:14px;text-align:center}
h1{font-size:22px;margin:0 0 6px}
.sub{color:#9aa3bd;margin:0 0 18px;font-size:14px}
.players{display:flex;align-items:center;justify-content:center;gap:14px;margin:0 0 18px}
.player{display:flex;flex-direction:column;align-items:center;gap:2px;min-width:110px}
.banner{display:block;max-width:100%;height:auto;margin:0 auto 12px;image-rendering:pixelated}
.player span{color:#9aa3bd;font-size:13px}
.vs{font-weight:700;color:${THEME}}
a.open{display:block;padding:14px;border-radius:10px;background:${THEME};color:#1a1a1a;font-weight:700;font-size:18px;text-decoration:none}
a.open:hover{filter:brightness(1.08)}
.code{display:flex;gap:8px;margin:16px 0 0}
.code code{flex:1;padding:9px 10px;background:#0e1220;border:1px solid #2a3150;border-radius:8px;font:14px ui-monospace,Consolas,monospace;overflow-wrap:anywhere;text-align:left}
.code button{padding:0 14px;border-radius:8px;border:1px solid #2a3150;background:#232a44;color:#e6e8ef;font:inherit;cursor:pointer}
.get{margin:18px 0 0;color:#9aa3bd;font-size:14px}
.get a{color:${THEME}}`}
</style>
</head>
<body>${header ? `\n${header}` : ""}
<main${isList ? ' class="public-match-pane"' : ""}>
${heading}
${details}${isSpectate ? `\n<canvas id="match-sprites" aria-hidden="true" hidden></canvas>\n${SPECTATE_TEXT_FILTERS}` : ""}
${isList ? "" : `<p class="get">Don't have Sango? <a href="${GET_SANGO_URL}">Get it here</a>.</p>`}
</main>
${isSpectate ? '<div id="match-tooltip" class="match-tooltip" role="tooltip" hidden><span></span></div>\n' : ""}<script nonce="${nonce}">
${isSpectate ? "" : 'document.getElementById("copy").onclick=function(){var b=this;navigator.clipboard.writeText(document.getElementById("code").textContent).then(function(){b.textContent="Copied!";setTimeout(function(){b.textContent="Copy code"},1500)})};\nlocation.href=document.getElementById("open").href;'}
${isSpectate ? `const constellations = ${CONSTELLATIONS};\n${SPECTATE_SCRIPT}\n` : ""}</script>
</body>${isSpectate ? `\n${LUCIDE_NOTICE}` : ""}
</html>
`;
    const csp = `default-src 'none'; img-src 'self'${isSpectate ? " data:; connect-src 'self'; font-src 'self'" : ""}; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`;
    return { html, csp };
  }

  function notFound(res, head) {
    const body = `<!doctype html><meta charset="utf-8"><title>Not a Sango link</title><style>body{background:#0e1220;color:#e6e8ef;font:16px system-ui,sans-serif;text-align:center;padding:60px 16px}a{color:${THEME}}</style><h1>Not a Sango link</h1><p><a href="${GET_SANGO_URL}">Sango</a></p>`;
    res.writeHead(404, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "public, max-age=60",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'",
      "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : body);
  }

  function sendFile(res, head, path, type) {
    let size;
    try {
      size = statSync(path).size;
    } catch {
      return false;
    }
    res.writeHead(200, {
      "Content-Type": type,
      "Content-Length": size,
      "Cache-Control": "public, max-age=86400",
      "X-Content-Type-Options": "nosniff",
    });
    if (head) res.end();
    else createReadStream(path).pipe(res);
    return true;
  }

  function sendPage(res, head, view, cache) {
    const { html, csp } = page(view);
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": cache,
      "Content-Security-Policy": csp, "Referrer-Policy": "no-referrer", "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
  }

  function sendLiveJson(res, head, data) {
    res.writeHead(200, { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" });
    res.end(head ? undefined : JSON.stringify(data));
  }

  return function handle(req, res) {
    const head = req.method === "HEAD";
    if (req.method !== "GET" && !head) {
      res.writeHead(405, { Allow: "GET, HEAD", "Content-Type": "text/plain" }).end("method not allowed");
      return;
    }
    let url;
    let path;
    try {
      url = new URL(req.url ?? "/", "http://localhost");
      path = decodeURIComponent(url.pathname);
    } catch {
      return notFound(res, head);
    }
    if (path === "/" || path === "") {
      res.writeHead(302, { Location: GET_SANGO_URL, "Cache-Control": "public, max-age=300" }).end();
      return;
    }
    if (path === "/icon.png") {
      if (!sendFile(res, head, iconPath, "image/png")) notFound(res, head);
      return;
    }
    if (path === FONT_PATH) {
      if (!sendFile(res, head, SPECTATE_FONT, "font/ttf")) notFound(res, head);
      return;
    }
    // /banner/F1-F2-HP1-HP2.png: forms 0-11, HP 1-9999 or x (an empty box).
    const b = /^\/banner\/(\d{1,2})-(\d{1,2})-(\d{1,4}|x)-(\d{1,4}|x)\.png$/.exec(path);
    if (b) {
      const hp = (s) => (s === "x" ? null : Number(s));
      const png = banners.png([Number(b[1]), Number(b[2])], [hp(b[3]), hp(b[4])]);
      if (png == null) return notFound(res, head);
      res.writeHead(200, {
        "Content-Type": "image/png",
        "Content-Length": png.length,
        // The same address is always the same picture.
        "Cache-Control": "public, max-age=86400",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(head ? undefined : png);
      return;
    }
    const portrait = /^\/portraits\/([a-z]+\.png)$/.exec(path);
    if (portrait) {
      if (!PORTRAIT_FILES.has(portrait[1]) || !sendFile(res, head, join(portraitsDir, portrait[1]), "image/png")) notFound(res, head);
      return;
    }
    if (path === "/spectate" || path === "/spectate/") {
      return sendPage(res, head, { kind: "spectate-list", title: PUBLIC_LIST, pageUrl: `${baseUrl}/spectate/`, lines: [], images: [], cards: publicCards(false) }, "no-store");
    }
    if (path === "/spectate/matches.json") return sendLiveJson(res, head, { cards: publicCards(true) });

    const livePath = /^\/spectate\/([^/]+)\/live\/?$/.exec(path);
    if (livePath) {
      const code = livePath[1].toLowerCase();
      if (!MATCH_ID_RE.test(code)) return notFound(res, head);
      const v = spectateView(code, { includeEmbed: false, human: true });
      const animated = url.searchParams.get("animated") === "1";
      return sendLiveJson(res, head, { title: v.title, heading: v.heading, ...cardData(v, animated) });
    }
    if (path === "/spectate-hud.json") {
      const body = hudAtlas();
      if (!body) return notFound(res, head);
      res.writeHead(200, { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "public, max-age=300", "X-Content-Type-Options": "nosniff" });
      res.end(head ? undefined : body);
      return;
    }
    // /spectate/CODE, /spectate/CODE.json, /play/CODE, /play/CODE.json
    // (a trailing slash allowed on the page). Codes as typed, any case.
    const m = /^\/(spectate|play)\/([^/]+?)(\.json)?\/?$/.exec(path);
    if (m == null) return notFound(res, head);
    const code = m[2].toLowerCase();
    const valid = m[1] === "spectate" ? MATCH_ID_RE.test(code) : LINK_CODE_RE.test(code);
    if (!valid) return notFound(res, head);
    const v = m[1] === "spectate" ? spectateView(code, { human: !m[3] }) : playView(code);
    // Short: an embed may be fetched again a little later, and a match
    // can be taken out of the list while it runs.
    const cache = "public, max-age=60";
    if (m[3]) {
      const body = activityJson(v);
      res.writeHead(200, {
        "Content-Type": "application/activity+json; charset=utf-8",
        "Cache-Control": cache,
        "Access-Control-Allow-Origin": "*",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(head ? undefined : body);
      return;
    }
    sendPage(res, head, v, v.match?.endedAtMs ? "no-store" : cache);
  };
}

/// Whether a request is for the pages host (`Host` without its port).
export function isPagesHost(req, pagesHost) {
  const host = String(req.headers.host ?? "").toLowerCase().replace(/:\d+$/, "");
  return host === pagesHost.toLowerCase();
}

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

import { createReadStream, existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import * as lucide from "./lucide.mjs";
import { randomBytes } from "node:crypto";
import { inflateRawSync } from "node:zlib";
import { PICTURE_H, PICTURE_STYLE, PICTURE_W, croppedLogo, endKey, endOf, makeBanners, paddedLogo, parseEndKey } from "./banner.mjs";
import { makeLiveCard } from "./live-card.mjs";
import { SAMPLE_PLAY, SAMPLE_UNKNOWN, sampleMatches } from "./samples.mjs";
import { CLOCK_FADING_ICON, GAMEPAD_ICON, HOUSE_ICON, LINK_ICON, LUCIDE_NOTICE, MONITOR_PLAY_ICON, PLAY_ICON, RADIO_TOWER_ICON, REFRESH_ICON } from "./lucide.mjs";

/// Match codes (as server.mjs): 26 characters of lowercase base32.
const MATCH_ID_RE = /^[a-z2-7]{26}$/;
/// Link codes as the Play tab takes them: letters, digits and '-',
/// lowercased, at most 24 characters (no '/' direct commands).
const LINK_CODE_RE = /^[a-z0-9-]{1,24}$/;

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
const BANNER_SIZE = { width: PICTURE_W, height: PICTURE_H };

const GAME_NAME = "Mega Man Star Force 3";
const ONGOING_SPECTATE = "Match ongoing";
const ENDED_SPECTATE = "Match ended";
const UNAVAILABLE_SPECTATE = "This match doesn’t exist or has expired.";
/// The unavailable match's embed (owner's words, 2026-12-12).
const UNAVAILABLE_LABEL = "Expired or doesn’t exist";
const UNAVAILABLE_EMBED = "This match has expired or never existed.";
/// Under an expired or unknown match's line (owner's words, 2026-12-11).
const EXPIRED_NOTE = "This match’s details are no longer available, they have either expired or a match on this link never existed.";
const MISSING_NOTE = "There’s nothing at this address. The matches being played right now are on the Spectate page.";
const PUBLIC_LIST = "Public live matches";
const EMPTY_LIST = "No public matches right now. Hidden matches can still be watched with their link.";
/// A play link's embed (owner's words, 2026-12-12).
const GENERIC_PLAY = "Match search";
const PLAY_LINE = "Start searching for a match on Sango!";
const GET_SANGO_URL = "https://f-00.xyz";
/// The main page's drafts (sendLanding).
const LANDING_DIR = fileURLToPath(new URL("./landing/", import.meta.url));
const LICENSES_PATH = fileURLToPath(new URL("./licenses.html", import.meta.url));
const THEME = "#fbd300";
const LINK_STYLE = readFileSync(new URL("./spectate.css", import.meta.url), "utf8").trim();
const LINK_SCRIPT = readFileSync(new URL("./spectate.js", import.meta.url), "utf8").trim();
const SPECTATE_HUD_SCRIPT = readFileSync(new URL("./spectate-hud.js", import.meta.url), "utf8").trim();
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
const SPECTATE_FONT = existsSync(DEPLOYED_FONT) ? DEPLOYED_FONT : new URL(`../../crates/sango${FONT_PATH}`, import.meta.url);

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

/// Mod and Patches, as the Spectate tab's box shows them (`kind` and
/// `title` as sent:
/// the relay has no library to look packages up in).
function matchPackages(info) {
  // The package's title (Sango 0.9.4-44 and later send it), else its id.
  const title = (m) => [...String(m.title ?? "")].filter((c) => isPrintable(c.codePointAt(0))).join("").trim();
  const label = (m) => `${[...title(m)].slice(0, 64).join("") || cleanName(m.name)} ${String(m.version ?? "").slice(0, 32)}`.trim();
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
    };
  });
  const packages = matchPackages(info);
  return {
    title: `Watch ${players[0].name} vs ${players[1].name} in Sango`,
    players,
    // Embeds name only the Mod, which both players need; Patches are each
    // player's own (the page keeps them in a tooltip).
    mods: packages.mods.length ? `Mod: ${packages.mods.join(", ")}` : null,
    packages,
    startedAt: new Date(Number(startedAtMs) || Date.now()).toISOString(),
  };
}

/// Discord shows a page's embed from a Mastodon status when the page links
/// one (`/users/NAME/statuses/ID`, then `/api/v1/statuses/ID` on the same
/// host; the ID must be digits). The link's kind and code, as digits: 1
/// (spectate) or 2 (play), then two digits per character.
const STATUS_CHARS = "abcdefghijklmnopqrstuvwxyz0123456789-";
const STATUS_KINDS = ["spectate", "play"];
export function statusId(kind, code) {
  return String(STATUS_KINDS.indexOf(kind) + 1) + [...code].map((c) => String(STATUS_CHARS.indexOf(c)).padStart(2, "0")).join("");
}
export function parseStatusId(id) {
  const m = /^([12])((?:\d\d){1,100})$/.exec(id);
  if (m == null) return null;
  const code = m[2].match(/\d\d/g).map((d) => STATUS_CHARS[Number(d)] ?? "?").join("");
  const kind = STATUS_KINDS[Number(m[1]) - 1];
  const valid = kind === "spectate" ? MATCH_ID_RE.test(code) : LINK_CODE_RE.test(code);
  return valid ? { kind, code } : null;
}

/// Text for Discord markdown: the marks that would format it escaped.
const md = (s) => String(s).replace(/[\\*_~`|[\]()<>#]/g, "\\$&").replace(/^[-+]/, "\\$&");
/// A player's name inside the embed's bold line: every Markdown mark
/// escaped, and also `:` (emoji names), `@` (mentions), `/` (links,
/// `https://` written in a name) and `.`, so nothing in a name can end
/// the bold, make a link, an emoji or a mention. Names never hold line
/// breaks (`cleanName`).
const mdName = (s) => md(s).replace(/[:@/.]/g, "\\$&");
/// The public match list's link preview (Discord embed and Open Graph),
/// the owner's words (2026-12-16). `live`: the public matches on now.
const LIST_EMBED = {
  title: "Live matches list!",
  emoji: "🌐",
  label: "Matches being played right now:",
  lines: (live) => [`Matches being played right now: ${live}`, "Explore the list of matches on Sango!"],
  button: "Explore the list",
};

/// Discord's cap on a component embed's JSON.
const COMPONENT_EMBED_MAX_BYTES = 3000;
const ACCENT = parseInt(THEME.slice(1), 16);

/// The newest release's version for the main page's download button,
/// from GitHub (drafts and prereleases left out), without the tag's "v".
/// Asked again at most every 10 minutes; while GitHub can't be reached
/// the last one it gave stays, and before it ever answers the page's own.
const LATEST_RELEASE_URL = "https://api.github.com/repos/sangosf/sango/releases/latest";
const LATEST_RELEASE_EVERY_MS = 10 * 60 * 1000;
const latestRelease = { version: null, askedAt: -Infinity, asking: null };
function askLatestRelease() {
  latestRelease.askedAt = Date.now();
  latestRelease.asking = fetch(LATEST_RELEASE_URL, {
    headers: { Accept: "application/vnd.github+json", "User-Agent": "sango-pages" },
    signal: AbortSignal.timeout(4000),
  })
    .then((r) => (r.ok ? r.json() : null))
    .then((j) => {
      const v = typeof j?.tag_name === "string" ? j.tag_name.trim().replace(/^v/i, "") : "";
      if (/^\d+(\.\d+)*([-+][0-9A-Za-z.-]+)?$/.test(v)) latestRelease.version = v;
    })
    .catch(() => {})
    .finally(() => { latestRelease.asking = null; });
  return latestRelease.asking;
}
/// The version to show now. Only the very first page waits for GitHub
/// (up to 4 s); after that a stale one is shown while a new ask runs.
async function latestVersion() {
  if (!latestRelease.asking && Date.now() - latestRelease.askedAt >= LATEST_RELEASE_EVERY_MS) askLatestRelease();
  if (latestRelease.version === null && latestRelease.asking) await latestRelease.asking;
  return latestRelease.version;
}
/// The request handler for the pages host. `lookup(code)` gives a match's
/// the public list entry and its max HPs only when it is live and listed, else null
/// (the relay decides what is public). `portraitsDir` holds the game art
/// (never in the repo: made from the user's own ROM): the Noise portraits
/// and the banner's parts; `iconPath` Sango's own icon.
export function makePages({ baseUrl, portraitsDir, shotsDir = null, modsDir = null, ogCardPath = null, iconPath, lookup, lookupFinished = () => null, lookupList = () => [] }) {
  baseUrl = baseUrl.replace(/\/+$/, "");
  // The page previews' made-up matches (samples.mjs), found by their own
  // codes before the real ones.
  const sample = (code) => sampleMatches().find((s) => s.match.matchId === code)?.match;
  const realLookup = lookup;
  const realFinished = lookupFinished;
  lookup = (code) => { const s = sample(code); return s ? (s.endedAtMs ? null : s) : realLookup(code); };
  lookupFinished = (code) => { const s = sample(code); return s ? (s.endedAtMs ? s : null) : realFinished(code); };
  /// The list's matches: the real ones, or with ?sample=1 the samples
  /// (?sample=empty: none).
  const listFor = (params) => {
    const which = params.get("sample");
    if (which === "1") return sampleMatches().map((s) => s.match);
    if (which === "empty") return [];
    return lookupList();
  };
  const banners = makeBanners(join(portraitsDir, "banner-parts.json"),
    { hudPath: join(portraitsDir, "live-hud.json"), iconPath, gameName: GAME_NAME });
  const { render: liveCard, hudAtlas } = makeLiveCard({ portraitsDir, noiseForms: NOISE_FORMS, gameName: GAME_NAME, esc });
  /// The banner's address: everything it shows is in it (Discord fetches
  /// images later, maybe after the match ended), so it never looks a
  /// match up. Each HP box shows its player's max HP (the save's, the
  /// same all match long); none known yet: an empty box. The names go in
  /// the query (`p1`, `p2`), as the pages show them, with the picture's
  /// style (`s`), so a new look gets a new address.
  const bannerUrl = (forms, hps, names, mods, end = null, score = null) => {
    if (!banners.available()) return null;
    const hp = (h) => (Number.isInteger(h) && h > 0 ? String(Math.min(h, 9999)) : "x");
    const q = new URLSearchParams({ p1: names[0], p2: names[1], ...(mods ? { m: mods } : {}), ...(end ? { e: endKey(end) } : {}),
      ...(score ? { sc: score.join("-") } : {}), s: PICTURE_STYLE });
    return `${baseUrl}/banner/${forms.join("-")}-${hps.map(hp).join("-")}.png?${q}`;
  };
  const iconUrl = existsSync(iconPath) ? `${baseUrl}/icon.png` : null;
  /// The embed's thumbnail: the logo alone (no transparent border), at
  /// twice the icon's size, centred in a square it fills 3/4 of: Discord
  /// crops thumbnails square (owner's pick from the test page, 2026-12-11;
  /// a 64x32 picture didn't make the embed shorter). The settings are in
  /// the address: a new look, a new address (Discord keeps pictures).
  const LOGO_FILL = 0.5;
  const LOGO_W = 256;
  const LOGO_H = 256;
  const embedLogo = paddedLogo(iconPath, LOGO_FILL, LOGO_W, LOGO_H);
  const embedLogoUrl = embedLogo ? `${baseUrl}/embed-logo.png?crop=1&x=2&sq=1&f=0.75` : iconUrl;
  /// Other logo pictures for the embed test page: `w`, `h` (8-512) and
  /// `f` (0.05-1, the logo's share of the shorter side), made on demand.
  const logoCache = new Map();
  function logoPicture(params) {
    const num = (k, lo, hi, d) => {
      const n = Number(params.get(k));
      return params.has(k) && Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : d;
    };
    let w = LOGO_W;
    let h = LOGO_H;
    const s = /^(\d{1,3})x(\d{1,3})$/.exec(params.get("s") ?? "");
    if (s) [w, h] = [Number(s[1]), Number(s[2])];
    w = Math.round(num("w", 8, 512, Math.min(512, Math.max(8, w))));
    h = Math.round(num("h", 8, 512, Math.min(512, Math.max(8, h))));
    const f = Math.round(num("f", 0.05, 1, LOGO_FILL) * 100) / 100;
    // crop=1: the logo alone, no border, x = 1-4 times the icon's pixels.
    if (params.get("crop") === "1") {
      const x = Math.round(num("x", 1, 4, 1));
      const square = params.get("sq") === "1";
      const fill = square ? Math.round(num("f", 0.05, 1, 1) * 100) / 100 : 1;
      const align = square && ["l", "r"].includes(params.get("a")) ? params.get("a") : "";
      const key = `crop@${x}${square ? `sq${fill}${align}` : ""}`;
      if (!logoCache.has(key)) logoCache.set(key, croppedLogo(iconPath, x, square, fill, align));
      return logoCache.get(key);
    }
    const key = `${w}x${h}@${f}`;
    let png = logoCache.get(key);
    if (png === undefined) {
      png = paddedLogo(iconPath, f, w, h);
      if (logoCache.size >= 64) logoCache.delete(logoCache.keys().next().value);
      logoCache.set(key, png);
    }
    return png;
  }

  /// The rounds won to show under VS (as the Spectate tab): a match of
  /// more than one round, live or ended by a disconnect or an error
  /// (otherwise an ended one's score is its banner); else null.
  const vsScore = (m) => {
    const w = m.roundsWon ?? [];
    const show = (m.info?.rounds ?? 1) > 1 && w.length === 2 && (!m.endedAtMs || m.disconnected || m.error);
    return show ? w.map((n) => Math.min(99, Math.max(0, n | 0))) : null;
  };

  /// How an ended match ended, in words: `text` plain, `md` for Discord.
  function endedResult(m, names) {
    const [a, b] = m.roundsWon ?? [];
    const rounds = m.info?.rounds ?? 1;
    if (m.error) return { text: "The match ended with an error.", md: "The match ended with an error." };
    if (m.disconnected === 1 || m.disconnected === 2) {
      const who = names[m.disconnected - 1];
      return { text: `${who} disconnected.`, md: `${mdName(who)} disconnected.` };
    }
    if (m.disconnected) return { text: "A player disconnected.", md: "A player disconnected." };
    if (b == null) return { text: "The match has ended.", md: "The match has ended." };
    if (a === b) return { text: "It's a draw!", md: "It's a draw!" };
    const w = a > b ? 0 : 1;
    const score = rounds > 1 ? ` ${Math.max(a, b)}-${Math.min(a, b)}` : "";
    return { text: `${names[w]} won${score}!`, md: `${mdName(names[w])} won${score}!` };
  }

  /// What one link's page and embed say.
  function spectateView(code, { includeEmbed = true } = {}) {
    // An ended match too, while it is kept (the list's rule): its page
    // and embed show how it ended.
    const m = lookup(code) ?? lookupFinished(code);
    const pageUrl = `${baseUrl}/spectate/${code}`;
    const base = { kind: "spectate", code, pageUrl, appLink: `sango://spectate/${code}` };
    if (m == null) return {
      ...base, title: "Match unavailable", embedTitle: "Match unavailable", embedLine: UNAVAILABLE_EMBED,
      heading: UNAVAILABLE_SPECTATE, lines: [UNAVAILABLE_SPECTATE], images: [], published: new Date().toISOString(),
    };
    const d = describeMatch(m.info, m.startedAtMs);
    if (m.endedAtMs) {
      const result = endedResult(m, d.players.map((p) => p.name));
      const banner = includeEmbed && bannerUrl(
        d.players.map((p) => p.form ?? 0),
        [0, 1].map((i) => m.live?.[i]?.maxHp || null),
        d.players.map((p) => p.name),
        d.packages.mods.join(", "),
        endOf(m),
        vsScore(m),
      );
      return {
        ...base, title: ENDED_SPECTATE, heading: ENDED_SPECTATE, result,
        players: d.players, packages: d.packages, mods: d.mods, lines: [GAME_NAME, result.text], images: banner ? [banner] : [],
        published: new Date(m.endedAtMs).toISOString(), match: m,
      };
    }
    const lines = [GAME_NAME];
    for (const p of d.players) {
      lines.push(p.noise ? `${p.name}: Noise: ${p.noise}` : p.name);
    }
    if (d.mods) lines.push(d.mods);
    // One banner (both portraits, HP boxes, VS); without the art, none.
    const banner = includeEmbed && bannerUrl(
      d.players.map((p) => p.form ?? 0),
      [0, 1].map((i) => m.maxHps?.[i]),
      d.players.map((p) => p.name),
      d.packages.mods.join(", "),
      null,
      vsScore(m),
    );
    const images = banner ? [banner] : [];
    return { ...base, title: d.title, heading: ONGOING_SPECTATE, players: d.players, packages: d.packages, mods: d.mods, lines, images, published: d.startedAt, match: m };
  }
  function playView(code) {
    return {
      kind: "play",
      code,
      pageUrl: `${baseUrl}/play/${code}`,
      appLink: `sango://play/${code}`,
      title: GENERIC_PLAY,
      embedTitle: GENERIC_PLAY,
      heading: "Match code",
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

  function publicCards(animated, list = lookupList()) {
    return list.map((match) => {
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

  /// The heading an embed shows: "Match ongoing", "Match search", or the
  /// generic line when the match isn't public.
  const embedHeading = (v) => v.embedTitle ?? v.heading;
  const host = new URL(baseUrl).host;

  /// What Discord reads for the embed as a Mastodon status (the pattern
  /// FixupX uses): "HEADING (@HOST)" on top, then the lines, then the
  /// banner. Lines are joined with <br> (a <p> each leaves a blank line).
  function mastodonStatus(v) {
    const lines = [];
    if (v.kind === "spectate" && v.players && !v.match?.endedAtMs) {
      for (const pl of v.players) lines.push(`<b>${esc(pl.name)}</b>${pl.noise ? ` <code>Noise: ${esc(pl.noise)}</code>` : ""}`);
      lines.push(esc(GAME_NAME));
      if (v.mods) lines.push(esc(v.mods));
    } else if (v.kind === "spectate" && v.players) {
      lines.push(`<b>${v.players.map((pl) => esc(pl.name)).join(" vs ")}</b>`, esc(v.result.text), esc(GAME_NAME));
    } else if (v.kind === "spectate") {
      lines.push(`<b>${esc(UNAVAILABLE_LABEL)}</b>`, esc(v.embedLine ?? ""));
    } else if (v.kind === "play") {
      lines.push(`<b>Link code:</b> <code>${esc(v.code)}</code>`, esc(PLAY_LINE));
    }
    const created = "2026-11-30T00:00:00.000Z";
    return JSON.stringify({
      id: statusId(v.kind, v.code),
      url: v.pageUrl,
      uri: v.pageUrl,
      created_at: v.published,
      edited_at: null,
      reblog: null,
      in_reply_to_id: null,
      in_reply_to_account_id: null,
      language: "en",
      content: lines.length ? `<p>${lines.join("<br>")}</p>` : "",
      spoiler_text: "",
      visibility: "public",
      application: { name: "Sango", website: null },
      media_attachments: v.images.map((url, i) => ({
        id: String(i + 1),
        type: "image",
        url,
        preview_url: url,
        remote_url: null,
        preview_remote_url: null,
        text_url: null,
        description: null,
        blurhash: null,
        meta: { original: { ...BANNER_SIZE, size: `${BANNER_SIZE.width}x${BANNER_SIZE.height}`, aspect: BANNER_SIZE.width / BANNER_SIZE.height } },
      })),
      account: {
        id: "1",
        display_name: embedHeading(v),
        username: "sango",
        acct: host,
        url: baseUrl,
        uri: baseUrl,
        created_at: created,
        locked: false,
        bot: false,
        discoverable: true,
        indexable: false,
        group: false,
        avatar: iconUrl ?? "",
        avatar_static: iconUrl ?? "",
        header: "",
        header_static: "",
        followers_count: 0,
        following_count: 0,
        statuses_count: 0,
        hide_collections: false,
        noindex: false,
        emojis: [],
        roles: [],
        fields: [],
      },
      mentions: [],
      tags: [],
      emojis: [],
      card: null,
      poll: null,
    });
  }

  /// Discord's component embed (developers/link-previews/component-embeds
  /// in discord-api-docs): one Container of message components, shown in
  /// place of the preview where Discord supports it. Null when it would
  /// pass Discord's size cap (the Mastodon status and Open Graph remain).
  /// The Discord component embed, the owner's sample of 2026-12-10: a
  /// header with a line under it and Sango's logo beside them, the banner,
  /// and the link button. `deco` (the page's ?embed=deco, a test) adds the
  /// sample's grey 3号 buttons either side, which aren't link buttons.
  function componentEmbed(v, deco = false) {
    const text = (content) => ({ type: 10, content });
    const header = (content) => (iconUrl
      ? { type: 9, components: [text(content)], accessory: { type: 11, media: { url: embedLogoUrl }, description: "Sango" } }
      : text(content));
    const parts = [];
    const vs = () => `**${v.players.map((pl) => mdName(pl.name)).join(" vs ")}**`;
    if (v.kind === "spectate-list") {
      // The public list (2026-12-16): the matches' layout, its own words.
      // The count as the play link's code: bold label, the number as code.
      const [, line] = LIST_EMBED.lines(0);
      parts.push(header(`# ${LIST_EMBED.emoji} ${LIST_EMBED.title}\n**${LIST_EMBED.label}** \`${v.liveCount ?? 0}\`\n${line}`));
    } else if (v.kind === "spectate" && v.players && !v.match?.endedAtMs) {
      // The owner's layout from the embed test page (2026-12-11).
      parts.push(header(`# 🌠 Match ongoing!\n${vs()}\nCurrently being played on Sango!`));
    } else if (v.kind === "spectate" && v.players) {
      // Ended, kept as long as the list keeps it: the owner's words
      // (2026-12-11); the banner shows the result.
      parts.push(header(`# 🌠 Match ended!\n${vs()}\nThis match on Sango has concluded!`));
    } else if (v.kind === "play") {
      // The owner's layout (2026-12-12): the code on its own line.
      parts.push(header(`# 🔍 Match search!\n**Link code:** \`${v.code}\`\n${PLAY_LINE}`));
    } else {
      // Nothing known about it: the play link's look, its own words.
      // The owner's layout (2026-12-12).
      parts.push(header(`# 🕓 ${md(embedHeading(v))}\n**${md(UNAVAILABLE_LABEL)}**\n${md(v.embedLine ?? "")}`));
    }
    if (v.players && v.images[0]) parts.push({ type: 12, items: [{ media: { url: v.images[0] }, description: v.players.map((pl) => pl.name).join(" vs ") }] });
    const label = v.kind === "play" ? "Search on Sango" : v.kind === "spectate-list" ? LIST_EMBED.button : "Watch on Sango";
    const emoji = v.kind === "play" ? "🔍" : v.kind === "spectate-list" ? LIST_EMBED.emoji : "📡";
    const open = { type: 2, style: 5, url: v.pageUrl, label, emoji: { name: emoji } };
    // An ended match can't be watched: its button greyed out (owner,
    // 2026-12-11).
    // Nor can one that's unavailable (owner, 2026-12-12).
    if (v.match?.endedAtMs || (v.kind === "spectate" && !v.players)) open.disabled = true;
    const side = (n) => ({ type: 2, style: 2, label: "3号", custom_id: `sango-deco-${n}`, disabled: true });
    parts.push({ type: 1, components: deco ? [side(1), open, side(2)] : [open] });
    const json = JSON.stringify({ component: { type: 17, accent_color: ACCENT, components: parts } })
      .replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026");
    return Buffer.byteLength(json) <= COMPONENT_EMBED_MAX_BYTES ? json : null;
  }

  /// The words other apps' previews show (Open Graph): the Discord
  /// embed's, its header as the title and its two lines as the
  /// description. The list and the 404 keep their plain ones.
  function ogText(v) {
    if (v.kind === "spectate-list") return { title: `${LIST_EMBED.emoji} ${LIST_EMBED.title}`, lines: LIST_EMBED.lines(v.liveCount ?? 0) };
    const vs = () => v.players.map((pl) => pl.name).join(" vs ");
    if (v.kind === "spectate" && v.players && !v.match?.endedAtMs) {
      return { title: "🌠 Match ongoing!", lines: [vs(), "Currently being played on Sango!"] };
    }
    if (v.kind === "spectate" && v.players) {
      return { title: "🌠 Match ended!", lines: [vs(), "This match on Sango has concluded!"] };
    }
    if (v.kind === "play") return { title: "🔍 Match search!", lines: [`Link code: ${v.code}`, PLAY_LINE] };
    return { title: `🕓 ${embedHeading(v)}`, lines: [UNAVAILABLE_LABEL, v.embedLine ?? ""].filter(Boolean) };
  }

  function page(v) {
    const nonce = randomBytes(16).toString("base64");
    const isList = v.kind === "spectate-list";
    const isPlay = v.kind === "play";
    // A page that isn't one (the 404): the site's look, pointing to the list.
    const isMissing = v.kind === "missing";
    const ended = Boolean(v.match?.endedAtMs);
    const unavailable = !isPlay && !isList && !isMissing && !v.match;
    const words = isMissing ? { title: embedHeading(v), lines: v.lines } : ogText(v);
    // The embed's two lines joined by " - " (owner, 2026-12-16: WhatsApp
    // drops a line break with no space); the list and the 404 keep " • ".
    const description = words.lines.join(isMissing ? " • " : " - ");
    const og = [
      ["og:title", words.title],
      ["og:url", v.pageUrl],
      ["og:site_name", "Sango"],
      ["og:type", "website"],
    ];
    if (description) og.push(["og:description", description]);
    // Open Graph's copy is solid (c=1, see banner.mjs); Discord
    // reads the component embed and the Mastodon status, which keep the
    // smooth one.
    if (v.images[0]) og.push(["og:image", `${v.images[0]}&c=1`], ["og:image:width", BANNER_SIZE.width], ["og:image:height", BANNER_SIZE.height]);
    let meta = og.map(([k, val]) => `<meta property="${k}" content="${esc(val)}">`).join("\n");
    // The large picture under the text, as the Mastodon embed shows it.
    if (v.images[0]) meta += `\n<meta name="twitter:card" content="summary_large_image">`;
    const component = isMissing ? null : componentEmbed(v, v.deco);
    // Home (the main page) first, as on the main page itself.
    const tab = `<a class="spectate-tab" href="/">${HOUSE_ICON}Home</a>` + (isPlay
      ? `<a class="spectate-tab" href="${esc(v.pageUrl)}" aria-current="page">${GAMEPAD_ICON}Play</a>`
      : `<a class="spectate-tab" href="/spectate/"${isList ? ' aria-current="page"' : ""}>${MONITOR_PLAY_ICON}Spectate</a>`);
    const header = `<header class="top-bar">${iconUrl ? `<img src="${esc(iconUrl)}" width="35" height="35" alt="Sango">` : ""}${tab}<canvas id="brother-band" aria-hidden="true"></canvas></header>
<canvas id="backdrop" aria-hidden="true"></canvas>`;
    // The cacheable HTML can show stable match information. The browser
    // loads current readings from the uncached card route.
    const open = `<a class="open" id="open" ${ended ? 'aria-disabled="true"' : `href="${esc(v.appLink)}"`}${isPlay || (v.match && !ended) ? " data-auto-open" : ""}><canvas id="open-plate" aria-hidden="true" hidden></canvas>${PLAY_ICON}<span class="open-label">${ended ? "Watch" : "Open Sango"}</span></a>`;
    const heading = isList ? `<div class="match-list-heading"><h1>${RADIO_TOWER_ICON}${PUBLIC_LIST}</h1><button id="refresh-matches" class="copy-code" type="button" data-tip="Refresh the list" aria-label="Refresh the list">${REFRESH_ICON}</button></div>`
      : `<h1 class="match-heading${v.players ? " ongoing" : isPlay ? " play-heading" : " expired-heading"}">${isPlay ? LINK_ICON : unavailable ? CLOCK_FADING_ICON : isMissing ? "" : GAMEPAD_ICON}<span id="match-heading-text">${esc(v.heading)}</span></h1>`;
    const notice = isPlay
      ? `<p class="play-note">Clicking on the "Open Sango" button will start searching for an opponent on this code.</p>\n`
      : `<p id="match-unavailable" class="match-unavailable"${unavailable ? "" : " hidden"}>${esc(EXPIRED_NOTE)}</p>\n`;
    const matchCard = isPlay ? "" : `<div id="match-card" data-live="/spectate/${v.code}/live">${v.players ? liveCard(v, ended ? { ...v.match, rounds: v.match.info.rounds } : undefined) : ""}</div>`;
    const details = isMissing
      ? `<p class="match-unavailable">${esc(MISSING_NOTE)}</p>
<div class="matchup"><a class="open" id="open" href="/spectate/"><canvas id="open-plate" aria-hidden="true" hidden></canvas>${MONITOR_PLAY_ICON}<span class="open-label">Go to Spectate</span></a></div>`
      : isList
      ? `<p id="match-list-note" class="match-list-note" role="status"${v.cards.length ? " hidden" : ""}>${EMPTY_LIST}</p><div id="public-match-grid">${v.cards.map(({ card }) => card).join("")}</div>`
      : `${notice}<div class="matchup"${ended ? ' data-state="ended"' : ""}>${matchCard}
${open}
<button id="copy" class="copy-code" type="button" data-tip="${isPlay ? "Copy code" : "Copy the spectate link"}" data-tip-position="bottom"${ended ? " disabled" : ""}>${LINK_ICON}<span id="copy-label" aria-live="polite">Copy code</span></button></div>
<div class="code"><canvas id="code-plate" aria-hidden="true" hidden></canvas><input id="code" type="text" readonly aria-label="${isPlay ? "Match code" : "Spectate link"}" value="${esc(isPlay ? v.code : v.appLink)}" data-code="${esc(v.code)}"></div>`;
    const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(isPlay ? v.heading : v.title)}</title>
${meta}
<meta name="theme-color" content="${THEME}">
${isList || isMissing ? "" : `<link href="${esc(`${baseUrl}/users/sango/statuses/${statusId(v.kind, v.code)}`)}" rel="alternate" type="application/activity+json">`}
${component ? `<script id="discord:component-embed" type="application/json">${component}</script>` : ""}
${iconUrl ? `<link rel="icon" href="${esc(iconUrl)}" type="image/png">` : ""}
<style nonce="${nonce}">
${LINK_STYLE}
</style>
</head>
<body>
${header}
<main${isList ? ' class="public-match-pane"' : ""}>
${heading}
${details}${isPlay || isMissing ? "" : '\n<canvas id="match-sprites" aria-hidden="true" hidden></canvas>'}
${SPECTATE_TEXT_FILTERS}
${isList ? "" : `<p class="get">Don't have Sango? <a href="/">Get it here</a></p>`}
</main>
<div id="match-tooltip" class="match-tooltip" role="tooltip" hidden><span></span></div>
<script nonce="${nonce}">
const constellations = ${CONSTELLATIONS};
${isPlay || isMissing ? "" : `${SPECTATE_HUD_SCRIPT}\n`}${LINK_SCRIPT}
</script>
</body>
${LUCIDE_NOTICE}
</html>
`;
    const csp = `default-src 'none'; img-src 'self'${isPlay || isMissing ? "" : " data:; connect-src 'self'"}; font-src 'self'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`;
    return { html, csp };
  }

  function notFound(res, head) {
    const { html, csp } = page({
      kind: "missing", title: "Not a Sango link", heading: "Not a Sango link", pageUrl: `${baseUrl}/`, lines: [], images: [],
    });
    res.writeHead(404, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "public, max-age=60",
      "Content-Security-Policy": csp, "Referrer-Policy": "no-referrer",
      "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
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

  /// Sango's main mod list and its packages (/mods/index.json and
  /// /mods/<name>-<version>.sangomod), as plain files from `modsDir`.
  /// Sango asks for the list every 15 minutes with If-None-Match, so the
  /// list gets an ETag and a short cache. A published package version
  /// never changes, so packages are cached for good.
  function sendModFile(res, head, req, name) {
    const isList = name === "index.json";
    let st;
    try {
      st = statSync(join(modsDir, name));
    } catch {
      return false;
    }
    if (!st.isFile()) return false;
    const etag = `"${st.size.toString(16)}-${Math.floor(st.mtimeMs).toString(16)}"`;
    const headers = {
      "Content-Type": isList ? "application/json" : "application/zip",
      "Cache-Control": isList ? "public, max-age=60" : "public, max-age=31536000, immutable",
      ETag: etag,
      "X-Content-Type-Options": "nosniff",
    };
    if (req.headers["if-none-match"] === etag) {
      res.writeHead(304, headers).end();
      return true;
    }
    res.writeHead(200, { ...headers, "Content-Length": st.size });
    if (head) res.end();
    else createReadStream(join(modsDir, name)).pipe(res);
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

  /// The embed's status JSON. Short cache: an embed may be fetched again
  /// a little later, and a match can be taken out of the list while it runs.
  function sendStatus(res, head, v) {
    const body = mastodonStatus(v);
    res.writeHead(200, {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "public, max-age=60",
      "Access-Control-Allow-Origin": "*",
      "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : body);
  }

  /// The embed test: a page whose Discord embed is whatever JSON the
  /// link carries (deflated, base64url), so the embed can be tried
  /// without a match or a deploy. Every change is a new link, which
  /// Discord has not cached yet.
  function sampleEmbed() {
    const names = ["F-00", "F-00"];
    const v = {
      kind: "spectate", code: "sample", pageUrl: `${baseUrl}/spectate/`, heading: ONGOING_SPECTATE,
      players: names.map((name) => ({ name })), match: {},
      images: [bannerUrl([0, 1], [3400, 2950], names, "Sample Mod 1.0.0")].filter(Boolean),
    };
    return componentEmbed(v) ?? "{}";
  }

  function sendEmbedEditor(res, head) {
    const nonce = randomBytes(16).toString("base64");
    const sample = JSON.stringify(JSON.parse(sampleEmbed()), null, 2);
    const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><title>Sango embed test</title>
<style nonce="${nonce}">
body{background:#1b1d1c;color:#e6e6e6;font:14px system-ui,sans-serif;max-width:900px;margin:24px auto;padding:0 16px}
textarea,input{width:100%;box-sizing:border-box;background:#111;color:#e6e6e6;border:1px solid #444;border-radius:6px;padding:8px;font:13px ui-monospace,monospace}
textarea{height:420px}button{background:#333;color:#fff;border:1px solid #555;border-radius:6px;padding:6px 14px;margin:8px 8px 8px 0;cursor:pointer}
code{background:#111;padding:1px 4px;border-radius:4px}#err{color:#f77}
</style></head><body>
<h1>Discord embed test</h1>
<p>Edit the component JSON (the sample's shape, or a whole message JSON from a Discord embed builder), then make a link and paste it in Discord. Each change makes a new link, so Discord never shows an old preview.</p>
<p>Logo pictures: <code>${esc(baseUrl)}/embed-logo.png?w=64&amp;h=32&amp;f=1</code> (w, h 8 to 512; f is the logo's share of the shorter side, 0.05 to 1), or <code>${esc(baseUrl)}/embed-logo.png?crop=1&amp;x=2</code> (the logo alone, no border, x 1 to 4 times the icon's size; add <code>&amp;sq=1</code> to centre it in a square, since Discord crops thumbnails square, <code>&amp;f=0.75</code> for how much of the square it fills, and <code>&amp;a=l</code> or <code>&amp;a=r</code> to push it to the square's left or right edge). Banner: the sample's gallery URL; <code>p1</code>, <code>p2</code>, <code>m</code> set the names and the Mod line.</p>
<textarea id="json" spellcheck="false">${esc(sample)}</textarea>
<button id="make" type="button">Make link</button><button id="reset" type="button">Reset to the current embed</button>
<p id="err" role="alert"></p>
<input id="link" readonly placeholder="The test link appears here and is copied">
<script nonce="${nonce}">
const sample = ${JSON.stringify(sample).replace(/</g, "\\u003c")};
const ta = document.getElementById("json");
const saved = localStorage.getItem("sango-embed-test");
if (saved) ta.value = saved;
ta.addEventListener("input", () => localStorage.setItem("sango-embed-test", ta.value));
document.getElementById("reset").onclick = () => { ta.value = sample; localStorage.removeItem("sango-embed-test"); };
document.getElementById("make").onclick = async () => {
  const err = document.getElementById("err");
  err.textContent = "";
  let json;
  try { json = JSON.stringify(JSON.parse(ta.value)); } catch (e) { err.textContent = "Not valid JSON: " + e.message; return; }
  const stream = new Blob([json]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
  let b = ""; for (const x of bytes) b += String.fromCharCode(x);
  const code = btoa(b).replace(/\\+/g, "-").replace(/\\//g, "_").replace(/=+$/, "");
  const link = location.origin + "/embed-test/" + code;
  const out = document.getElementById("link");
  out.value = link;
  try { await navigator.clipboard.writeText(link); } catch {}
  if (link.length > 1900) err.textContent = "The link is " + link.length + " characters; Discord messages hold 2000.";
};
</script></body></html>`;
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store",
      "Content-Security-Policy": `default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'`,
      "Referrer-Policy": "no-referrer", "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
  }

  /// A message as Discord's own tools copy it works too: its first
  /// component becomes the embed, without the ids Discord adds, and
  /// Discord's image proxy addresses go back to the pictures' own.
  function fromDiscordMessage(j) {
    if (j?.component == null && Array.isArray(j?.components)) j = { component: j.components[0] };
    const proxy = /^https:\/\/images-ext-\d+\.discordapp\.net\/external\/[^/]+\/(?:(%3F[^/]*)\/)?(https?)\/([^?]+)/;
    const clean = (x) => {
      if (Array.isArray(x)) return x.map(clean);
      if (x == null || typeof x !== "object") {
        const m = typeof x === "string" && proxy.exec(x);
        return m ? `${m[2]}://${m[3]}${m[1] ? decodeURIComponent(m[1]) : ""}` : x;
      }
      return Object.fromEntries(Object.entries(x).filter(([k]) => k !== "id" && k !== "action_set_id").map(([k, v]) => [k, clean(v)]));
    };
    return clean(j);
  }

  function sendEmbedTest(res, head, data) {
    let component;
    try {
      const raw = inflateRawSync(Buffer.from(data, "base64url"), { maxOutputLength: 16384 }).toString("utf8");
      component = JSON.stringify(fromDiscordMessage(JSON.parse(raw))).replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026");
    } catch {
      return notFound(res, head);
    }
    const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="robots" content="noindex"><title>Sango embed test</title>
<meta property="og:title" content="Sango embed test"><meta property="og:site_name" content="Sango">
<meta name="theme-color" content="${THEME}">
<script id="discord:component-embed" type="application/json">${component}</script>
</head><body><p>Sango embed test. <a href="/embed-test">Edit</a></p></body></html>`;
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": "public, max-age=86400",
      "Content-Security-Policy": "default-src 'none'", "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
  }

  /// The main page: what Sango is and where to get it. Its body and
  /// styles come from landing/<variant>.mjs (drafts while one is chosen;
  /// `?variant=` picks one, the first by default).
  /// What a landing draft gets to build with: escaping, the site's
  /// Lucide icons (and `icon(paths)` for another one), the logo, links.
  /// The main page's screenshots, PREFIX-N-WIDTH.webp: each one shrunk
  /// ahead of time to several widths (Bicubic), so the browser picks one
  /// instead of shrinking a big one itself. In number order, each as
  /// { src, srcset }; none: an empty list.
  const shots = (prefix) => {
    if (!shotsDir || !existsSync(shotsDir)) return [];
    const re = new RegExp(`^${prefix}-(\\d{1,2})-(\\d{3,4})\\.webp$`);
    const byShot = new Map();
    for (const f of readdirSync(shotsDir)) {
      const m = re.exec(f);
      if (!m) continue;
      const n = Number(m[1]);
      if (!byShot.has(n)) byShot.set(n, []);
      // The file's time in the address: a picture replaced under the same
      // name gets a new address, so no browser keeps the old one.
      const v = Math.floor(statSync(join(shotsDir, f)).mtimeMs).toString(36);
      byShot.get(n).push([Number(m[2]), `/shots/${f}?v=${v}`]);
    }
    return [...byShot.keys()].sort((a, b) => a - b).map((n) => {
      const sizes = byShot.get(n).sort((a, b) => a[0] - b[0]);
      return { src: (sizes.find(([w]) => w >= 575) ?? sizes.at(-1))[1], full: sizes.at(-1)[1], srcset: sizes.map(([w, u]) => `${u} ${w}w`).join(", ") };
    });
  };
  const landingKit = { esc, icons: lucide, iconUrl, baseUrl, GAME_NAME, GET_SANGO_URL, shots };

  /// The main page's link preview from its `embed` words: Discord's
  /// component embed (the other pages' layout) and, for other apps, the
  /// same words as Open Graph with the logo as the picture.
  function landingEmbed(e) {
    if (!e) return "";
    const title = `${e.emoji} ${e.title}`;
    // Other apps drop line breaks (WhatsApp): one line each there.
    const flat = (s) => s.replace(/\s*\n\s*/g, " ");
    let out = `<meta property="og:title" content="${esc(title)}">\n<meta property="og:description" content="${esc(`${flat(e.bold)} - ${flat(e.line)}`)}">`;
    // The big picture (tools/og-card.mjs, 2026-12-17) under the words, as
    // Tango's page shows its own; the address carries the file's time so
    // a new picture is fetched again. None made: the logo.
    // Discord's copy is the match cards' size and shape (og-card-embed.png:
    // 400 wide, see-through corners); other apps get the big solid one.
    const cardUrl = (file, name) => (existsSync(file) ? `${baseUrl}/${name}?v=${Math.floor(statSync(file).mtimeMs).toString(36)}` : null);
    const card = ogCardPath ? cardUrl(ogCardPath, "og-card.png") : null;
    const small = ogCardPath ? cardUrl(ogCardPath.replace(/\.png$/, "-embed.png"), "og-card-embed.png") ?? card : null;
    if (card) out += `\n<meta property="og:image" content="${esc(card)}">\n<meta property="og:image:width" content="1200">\n<meta property="og:image:height" content="630">\n<meta name="twitter:card" content="summary_large_image">`;
    else if (embedLogoUrl) out += `\n<meta property="og:image" content="${esc(embedLogoUrl)}">`;
    const lines = (s) => s.split("\n").map(md).join("\n");
    const text = { type: 10, content: `# ${title}\n**${lines(e.bold)}**\n${lines(e.line)}` };
    // With the picture the logo is in it: the words alone, then the picture.
    const parts = card
      ? [text, { type: 12, items: [{ media: { url: small }, description: "Sango" }] }]
      : [embedLogoUrl ? { type: 9, components: [text], accessory: { type: 11, media: { url: embedLogoUrl }, description: "Sango" } } : text];
    const button = { type: 2, style: 5, url: e.button.url, label: e.button.label, emoji: { name: e.button.emoji } };
    const json = JSON.stringify({ component: { type: 17, accent_color: ACCENT, components: [...parts, { type: 1, components: [button] }] } })
      .replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026");
    if (Buffer.byteLength(json) <= COMPONENT_EMBED_MAX_BYTES) out += `\n<script id="discord:component-embed" type="application/json">${json}</script>`;
    return out;
  }

  async function sendLanding(res, head, variant) {
    const names = existsSync(LANDING_DIR) ? readdirSync(LANDING_DIR).filter((f) => /^[a-z0-9-]+\.mjs$/.test(f)).sort() : [];
    // The owner's pick (direction C) unless a draft is asked for by name.
    const file = names.find((f) => f === `${variant}.mjs`) ?? names.find((f) => f === "c-app.mjs") ?? names[0];
    if (!file) {
      res.writeHead(302, { Location: GET_SANGO_URL, "Cache-Control": "public, max-age=300" }).end();
      return;
    }
    let body;
    try {
      // Read fresh each time while drafting (no import cache).
      const mod = await import(`${pathToFileURL(join(LANDING_DIR, file)).href}?t=${statSync(join(LANDING_DIR, file)).mtimeMs}`);
      body = mod.default({ ...landingKit, version: await latestVersion() });
    } catch (e) {
      console.error(`landing ${file}: ${e.stack ?? e}`);
      return notFound(res, head);
    }
    const nonce = randomBytes(16).toString("base64");
    const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(body.title ?? "Sango")}</title>
<meta name="description" content="${esc(body.description ?? "")}">
${body.embed ? "" : `<meta property="og:title" content="${esc(body.title ?? "Sango")}">
<meta property="og:description" content="${esc(body.description ?? "")}">
`}<meta property="og:url" content="${esc(`${baseUrl}/`)}">
<meta property="og:site_name" content="Sango">
<meta property="og:type" content="website">
${landingEmbed(body.embed)}
<meta name="theme-color" content="${THEME}">
${iconUrl ? `<link rel="icon" href="${esc(iconUrl)}" type="image/png">` : ""}
<style nonce="${nonce}">
${LINK_STYLE}
${body.css ?? ""}
</style>
</head>
<body class="landing">
<header class="top-bar">${iconUrl ? `<a class="home" href="/"><img src="${esc(iconUrl)}" width="35" height="35" alt="Sango"></a>` : ""}${body.tabs ?? `<a class="spectate-tab" href="/spectate/">${MONITOR_PLAY_ICON}Spectate</a>`}<canvas id="brother-band" aria-hidden="true"></canvas></header>
<canvas id="backdrop" aria-hidden="true"></canvas>
<main class="landing-main">
${body.html}
</main>
<div id="match-tooltip" class="match-tooltip" role="tooltip" hidden><span></span></div>
<script nonce="${nonce}">
const constellations = ${CONSTELLATIONS};
${LINK_SCRIPT}
${body.script ?? ""}
</script>
</body>
${LUCIDE_NOTICE}
</html>
`;
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      "Content-Security-Policy": `default-src 'none'; img-src 'self' data:; connect-src 'self'; font-src 'self'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
      "Referrer-Policy": "no-referrer",
      "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
  }

  /// The open source licenses page Sango's About links to
  /// (licenses.html, made by tools/licenses.py): static, no script.
  function sendLicenses(res, head) {
    let html;
    try {
      html = readFileSync(LICENSES_PATH);
    } catch {
      return notFound(res, head);
    }
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8",
      "Content-Length": html.length,
      "Cache-Control": "public, max-age=3600",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; font-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
      "Referrer-Policy": "no-referrer",
      "X-Content-Type-Options": "nosniff",
    });
    res.end(head ? undefined : html);
  }

  /// Every page the site can show, with made-up matches (samples.mjs).
  function sendPreviewIndex(res, head) {
    const row = (href, what) => `<li><a href="${esc(href)}">${esc(what)}</a> <code>${esc(href)}</code></li>`;
    const embedRow = (href, what) => `<li>${esc(what)}: <code>${esc(`${baseUrl}${href}`)}</code></li>`;
    const spectate = sampleMatches().map((s) => row(`/spectate/${s.match.matchId}`, s.what));
    const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><title>Sango page previews</title>
<style>body{background:#1b1d1c;color:#e6e6e6;font:15px system-ui,sans-serif;max-width:960px;margin:24px auto;padding:0 16px;line-height:1.6}a{color:${THEME}}code{color:#9a9a9a;font-size:12px;margin-left:6px}h2{margin-top:28px}</style>
</head><body>
<h1>Sango page previews</h1>
<p>Every page the site can show, filled with made-up matches. The matches' times count from when a page is opened. Paste a link into Discord to see its embed.</p>
<h2>Spectate links</h2><ul>${spectate.join("")}
${row(`/spectate/${SAMPLE_UNKNOWN}`, "Unavailable: unknown or expired match")}</ul>
<h2>Play links</h2><ul>${row(`/play/${SAMPLE_PLAY}`, "Link code page")}</ul>
<h2>Public match list</h2><ul>${row("/spectate/?sample=1", "With every sample match")}
${row("/spectate/?sample=empty", "No matches")}
${row("/spectate/", "The real list, as it is now")}</ul>
<h2>Other</h2><ul>${row("/no-such-page", "Not a Sango link (404)")}
${row("/embed-test", "Embed test page")}
${row("/licenses", "Open source licenses")}</ul>
<h2>Embeds (paste these into Discord)</h2><ul>${sampleMatches().map((s) => embedRow(`/spectate/${s.match.matchId}`, s.what)).join("")}
${embedRow(`/spectate/${SAMPLE_UNKNOWN}`, "Unavailable")}
${embedRow(`/play/${SAMPLE_PLAY}`, "Play link")}</ul>
</body></html>`;
    res.writeHead(200, {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'", "X-Content-Type-Options": "nosniff",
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
    if (path === "/" || path === "") return sendLanding(res, head, url.searchParams.get("variant"));
    if (path === "/licenses" || path === "/licenses/") return sendLicenses(res, head);
    if (path === "/embed-logo.png" && embedLogo) {
      const png = logoPicture(url.searchParams);
      if (png == null) return notFound(res, head);
      res.writeHead(200, {
        "Content-Type": "image/png",
        "Content-Length": png.length,
        "Cache-Control": "public, max-age=86400",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(head ? undefined : png);
      return;
    }
    if (path === "/embed-test" || path === "/embed-test/") return sendEmbedEditor(res, head);
    const et = /^\/embed-test\/([A-Za-z0-9_-]{1,4000})$/.exec(path);
    if (et) return sendEmbedTest(res, head, et[1]);
    if (path === "/icon.png") {
      if (!sendFile(res, head, iconPath, "image/png")) notFound(res, head);
      return;
    }
    if (path === FONT_PATH) {
      if (!sendFile(res, head, SPECTATE_FONT, "font/ttf")) notFound(res, head);
      return;
    }
    // /banner/F1-F2-HP1-HP2.png?p1=NAME&p2=NAME: forms 0-11, HP 1-9999 or x
    // (an empty box), the names under the portraits (none: no name).
    const b = /^\/banner\/(\d{1,2})-(\d{1,2})-(\d{1,4}|x)-(\d{1,4}|x)\.png$/.exec(path);
    if (b) {
      const hp = (s) => (s === "x" ? null : Number(s));
      // The names as a page shows them (printable, at most 32 characters).
      const names = ["p1", "p2"].map((k) => (url.searchParams.has(k) ? cleanName(url.searchParams.get(k)) : ""));
      // The Mod line, printable and short (as a match's own).
      const mods = [...(url.searchParams.get("m") ?? "")].filter((c) => c >= " " && c !== "").slice(0, 200).join("");
      // An ended match's look (e=...); a bad one: not found.
      const end = url.searchParams.has("e") ? parseEndKey(url.searchParams.get("e")) : null;
      if (url.searchParams.has("e") && end == null) return notFound(res, head);
      // The rounds won under VS (sc=A-B, 0-99 each).
      const sc = /^(\d{1,2})-(\d{1,2})$/.exec(url.searchParams.get("sc") ?? "");
      if (url.searchParams.has("sc") && sc == null) return notFound(res, head);
      // Solid, the corners filled in (c=1), for Open Graph.
      const solid = url.searchParams.get("c") === "1";
      if (url.searchParams.has("c") && !solid) return notFound(res, head);
      const png = banners.png([Number(b[1]), Number(b[2])], [hp(b[3]), hp(b[4])], names, mods, end, sc && [Number(sc[1]), Number(sc[2])], solid);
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
    if (path === "/og-card.png" || path === "/og-card-embed.png") {
      const file = ogCardPath && (path === "/og-card.png" ? ogCardPath : ogCardPath.replace(/\.png$/, "-embed.png"));
      if (!file || !sendFile(res, head, file, "image/png")) notFound(res, head);
      return;
    }
    const shot = /^\/shots\/([a-z]+-\d{1,2}-\d{3,4}\.webp)$/.exec(path);
    if (shot) {
      if (!shotsDir || !sendFile(res, head, join(shotsDir, shot[1]), "image/webp")) notFound(res, head);
      return;
    }
    const mod = /^\/mods\/(index\.json|[A-Za-z0-9][A-Za-z0-9_-]*-\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?\.sangomod)$/.exec(path);
    if (mod) {
      if (!modsDir || !sendModFile(res, head, req, mod[1])) notFound(res, head);
      return;
    }
    const portrait = /^\/portraits\/([a-z]+\.png)$/.exec(path);
    if (portrait) {
      if (!PORTRAIT_FILES.has(portrait[1]) || !sendFile(res, head, join(portraitsDir, portrait[1]), "image/png")) notFound(res, head);
      return;
    }
    if (path === "/spectate" || path === "/spectate/") {
      const list = listFor(url.searchParams);
      const liveCount = list.filter((m) => !m.endedAtMs).length;
      return sendPage(res, head, { kind: "spectate-list", title: PUBLIC_LIST, pageUrl: `${baseUrl}/spectate/`, lines: [], images: [], liveCount, cards: publicCards(false, list) }, "no-store");
    }
    if (path === "/spectate/matches.json") return sendLiveJson(res, head, { cards: publicCards(true, listFor(url.searchParams)) });
    if (path === "/preview" || path === "/preview/") return sendPreviewIndex(res, head);

    const livePath = /^\/spectate\/([^/]+)\/live\/?$/.exec(path);
    if (livePath) {
      const code = livePath[1].toLowerCase();
      if (!MATCH_ID_RE.test(code)) return notFound(res, head);
      const v = spectateView(code, { includeEmbed: false });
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
    // The embed's Mastodon status, as Discord asks for it.
    const st = /^\/(?:users\/sango\/statuses|api\/v1\/statuses)\/(\d+)\/?$/.exec(path);
    if (st) {
      const link = parseStatusId(st[1]);
      if (link == null) return notFound(res, head);
      return sendStatus(res, head, link.kind === "spectate" ? spectateView(link.code) : playView(link.code));
    }
    // /spectate/CODE, /spectate/CODE.json, /play/CODE, /play/CODE.json
    // (a trailing slash allowed on the page). Codes as typed, any case.
    const m = /^\/(spectate|play)\/([^/]+?)(\.json)?\/?$/.exec(path);
    if (m == null) return notFound(res, head);
    const code = m[2].toLowerCase();
    const valid = m[1] === "spectate" ? MATCH_ID_RE.test(code) : LINK_CODE_RE.test(code);
    if (!valid) return notFound(res, head);
    const v = m[1] === "spectate" ? spectateView(code) : playView(code);
    // A test of Discord's embed: the sample's non-link buttons.
    if (url.searchParams.get("embed") === "deco") v.deco = true;
    // Short: an embed may be fetched again a little later, and a match
    // can be taken out of the list while it runs.
    const cache = "public, max-age=60";
    if (m[3]) return sendStatus(res, head, v);
    sendPage(res, head, v, v.match?.endedAtMs ? "no-store" : cache);
  };
}

/// Whether a request is for the pages host (`Host` without its port).
export function isPagesHost(req, pagesHost) {
  const host = String(req.headers.host ?? "").toLowerCase().replace(/:\d+$/, "");
  return host === pagesHost.toLowerCase();
}

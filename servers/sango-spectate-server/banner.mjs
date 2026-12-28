// The link embed's banner (pages.mjs): a Spectate tab match card as a
// picture (the owner's design of 2026-12-10), at 1x as the desktop app
// draws it at 125%: both players' Noise portraits with their names under
// them, each one's HP box (their max HP) beside the portrait, "ONGOING" on
// the turn banner's bar with "VS" under it, then the game and its Mod
// (no logo: the embed's thumbnail is Sango's logo). Nothing live
// (HP now, Noise). The pieces are the game's art, made from the user's
// own ROM by tools/portraits.sh into `banner-parts.json` and
// `live-hud.json` (never in the repo); this only puts them together, with
// Node's own zlib and resvg (the card and the text). Everything
// drawn comes from the picture's address: a Noise form (0-11), a max HP
// and a name per side, and the Mod line.
//
// Layout (CSS px of the web card, which matches the desktop's at 125%):
//
//   card 350x146, padding 10/15, pane colour, 1.25 px accent edge at 20%,
//   8 px corners (Discord's clip; the desktop card's are 5)
//   P1 HP box (48x18) at (21, 25)        P2 HP box at (280, 25)
//   P1 portrait (40x48) at (74, 10)      P2 portrait at (235, 10)
//   names 16.25 px, centred under the portraits, their line at y 64
//   "ONGOING" (88x16) at (131, 10), "VS" 22.5 px centred under it at y 27.5
//   game 16.25 px at (15, 97.6), Mod 13.75 px at (15, 117.75); no Mod:
//   game at (15, 105.1)

import { existsSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { crc32, deflateSync } from "node:zlib";

export const BANNER_W = 200;
export const BANNER_H = 54;

/// Goes up with each change to how the picture looks: it is in the
/// picture's address, which Cloudflare and Discord keep for a day.
export const PICTURE_STYLE = 8;
export const PICTURE_W = 350;
export const PICTURE_H = 146;
const PANE = "#1b1d1c";
const PANE_RGB = [0x1b, 0x1d, 0x1c];
/// Discord clips a gallery picture to 8 px corners: the card's follow them.
const CORNER = 8;
const TEXT = "#eceeed";
/// Captions: the text mixed 75% into the surface (spectate.css --muted).
const MUTED = "#b5b6b6";
const BODY = 16.25;
const CAPTION = 13.75;
const PORTRAITS = [[74, 10], [235, 10]];
const HP_BOXES = [[21, 25], [280, 25]];
const ONGOING_AT = [131, 10];
const GAME_X = 15;
const GAME_MAX = 284 - 8 - GAME_X;

/// The fonts (as the web pages serve them): deployed next to this file, or
/// the app's own in the repo. Noto Sans, and the CJK ones for names that
/// need them.
const fontsDir = [new URL("./fonts/", import.meta.url), new URL("../../crates/sango/fonts/", import.meta.url)].find((u) =>
  existsSync(new URL("NotoSans-Regular.ttf", u)));
const fontPath = (f) => fileURLToPath(new URL(f, fontsDir));
const LATIN_FONTS = ["NotoSans-Regular.ttf"];
const CJK_FONTS = ["NotoSansJP-Regular.otf", "NotoSansSC-Regular.otf", "NotoSansTC-Regular.otf"];
/// resvg draws the names; without it (or the fonts) a banner has none.
let Resvg = null;
try {
  Resvg = createRequire(import.meta.url)("@resvg/resvg-js").Resvg;
} catch (e) {
  console.error(`banner names off: ${e.message}`);
}

const xmlEsc = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/// Noto Sans' line box: where the baseline sits in a line `lh` high.
const baseline = (top, size, lh) => top + (lh - 1.362 * size) / 2 + 1.069 * size;

const fontFiles = (text) =>
  fontsDir == null ? [] : [...LATIN_FONTS, ...(/[^\u0000-\u024f\u2026]/.test(text) ? CJK_FONTS : [])].map(fontPath).filter((f) => existsSync(f));

/// How wide `text` draws at `size` (its ink), 0 without resvg.
function textWidth(text, size) {
  if (Resvg == null || !text) return 0;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="${Math.ceil(size * 2)}">` +
    `<text x="0" y="${size * 1.4}" font-family="Noto Sans, Noto Sans JP, Noto Sans SC, Noto Sans TC" font-size="${size}">${xmlEsc(text)}</text></svg>`;
  const box = new Resvg(svg, { font: { fontFiles: fontFiles(text), loadSystemFonts: false, defaultFontFamily: "Noto Sans" } }).getBBox();
  return box ? box.x + box.width : 0;
}

/// `text` shortened with "…" until it fits `max` pixels.
function fit(text, size, max) {
  let chars = [...text];
  let s = text;
  while (chars.length > 1 && textWidth(s, size) > max) {
    chars = chars.slice(0, -1);
    s = `${chars.join("").trimEnd()}…`;
  }
  return s;
}

const svgText = (s, x, top, size, lh, fill, anchor = "start") =>
  s ? `<text x="${x}" y="${baseline(top, size, lh).toFixed(2)}" text-anchor="${anchor}" font-family="Noto Sans, Noto Sans JP, Noto Sans SC, Noto Sans TC" font-size="${size}" fill="${fill}">${xmlEsc(s)}</text>` : "";

const FORMS = 12;
/// The HP box shows up to 4 digits (`HudArt::hp_box`).
const MAX_HP = 9999;

export const picture = (o) => {
  if (o == null || !Number.isInteger(o.w) || !Number.isInteger(o.h) || typeof o.rgba !== "string") throw new Error("bad picture");
  const rgba = Buffer.from(o.rgba, "hex");
  if (rgba.length !== o.w * o.h * 4) throw new Error("bad picture size");
  return { w: o.w, h: o.h, rgba };
};

/// An RGBA canvas; `put` draws a picture over it (source over).
export function canvas(w, h) {
  const px = Buffer.alloc(w * h * 4);
  const put = (p, x0, y0) => {
    for (let y = 0; y < p.h; y++) {
      const ty = y0 + y;
      if (ty < 0 || ty >= h) continue;
      for (let x = 0; x < p.w; x++) {
        const tx = x0 + x;
        if (tx < 0 || tx >= w) continue;
        const s = (y * p.w + x) * 4;
        const a = p.rgba[s + 3];
        if (a === 0) continue;
        const d = (ty * w + tx) * 4;
        if (a === 255 || px[d + 3] === 0) {
          p.rgba.copy(px, d, s, s + 4);
          continue;
        }
        // Partly see-through over something: blend (the game's art is
        // all opaque or clear, so this is only a fallback).
        const da = px[d + 3] / 255;
        const sa = a / 255;
        const oa = sa + da * (1 - sa);
        for (let c = 0; c < 3; c++) px[d + c] = Math.round((p.rgba[s + c] * sa + px[d + c] * da * (1 - sa)) / oa);
        px[d + 3] = Math.round(oa * 255);
      }
    }
  };
  return { w, h, px, put };
}

/// The HP box with `hp` right-aligned (none, not known yet: "????", or
/// an empty box with art from before the "?"), 48x18: left cap, blank
/// cells, the digits, right cap, and the shadow under it, as
/// `HudArt::hp_box` builds it.
export function hpBox(parts, hp) {
  const box = canvas(48, 18);
  const digits = hp == null ? "" : String(Math.min(hp, MAX_HP));
  const unknown = hp == null && parts.hp.question;
  const cells = unknown
    ? [parts.hp.left, ...Array(4).fill(parts.hp.question), parts.hp.right]
    : [parts.hp.left, ...Array(4 - digits.length).fill(parts.hp.blank), ...[...digits].map((d) => parts.hp.digits[d]), parts.hp.right];
  cells.forEach((c, i) => box.put(c, 8 * i, 0));
  const shadow = [parts.hp.shadow[0], ...Array(4).fill(parts.hp.shadow[1]), parts.hp.shadow[2]];
  shadow.forEach((c, i) => box.put(c, 8 * i, 16));
  return { w: 48, h: 18, rgba: box.px };
}

// Match list_score_banner and result_kind in the desktop Spectate tab.
export function finalScore({ bar, digits, dash }, a, b) {
  const cells = String(a).length + String(b).length + 7;
  const score = canvas(cells * 8, 16);
  const [left, middle, right] = bar;
  const first = [...String(a)];
  const second = [...String(b)];
  const parts = [left, middle, ...first.map(() => middle), middle, dash, middle,
    ...second.map(() => middle), middle, right];
  parts.forEach((part, i) => score.put(part, i * 8, 0));
  first.forEach((digit, i) => score.put(digits[digit], (i + 2) * 8, 0));
  second.forEach((digit, i) => score.put(digits[digit], (i + 5 + first.length) * 8, 0));
  return { w: score.w, h: score.h, rgba: score.px };
}

/// LOST 0, WON! 1, WON? 2 (the other disconnected), D/C 3; none for an
/// error, a draw or no score.
export function resultKind(match, seat) {
  if (match.error) return null;
  if (match.disconnected === 1 || match.disconnected === 2) return match.disconnected === seat + 1 ? 3 : 2;
  const [a, b] = match.roundsWon ?? [];
  return !match.disconnected && b != null && a !== b ? Number((a > b) === (seat === 0)) : null;
}

/// An ended match as a banner's `end`: its top banner ("A-B" final score,
/// "draw", "dc" or "err"; "" none) and each player's result kind.
export function endOf(match) {
  const [a, b] = match.roundsWon ?? [];
  const top = match.error ? "err" : match.disconnected ? "dc" : b == null ? "" : a === b ? "draw" : `${Math.min(a, 99)}-${Math.min(b, 99)}`;
  return { top, results: [0, 1].map((i) => resultKind(match, i)) };
}

/// `end` in a banner's address (`e`), and back (null: not one).
export const endKey = (end) => `${end.top || "x"}_${end.results.map((r) => r ?? "n").join("")}`;
export function parseEndKey(s) {
  const m = /^(\d{1,2}-\d{1,2}|draw|dc|err|x)_([0-3n])([0-3n])$/.exec(s ?? "");
  if (!m) return null;
  return { top: m[1] === "x" ? "" : m[1], results: [m[2], m[3]].map((r) => (r === "n" ? null : Number(r))) };
}

/// RGBA pixels as a PNG (8-bit RGBA, no filtering).
export function encodePng(w, h, px) {
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(td) >>> 0);
    return Buffer.concat([len, td, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) px.copy(raw, y * (w * 4 + 1) + 1, y * w * 4, (y + 1) * w * 4);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/// Banners from the parts in `partsPath` and the "ONGOING" bar in
/// `hudPath`, with the game's name,
/// made on request and kept (the inputs are few).
export function makeBanners(partsPath, { hudPath = null, iconPath = null, gameName = "" } = {}) {
  let parts = null;
  let partsMtime = null;
  const cache = new Map();
  const CACHE_MAX = 512;
  let ongoing;
  let ongoingMtime;

  /// The parts, read again when the file changes (a new deploy of the
  /// art); null when there are none.
  function load() {
    let mtime;
    try {
      mtime = statSync(partsPath).mtimeMs;
    } catch {
      parts = null;
      partsMtime = null;
      return null;
    }
    if (mtime === partsMtime) return parts;
    try {
      const j = JSON.parse(readFileSync(partsPath, "utf8"));
      const portraits = j.portraits.map((p) => (p == null ? null : picture(p)));
      if (portraits.length !== FORMS || portraits[0] == null) throw new Error("bad portraits");
      parts = {
        portraits,
        hp: {
          left: picture(j.hp.left),
          right: picture(j.hp.right),
          blank: picture(j.hp.blank),
          digits: j.hp.digits.map(picture),
          shadow: j.hp.shadow.map(picture),
          // From newer art (tools/portraits.sh): none, an empty box.
          question: j.hp.question ? picture(j.hp.question) : null,
        },
      };
      if (parts.hp.digits.length !== 10 || parts.hp.shadow.length !== 3) throw new Error("bad HP cells");
    } catch (e) {
      console.error(`banner parts ${partsPath}: ${e.message}`);
      parts = null;
    }
    partsMtime = mtime;
    cache.clear();
    return parts;
  }

  /// The HUD art the banner uses: "ONGOING" on its bar, and an ended
  /// match's pictures (each null: none in the art yet).
  function hudArt() {
    if (hudPath == null) return { ongoing: null, ended: null };
    let mtime = null;
    try {
      mtime = statSync(hudPath).mtimeMs;
    } catch {}
    if (mtime === ongoingMtime) return ongoing;
    ongoingMtime = mtime;
    ongoing = { ongoing: null, ended: null };
    try {
      const j = mtime == null ? null : JSON.parse(readFileSync(hudPath, "utf8"));
      if (j?.ongoing) ongoing.ongoing = picture(j.ongoing);
      const e = j?.ended;
      if (e) ongoing.ended = {
        results: e.results.map(picture), draw: picture(e.draw), error: picture(e.error), disconnect: picture(e.disconnect),
        bar: e.bar.map(picture), digits: e.digits.map(picture), dash: picture(e.dash), grey: e.grey.map((g) => g && picture(g)),
      };
    } catch (err) {
      console.error(`banner ${hudPath}: ${err.message}`);
    }
    cache.clear();
    return ongoing;
  }

  /// An ended match's top banner from its key's top part.
  function endBanner(art, top) {
    if (top === "draw") return art.draw;
    if (top === "dc") return art.disconnect;
    if (top === "err") return art.error;
    const score = /^(\d{1,2})-(\d{1,2})$/.exec(top ?? "");
    return score ? finalScore(art, Number(score[1]), Number(score[2])) : null;
  }

  return {
    /// Whether banners can be made.
    available: () => load() != null && Resvg != null,
    /// The banner PNG for Noise forms `forms` (0-11; P1, P2), max HP
    /// numbers `hps` (0-9999, or null for an empty box), the players'
    /// names and the Mod line; null when there are no parts or an input
    /// is out of range. `end` (an ended match, see [endKey]): its top
    /// banner (final score, DRAW!, ! D/C ! or ERROR) in place of ONGOING,
    /// each player's result under their HP box, a loser's portrait grey.
    /// `score` ([P1, P2] rounds won, or null): under VS, as the Spectate
    /// tab shows it in a match of more than one round.
    /// `solid`: nothing see-through, the corners filled with the card's
    /// own colour (owner, 2026-12-16). For the Open Graph picture: WhatsApp
    /// drew see-through edge pixels light around the rounding.
    png(forms, hps, names = ["", ""], mods = "", end = null, score = null, solid = false) {
      const p = load();
      if (p == null || Resvg == null) return null;
      if (!forms.every((f) => Number.isInteger(f) && f >= 0 && f < FORMS)) return null;
      if (!hps.every((h) => h == null || (Number.isInteger(h) && h >= 0 && h <= MAX_HP))) return null;
      const hud = hudArt();
      const ended = end && hud.ended;
      const scoreText = score ? `${score[0]} - ${score[1]}` : "";
      const key = JSON.stringify([forms, hps, names, mods, end, scoreText, solid]);
      const hit = cache.get(key);
      if (hit) {
        cache.delete(key);
        cache.set(key, hit);
        return hit;
      }
      // The game's art in whole pixels, one layer the card's size.
      const art = canvas(PICTURE_W, PICTURE_H);
      for (let i = 0; i < 2; i++) {
        const result = ended ? end.results[i] : null;
        const lost = result === 0 || result === 3;
        // A form whose portrait the cart lacks: No Noise's, as the list.
        const face = (lost && (ended.grey[forms[i]] ?? ended.grey[0])) || p.portraits[forms[i]] || p.portraits[0];
        art.put(face, ...PORTRAITS[i]);
        const box = hpBox(p, hps[i]);
        if (result == null) {
          art.put(box, ...HP_BOXES[i]);
        } else {
          // The HP box and the result under it, centred on the portrait
          // together (as the match card).
          const r = ended.results[result];
          const top = Math.round(PORTRAITS[i][1] + 24 - (box.h + r.h) / 2);
          art.put(box, HP_BOXES[i][0], top);
          art.put(r, i === 0 ? HP_BOXES[i][0] + box.w - r.w : HP_BOXES[i][0], top + box.h);
        }
      }
      // ONGOING where it always was; an ended match's banner centred on
      // the same spot (none without its art).
      if (!end && hud.ongoing) art.put(hud.ongoing, ...ONGOING_AT);
      const top = ended && endBanner(ended, end.top);
      if (top) art.put(top, Math.round(ONGOING_AT[0] + 44 - top.w / 2), ONGOING_AT[1]);
      const artUri = `data:image/png;base64,${encodePng(PICTURE_W, PICTURE_H, art.px).toString("base64")}`;
      // Each name centred under its portrait, reaching toward VS until a
      // character's width before the middle (two between the names), as
      // far out the other way; cut with "…" past that (as the web card).
      // A score under VS sits level with them: before it instead.
      const ch = textWidth("0", BODY);
      const scoreHalf = scoreText ? textWidth(scoreText, CAPTION) / 2 : 0;
      const nameTexts = [0, 1].map((i) => {
        const center = PORTRAITS[i][0] + 20;
        const s = fit(names[i] ?? "", BODY, 2 * (Math.abs(PICTURE_W / 2 - center) - ch - scoreHalf));
        const w = textWidth(s, BODY);
        return svgText(s, (center - w / 2).toFixed(2), 64, BODY, 21.125, TEXT);
      });
      const game = fit(gameName, BODY, GAME_MAX);
      const mod = fit(mods, CAPTION, GAME_MAX);
      const all = [...names, gameName, mods, scoreText].join("");
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${PICTURE_W}" height="${PICTURE_H}">` +
        `<rect width="${PICTURE_W}" height="${PICTURE_H}" rx="${CORNER}" fill="${PANE}"/>` +
        `<rect x="0.625" y="0.625" width="${PICTURE_W - 1.25}" height="${PICTURE_H - 1.25}" rx="${CORNER - 0.625}" fill="none" stroke="#e6b422" stroke-opacity="0.2" stroke-width="1.25"/>` +
        `<image width="${PICTURE_W}" height="${PICTURE_H}" image-rendering="optimizeSpeed" xlink:href="${artUri}"/>` +
        nameTexts.join("") +
        svgText("VS", 175, 27.5, 22.5, 27, TEXT, "middle") +
        svgText(scoreText, 175, 54.5, CAPTION, 17.875, TEXT, "middle") +
        // With no Mod line the game's name sits centred on the row, as
        // Sango and the web card place it (105.1 there), not left at the
        // two-line spot with an empty line under it.
        svgText(game, GAME_X, mod ? 97.63 : 105.1, BODY, 21.125, TEXT) +
        svgText(mod, GAME_X, 117.75, CAPTION, 17.875, MUTED) +

        "</svg>";
      const img = new Resvg(svg, { font: { fontFiles: fontFiles(all), loadSystemFonts: false, defaultFontFamily: "Noto Sans" } }).render();
      // resvg's pixels are premultiplied; a PNG's are not.
      const px = Buffer.from(img.pixels);
      for (let i = 0; i < px.length; i += 4) {
        const a = px[i + 3];
        if (a && a < 255) for (let k = 0; k < 3; k++) px[i + k] = Math.min(255, Math.round((px[i + k] * 255) / a));
        // Over the card's colour: resvg's premultiplied pixel plus the
        // pane where it is see-through.
        if (solid && a < 255) {
          for (let k = 0; k < 3; k++) px[i + k] = Math.round(img.pixels[i + k] + (PANE_RGB[k] * (255 - a)) / 255);
          px[i + 3] = 255;
        }
      }
      const png = encodePng(PICTURE_W, PICTURE_H, px);
      cache.set(key, png);
      if (cache.size > CACHE_MAX) cache.delete(cache.keys().next().value);
      return png;
    },
  };
}

/// Sango's logo for the embed's thumbnail: Discord draws a thumbnail in a
/// fixed box (about 85 px), so a smaller logo needs see-through room
/// around it: the logo at `fill` of a 256 px square, centred. Null
/// without the icon or resvg.
/// The icon cut to the logo itself (no transparent border around it),
/// `scale` times the icon file's own pixels; `square`: centred in a
/// square (Discord crops thumbnails square) that the logo fills `fill`
/// of, along its longer side; `align` "l" or "r": against the square's
/// left or right edge (else centred).
export function croppedLogo(iconPath, scale = 1, square = false, fill = 1, align = "") {
  if (Resvg == null || !iconPath || !existsSync(iconPath)) return null;
  const file = readFileSync(iconPath);
  const href = `data:image/png;base64,${file.toString("base64")}`;
  const size = file.readUInt32BE(16);
  // The logo's box: where the icon's own pixels aren't transparent.
  const full = new Resvg(`<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${size}" height="${size}"><image width="${size}" height="${size}" xlink:href="${href}"/></svg>`).render();
  const px = full.pixels;
  let [x0, y0, x1, y1] = [size, size, -1, -1];
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    if (px[(y * size + x) * 4 + 3] === 0) continue;
    if (x < x0) x0 = x;
    if (x > x1) x1 = x;
    if (y < y0) y0 = y;
    if (y > y1) y1 = y;
  }
  if (x1 < 0) return null;
  let w = x1 - x0 + 1;
  let h = y1 - y0 + 1;
  if (square) {
    const side = Math.round(Math.max(w, h) / fill);
    x0 -= align === "r" ? side - w : align === "l" ? 0 : (side - w) / 2;
    y0 -= (side - h) / 2;
    w = h = side;
  }
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${w * scale}" height="${h * scale}" viewBox="${x0} ${y0} ${w} ${h}">` +
    `<image width="${size}" height="${size}" xlink:href="${href}"/></svg>`;
  return Buffer.from(new Resvg(svg).render().asPng());
}

export function paddedLogo(iconPath, fill, width = 256, height = width) {
  if (Resvg == null || !iconPath || !existsSync(iconPath)) return null;
  const inner = Math.round(Math.min(width, height) * fill);
  const x = (width - inner) / 2;
  const y = (height - inner) / 2;
  const href = `data:image/png;base64,${readFileSync(iconPath).toString("base64")}`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${width}" height="${height}">` +
    `<image x="${x}" y="${y}" width="${inner}" height="${inner}" xlink:href="${href}"/></svg>`;
  return Buffer.from(new Resvg(svg).render().asPng());
}

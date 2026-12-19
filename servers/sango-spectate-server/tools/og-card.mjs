// The main page's link preview picture (Open Graph, 1200x630): Sango's
// logo, name and tagline on the match cards' pane colour, with the site's
// constellation backdrop for decoration.
//   node tools/og-card.mjs [out.png] [width] [round]
// (default: og-card.png next to server.mjs, 1200 wide). The match cards'
// edge (banner.mjs): 8 px corners and a 1.25 px accent line at 20%, in the
// picture's own pixels. `round`: the corners outside it see-through, as
// Discord's copy of a match card; otherwise filled with the card colour,
// as other apps' copy (c=1).
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { encodePng } from "../banner.mjs";

const here = (p) => fileURLToPath(new URL(`../${p}`, import.meta.url));
const { Resvg } = createRequire(import.meta.url)("@resvg/resvg-js");

const W = 1200;
// How far inside the edge the decoration stays.
const INSET = 40;
const H = 630;
const ACCENT = [230, 180, 34];
const PANE = [0x1b, 0x1d, 0x1c];
const TEXT = "#eceeed";
const MUTED = "#b5b6b6";
const glow = (a) => `rgb(${ACCENT.join(",")})" fill-opacity="${a.toFixed(3)}`;
const mix = (a, b, t) => a.map((c, i) => Math.round(c * (1 - t) + b[i] * t));
const hex = (c) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

const constellations = JSON.parse(readFileSync(here("constellations.json"), "utf8"));
const iconPath = [here("icon.png"), here("../../crates/sango/src/icon.png")].find(existsSync);
const icon = readFileSync(iconPath).toString("base64");
const fontsDir = [here("fonts/"), here("../../crates/sango/fonts/")].find((d) => existsSync(`${d}NotoSans-Regular.ttf`));

let svg = "";
const circle = (x, y, r, a, stroke = false) => {
  svg += stroke
    ? `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r.toFixed(2)}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${a.toFixed(3)}" stroke-width="1.5"/>`
    : `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r.toFixed(2)}" fill="rgb(${ACCENT})" fill-opacity="${a.toFixed(3)}"/>`;
};

// As spectate.js draws them, scaled up for the bigger picture.
function constellation(c, x, y, size, boost) {
  const pts = c.stars.map(([px, py, mag]) => [x + px * size, y + py * size, mag]);
  const d = c.lines.map(([a, b]) => `M${pts[a][0].toFixed(1)} ${pts[a][1].toFixed(1)}L${pts[b][0].toFixed(1)} ${pts[b][1].toFixed(1)}`).join("");
  svg += `<path d="${d}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${(0.16 * boost).toFixed(3)}" stroke-width="1.6"/>`;
  for (const [px, py, mag] of pts) {
    const r = 1.3 * Math.max(1.2, Math.min(3.4, 3.4 - 0.5 * mag));
    if (mag < 2.2) {
      circle(px, py, r * 4, 0.04 * boost);
      circle(px, py, r * 2.4, 0.12 * boost, true);
    }
    circle(px, py, r, 0.45 * boost);
  }
}

function sparkle(x, y, r, a) {
  circle(x, y, r * 0.9, a * 0.18);
  const w = r * 0.22;
  const pts = [[0, -r], [w, -w], [r, 0], [w, w], [0, r], [-w, w], [-r, 0], [-w, -w]].map(([dx, dy]) => `${(x + dx).toFixed(1)},${(y + dy).toFixed(1)}`);
  svg += `<polygon points="${pts.join(" ")}" fill="rgb(${ACCENT})" fill-opacity="${a.toFixed(3)}"/>`;
}

function heartbeat(fraction, fromLeft, alpha) {
  const y = H * fraction;
  const amp = H * 0.05;
  // Runs in from the card's edge, under its edge line, as on the site.
  const x = (d) => (fromLeft ? d : W - d);
  let d = W * 0.04;
  let lift = 0;
  const p = [[x(0), y], [x(d), y]];
  for (const rise of [-1, 2.4, -1.9, 0.5]) {
    d += (Math.abs(rise) * amp) / 2.4;
    lift += rise;
    p.push([x(d), y - lift * amp]);
  }
  const end = x(d + W * 0.05);
  p.push([end, y]);
  const path = p.map(([px, py], i) => `${i ? "L" : "M"}${px.toFixed(1)} ${py.toFixed(1)}`).join("");
  for (const [width, op] of [[8, alpha * 0.25], [2, alpha]]) {
    svg += `<path d="${path}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="${op.toFixed(3)}" stroke-width="${width}" stroke-linejoin="round"/>`;
  }
  circle(end, y, amp * 0.22, alpha * 0.25);
  circle(end, y, 4.5, alpha * 2.2);
}

// Background: the match cards' plain pane colour (no glow at the top).
svg += `<rect width="${W}" height="${H}" fill="${hex(PANE)}"/>`;

// Constellations: five, as Sango's own backdrop (chrome.rs), spread over
// the card instead of stacked, at its five slot sizes (longer side 0.40,
// 0.34, 0.26, 0.24 and 0.22 of the height) and brightness, each in the
// middle of a free area clear of the words, the heartbeat traces and the
// card's edge (shrunk only where the area is smaller). Areas: x0, y0, x1,
// y1 on the 1200x630 card. `PICKS` is the roll (indices into
// constellations.json, one per area): change it to reroll.
const AREAS = [[60, 55, 420, 270, 0.40, 1], [985, 330, 1140, 545, 0.34, 0.9], [700, 40, 840, 190, 0.26, 0.8],
  [60, 315, 210, 475, 0.24, 0.75], [910, 130, 1135, 285, 0.22, 0.7]];
const PICKS = (process.env.OG_PICKS ?? "10,7,9,2,5").split(",").map(Number);
AREAS.forEach(([x0, y0, x1, y1, share, boost], n) => {
  const c = constellations[PICKS[n] % constellations.length];
  const xs = c.stars.map((s) => s[0]), ys = c.stars.map((s) => s[1]);
  const cw = Math.max(...xs) - Math.min(...xs), ch = Math.max(...ys) - Math.min(...ys);
  const size = Math.min(H * share, (x1 - x0) / cw, (y1 - y0) / ch);
  const cx = (x0 + x1) / 2 - ((Math.max(...xs) + Math.min(...xs)) / 2) * size;
  const cy = (y0 + y1) / 2 - ((Math.max(...ys) + Math.min(...ys)) / 2) * size;
  constellation(c, cx, cy, size, boost);
});
heartbeat(0.9, true, 0.15);
heartbeat(0.12, false, 0.11);
for (const [x, y, r, a] of [[0.40, 0.10, 12, 0.28], [0.29, 0.58, 8, 0.2], [0.74, 0.86, 11, 0.26], [0.69, 0.79, 6, 0.18], [0.07, 0.50, 7, 0.2], [0.955, 0.40, 7, 0.2]]) {
  sparkle(W * x, H * y, r, a);
}

// The site's own hero: the logo above the name and the tagline, centred.
const outW = Number(process.argv[3] ?? W);
const outH = Math.round((outW * H) / W);
const round = process.argv[4] === "round";
const k = W / outW;
const corner = 8 * k;
const line = 1.25 * k;
const fontOpts = { font: { fontFiles: [`${fontsDir}NotoSans-Regular.ttf`], loadSystemFonts: false, defaultFontFamily: "Noto Sans" } };

// The words, laid out from y 0; their ink box measured so the block of
// logo and words can be centred on what shows, not on the boxes.
const mid = W / 2;
const words = (dy) =>
  `<text x="${mid}" y="${dy + 108}" text-anchor="middle" font-family="Noto Sans" font-size="104" fill="rgb(${ACCENT})">Sango</text>` +
  `<text x="${mid}" y="${dy + 190}" text-anchor="middle" font-family="Noto Sans" font-size="40" fill="${TEXT}">A rollback netcode solution for the</text>` +
  `<text x="${mid}" y="${dy + 242}" text-anchor="middle" font-family="Noto Sans" font-size="40" fill="${TEXT}">Mega Man Star Force series of games.</text>`;
const wordsBox = new Resvg(`<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}">${words(0)}</svg>`, fontOpts).getBBox();

// The logo, shrunk here (area average in linear light) to exactly the
// pixels it covers and put on whole pixels, so nothing resamples it again
// and its edges stay smooth.
const ICON_INK = { top: 14, bottom: 498, left: 48, right: 463, size: 512 };
const LOGO = 190;
const logoPx = Math.round(LOGO / k);
const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
const srgb = (l) => Math.round(255 * (l <= 0.0031308 ? l * 12.92 : 1.055 * l ** (1 / 2.4) - 0.055));
function shrinkLogo(n) {
  const src = new Resvg(`<svg xmlns="http://www.w3.org/2000/svg" width="${ICON_INK.size}" height="${ICON_INK.size}"><image href="data:image/png;base64,${icon}" width="${ICON_INK.size}" height="${ICON_INK.size}"/></svg>`).render();
  const S = src.width;
  const p = src.pixels;
  const out = Buffer.alloc(n * n * 4);
  const f = S / n;
  const spans = (o) => {
    const a = o * f, b = a + f, list = [];
    for (let i = Math.floor(a); i < Math.ceil(b); i++) list.push([i, Math.min(b, i + 1) - Math.max(a, i)]);
    return list;
  };
  for (let oy = 0; oy < n; oy++) {
    const ys = spans(oy);
    for (let ox = 0; ox < n; ox++) {
      let r = 0, g = 0, b = 0, a = 0, wsum = 0;
      for (const [sy, wy] of ys) for (const [sx, wx] of spans(ox)) {
        const w = wx * wy, q = (sy * S + sx) * 4, al = p[q + 3] / 255;
        r += lin(p[q]) * al * w; g += lin(p[q + 1]) * al * w; b += lin(p[q + 2]) * al * w; a += al * w; wsum += w;
      }
      const o = (oy * n + ox) * 4;
      if (a > 0) { out[o] = srgb(r / a); out[o + 1] = srgb(g / a); out[o + 2] = srgb(b / a); }
      out[o + 3] = Math.round((255 * a) / wsum);
    }
  }
  return encodePng(n, n, out).toString("base64");
}
const logo = shrinkLogo(logoPx);

// Centre the block (logo ink top to the words' ink bottom) on the card.
// The site's hero (2026-12-17 measure): 18.4 px of air between the logo's
// ink and the 56 px wordmark's ink, a third of its size.
const GAP = (104 * 18.4) / 56;
const inkH = (LOGO * (ICON_INK.bottom - ICON_INK.top)) / ICON_INK.size;
const blockH = inkH + GAP + wordsBox.height;
const blockTop = (H - blockH) / 2;
// Whole output pixels for the logo's box.
const logoTop = Math.round((blockTop - (LOGO * ICON_INK.top) / ICON_INK.size) / k) * k;
const inkMid = (LOGO * (ICON_INK.left + ICON_INK.right)) / 2 / ICON_INK.size;
const logoLeft = Math.round((mid - inkMid) / k) * k;
svg += `<image href="data:image/png;base64,${logo}" x="${logoLeft}" y="${logoTop}" width="${logoPx * k}" height="${logoPx * k}" image-rendering="optimizeSpeed"/>`;
svg += words(blockTop + inkH + GAP - wordsBox.y);

const doc = `<svg xmlns="http://www.w3.org/2000/svg" width="${outW}" height="${outH}" viewBox="0 0 ${W} ${H}">` +
  (round ? "" : `<rect width="${W}" height="${H}" fill="${hex(PANE)}"/>`) +
  `<defs><clipPath id="card"><rect width="${W}" height="${H}" rx="${corner}"/></clipPath></defs>` +
  `<g clip-path="url(#card)">${svg}</g>` +
  `<rect x="${line / 2}" y="${line / 2}" width="${W - line}" height="${H - line}" rx="${corner - line / 2}" fill="none" stroke="rgb(${ACCENT})" stroke-opacity="0.2" stroke-width="${line}"/></svg>`;
const png = new Resvg(doc, fontOpts).render().asPng();
const out = process.argv[2] ?? here("og-card.png");
writeFileSync(out, png);
console.log(out, png.length);

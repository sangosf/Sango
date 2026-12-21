// Dark-mode port of crates/sango/src/ui/widgets/chrome.rs::cyber_backdrop.
const backdrop = document.getElementById("backdrop");
const pen = backdrop.getContext("2d");
const accent = [230, 180, 34];
const surface = [14, 16, 17];
const rgb = (colour, alpha = 1) => `rgb(${colour.join(" ")} / ${alpha})`;
const glow = (alpha) => rgb(accent, alpha);
const mix = (a, b, t) => a.map((channel, i) => channel * (1 - t) + b[i] * t);

// Match the desktop xorshift shuffle, holding the choice through resize.
let seed = crypto.getRandomValues(new BigUint64Array(1))[0] | 1n;
const chosen = [...constellations];
for (let i = chosen.length - 1; i > 0; i--) {
  seed = BigInt.asUintN(64, seed ^ (seed << 13n));
  seed ^= seed >> 7n;
  seed = BigInt.asUintN(64, seed ^ (seed << 17n));
  const j = Number(seed % BigInt(i + 1));
  [chosen[i], chosen[j]] = [chosen[j], chosen[i]];
}

function circle(x, y, radius, alpha, stroke = false) {
  pen.beginPath();
  pen.arc(x, y, radius, 0, Math.PI * 2);
  if (stroke) {
    pen.lineWidth = 1;
    pen.strokeStyle = glow(alpha);
    pen.stroke();
  } else {
    pen.fillStyle = glow(alpha);
    pen.fill();
  }
}

function drawConstellation(constellation, x, y, size, boost) {
  const points = constellation.stars.map(([px, py, mag]) => [x + px * size, y + py * size, mag]);
  pen.beginPath();
  for (const [a, b] of constellation.lines) {
    pen.moveTo(points[a][0], points[a][1]);
    pen.lineTo(points[b][0], points[b][1]);
  }
  pen.lineWidth = 1.2;
  pen.strokeStyle = glow(0.16 * boost);
  pen.stroke();
  for (const [px, py, mag] of points) {
    const radius = Math.max(1.2, Math.min(3.4, 3.4 - 0.5 * mag));
    if (mag < 2.2) {
      circle(px, py, radius * 4, 0.04 * boost);
      circle(px, py, radius * 2.4, 0.12 * boost, true);
    }
    circle(px, py, radius, 0.45 * boost);
  }
}

function heartbeat(w, h, fraction, fromLeft, alpha) {
  const y = h * fraction;
  const amplitude = h * 0.05;
  const x = (distance) => fromLeft ? distance : w - distance;
  let distance = w * 0.04;
  let lift = 0;
  pen.beginPath();
  pen.moveTo(x(0), y);
  pen.lineTo(x(distance), y);
  for (const rise of [-1, 2.4, -1.9, 0.5]) {
    distance += Math.abs(rise) * amplitude / 2.4;
    lift += rise;
    pen.lineTo(x(distance), y - lift * amplitude);
  }
  const end = x(distance + w * 0.05);
  pen.lineTo(end, y);
  pen.save();
  pen.lineJoin = "round";
  for (const [width, opacity] of [[6, alpha * 0.25], [1.5, alpha]]) {
    pen.lineWidth = width;
    pen.strokeStyle = glow(opacity);
    pen.stroke();
  }
  pen.restore();
  // The glow is sized from the window, as Sango sizes it from its window:
  // the backdrop runs the whole page here, and a long page made it huge.
  const view = Math.min(h, window.innerHeight - 73);
  circle(end, y, view * 0.05 * 0.22, alpha * 0.25);
  circle(end, y, 3.5, alpha * 2.2);
}

function starPath(ctx, x, y, tip, waist) {
  ctx.beginPath();
  ctx.moveTo(x, y - tip);
  for (const [dx, dy] of [[waist, -waist], [tip, 0], [waist, waist], [0, tip], [-waist, waist], [-tip, 0], [-waist, -waist]]) {
    ctx.lineTo(x + dx, y + dy);
  }
  ctx.closePath();
}

function sparkle(x, y, radius, alpha) {
  circle(x, y, radius * 0.9, alpha * 0.18);
  starPath(pen, x, y, radius, radius * 0.22);
  pen.fillStyle = glow(alpha);
  pen.fill();
}

function drawBackdrop() {
  const { width: w, height: h } = backdrop.getBoundingClientRect();
  if (w === 0 || h === 0) return;
  const ratio = window.devicePixelRatio || 1;
  backdrop.width = Math.round(w * ratio);
  backdrop.height = Math.round(h * ratio);
  pen.setTransform(ratio, 0, 0, ratio, 0, 0);
  const wash = pen.createLinearGradient(0, 0, 0, h);
  // No accent-tinted glow at the top (removed in Sango too, 2026-12-21).
  wash.addColorStop(0, rgb(surface));
  wash.addColorStop(0.55, rgb(surface));
  wash.addColorStop(1, rgb(mix(surface, [0, 0, 0], 0.28)));
  pen.fillStyle = wash;
  pen.fillRect(0, 0, w, h);
  const slots = [[0.15, 0.36, 0.40, 1], [0.86, 0.62, 0.34, 0.9], [0.45, 0.20, 0.22, 0.7],
    [0.34, 0.78, 0.24, 0.75], [0.70, 0.40, 0.26, 0.8]];
  slots.forEach(([x, y, size, boost], i) => drawConstellation(chosen[i], w * x, h * y, h * size, boost));
  heartbeat(w, h, 0.74, true, 0.15);
  heartbeat(w, h, 0.38, false, 0.11);
  const stars = [[0.90, 0.16, 11, 0.30], [0.94, 0.27, 6, 0.22], [0.855, 0.30, 4.5, 0.18],
    [0.10, 0.82, 9, 0.26], [0.16, 0.90, 5, 0.18], [0.28, 0.08, 6, 0.20],
    [0.60, 0.90, 7, 0.22], [0.54, 0.40, 4, 0.16]];
  for (const [x, y, radius, alpha] of stars) sparkle(w * x, h * y, radius, alpha);
}

if (pen) {
  new ResizeObserver(drawBackdrop).observe(backdrop);
  window.addEventListener("resize", drawBackdrop);
}

// The header's Brother Band, drawn in the desktop's logical pixels.
const bandCanvas = document.getElementById("brother-band");
const bandPen = bandCanvas.getContext("2d");
function drawBrotherBand() {
  const { width, height } = bandCanvas.getBoundingClientRect();
  if (width === 0 || height === 0) return;
  const ratio = window.devicePixelRatio || 1;
  bandCanvas.width = Math.round(width * ratio);
  bandCanvas.height = Math.round(height * ratio);

  const r = 32 / 4.4;
  const cy = 16;
  const count = 6;
  const trace = 26;
  const logicalWidth = r * (1.6 + 3 * (count - 1) + 1.35) + trace;
  bandPen.setTransform(bandCanvas.width / logicalWidth, 0, 0, bandCanvas.height / 32, 0, 0);
  const center = Array.from({ length: count }, (_, i) => [r * (1.6 + i * 3), cy + (i % 2 === 0 ? 1 : -1) * r * 0.75]);

  bandPen.lineWidth = 1.5;
  for (let i = 0; i < count - 1; i++) {
    const [ax, ay] = center[i];
    const [bx, by] = center[i + 1];
    const trim = (r * 0.75) / Math.hypot(bx - ax, by - ay);
    const dx = (bx - ax) * trim;
    const dy = (by - ay) * trim;
    bandPen.beginPath();
    bandPen.moveTo(ax + dx, ay + dy);
    bandPen.lineTo(bx - dx, by - dy);
    bandPen.strokeStyle = glow(0.6 * Math.max(0.15, 1 - 0.17 * (i + 1)));
    bandPen.stroke();
  }

  const [lastX, lastY] = center[count - 1];
  const x = lastX + r * 1.35;
  const end = x + trace - 3;
  bandPen.beginPath();
  bandPen.moveTo(x, lastY);
  bandPen.lineTo(x + Math.abs(lastY - cy), cy);
  bandPen.lineTo(end, cy);
  bandPen.strokeStyle = glow(0.4);
  bandPen.stroke();
  bandPen.beginPath();
  bandPen.arc(end, cy, 2, 0, Math.PI * 2);
  bandPen.fillStyle = glow(0.75);
  bandPen.fill();

  const [firstX, firstY] = center[0];
  bandPen.beginPath();
  bandPen.arc(firstX, firstY, r * 1.5, 0, Math.PI * 2);
  bandPen.fillStyle = glow(0.14);
  bandPen.fill();
  center.forEach(([px, py], i) => {
    starPath(bandPen, px, py, r * 1.35, r * 0.38);
    if (i < 3) {
      bandPen.fillStyle = i === 0 ? rgb(mix(accent, [255, 255, 255], 0.25)) : glow(i === 1 ? 0.85 : 0.45);
      bandPen.fill();
    }
    if (i === 0 || i > 2) {
      bandPen.lineWidth = i === 0 ? 1.2 : 1.3;
      bandPen.lineJoin = i === 0 ? "miter" : "round";
      bandPen.strokeStyle = i === 0 ? rgb(mix(accent, [255, 255, 255], 0.6)) : glow(Math.max(0.15, 0.55 - 0.13 * (i - 3)));
      bandPen.stroke();
    }
  });
}
if (bandPen) new ResizeObserver(drawBrotherBand).observe(bandCanvas);

// Match game_pixels from the Spectate tab on a 125% UI. A single canvas
// aligned to the viewport avoids CSS filtering of individual sprite edges
// at fractional device pixel ratios. The images still provide layout and alt text.
const matchCard = document.getElementById("match-card");
const matchList = document.getElementById("public-match-grid");
const matchArea = matchList ?? matchCard;
let listCards = new Map();
const spriteCanvas = document.getElementById("match-sprites");
const spritePen = spriteCanvas?.getContext("2d");
const spriteScale = (ratio) => 1.25 * ratio >= 1.75 - 1e-3 ? 2 : 1;
let spriteFrame = 0;

function paintGameArt() {
  spriteFrame = 0;
  const images = [...matchArea.querySelectorAll(".players img")];
  if (!images.length && !(hudAtlas && cardHuds().some(({ hudSlots }) => hudSlots.length))) {
    spriteCanvas.hidden = true;
    spriteCanvas.width = 0;
    spriteCanvas.height = 0;
    return;
  }
  const ratio = window.devicePixelRatio || 1;
  const scale = spriteScale(ratio);
  const width = Math.round(document.documentElement.clientWidth * ratio);
  const height = Math.round(window.innerHeight * ratio);
  if (spriteCanvas.width !== width || spriteCanvas.height !== height) {
    spriteCanvas.width = width;
    spriteCanvas.height = height;
  }
  spriteCanvas.style.width = `${width / ratio}px`;
  spriteCanvas.style.height = `${height / ratio}px`;
  spriteCanvas.hidden = false;
  spritePen.clearRect(0, 0, width, height);
  spritePen.imageSmoothingEnabled = false;
  for (const image of images) {
    if (!image.complete || !image.naturalWidth) continue;
    const { left, top } = image.getBoundingClientRect();
    const w = Number(image.getAttribute("width")) * scale;
    const h = Number(image.getAttribute("height")) * scale;
    spritePen.filter = image.classList.contains("portrait-muted") ? "grayscale(1)" : "none";
    spritePen.drawImage(image, Math.round(left * ratio), Math.round(top * ratio), w, h);
    image.classList.add("sprite-painted");
  }
  spritePen.filter = "none";
  paintLiveHud(ratio, scale);
}

function scheduleGamePaint() {
  if (spritePen && !spriteFrame) spriteFrame = requestAnimationFrame(paintGameArt);
}

function layoutGameArt() {
  const ratio = window.devicePixelRatio || 1;
  const pixel = spriteScale(ratio) / ratio;
  document.documentElement.style.setProperty("--game-pixel", `${pixel}px`);
  for (const players of matchArea.querySelectorAll(".players")) {
    for (const image of players.querySelectorAll("img")) {
      image.style.width = `${Number(image.getAttribute("width")) * pixel}px`;
      image.style.height = `${Number(image.getAttribute("height")) * pixel}px`;
    }
    const groupGap = Number.parseFloat(getComputedStyle(players).columnGap);
    const playerGap = Number.parseFloat(getComputedStyle(players.firstElementChild).columnGap);
    players.classList.toggle("stack-gauges", 264 * pixel + 2 * (groupGap + playerGap) > players.clientWidth + 0.5);
  }
  scheduleGamePaint();
}
if (matchArea) {
  new ResizeObserver(layoutGameArt).observe(document.querySelector("main"));
  window.addEventListener("resize", layoutGameArt);
  window.addEventListener("scroll", scheduleGamePaint, { passive: true });
  matchArea.addEventListener("load", scheduleGamePaint, true);
  document.fonts.ready.then(layoutGameArt);
  layoutGameArt();
}

const codeInput = document.getElementById("code");
const codePlate = document.getElementById("code-plate");
const codePen = codePlate?.getContext("2d");
const openButton = document.getElementById("open");
const openLabel = openButton?.querySelector(".open-label");
const forcedColors = window.matchMedia("(forced-colors: active)");
const clamp01 = (value) => Math.min(1, Math.max(0, value));

// Match the smooth gradient and one-physical-pixel edge of Iced's quad.
function paintControlPlate(plate, pen, bounds, style) {
  if (!pen || forcedColors.matches) {
    plate.hidden = true;
    return;
  }
  const { width, height } = bounds;
  const ratio = window.devicePixelRatio || 1;
  const w = Math.round(width * ratio);
  const h = Math.round(height * ratio);
  if (!w || !h) return;
  plate.width = w;
  plate.height = h;
  const raster = pen.createImageData(w, h);
  const { top, bottom, border, edgeWidth, edgeAlpha = 1, heightTrim = 0, topOffset = 0 } = style;
  const paintedHeight = height - heightTrim;
  for (let y = 0; y < h; y++) {
    const py = (y + 0.5) / ratio - topOffset;
    const t = clamp01(py / paintedHeight);
    const fill = mix(top, bottom, t * t * (3 - 2 * t));
    for (let x = 0; x < w; x++) {
      const px = (x + 0.5) / ratio;
      const radius = (px < width / 2) === (py < paintedHeight / 2) ? 12.5 : 3.125;
      const dx = Math.abs(px - width / 2) - width / 2 + radius;
      const dy = Math.abs(py - paintedHeight / 2) - paintedHeight / 2 + radius;
      const d = Math.min(Math.max(dx, dy), 0) + Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) - radius;
      const edge = clamp01(0.5 + (d + edgeWidth) * ratio);
      const at = (y * w + x) * 4;
      for (let c = 0; c < 3; c++) raster.data[at + c] = fill[c] + (border[c] - fill[c]) * edge;
      raster.data[at + 3] = 255 * clamp01(0.5 - d * ratio) * (1 - (1 - edgeAlpha) * edge);
    }
  }
  pen.putImageData(raster, 0, 0);
  plate.hidden = false;
}

function paintCodePlate() {
  const focused = codeInput.matches(":focus");
  const hovered = codeInput.matches(":hover");
  const lift = mix(accent, [236, 238, 237], 0.82);
  paintControlPlate(codePlate, codePen, codeInput.getBoundingClientRect(), {
    top: mix(surface, lift, 0.15), bottom: mix(surface, lift, 0.09),
    border: focused || hovered ? accent : [46, 52, 56],
    edgeWidth: focused ? 2.5 : 1.25, edgeAlpha: !focused && hovered ? 0.6 : 1,
    heightTrim: 0.5, topOffset: 0.3,
  });
}
if (codeInput) {
  new ResizeObserver(paintCodePlate).observe(codeInput);
  for (const event of ["mouseenter", "mouseleave", "focus", "blur"]) codeInput.addEventListener(event, paintCodePlate);
  window.addEventListener("resize", paintCodePlate);
  forcedColors.addEventListener("change", paintCodePlate);
}

// Iced's gradient quad draws these stops bottom-to-top. The shader in
// vendor/iced_wgpu/src/shader/quad/gradient.wgsl does not render a shadow.
const white = [255, 255, 255];
const black = [0, 0, 0];
// Spectate card Watch: crates/sango-ui/src/widgets.rs::tinted_button.
const watchLight = mix(accent, white, 0.20);
const watchDark = mix(accent, black, 0.20);
const watchPlate = {
  idle: [watchDark, watchLight],
  hover: [accent, mix(watchLight, white, 0.10)],
  pressed: [mix(watchDark, black, 0.10), watchDark],
  border: mix(accent, white, 0.35), edgeWidth: 1.25,
};
const paintedButtons = new WeakMap();
function paintOpenButton(button) {
  const plate = button.querySelector("canvas");
  if (button.hasAttribute("aria-disabled")) {
    paintedButtons.delete(button);
    plate.hidden = true;
    return;
  }
  const state = button.matches(":active") ? "pressed" : button.matches(":hover") ? "hover" : "idle";
  const bounds = button.getBoundingClientRect();
  const key = `${state}/${bounds.width}/${bounds.height}/${window.devicePixelRatio}/${forcedColors.matches}`;
  if (paintedButtons.get(button) === key) return;
  paintedButtons.set(button, key);
  const [top, bottom] = watchPlate[state];
  paintControlPlate(plate, plate.getContext("2d"), bounds, { top, bottom, border: watchPlate.border, edgeWidth: watchPlate.edgeWidth });
}

// The page's yellow buttons: its Open button, the list's, or (the main
// page) every .open in <main> with a plate canvas.
const openScope = openButton ?? matchList ?? document.querySelector("main");
function paintOpenPlate() {
  if (openButton) paintOpenButton(openButton);
  else for (const button of openScope.querySelectorAll(".open")) if (button.querySelector("canvas")) paintOpenButton(button);
}

new ResizeObserver(paintOpenPlate).observe(openScope);
for (const event of ["pointerover", "pointerout", "pointerdown", "keydown", "keyup", "focusout"]) {
  openScope.addEventListener(event, (e) => {
    const button = e.target.closest(".open");
    if (button) requestAnimationFrame(() => paintOpenButton(button));
  });
}
for (const event of ["pointerup", "pointercancel", "resize"]) window.addEventListener(event, () => requestAnimationFrame(paintOpenPlate));
forcedColors.addEventListener("change", paintOpenPlate);

const copyButton = document.getElementById("copy");
const copyLabel = document.getElementById("copy-label");
const copyTip = copyButton?.dataset.tip;
const COPY_CONTROL = "#copy, [data-copy-link]";
const copyRequests = new WeakMap();
const tooltip = document.getElementById("match-tooltip");
const tipText = tooltip.firstElementChild;
// Iced positions the bubble using its 4-unit gap and 5-unit overlay padding.
const TIP_VIEWPORT_PAD = 6.25;
const TIP_GAP = 11.25;
let tipAnchor;
let restoringFocus = false;

function placeTooltip() {
  if (!tipAnchor) return;
  const anchor = tipAnchor.getBoundingClientRect();
  const { width, height } = tooltip.getBoundingClientRect();
  const viewportWidth = document.documentElement.clientWidth;
  const viewportHeight = window.innerHeight;
  const above = anchor.top - height - TIP_GAP;
  const below = anchor.bottom + TIP_GAP;
  const y = tipAnchor.dataset.tipPosition === "bottom" ? below : above;
  const x = anchor.left + (anchor.width - width) / 2;
  tooltip.style.left = `${Math.max(TIP_VIEWPORT_PAD, Math.min(x, viewportWidth - width - TIP_VIEWPORT_PAD))}px`;
  tooltip.style.top = `${Math.max(TIP_VIEWPORT_PAD, Math.min(y, viewportHeight - height - TIP_VIEWPORT_PAD))}px`;
}

function showTooltip(anchor) {
  if (tipAnchor !== anchor) tipAnchor?.removeAttribute("aria-describedby");
  tipAnchor = anchor?.dataset.tip ? anchor : null;
  tooltip.hidden = !tipAnchor;
  tipText.textContent = tipAnchor?.dataset.tip ?? "";
  if (!tipAnchor) return;
  tipAnchor.setAttribute("aria-describedby", tooltip.id);
  placeTooltip();
}

function resetCopyFeedback(button) {
  if (!button || !copyRequests.delete(button)) return;
  button.dataset.tip = button === copyButton ? copyTip : "Copy the spectate link";
  if (button === copyButton) copyLabel.textContent = "Copy code";
  if (tipAnchor === button) showTooltip(button);
}

document.addEventListener("pointerover", (event) => {
  const anchor = event.target.closest("[data-tip]");
  if (anchor && event.pointerType !== "touch") showTooltip(anchor);
});
document.addEventListener("pointerout", (event) => {
  const copy = event.target.closest(COPY_CONTROL);
  if (copy && event.pointerType === "touch") return;
  if (copy && !copy.contains(event.relatedTarget)) resetCopyFeedback(copy);
  if (tipAnchor?.contains(event.target) && !tipAnchor.contains(event.relatedTarget) && !tipAnchor.matches(":focus-visible")) {
    showTooltip(null);
  }
});
document.addEventListener("focusin", (event) => {
  const anchor = event.target.closest("[data-tip]");
  if (!restoringFocus && anchor?.matches(":focus-visible")) showTooltip(anchor);
});
document.addEventListener("focusout", (event) => {
  if (!event.target.matches(":hover")) {
    resetCopyFeedback(event.target);
    if (tipAnchor === event.target) showTooltip(null);
  }
});
document.addEventListener("pointerup", (event) => {
  if (event.pointerType !== "touch") return;
  const anchor = event.target.closest("[data-tip]");
  if (!anchor?.matches(".copy-code")) {
    resetCopyFeedback(tipAnchor);
    showTooltip(tipAnchor === anchor ? null : anchor);
  }
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    resetCopyFeedback(tipAnchor);
    showTooltip(null);
  }
});
window.addEventListener("resize", placeTooltip);
window.addEventListener("scroll", placeTooltip, { passive: true });

async function copyWithFeedback(button, text) {
  const request = { button };
  copyRequests.set(button, request);
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    if (copyRequests.get(request.button) === request) resetCopyFeedback(request.button);
    return;
  }
  const target = request.button;
  if (copyRequests.get(target) !== request || !target.isConnected || target.disabled) return;
  target.dataset.tip = "Copied!";
  if (target === copyButton) copyLabel.textContent = "Copied!";
  showTooltip(target);
}

if (copyButton) copyButton.onclick = () => copyWithFeedback(copyButton, codeInput.dataset.code);

matchList?.addEventListener("click", (event) => {
  const button = event.target.closest("[data-copy-link]");
  if (button) copyWithFeedback(button, button.dataset.copyLink);
});

function retainCopyFeedback(previous, replacement) {
  const from = previous.querySelector("[data-copy-link]");
  const request = from && copyRequests.get(from);
  if (!request) return;
  const to = replacement.querySelector("[data-copy-link]");
  if (!to || from.dataset.copyLink !== to.dataset.copyLink) return;
  copyRequests.delete(from);
  request.button = to;
  copyRequests.set(to, request);
  to.dataset.tip = from.dataset.tip;
}

const headingText = document.getElementById("match-heading-text");
const unavailableNote = document.getElementById("match-unavailable");
// The list keeps its own query (?sample=... on the previews).
const liveUrl = matchList ? new URL(`/spectate/matches.json${location.search}`, location.href) : matchCard && new URL(matchCard.dataset.live, location.href);
if (matchCard) liveUrl.searchParams.set("animated", "1");
let pollTimer;
let clockTimer;
let pending = false;
let lastCard;
let startedAtMs;
let clock;
let hudAtlas;
let atlasPending = false;
let atlasRetryAt = 0;
let hudSlots = [];
let hudRolls = [];
let hudRandom = 0;
let hudFrame;
let hudTime;

function cardHuds() {
  return matchList ? [...listCards.values()] : [{ hudRolls, hudSlots, clock, startedAtMs }];
}

function tickMatchClock() {
  clearTimeout(clockTimer);
  if (document.hidden) return;
  const now = Date.now();
  let delay = Infinity;
  for (const { clock, startedAtMs } of cardHuds()) {
    if (!clock || startedAtMs == null) continue;
    const ms = Math.max(0, now - startedAtMs);
    const seconds = Math.floor(ms / 1000);
    clock.textContent = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
    delay = Math.min(delay, 1000 - ms % 1000);
  }
  if (Number.isFinite(delay)) clockTimer = setTimeout(tickMatchClock, delay);
}

async function loadHudAtlas() {
  if (!spritePen || hudAtlas || atlasPending || performance.now() < atlasRetryAt) return;
  atlasPending = true;
  try {
    const response = await fetch("/spectate-hud.json");
    if (!response.ok) return;
    const atlas = await response.json();
    const image = new Image();
    image.src = atlas.src;
    await image.decode();
    hudAtlas = { ...atlas, image };
    scheduleGamePaint();
  } catch {
    // Keep the readable numbers when the art is unavailable.
  } finally {
    atlasPending = false;
    atlasRetryAt = performance.now() + 30_000;
  }
}

function hudReadingText(roll) {
  return {
    hp: String(Math.min(9999, roll.shown)),
    noise: roll.noiseShown == null ? "?.?%" : `${(Math.min(9999, roll.noiseShown) / 10).toFixed(1)}%`,
  };
}

function forEachHud(callback) {
  for (const { hudSlots, hudRolls } of cardHuds()) hudRolls.forEach((roll, i) => {
    const slots = hudSlots[i];
    if (!slots?.hp || !slots.noise) return;
    callback(roll, slots);
  });
}

function updateHudLabels() {
  forEachHud((roll, slots) => {
    const { hp, noise } = hudReadingText(roll);
    slots.hp.setAttribute("aria-label", `HP: ${hp}`);
    slots.noise.setAttribute("aria-label", `Noise: ${noise}`);
    if (!hudAtlas) {
      slots.hp.textContent = hp;
      slots.noise.textContent = noise;
    }
  });
}

function paintLiveHud(ratio, scale, clear = false) {
  if (!hudAtlas) return;
  function drawAt(slot, height) {
    const { left, top } = slot.getBoundingClientRect();
    const x = Math.round(left * ratio);
    const y = Math.round(top * ratio);
    if (clear) spritePen.clearRect(x, y, 48 * scale, height * scale);
    slot.classList.add("sprite-painted");
    return ([sx, sy, w, h], dx, dy) => {
      const width = Math.min(w, 48 - dx);
      const rows = Math.min(h, height - dy);
      spritePen.drawImage(hudAtlas.image, sx, sy, width, rows, x + dx * scale, y + dy * scale, width * scale, rows * scale);
    };
  }
  forEachHud((roll, slots) => {
    const hp = Math.min(9999, roll.shown);
    const noise = roll.noiseShown == null ? null : Math.min(9999, roll.noiseShown);
    drawHudHp(drawAt(slots.hp, 18), hudAtlas.hp[roll.palette], hp);
    drawHudNoise(drawAt(slots.noise, 17), hudAtlas.noise, roll.band, noise, roll.noiseQuestion);
  });
}

function scheduleHudStep() {
  if (!cardHuds().some(({ hudRolls }) => hudRolls.some((roll) => roll.moving))) {
    hudTime = undefined;
    return;
  }
  hudTime ??= performance.now();
  if (hudFrame == null && !document.hidden) hudFrame = requestAnimationFrame(stepHud);
}

function stepHud(now) {
  hudFrame = undefined;
  if (document.hidden || hudTime == null) return;
  const steps = Math.min(600, Math.floor((now - hudTime) / HUD_STEP));
  if (steps > 0) {
    for (const { hudRolls } of cardHuds()) for (const roll of hudRolls) {
      for (let i = 0; i < steps; i++) hudRandom = roll.step(hudRandom);
    }
    hudTime += steps * HUD_STEP;
    if (hudAtlas) {
      const ratio = window.devicePixelRatio || 1;
      if (!spriteFrame && !spriteCanvas.hidden) paintLiveHud(ratio, spriteScale(ratio), true);
    } else updateHudLabels();
  }
  scheduleHudStep();
}

function updateRolls(rolls, players) {
  return players.map((reading, i) => {
    const roll = rolls[i];
    if (!roll) return new SpectateHudRoll(reading);
    roll.update(reading);
    return roll;
  });
}

function cardSlots(node) {
  return [...node.querySelectorAll(".match-player")].map((player) => ({
    hp: player.querySelector(".hp.hud-slot"), noise: player.querySelector(".noise-gauge.hud-slot"),
  }));
}

function localEndTime(node, endedAtMs) {
  const endedTip = node.querySelector("[data-ended-at]");
  if (endedTip) endedTip.dataset.tip = `Ended ${new Date(endedAtMs).toLocaleString("sv-SE", {
    year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit",
  })}`;
}

function restoreCardFocus(focused, previousTip) {
  if (focused && document.activeElement.id !== focused) {
    restoringFocus = true;
    document.getElementById(focused)?.focus({ preventScroll: true });
    restoringFocus = false;
  }
  if (previousTip) showTooltip(document.getElementById(previousTip));
}

const listNote = document.getElementById("match-list-note");
const emptyListText = listNote?.textContent;
function updateMatchList(cards) {
  const focused = matchList.contains(document.activeElement) ? document.activeElement.id : "";
  const previousTip = matchList.contains(tipAnchor) ? tipAnchor.id : "";
  const next = new Map();
  const template = document.createElement("template");
  let geometryChanged = cards.length !== matchList.children.length;
  if (!listCards.size) matchList.replaceChildren();
  let cursor = matchList.firstElementChild;
  for (const { key, card, startedAtMs, endedAtMs, players = [] } of cards) {
    const previous = listCards.get(key);
    let node = previous?.node;
    if (previous?.card !== card) {
      template.innerHTML = card;
      const replacement = template.content.firstElementChild;
      if (node) {
        retainCopyFeedback(node, replacement);
        if (cursor === node) cursor = replacement;
        node.replaceWith(replacement);
      }
      node = replacement;
      localEndTime(node, endedAtMs);
      geometryChanged = true;
    }
    if (node !== cursor) {
      matchList.insertBefore(node, cursor);
      geometryChanged = true;
    }
    cursor = node.nextElementSibling;
    next.set(key, {
      node, card, startedAtMs, clock: node.querySelector(".match-elapsed"),
      hudRolls: updateRolls(previous?.hudRolls ?? [], players),
      hudSlots: previous?.node === node ? previous.hudSlots : cardSlots(node),
    });
  }
  for (const [key, { node }] of listCards) if (!next.has(key)) node.remove();
  listCards = next;
  listNote.hidden = cards.length > 0;
  listNote.textContent = emptyListText;
  listNote.removeAttribute("data-error");
  if (geometryChanged) {
    layoutGameArt();
    paintOpenPlate();
    restoreCardFocus(focused, previousTip);
  }
  tickMatchClock();
}

// Poll on Sango's two-second cadence. The clock and HUD advance locally
// between readings. Listing and Noise privacy still come from the relay.
async function refreshCard() {
  if (document.hidden || pending) return;
  pending = true;
  try {
    const response = await fetch(liveUrl, { cache: "no-store" });
    if (!response.ok) throw new Error(String(response.status));
    if (matchList) {
      const { cards } = await response.json();
      updateMatchList(cards);
      updateHudLabels();
      if (cardHuds().some(({ hudRolls }) => hudRolls.length)) loadHudAtlas();
      scheduleHudStep();
      scheduleGamePaint();
      return;
    }
    const { card, heading, title, startedAtMs: started, endedAtMs, players = [] } = await response.json();
    const autoOpen = openButton.hasAttribute("data-auto-open");
    openButton.removeAttribute("data-auto-open");
    document.title = title;
    if (headingText.textContent !== heading) headingText.textContent = heading;
    headingText.parentElement.classList.toggle("ongoing", Boolean(card));
    if (unavailableNote) unavailableNote.hidden = Boolean(card);
    const ended = Boolean(endedAtMs);
    if (copyButton.disabled !== ended) {
      copyButton.disabled = ended;
      if (ended) {
        resetCopyFeedback(copyButton);
        openButton.setAttribute("aria-disabled", "true");
        openButton.removeAttribute("href");
      } else {
        openButton.removeAttribute("aria-disabled");
        openButton.href = codeInput.value;
      }
      openLabel.textContent = ended ? "Watch" : "Open Sango";
      paintOpenPlate();
    }
    matchCard.parentElement.dataset.state = ended ? "ended" : card ? "live" : "";
    if (startedAtMs !== started) hudRolls = [];
    const clockChanged = startedAtMs !== started || lastCard !== card;
    startedAtMs = started;
    if (lastCard !== card) {
      lastCard = card;
      const focused = matchCard.contains(document.activeElement) ? document.activeElement.id : "";
      const previousTip = tipAnchor?.id;
      matchCard.innerHTML = card;
      localEndTime(matchCard, endedAtMs);
      clock = matchCard.querySelector(".match-elapsed");
      hudSlots = cardSlots(matchCard);
      layoutGameArt();
      restoreCardFocus(focused, previousTip);
    }
    hudRolls = updateRolls(hudRolls, players);
    updateHudLabels();
    if (clockChanged) tickMatchClock();
    if (hudRolls.length) loadHudAtlas();
    scheduleHudStep();
    scheduleGamePaint();
    if (autoOpen && card && !ended) location.href = openButton.href;
  } catch (error) {
    if (matchList) {
      updateMatchList([]);
      listNote.dataset.error = "";
      listNote.textContent = `Couldn't load the list of matches: ${error.message}`;
    }
  } finally {
    pending = false;
  }
}
function resumeLiveCard() {
  clearInterval(pollTimer);
  tickMatchClock();
  if (document.hidden) {
    cancelAnimationFrame(hudFrame);
    hudFrame = undefined;
    return;
  }
  scheduleHudStep();
  refreshCard();
  pollTimer = setInterval(refreshCard, 2000);
}
if (liveUrl) {
  document.addEventListener("visibilitychange", resumeLiveCard);
  document.getElementById("refresh-matches")?.addEventListener("click", refreshCard);
  resumeLiveCard();
} else if (openButton?.hasAttribute("data-auto-open")) {
  location.href = openButton.href;
}

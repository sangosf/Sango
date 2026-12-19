// Port of HpRoll and step_hp in crates/sango/src/tabs/spectate.rs.
const HUD_STEP = Math.floor(1_000_000_000 / 30) / 1_000_000;

class SpectateHudRoll {
  constructor(reading) {
    this.shown = reading.hp;
    this.up = 0;
    this.down = 0;
    this.noiseAhead = 0;
    this.noiseQuestion = 0;
    this.update(reading);
  }

  update(reading) {
    this.hp = reading.hp;
    this.maxHp = reading.maxHp ?? 0;
    this.customScreen = reading.customScreen;
    this.noiseBand = reading.noiseBand ?? 0;
    const noise = reading.noise ?? null;
    if (this.noiseRead !== noise) {
      this.noiseRead = this.noise = this.noiseShown = noise;
      this.noiseAhead = 0;
    }
  }

  step(random) {
    if (this.noise > 500 && !this.customScreen && this.noiseAhead < 75) {
      this.noiseAhead++;
      this.noise = Math.max(500, this.noise - (this.noise <= 2000 ? 1 : 2));
    }
    if (this.noise == null || this.noise < 9999) {
      let r = random || 0x9e3779b9;
      r ^= r << 13;
      r ^= r >>> 17;
      r ^= r << 5;
      random = r >>> 0;
      if (this.noise == null) {
        if ((r >>> 8) % 100 < 68) this.noiseQuestion = (this.noiseQuestion + 1 + (r & 1)) % 3;
      } else {
        const range = this.noise < 5 ? 40 : this.noise > 9988 ? 20 : 50;
        const jitter = Math.floor(((r >>> 1) % range) / 10);
        this.noiseShown = Math.min(9999, Math.max(1, this.noise + jitter));
      }
    } else {
      this.noiseShown = this.noise;
    }

    const diff = this.hp - this.shown;
    if (diff < 0) {
      this.shown = Math.max(this.hp, this.shown + Math.trunc(diff / 8) - 4);
      this.up = 0;
      this.down = 8;
    } else if (diff > 0) {
      this.shown = Math.min(this.hp, this.shown + Math.trunc(diff / 8) + 4);
      this.up = 8;
      this.down = 0;
    } else {
      this.up = Math.max(0, this.up - 1);
      this.down = Math.max(0, this.down - 1);
    }
    return random;
  }

  get moving() {
    return this.shown !== this.hp || this.up > 0 || this.down > 0 || this.noise == null || this.noise < 9999;
  }

  get palette() {
    if (this.maxHp > 0 && this.hp < Math.floor(this.maxHp / 4)) return 1;
    if (this.up > 0) return 2;
    return this.down > 0 ? 1 : 0;
  }

  get band() {
    if (this.noise == null) return this.noiseBand;
    return this.noise < 500 ? 0 : this.noise < 2000 ? 1 : 2;
  }
}

// Positions in the desktop's 48x18 HP box and 48x17 Noise Gauge.
function drawHudHp(draw, art, hp) {
  const cells = String(hp).padStart(4);
  draw(art.left, 0, 0);
  [...cells].forEach((digit, i) => draw(digit === " " ? art.blank : art.digits[digit], 8 * (i + 1), 0));
  draw(art.right, 40, 0);
  [0, 1, 1, 1, 1, 2].forEach((cell, i) => draw(art.shadow[cell], i * 8, 16));
}

function drawHudNoise(draw, art, band, noise, question) {
  if (noise == null) {
    draw(art.hidden[band][question], 0, 0);
    return;
  }
  draw(art.boxes[band], 0, 1);
  [...String(Math.floor(noise / 10)).padStart(3)].forEach((digit, i) => {
    if (digit !== " ") draw(art.digits[digit], 8 + i * 8, 0);
  });
  draw(art.decimals[noise % 10], 32, 0);
  draw(art.percent, 40, 0);
}

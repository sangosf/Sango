//! Star patterns for the backdrop: the constellations the Star Force 1
//! bosses are named after (the nine FM-ians, Andromeda, and the three
//! Satellite Admins). Positions are real sky coordinates (right
//! ascension in hours, declination in degrees, visual magnitude) —
//! public astronomy data, not game art — projected flat at draw time.

/// One star: right ascension (hours), declination (degrees), magnitude.
pub struct Star(pub f32, pub f32, pub f32);

pub struct Constellation {
    /// Constellation and the SF1 boss it belongs to (debug gallery).
    pub name: &'static str,
    pub stars: &'static [Star],
    /// Stick-figure lines, as index pairs into `stars`.
    pub lines: &'static [(u8, u8)],
}

pub const ALL: &[Constellation] = &[
    // Taurus (Taurus Fire)
    Constellation {
        name: "Taurus · Taurus Fire",
        stars: &[
            Star(4.598, 16.51, 0.85), // 0 Aldebaran
            Star(5.438, 28.61, 1.65), // 1 Elnath
            Star(5.627, 21.14, 3.0),  // 2 zeta
            Star(4.477, 15.87, 3.4),  // 3 theta2
            Star(4.330, 15.63, 3.65), // 4 gamma
            Star(4.382, 17.54, 3.76), // 5 delta1
            Star(4.477, 19.18, 3.53), // 6 epsilon
            Star(4.011, 12.49, 3.4),  // 7 lambda
            Star(3.414, 9.03, 3.6),   // 8 omicron
            Star(3.791, 24.11, 2.87), // 9 Alcyone (Pleiades)
        ],
        lines: &[(2, 0), (0, 3), (3, 4), (4, 7), (7, 8), (1, 6), (6, 5), (5, 4)],
    },
    // Cygnus (Cygnus Wing)
    Constellation {
        name: "Cygnus · Cygnus Wing",
        stars: &[
            Star(20.690, 45.28, 1.25), // 0 Deneb
            Star(20.370, 40.26, 2.2),  // 1 Sadr
            Star(20.770, 33.97, 2.48), // 2 epsilon
            Star(19.750, 45.13, 2.87), // 3 delta
            Star(19.512, 27.96, 3.05), // 4 Albireo
            Star(21.216, 30.23, 3.2),  // 5 zeta
            Star(19.938, 35.08, 3.9),  // 6 eta
            Star(19.495, 51.73, 3.8),  // 7 iota
            Star(19.285, 53.37, 3.8),  // 8 kappa
        ],
        lines: &[(0, 1), (1, 6), (6, 4), (1, 3), (3, 7), (7, 8), (1, 2), (2, 5)],
    },
    // Lyra (Harp Note)
    Constellation {
        name: "Lyra · Harp Note",
        stars: &[
            Star(18.616, 38.78, 0.03), // 0 Vega
            Star(18.739, 39.61, 4.6),  // 1 epsilon
            Star(18.746, 37.61, 4.3),  // 2 zeta
            Star(18.908, 36.90, 4.3),  // 3 delta2
            Star(18.982, 32.69, 3.25), // 4 gamma
            Star(18.835, 33.36, 3.5),  // 5 beta
        ],
        lines: &[(0, 1), (0, 2), (1, 2), (2, 3), (3, 4), (4, 5), (5, 2)],
    },
    // Libra (Libra Scales)
    Constellation {
        name: "Libra · Libra Scales",
        stars: &[
            Star(14.848, -16.04, 2.75), // 0 Zubenelgenubi
            Star(15.283, -9.38, 2.6),   // 1 Zubeneschamali
            Star(15.592, -14.79, 3.9),  // 2 gamma
            Star(15.068, -25.28, 3.3),  // 3 sigma
            Star(15.617, -28.13, 3.6),  // 4 upsilon
            Star(15.645, -29.78, 3.7),  // 5 tau
        ],
        lines: &[(0, 1), (1, 2), (2, 0), (0, 3), (2, 4), (4, 5)],
    },
    // Ophiuchus (Queen Ophiuca)
    Constellation {
        name: "Ophiuchus · Queen Ophiuca",
        stars: &[
            Star(17.582, 12.56, 2.08),  // 0 Rasalhague
            Star(17.725, 4.57, 2.75),   // 1 Cebalrai
            Star(16.961, 9.38, 3.2),    // 2 kappa
            Star(16.239, -3.69, 2.75),  // 3 delta
            Star(16.305, -4.69, 3.2),   // 4 epsilon
            Star(16.619, -10.57, 2.55), // 5 zeta
            Star(17.173, -15.72, 2.43), // 6 Sabik
            Star(17.984, -9.77, 3.3),   // 7 nu
        ],
        lines: &[(0, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 1), (1, 0)],
    },
    // Gemini (Gemini Spark)
    Constellation {
        name: "Gemini · Gemini Spark",
        stars: &[
            Star(7.577, 31.89, 1.58), // 0 Castor
            Star(7.755, 28.03, 1.14), // 1 Pollux
            Star(6.629, 16.40, 1.9),  // 2 Alhena
            Star(6.383, 22.51, 2.9),  // 3 mu
            Star(6.732, 25.13, 3.0),  // 4 epsilon
            Star(7.335, 21.98, 3.5),  // 5 delta
            Star(7.068, 20.57, 3.9),  // 6 zeta
            Star(7.741, 24.40, 3.6),  // 7 kappa
            Star(7.186, 30.24, 4.4),  // 8 tau
            Star(6.248, 22.51, 3.3),  // 9 eta
        ],
        lines: &[(0, 1), (0, 8), (8, 4), (4, 3), (3, 9), (1, 5), (5, 6), (6, 2), (1, 7)],
    },
    // Cancer (Cancer Bubble)
    Constellation {
        name: "Cancer · Cancer Bubble",
        stars: &[
            Star(8.275, 9.19, 3.5),   // 0 beta
            Star(8.745, 18.15, 3.9),  // 1 delta
            Star(8.721, 21.47, 4.65), // 2 gamma
            Star(8.975, 11.86, 4.25), // 3 Acubens
            Star(8.778, 28.76, 4.0),  // 4 iota
        ],
        lines: &[(0, 1), (1, 2), (2, 4), (1, 3)],
    },
    // Lupus (Wolf Woods)
    Constellation {
        name: "Lupus · Wolf Woods",
        stars: &[
            Star(14.699, -47.39, 2.3),  // 0 alpha
            Star(14.976, -43.13, 2.7),  // 1 beta
            Star(15.586, -41.17, 2.8),  // 2 gamma
            Star(15.356, -40.65, 3.2),  // 3 delta
            Star(15.378, -44.69, 3.4),  // 4 epsilon
            Star(15.205, -52.10, 3.4),  // 5 zeta
            Star(16.002, -38.40, 3.4),  // 6 eta
            Star(15.364, -36.26, 3.55), // 7 phi1
        ],
        lines: &[(0, 1), (1, 3), (3, 2), (2, 6), (3, 7), (1, 4), (0, 5)],
    },
    // Corona Borealis (Crown Thunder)
    Constellation {
        name: "Corona Borealis · Crown Thunder",
        stars: &[
            Star(15.549, 31.36, 4.1),  // 0 theta
            Star(15.464, 29.11, 3.65), // 1 beta
            Star(15.578, 26.71, 2.2),  // 2 Alphecca
            Star(15.713, 26.30, 3.8),  // 3 gamma
            Star(15.826, 26.07, 4.6),  // 4 delta
            Star(15.960, 26.88, 4.1),  // 5 epsilon
            Star(16.024, 29.85, 4.95), // 6 iota
        ],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6)],
    },
    // Andromeda (Andromeda)
    Constellation {
        name: "Andromeda · Andromeda",
        stars: &[
            Star(0.140, 29.09, 2.06), // 0 Alpheratz
            Star(0.655, 30.86, 3.27), // 1 delta
            Star(1.162, 35.62, 2.05), // 2 Mirach
            Star(2.065, 42.33, 2.1),  // 3 Almach
            Star(0.614, 33.72, 4.35), // 4 pi
            Star(0.946, 38.50, 3.85), // 5 mu
            Star(0.830, 41.08, 4.5),  // 6 nu
        ],
        lines: &[(0, 1), (1, 2), (2, 3), (2, 5), (5, 6), (1, 4)],
    },
    // Pegasus (Pegasus Magic)
    Constellation {
        name: "Pegasus · Pegasus Magic",
        stars: &[
            Star(23.079, 15.21, 2.5),  // 0 Markab
            Star(23.063, 28.08, 2.4),  // 1 Scheat
            Star(0.220, 15.18, 2.8),   // 2 Algenib
            Star(0.140, 29.09, 2.06),  // 3 Alpheratz
            Star(21.736, 9.88, 2.4),   // 4 Enif
            Star(22.170, 6.20, 3.5),   // 5 theta
            Star(22.691, 10.83, 3.4),  // 6 zeta
            Star(22.717, 30.22, 2.95), // 7 eta
            Star(22.833, 24.60, 3.5),  // 8 mu
            Star(22.775, 23.57, 3.9),  // 9 lambda
        ],
        lines: &[
            (0, 1),
            (1, 3),
            (3, 2),
            (2, 0),
            (0, 6),
            (6, 5),
            (5, 4),
            (1, 7),
            (1, 8),
            (8, 9),
        ],
    },
    // Leo (Leo Kingdom)
    Constellation {
        name: "Leo · Leo Kingdom",
        stars: &[
            Star(10.139, 11.97, 1.35), // 0 Regulus
            Star(11.818, 14.57, 2.1),  // 1 Denebola
            Star(10.333, 19.84, 2.0),  // 2 Algieba
            Star(11.235, 20.52, 2.55), // 3 Zosma
            Star(11.237, 15.43, 3.3),  // 4 Chertan
            Star(9.764, 23.77, 3.0),   // 5 epsilon
            Star(9.879, 26.01, 3.9),   // 6 mu
            Star(10.278, 23.42, 3.45), // 7 zeta
            Star(10.122, 16.76, 3.5),  // 8 eta
        ],
        lines: &[(0, 8), (8, 2), (2, 7), (7, 6), (6, 5), (2, 3), (3, 1), (1, 4), (4, 0)],
    },
    // Draco (Dragon Sky)
    Constellation {
        name: "Draco · Dragon Sky",
        stars: &[
            Star(17.943, 51.49, 2.2),  // 0 Eltanin
            Star(17.507, 52.30, 2.8),  // 1 Rastaban
            Star(17.537, 55.18, 4.9),  // 2 nu
            Star(17.892, 56.87, 3.75), // 3 xi
            Star(19.209, 67.66, 3.1),  // 4 delta
            Star(19.803, 70.27, 4.0),  // 5 epsilon
            Star(18.351, 72.73, 3.55), // 6 chi
            Star(17.146, 65.71, 3.2),  // 7 zeta
            Star(16.400, 61.51, 2.7),  // 8 eta
            Star(16.031, 58.57, 4.0),  // 9 theta
            Star(15.415, 58.97, 3.3),  // 10 iota
            Star(14.073, 64.38, 3.65), // 11 Thuban
            Star(12.558, 69.79, 3.85), // 12 kappa
            Star(11.523, 69.33, 3.85), // 13 lambda
        ],
        lines: &[
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (3, 4),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 8),
            (8, 9),
            (9, 10),
            (10, 11),
            (11, 12),
            (12, 13),
        ],
    },
];

/// `c`'s stars flattened onto a plane around the constellation's
/// center (east to the left, north up, as seen on the sky) and scaled
/// so the longer side spans 1.0, centered on the origin. Also returns
/// each star's magnitude.
pub fn projected(c: &Constellation) -> Vec<(f32, f32, f32)> {
    let wrap = |d: f32| (d + 180.0).rem_euclid(360.0) - 180.0;
    let ra0 = c.stars[0].0 * 15.0;
    // Mean position, with right ascension unwrapped around the first
    // star so constellations straddling 0h (Pegasus, Andromeda) hold.
    let n = c.stars.len() as f32;
    let ra_c = ra0 + c.stars.iter().map(|s| wrap(s.0 * 15.0 - ra0)).sum::<f32>() / n;
    let dec_c = c.stars.iter().map(|s| s.1).sum::<f32>() / n;
    let cos = dec_c.to_radians().cos();
    let raw: Vec<(f32, f32)> = c
        .stars
        .iter()
        .map(|s| (-wrap(s.0 * 15.0 - ra_c) * cos, -(s.1 - dec_c)))
        .collect();
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for &(x, y) in &raw {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let span = (x1 - x0).max(y1 - y0).max(1e-3);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    raw.iter()
        .zip(c.stars)
        .map(|(&(x, y), s)| ((x - mx) / span, (y - my) / span, s.2))
        .collect()
}

static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The current pick's seed: drawn from the clock on first use, then
/// fixed until [`reroll`]. The backdrop folds it into its cache key.
pub fn seed() -> u64 {
    use std::sync::atomic::Ordering;
    let s = SEED.load(Ordering::Relaxed);
    if s != 0 {
        return s;
    }
    let fresh = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        | 1;
    match SEED.compare_exchange(0, fresh, Ordering::Relaxed, Ordering::Relaxed) {
        Ok(_) => fresh,
        Err(won) => won,
    }
}

/// New random pick (Debug tab). Takes effect on the next backdrop draw.
pub fn reroll() {
    let next = seed().wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(0x632b_e59b_d9b4_e019) | 1;
    SEED.store(next, std::sync::atomic::Ordering::Relaxed);
}

/// Which constellations the backdrop shows: `n` distinct indices into
/// [`ALL`], shuffled from [`seed`] — so the same pick holds for the
/// whole launch unless the Debug tab rerolls it.
pub fn picks(n: usize) -> Vec<usize> {
    let mut x = seed();
    let mut next = || {
        // xorshift64
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut idx: Vec<usize> = (0..ALL.len()).collect();
    for i in (1..idx.len()).rev() {
        idx.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    idx.truncate(n.min(ALL.len()));
    idx
}

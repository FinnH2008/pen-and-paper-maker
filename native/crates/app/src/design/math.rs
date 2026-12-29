//! Kleine Rechenhelfer für Schmiede und Würfel.
pub type V3 = [f32; 3];
pub type M3 = [V3; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
/// Farbe mal Farbe
pub fn tint(a: V3, b: V3) -> V3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn norm(a: V3) -> V3 {
    mul(a, 1.0 / len(a).max(1e-9))
}
pub fn mix(a: V3, b: V3, t: f32) -> V3 {
    add(mul(a, 1.0 - t), mul(b, t))
}
/// Matrix mal Vektor; `m` liegt zeilenweise vor.
pub fn apply(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
pub fn transpose(m: &M3) -> M3 {
    [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]]
}
pub fn matmul(a: &M3, b: &M3) -> M3 {
    let t = transpose(b);
    [apply(&t, a[0]), apply(&t, a[1]), apply(&t, a[2])]
}
/// Drehung um eine Achse (Rodrigues).
pub fn rotation(axis: V3, angle: f32) -> M3 {
    let [x, y, z] = norm(axis);
    let (s, c) = angle.sin_cos();
    let k = 1.0 - c;
    [[c + x * x * k, x * y * k - z * s, x * z * k + y * s], [y * x * k + z * s, c + y * y * k, y * z * k - x * s], [z * x * k - y * s, z * y * k + x * s, c + z * z * k]]
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// 0 bei `a`, 1 bei `b` (auch fallend), weich dazwischen.
pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
/// Weiches Rauschen, das sich nach `period` Gitterzellen wiederholt.
pub fn noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xi as i32, yi as i32);
    let at = |dx: i32, dy: i32| hash((xi + dx).rem_euclid(period), (yi + dy).rem_euclid(period), seed);
    lerp(lerp(at(0, 0), at(1, 0), ux), lerp(at(0, 1), at(1, 1), ux), uy)
}
/// Mehrere Lagen Rauschen, kachelbar für x, y in 0..1.
pub fn fbm(x: f32, y: f32, freq: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut f) = (0.0, 0.5, 0.0, freq);
    for o in 0..octaves {
        sum += noise(x * f as f32, y * f as f32, f, seed + o) * amp;
        total += amp;
        amp *= 0.5;
        f *= 2;
    }
    sum / total
}

/// Weiches Auslaufen, Überschwingen und Aufprallen für Bewegungen (0..1 → 0..1).
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
pub fn ease_in_out(t: f32) -> f32 {
    step(0.0, 1.0, t)
}
pub fn ease_back(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * u * u * u + 1.4 * u * u
}

pub fn to_linear(c: f32) -> f32 {
    c.powf(2.2)
}
/// Lineares Licht → Bildschirmwert 0..255, helle Stellen laufen weich aus.
pub fn display(c: f32) -> u8 {
    static LUT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        (0..4096)
            .map(|i| {
                let v = i as f32 / 512.0;
                let v = v * (1.0 + v * 0.06) / (1.0 + v * 0.5);
                (v.min(1.0).powf(1.0 / 2.2) * 255.0).round() as u8
            })
            .collect()
    });
    lut[((c.max(0.0) * 512.0) as usize).min(4095)]
}

/// Das Licht im Raum: warme Kerzen links oben, kühler Widerschein rechts unten. y zeigt nach oben, z zum Betrachter.
pub fn env(d: V3) -> V3 {
    const KEY: V3 = [-0.4915, 0.6881, 0.5338];
    const FILL: V3 = [0.8207, -0.2565, 0.5129];
    let mut c = mix([0.045, 0.03, 0.02], [0.15, 0.16, 0.18], step(-0.7, 0.9, d[1]));
    let k = dot(d, KEY).max(0.0);
    let k2 = k * k;
    let k4 = k2 * k2;
    c = add(c, mul([1.35, 1.0, 0.62], k4 * k2));
    let k16 = k4 * k4 * k4 * k4;
    c = add(c, mul([3.2, 2.7, 1.9], k16 * k16 * k16));
    let f = dot(d, FILL).max(0.0);
    let f4 = f * f * f * f;
    c = add(c, mul([0.16, 0.42, 0.46], f4 * f4));
    let band = 1.0 - ((d[1] - 0.12) * 5.0).abs();
    if band > 0.0 {
        c = add(c, mul([0.16, 0.13, 0.1], band));
    }
    c
}

pub fn reflect(d: V3, n: V3) -> V3 {
    sub(d, mul(n, 2.0 * dot(d, n)))
}

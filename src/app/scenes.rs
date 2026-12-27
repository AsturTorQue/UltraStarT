//! Moving backgrounds drawn by the program for songs with no video and no background picture.
//! Each one is a few dozen simple shapes per frame (no pictures, no shaders), so they cost
//! almost nothing. They move with the clock and pulse with the beat of the song.

use egui::{ecolor::HsvaGamma, Color32, Painter, Pos2, Rect, Stroke, Vec2};

/// The choices, in order: «automatic» picks one per song (always the same for a song).
/// (Index 6, the still gradient, stays where it was so saved choices keep their meaning.)
pub(super) const SCENES: [&str; 18] = [
    "Automático (uno por canción)",
    "Aurora",
    "Burbujas",
    "Estrellas",
    "Ondas",
    "Horizonte",
    "Degradado quieto",
    "Lluvia de luz",
    "Confeti",
    "Luciérnagas",
    "Ecualizador",
    "Focos",
    "Puntos",
    "Caleidoscopio",
    "Nieve",
    "Fuegos artificiales",
    "Panal",
    "Túnel",
];

/// Index of the plain gradient (the old background).
pub(super) const PLAIN: u8 = 6;

/// A number 0..1 that is always the same for (seed, i).
fn rnd(seed: u64, i: u64) -> f32 {
    let mut z = seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

/// The same seed for the same song.
pub(super) fn song_seed(artist: &str, title: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in artist.bytes().chain(*b"|").chain(title.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

fn hsv(h: f32, s: f32, v: f32, a: f32) -> Color32 {
    HsvaGamma { h: h.rem_euclid(1.0), s, v, a }.into()
}

/// Paint the background. `scene` as in SCENES; `t` seconds (a clock), `beat` the song's beats
/// (one per crotchet), for the pulse.
pub(super) fn paint(p: &Painter, r: Rect, scene: u8, seed: u64, t: f32, beat: f32) {
    // automatic: any of the moving ones (all but the still gradient)
    let moving: Vec<u8> = (1..SCENES.len() as u8).filter(|&k| k != PLAIN).collect();
    let kind = if scene == 0 { moving[(seed % moving.len() as u64) as usize] } else { scene };
    let hue = rnd(seed, 1);
    // the base: a dark gradient in the song's colour
    let n = 24;
    for k in 0..n {
        let f = k as f32 / n as f32;
        let c = hsv(hue + f * 0.08, 0.65, 0.22 * (1.0 - f) + 0.05, 1.0);
        let y0 = r.min.y + r.height() * f;
        p.rect_filled(Rect::from_min_max(Pos2::new(r.min.x, y0), Pos2::new(r.max.x, y0 + r.height() / n as f32 + 1.0)), 0.0, c);
    }
    if kind == PLAIN {
        return;
    }
    // a soft kick on every beat: 1 right on it, fading to 0
    let pulse = (1.0 - beat.rem_euclid(1.0)).powi(3);
    let (w, h) = (r.width(), r.height());
    let c = r.center();
    match kind {
        1 => {
            // aurora: wavy veils of light
            for k in 0..4 {
                let kf = k as f32;
                let (ph, sp, fq) = (rnd(seed, 10 + k) * std::f32::consts::TAU, 0.15 + rnd(seed, 20 + k) * 0.25, 1.5 + rnd(seed, 30 + k) * 2.0);
                let base = r.min.y + h * (0.22 + 0.13 * kf);
                let pts: Vec<Pos2> = (0..=40)
                    .map(|i| {
                        let x = i as f32 / 40.0;
                        let y = base + (x * fq * std::f32::consts::TAU + t * sp + ph).sin() * h * 0.06 + (x * 9.0 - t * 0.3 + kf).sin() * h * 0.025;
                        Pos2::new(r.min.x + x * w, y)
                    })
                    .collect();
                let col = hsv(hue + 0.12 * kf + 0.25, 0.7, 1.0, 1.0);
                p.add(egui::Shape::line(pts.clone(), Stroke::new(h * (0.09 + 0.02 * pulse), col.gamma_multiply(0.06))));
                p.add(egui::Shape::line(pts, Stroke::new(h * 0.025, col.gamma_multiply(0.12 + 0.05 * pulse))));
            }
        }
        2 => {
            // bubbles rising slowly, a little bigger on the beat
            for i in 0..28u64 {
                let sp = 0.03 + rnd(seed, 100 + i) * 0.05;
                let rise = (rnd(seed, 200 + i) + t * sp).rem_euclid(1.0);
                let rad = (8.0 + rnd(seed, 300 + i) * 34.0) * (1.0 + 0.12 * pulse) * (h / 800.0);
                let x = r.min.x + rnd(seed, 400 + i) * w + (t * 0.4 + i as f32).sin() * 18.0;
                let y = r.max.y + rad - rise * (h + 2.0 * rad);
                let col = hsv(hue + rnd(seed, 500 + i) * 0.3, 0.5, 1.0, 1.0);
                p.circle(Pos2::new(x, y), rad, col.gamma_multiply(0.08), Stroke::new(1.5_f32, col.gamma_multiply(0.25)));
            }
        }
        3 => {
            // stars flying towards you
            for i in 0..140u64 {
                let z = (rnd(seed, 600 + i) - t * (0.05 + 0.03 * pulse)).rem_euclid(1.0).max(0.02);
                let (x, y) = (rnd(seed, 700 + i) - 0.5, rnd(seed, 800 + i) - 0.5);
                let pos = c + Vec2::new(x / z * w * 0.25, y / z * h * 0.25);
                if !r.contains(pos) {
                    continue;
                }
                let near = 1.0 - z;
                p.circle_filled(pos, 0.6 + near * 2.4, hsv(hue + 0.5, 0.25, 1.0, 1.0).gamma_multiply(near));
            }
        }
        4 => {
            // rings born on every beat, with dots going round
            let maxr = w.max(h) * 0.6;
            for k in 0..6 {
                let age = beat.rem_euclid(1.0) + k as f32;
                let rad = age / 6.0 * maxr;
                let a = (1.0 - age / 6.0).max(0.0);
                p.circle_stroke(c, rad, Stroke::new(3.0 + 3.0 * a, hsv(hue + 0.05 * k as f32, 0.6, 1.0, 1.0).gamma_multiply(a * 0.3)));
            }
            for i in 0..14u64 {
                let orbit = h * (0.15 + rnd(seed, 900 + i) * 0.3);
                let ang = t * (0.1 + rnd(seed, 950 + i) * 0.3) * if i % 2 == 0 { 1.0 } else { -1.0 } + rnd(seed, 990 + i) * std::f32::consts::TAU;
                let pos = c + Vec2::new(ang.cos() * orbit * 1.4, ang.sin() * orbit);
                p.circle_filled(pos, 3.0 + 3.0 * pulse, hsv(hue + 0.3, 0.5, 1.0, 1.0).gamma_multiply(0.5));
            }
        }
        5 => {
            // a horizon: a big sun and a floor of lines running towards you
            let hz = r.min.y + h * 0.58;
            let sun_r = h * 0.2 * (1.0 + 0.03 * pulse);
            let sun_c = Pos2::new(c.x, hz - sun_r * 0.35);
            p.circle_filled(sun_c, sun_r, hsv(hue + 0.08, 0.7, 1.0, 1.0).gamma_multiply(0.55));
            let ground = hsv(hue, 0.65, 0.07, 1.0);
            // stripes cut into the lower half of the sun
            for k in 0..5 {
                let y = sun_c.y + (hz - sun_c.y) * (0.1 + 0.19 * k as f32);
                p.rect_filled(Rect::from_min_max(Pos2::new(sun_c.x - sun_r, y), Pos2::new(sun_c.x + sun_r, y + 1.5 + k as f32 * 1.2)), 0.0, hsv(hue, 0.65, 0.12, 1.0));
            }
            p.rect_filled(Rect::from_min_max(Pos2::new(r.min.x, hz), r.max), 0.0, ground);
            let line = hsv(hue + 0.55, 0.7, 1.0, 1.0);
            for k in 0..12 {
                let z = ((k as f32 + (t * 0.6).rem_euclid(1.0)) / 12.0).powi(2);
                let y = hz + (r.max.y - hz) * z;
                p.line_segment([Pos2::new(r.min.x, y), Pos2::new(r.max.x, y)], Stroke::new(1.0 + z * 1.5, line.gamma_multiply(0.08 + 0.25 * z)));
            }
            for i in -12..=12 {
                let x0 = c.x + i as f32 * w * 0.12;
                let x1 = c.x + i as f32 * w * 0.012;
                p.line_segment([Pos2::new(x0, r.max.y), Pos2::new(x1, hz)], Stroke::new(1.2_f32, line.gamma_multiply(0.15 + 0.12 * pulse)));
            }
        }
        7 => {
            // streaks of light falling at a slant
            for i in 0..80u64 {
                let sp = 0.25 + rnd(seed, 1000 + i) * 0.35;
                let fall = (rnd(seed, 1100 + i) + t * sp).rem_euclid(1.0);
                let len = h * (0.04 + rnd(seed, 1200 + i) * 0.08);
                let x = r.min.x + rnd(seed, 1300 + i) * (w + h * 0.3) - fall * h * 0.3;
                let y = r.min.y - len + fall * (h + len);
                let col = hsv(hue + 0.55, 0.35, 1.0, 1.0).gamma_multiply(0.12 + 0.25 * rnd(seed, 1400 + i) + 0.1 * pulse);
                p.line_segment([Pos2::new(x, y), Pos2::new(x - len * 0.3, y + len)], Stroke::new(1.5_f32, col));
            }
        }
        8 => {
            // confetti turning as it falls
            for i in 0..60u64 {
                let sp = 0.06 + rnd(seed, 1500 + i) * 0.08;
                let fall = (rnd(seed, 1600 + i) + t * sp).rem_euclid(1.0);
                let x = r.min.x + rnd(seed, 1700 + i) * w + (t * 1.3 + i as f32).sin() * 25.0;
                let y = r.min.y - 20.0 + fall * (h + 40.0);
                let ang = t * (1.0 + rnd(seed, 1800 + i) * 3.0) + i as f32;
                let (sx, sy) = (7.0 * (h / 800.0), 3.5 * (h / 800.0) * (t * 3.0 + i as f32).cos().abs().max(0.2));
                let (ca, sa) = (ang.cos(), ang.sin());
                let pts = [(-sx, -sy), (sx, -sy), (sx, sy), (-sx, sy)].map(|(a, b)| Pos2::new(x + a * ca - b * sa, y + a * sa + b * ca)).to_vec();
                let col = hsv(hue + rnd(seed, 1900 + i), 0.75, 1.0, 1.0).gamma_multiply(0.55);
                p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            }
        }
        9 => {
            // fireflies wandering and blinking
            for i in 0..40u64 {
                let (a, b) = (rnd(seed, 2000 + i) * 50.0, rnd(seed, 2100 + i) * 50.0);
                let x = r.min.x + (rnd(seed, 2200 + i) + 0.08 * (t * 0.21 + a).sin() + 0.04 * (t * 0.53 + b).cos()).rem_euclid(1.0) * w;
                let y = r.min.y + (rnd(seed, 2300 + i) + 0.08 * (t * 0.17 + b).sin() + 0.04 * (t * 0.47 + a).sin()).rem_euclid(1.0) * h;
                let blink = (0.5 + 0.5 * (t * (0.8 + rnd(seed, 2400 + i)) + a).sin()).powi(2);
                let col = hsv(hue + 0.15, 0.6, 1.0, 1.0);
                p.circle_filled(Pos2::new(x, y), 9.0 + 4.0 * pulse, col.gamma_multiply(0.07 * blink));
                p.circle_filled(Pos2::new(x, y), 2.2, col.gamma_multiply(0.3 + 0.6 * blink));
            }
        }
        10 => {
            // an equaliser: bars rising from the floor, bigger on the beat
            let n = 40;
            let bw = w / n as f32;
            for i in 0..n {
                let x = i as f32 / n as f32;
                let lvl = 0.25 + 0.2 * (x * 7.0 + t * 1.7).sin() + 0.15 * (x * 17.0 - t * 2.3 + rnd(seed, 2500) * 9.0).sin() + 0.25 * pulse * (1.0 - (x - 0.5).abs());
                let bh = h * 0.45 * lvl.clamp(0.03, 1.0);
                let col = hsv(hue + x * 0.3, 0.7, 1.0, 1.0);
                let bar = Rect::from_min_max(Pos2::new(r.min.x + i as f32 * bw + 2.0, r.max.y - bh), Pos2::new(r.min.x + (i + 1) as f32 * bw - 2.0, r.max.y));
                p.rect_filled(bar, 2.0, col.gamma_multiply(0.14));
                p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width(), 3.0)), 1.0, col.gamma_multiply(0.45));
            }
        }
        11 => {
            // stage spotlights swinging from the top
            for k in 0..4u64 {
                let kf = k as f32;
                let top = Pos2::new(r.min.x + w * (0.15 + 0.233 * kf), r.min.y - 10.0);
                let ang = (t * (0.35 + 0.1 * kf) + kf * 1.7 + rnd(seed, 2600 + k) * 3.0).sin() * 0.45;
                let len = h * 1.25;
                let half = 0.13 + 0.02 * pulse;
                let a = Pos2::new(top.x + (ang - half).sin() * len, top.y + (ang - half).cos() * len);
                let b = Pos2::new(top.x + (ang + half).sin() * len, top.y + (ang + half).cos() * len);
                let col = hsv(hue + 0.2 * kf, 0.5, 1.0, 1.0);
                p.add(egui::Shape::convex_polygon(vec![top, a, b], col.gamma_multiply(0.07 + 0.04 * pulse), Stroke::NONE));
                let mid = Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                p.line_segment([top, mid], Stroke::new(2.0_f32, col.gamma_multiply(0.06)));
            }
        }
        12 => {
            // a field of dots lit by a wave
            let (cols, rows) = (32, 18);
            let (dx, dy) = (w / cols as f32, h / rows as f32);
            for j in 0..rows {
                for i in 0..cols {
                    let (x, y) = (i as f32 / cols as f32, j as f32 / rows as f32);
                    let d = ((x - 0.5) * (x - 0.5) * 3.0 + (y - 0.5) * (y - 0.5)).sqrt();
                    let v = 0.5 + 0.5 * (d * 14.0 - t * 2.0).sin() * (x * 5.0 + t * 0.4).cos();
                    let pos = Pos2::new(r.min.x + (i as f32 + 0.5) * dx, r.min.y + (j as f32 + 0.5) * dy);
                    p.circle_filled(pos, 1.5 + v * 2.5 + pulse * 0.8, hsv(hue + 0.4 + v * 0.15, 0.6, 1.0, 1.0).gamma_multiply(0.08 + 0.25 * v));
                }
            }
        }
        13 => {
            // a kaleidoscope: a few shapes repeated round the centre
            let rot = t * 0.12;
            for k in 0..3u64 {
                let kf = k as f32;
                let dist = h * (0.12 + 0.12 * kf) * (1.0 + 0.06 * pulse);
                let size = h * (0.07 + 0.03 * kf);
                for m in 0..8 {
                    let a = rot * if k % 2 == 0 { 1.0 } else { -1.0 } + m as f32 * std::f32::consts::TAU / 8.0 + kf * 0.4;
                    let cen = c + Vec2::new(a.cos(), a.sin()) * dist;
                    let pts: Vec<Pos2> = (0..3).map(|q| {
                        let b = a + q as f32 * std::f32::consts::TAU / 3.0 + t * 0.3;
                        cen + Vec2::new(b.cos(), b.sin()) * size
                    }).collect();
                    let col = hsv(hue + 0.12 * kf + 0.3, 0.7, 1.0, 1.0);
                    p.add(egui::Shape::convex_polygon(pts, col.gamma_multiply(0.07), Stroke::new(1.0_f32, col.gamma_multiply(0.3))));
                }
            }
        }
        14 => {
            // snow, slow and swaying
            for i in 0..90u64 {
                let near = rnd(seed, 2700 + i);
                let fall = (rnd(seed, 2800 + i) + t * (0.02 + near * 0.05)).rem_euclid(1.0);
                let x = r.min.x + rnd(seed, 2900 + i) * w + (t * (0.3 + near) + i as f32).sin() * 20.0 * (0.5 + near);
                let y = r.min.y - 5.0 + fall * (h + 10.0);
                p.circle_filled(Pos2::new(x, y), 1.0 + near * 2.8, Color32::WHITE.gamma_multiply(0.2 + 0.5 * near));
            }
        }
        15 => {
            // fireworks: one burst every two beats, somewhere new each time
            for k in 0..3 {
                let shot = (beat / 2.0).floor() - k as f32;
                let age = (beat / 2.0 - shot) / 3.0;
                if age > 1.0 || shot < 0.0 {
                    continue;
                }
                let sid = shot as u64;
                let o = Pos2::new(r.min.x + w * (0.15 + 0.7 * rnd(seed, 3000 + sid)), r.min.y + h * (0.15 + 0.35 * rnd(seed, 3100 + sid)));
                let col = hsv(hue + rnd(seed, 3200 + sid), 0.7, 1.0, 1.0);
                let reach = h * (0.18 + 0.1 * rnd(seed, 3300 + sid));
                for q in 0..28 {
                    let a = q as f32 * std::f32::consts::TAU / 28.0;
                    let d = reach * (1.0 - (1.0 - age).powi(3));
                    let pos = o + Vec2::new(a.cos() * d, a.sin() * d + age * age * h * 0.12);
                    p.circle_filled(pos, 2.2 * (1.0 - age) + 0.5, col.gamma_multiply((1.0 - age) * 0.8));
                }
            }
        }
        16 => {
            // a honeycomb whose cells light up in a slow wave
            let rad = h / 14.0;
            let (dx, dy) = (rad * 3.0_f32.sqrt(), rad * 1.5);
            let rows = (h / dy) as i32 + 2;
            let cols = (w / dx) as i32 + 2;
            for j in 0..rows {
                for i in 0..cols {
                    let cx = r.min.x + i as f32 * dx + if j % 2 == 1 { dx / 2.0 } else { 0.0 };
                    let cy = r.min.y + j as f32 * dy;
                    let v = (0.5 + 0.5 * ((cx - r.min.x) / w * 6.0 + (cy - r.min.y) / h * 3.0 - t * 0.8).sin()).powi(3);
                    let pts: Vec<Pos2> = (0..6).map(|q| {
                        let a = std::f32::consts::TAU / 6.0 * q as f32 + std::f32::consts::FRAC_PI_6;
                        Pos2::new(cx + a.cos() * rad * 0.92, cy + a.sin() * rad * 0.92)
                    }).collect();
                    let col = hsv(hue + 0.5, 0.6, 1.0, 1.0);
                    p.add(egui::Shape::convex_polygon(pts, col.gamma_multiply(0.1 * v + 0.04 * pulse * v), Stroke::new(1.0_f32, col.gamma_multiply(0.06 + 0.12 * v))));
                }
            }
        }
        17 => {
            // a tunnel of squares coming towards you, turning
            for k in 0..14 {
                let z = ((k as f32 + (t * 0.5).rem_euclid(1.0)) / 14.0).max(0.01);
                let size = z * z * w.max(h) * 0.9;
                let a = t * 0.15 + (1.0 - z) * 1.5;
                let pts: Vec<Pos2> = (0..4).map(|q| {
                    let b = a + q as f32 * std::f32::consts::FRAC_PI_2;
                    c + Vec2::new(b.cos(), b.sin()) * size
                }).collect();
                let col = hsv(hue + z * 0.3, 0.7, 1.0, 1.0);
                p.add(egui::Shape::closed_line(pts, Stroke::new(1.0 + 3.0 * z, col.gamma_multiply(0.08 + 0.3 * z * (0.7 + 0.3 * pulse)))));
            }
        }
        _ => {}
    }
}

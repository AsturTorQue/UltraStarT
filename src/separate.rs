//! Built-in vocal isolation (no external tools): centre-channel extraction in the
//! frequency domain plus harmonic/percussive separation to remove drums.

use crate::analysis::{resample_to, Progress};
use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;

pub const SEP_SR: u32 = 22050;

/// Returns (vocals, instrumental), mono at SEP_SR.
pub fn isolate_vocals(channels: &[Vec<f32>], sr: u32, strength: f32, progress: &Progress) -> (Vec<f32>, Vec<f32>) {
    let n_fft = 2048usize;
    let hop = 512usize;
    let bins = n_fft / 2 + 1;
    progress.set(0.02);
    let l = resample_to(&channels[0], sr, SEP_SR);
    let r = if channels.len() > 1 { resample_to(&channels[1], sr, SEP_SR) } else { l.clone() };
    let stereo = channels.len() > 1;
    let len = l.len().min(r.len());
    progress.set(0.1);
    let frames = if len > n_fft { (len - n_fft) / hop + 1 } else { 0 };
    let win: Vec<f32> = (0..n_fft).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n_fft as f32).cos()).collect();
    let mut planner = FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(n_fft);
    let inv = planner.plan_fft_inverse(n_fft);

    // frequency weighting: keep the singing range
    let hz = |k: usize| k as f32 * SEP_SR as f32 / n_fft as f32;
    let band: Vec<f32> = (0..bins)
        .map(|k| {
            let f = hz(k);
            let lo = ((f - 80.0) / 80.0).clamp(0.0, 1.0);
            let hi = ((11000.0 - f) / 3000.0).clamp(0.0, 1.0);
            lo * hi
        })
        .collect();
    let power = 1.0 + strength * 5.0;

    // pass 1: centre-extracted mid spectrum
    let mut mid = vec![Complex32::new(0.0, 0.0); frames * bins];
    let mut mixspec = vec![Complex32::new(0.0, 0.0); frames * bins];
    let mut bl = vec![Complex32::new(0.0, 0.0); n_fft];
    let mut br = vec![Complex32::new(0.0, 0.0); n_fft];
    for f in 0..frames {
        if f % 200 == 0 {
            progress.set(0.1 + 0.35 * f as f32 / frames.max(1) as f32);
        }
        let o = f * hop;
        for i in 0..n_fft {
            bl[i] = Complex32::new(l[o + i] * win[i], 0.0);
            br[i] = Complex32::new(r[o + i] * win[i], 0.0);
        }
        fwd.process(&mut bl);
        if stereo {
            fwd.process(&mut br);
        }
        for k in 0..bins {
            let (a, b) = if stereo { (bl[k], br[k]) } else { (bl[k], bl[k]) };
            let m = (a + b) * 0.5;
            mixspec[f * bins + k] = m;
            let mask = if stereo {
                let num = 2.0 * (a * b.conj()).re;
                let den = a.norm_sqr() + b.norm_sqr() + 1e-12;
                (num / den).clamp(0.0, 1.0).powf(power)
            } else {
                1.0
            };
            mid[f * bins + k] = m * (mask * band[k]);
        }
    }
    // pass 2: harmonic mask (median across time vs across frequency)
    let mag: Vec<f32> = mid.iter().map(|c| c.norm()).collect();
    let half_t = 8usize;
    let half_f = 8usize;
    let mut out_v = vec![0.0f32; len];
    let mut out_i = vec![0.0f32; len];
    let mut norm = vec![0.0f32; len];
    let mut buf = vec![Complex32::new(0.0, 0.0); n_fft];
    let mut bufi = vec![Complex32::new(0.0, 0.0); n_fft];
    let mut tmp: Vec<f32> = Vec::with_capacity(32);
    let hp_strength = 0.5 + strength;
    for f in 0..frames {
        if f % 200 == 0 {
            progress.set(0.45 + 0.5 * f as f32 / frames.max(1) as f32);
        }
        for k in 0..bins {
            let m = mid[f * bins + k];
            let mut v = Complex32::new(0.0, 0.0);
            if mag[f * bins + k] > 1e-9 {
                tmp.clear();
                for ff in f.saturating_sub(half_t)..(f + half_t + 1).min(frames) {
                    tmp.push(mag[ff * bins + k]);
                }
                let h = median_of(&mut tmp);
                tmp.clear();
                for kk in k.saturating_sub(half_f)..(k + half_f + 1).min(bins) {
                    tmp.push(mag[f * bins + kk]);
                }
                let p = median_of(&mut tmp) * hp_strength;
                let hm = h * h / (h * h + p * p + 1e-12);
                v = m * hm;
            }
            buf[k] = v;
            bufi[k] = mixspec[f * bins + k] - v;
            if k > 0 && k < n_fft / 2 {
                buf[n_fft - k] = v.conj();
                bufi[n_fft - k] = bufi[k].conj();
            }
        }
        inv.process(&mut buf);
        inv.process(&mut bufi);
        let o = f * hop;
        for i in 0..n_fft {
            out_v[o + i] += buf[i].re / n_fft as f32 * win[i];
            out_i[o + i] += bufi[i].re / n_fft as f32 * win[i];
            norm[o + i] += win[i] * win[i];
        }
    }
    for i in 0..len {
        if norm[i] > 1e-3 {
            out_v[i] /= norm[i];
            out_i[i] /= norm[i];
        }
    }
    // normalise vocal level
    let peak = out_v.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
    if peak > 1e-6 {
        let g = 0.9 / peak;
        out_v.iter_mut().for_each(|v| *v *= g);
    }
    progress.set(1.0);
    (out_v, out_i)
}


/// Split a vocal track into the lead voice (the main melody) and the backing vocals / choirs.
///
/// The lead is followed with a pitch tracker and kept with a harmonic comb that sits on its
/// harmonics; whatever sings at other pitches (harmonies, choirs) goes to the backing track.
/// When the vocal track is stereo, wide (side-panned) parts also count as backing.
/// Returns (lead, backing) mono at `SEP_SR`.
pub fn split_lead(vocal_ch: &[Vec<f32>], sr: u32, strength: f32, progress: &Progress) -> (Vec<f32>, Vec<f32>) {
    use crate::analysis::{track_pitch, AnalysisSettings, ANALYSIS_SR, FRAME_OFFSET_S, HOP_S};
    let n_fft = 2048usize;
    let hop = 512usize;
    let bins = n_fft / 2 + 1;
    progress.set(0.02);
    let l = resample_to(&vocal_ch[0], sr, SEP_SR);
    let r = if vocal_ch.len() > 1 { resample_to(&vocal_ch[1], sr, SEP_SR) } else { l.clone() };
    let stereo = vocal_ch.len() > 1;
    let len = l.len().min(r.len());
    let mono: Vec<f32> = (0..len).map(|i| 0.5 * (l[i] + r[i])).collect();

    // the lead melody
    let x16 = resample_to(&mono, SEP_SR, ANALYSIS_SR);
    let track = track_pitch(&x16, &AnalysisSettings::default(), progress, 0.05, 0.45);
    let f0_at = |t: f64| -> Option<f32> {
        let i = ((t - FRAME_OFFSET_S) / HOP_S).round();
        if i < 0.0 {
            return None;
        }
        let i = i as usize;
        // median of a few frames: steadier than one frame
        let mut v: Vec<f32> = (i.saturating_sub(2)..(i + 3).min(track.midi.len())).map(|k| track.midi[k]).filter(|m| !m.is_nan()).collect();
        if v.len() < 2 {
            return None;
        }
        Some(crate::audio::midi_to_hz(median_of(&mut v) as f64) as f32)
    };

    let frames = if len > n_fft { (len - n_fft) / hop + 1 } else { 0 };
    let win: Vec<f32> = (0..n_fft).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n_fft as f32).cos()).collect();
    let mut planner = FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(n_fft);
    let inv = planner.plan_fft_inverse(n_fft);
    let hz = |k: usize| k as f32 * SEP_SR as f32 / n_fft as f32;
    let sharp = 0.6 + strength * 1.8;
    let mut out = vec![0.0f32; len + n_fft];
    let mut norm = vec![0.0f32; len + n_fft];
    let mut bl = vec![Complex32::new(0.0, 0.0); n_fft];
    let mut br = vec![Complex32::new(0.0, 0.0); n_fft];
    for f in 0..frames {
        if f % 200 == 0 {
            progress.set(0.45 + 0.5 * f as f32 / frames.max(1) as f32);
        }
        let o = f * hop;
        for i in 0..n_fft {
            bl[i] = Complex32::new(l[o + i] * win[i], 0.0);
            br[i] = Complex32::new(r[o + i] * win[i], 0.0);
        }
        fwd.process(&mut bl);
        fwd.process(&mut br);
        let t = (o + n_fft / 2) as f64 / SEP_SR as f64;
        let f0 = f0_at(t);
        for k in 0..bins {
            let fr = hz(k);
            let mut m = match f0 {
                Some(f0) if fr >= f0 * 0.6 => {
                    let h = (fr / f0).round().max(1.0);
                    let d = (fr - h * f0).abs();
                    let bw = 24.0 + 0.025 * fr; // window width plus some vibrato
                    let comb = (-(d / bw) * (d / bw)).exp();
                    if fr > 5500.0 {
                        comb.max(0.6) // breath and "s" sounds: mostly the lead
                    } else {
                        comb
                    }
                }
                Some(_) => 0.05, // below the lead's fundamental: not the lead
                None => 0.55,    // consonants and pauses: shared
            };
            if stereo {
                let a = bl[k];
                let b = br[k];
                let e = a.norm_sqr() + b.norm_sqr();
                if e > 1e-12 {
                    let centre = (2.0 * (a.re * b.re + a.im * b.im)).max(0.0) / e;
                    m *= centre.powf(strength * 1.5);
                }
            }
            let m = m.clamp(0.0, 1.0).powf(sharp);
            let v = (bl[k] + br[k]) * 0.5 * m;
            bl[k] = v;
            if k > 0 && k < n_fft / 2 {
                bl[n_fft - k] = v.conj();
            }
        }
        inv.process(&mut bl);
        for i in 0..n_fft {
            out[o + i] += bl[i].re / n_fft as f32 * win[i];
            norm[o + i] += win[i] * win[i];
        }
    }
    out.truncate(len);
    for i in 0..len {
        if norm[i] > 1e-3 {
            out[i] /= norm[i];
        }
    }
    let backing: Vec<f32> = (0..len).map(|i| mono[i] - out[i]).collect();
    progress.set(1.0);
    (out, backing)
}

fn median_of(v: &mut [f32]) -> f32 {
    let mid = v.len() / 2;
    let (_, m, _) = v.select_nth_unstable_by(mid, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    *m
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolates_centre_and_is_fast() {
        let sr = 44100u32;
        let n = sr as usize * 180;
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let voice = 0.3 * (2.0 * std::f32::consts::PI * 330.0 * t).sin();
            let guitar = 0.3 * (2.0 * std::f32::consts::PI * 523.0 * t).sin();
            l[i] = voice + guitar; // guitar hard left
            r[i] = voice;
        }
        let p = Progress::new();
        let t0 = std::time::Instant::now();
        let (v, _i) = isolate_vocals(&[l, r], sr, 0.5, &p);
        let secs = t0.elapsed().as_secs_f32();
        println!("3 min stereo isolated in {secs:.1}s");
        // measure 330 Hz vs 523 Hz energy in the result (middle second)
        let s = &v[SEP_SR as usize * 60..SEP_SR as usize * 61];
        let goertzel = |f: f32| {
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (k, x) in s.iter().enumerate() {
                let a = 2.0 * std::f32::consts::PI * f * k as f32 / SEP_SR as f32;
                re += x * a.cos();
                im += x * a.sin();
            }
            (re * re + im * im).sqrt()
        };
        let (vo, gu) = (goertzel(330.0), goertzel(523.0));
        println!("voice {vo:.1} guitar {gu:.1}");
        assert!(vo > gu * 5.0);
        assert!(secs < 30.0);
    }

    #[test]
    fn separates_lead_from_choir() {
        let sr = 44100u32;
        let n = sr as usize * 6;
        let tone = |f: f32, t: f32| (1..=3).map(|h| (2.0 * std::f32::consts::PI * f * h as f32 * t).sin() / h as f32).sum::<f32>();
        let mix: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                0.3 * tone(220.0, t) + 0.12 * tone(277.2, t)
            })
            .collect();
        let p = Progress::new();
        let t0 = std::time::Instant::now();
        let (lead, back) = split_lead(&[mix], sr, 0.6, &p);
        println!("6 s split in {:.2}s", t0.elapsed().as_secs_f32());
        let g = |s: &[f32], f: f32| {
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (k, x) in s.iter().enumerate() {
                let a = 2.0 * std::f32::consts::PI * f * k as f32 / SEP_SR as f32;
                re += x * a.cos();
                im += x * a.sin();
            }
            (re * re + im * im).sqrt()
        };
        let a = SEP_SR as usize * 2;
        let (l, b) = (&lead[a..a + SEP_SR as usize], &back[a..a + SEP_SR as usize]);
        let (l_lead, l_choir) = (g(l, 220.0), g(l, 277.2));
        let (b_lead, b_choir) = (g(b, 220.0), g(b, 277.2));
        println!("lead track: lead {l_lead:.1} choir {l_choir:.1} · backing track: lead {b_lead:.1} choir {b_choir:.1}");
        assert!(l_lead > l_choir * 8.0, "the lead track keeps the lead");
        assert!(b_choir > b_lead * 3.0, "the backing track keeps the choir");
    }
}

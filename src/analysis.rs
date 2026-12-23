//! Pitch tracking (YIN), tempo / beat detection, note segmentation and quantisation.

use crate::song::Note;
use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const ANALYSIS_SR: u32 = 16000;
pub const HOP: usize = 160; // 10 ms
pub const HOP_S: f64 = HOP as f64 / ANALYSIS_SR as f64;
/// time of the centre of frame 0
pub const FRAME_OFFSET_S: f64 = 512.0 / ANALYSIS_SR as f64;

/// The pitch-track frame that sounds at `t` seconds (rounded), never past `len`.
pub fn frame_at(t: f64, len: usize) -> usize {
    (((t - FRAME_OFFSET_S) / HOP_S).round().max(0.0) as usize).min(len)
}

/// The moment (seconds) of pitch-track frame `f`.
pub fn frame_time(f: usize) -> f64 {
    f as f64 * HOP_S + FRAME_OFFSET_S
}

/// The text gets #BPM = tempo × 4: a finer grid, so notes sit closer to the voice.
pub const DEFAULT_BPM_MULTIPLIER: f64 = 4.0;

#[derive(Clone, Debug)]
pub struct AnalysisSettings {
    pub vocal_focus: bool,
    /// YIN threshold (lower = stricter)
    pub yin_threshold: f32,
    /// frames quieter than (loudest - gate) dB are silence
    pub energy_gate_db: f32,
    pub min_midi: f32,
    pub max_midi: f32,
    pub min_note_ms: f32,
    pub split_semitones: f32,
    pub phrase_gap_s: f32,
    pub max_line_notes: usize,
    /// Use this tempo instead of detecting
    pub tempo_override: Option<f64>,
    /// #BPM = tempo * this (1 = beats are sixteenth notes; 4, the default, = finer grid)
    pub bpm_multiplier: f64,
    pub fill_small_gaps: bool,
    pub golden_long_notes: bool,
    /// False-note filter: 0 = keep everything, 1 = very strict (drops quiet, wobbly or lonely blips)
    pub strictness: f32,
}

impl Default for AnalysisSettings {
    fn default() -> Self {
        AnalysisSettings {
            vocal_focus: true,
            yin_threshold: 0.2,
            energy_gate_db: 35.0,
            min_midi: 40.0,
            max_midi: 84.0,
            min_note_ms: 90.0,
            split_semitones: 0.8,
            phrase_gap_s: 0.55,
            max_line_notes: 14,
            tempo_override: None,
            bpm_multiplier: DEFAULT_BPM_MULTIPLIER,
            fill_small_gaps: true,
            golden_long_notes: false,
            strictness: 0.4,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PitchTrack {
    /// MIDI value per 10ms frame, NaN = unvoiced
    pub midi: Vec<f32>,
    pub conf: Vec<f32>,
    pub db: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct AnalysisResult {
    pub track: PitchTrack,
    pub tempo: f64,
    pub bpm: f64,
    pub gap_ms: f64,
    pub notes: Vec<Note>,
    pub key_name: String,
}

pub struct Progress {
    pub value: AtomicU32, // 0..1000
}
impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress { value: AtomicU32::new(0) })
    }
    pub fn set(&self, f: f32) {
        self.value.store((f.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed)
    }
    pub fn get(&self) -> f32 {
        self.value.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

// ---------------------------------------------------------------- filters

struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
impl Biquad {
    fn new(kind: &str, f: f32, q: f32, sr: f32) -> Biquad {
        let w = 2.0 * std::f32::consts::PI * f / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let (b0, b1, b2) = if kind == "lp" {
            ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0)
        } else {
            ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0)
        };
        let a0 = 1.0 + alpha;
        Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: -2.0 * c / a0, a2: (1.0 - alpha) / a0, z1: 0.0, z2: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub fn resample_to(input: &[f32], sr: u32, target: u32) -> Vec<f32> {
    if sr == target {
        return input.to_vec();
    }
    let mut x = input.to_vec();
    if target < sr {
        // anti-alias: two passes of a low-pass at 0.45 * target
        for _ in 0..2 {
            let mut f = Biquad::new("lp", target as f32 * 0.45, 0.707, sr as f32);
            for v in x.iter_mut() {
                *v = f.run(*v);
            }
        }
    }
    let ratio = sr as f64 / target as f64;
    let n = (x.len() as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = i as f64 * ratio;
        let k = p as usize;
        let fr = (p - k as f64) as f32;
        let a = x[k.min(x.len() - 1)];
        let b = x[(k + 1).min(x.len() - 1)];
        out.push(a + (b - a) * fr);
    }
    out
}

/// Emphasise the singing voice: centre of stereo image, 100 Hz..3 kHz band.
pub fn vocal_focus(channels: &[Vec<f32>], sr: u32) -> Vec<f32> {
    let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let mut x: Vec<f32> = if channels.len() >= 2 {
        // centre minus a little of the side signal reduces wide-panned instruments
        (0..len)
            .map(|i| {
                let m = (channels[0][i] + channels[1][i]) * 0.5;
                let s = (channels[0][i] - channels[1][i]) * 0.5;
                m - 0.3 * s.abs().min(m.abs()) * m.signum()
            })
            .collect()
    } else {
        channels.first().cloned().unwrap_or_default()
    };
    let mut hp1 = Biquad::new("hp", 100.0, 0.707, sr as f32);
    let mut hp2 = Biquad::new("hp", 100.0, 0.707, sr as f32);
    let mut lp = Biquad::new("lp", 3000.0, 0.707, sr as f32);
    for v in x.iter_mut() {
        *v = lp.run(hp2.run(hp1.run(*v)));
    }
    x
}

// ---------------------------------------------------------------- pitch

pub fn track_pitch(x: &[f32], s: &AnalysisSettings, progress: &Progress, p0: f32, p1: f32) -> PitchTrack {
    let sr = ANALYSIS_SR as f32;
    let w = 1024usize;
    let tau_max = ((sr / crate::audio::midi_to_hz(s.min_midi as f64 - 1.0) as f32) as usize).min(w / 2 - 1);
    let tau_min = ((sr / crate::audio::midi_to_hz(s.max_midi as f64 + 1.0) as f32) as usize).max(2);
    let nwin = w - tau_max; // integration window
    let fft_n = 2048usize;
    let mut planner = FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(fft_n);
    let inv = planner.plan_fft_inverse(fft_n);
    let frames = if x.len() > w { (x.len() - w) / HOP + 1 } else { 0 };
    let mut midi = vec![f32::NAN; frames];
    let mut conf = vec![0.0f32; frames];
    let mut db = vec![-120.0f32; frames];
    let mut a = vec![Complex32::new(0.0, 0.0); fft_n];
    let mut b = vec![Complex32::new(0.0, 0.0); fft_n];
    let mut prefix = vec![0.0f64; w + 1];
    let mut d = vec![0.0f32; tau_max + 1];
    for fi in 0..frames {
        if fi % 500 == 0 {
            progress.set(p0 + (p1 - p0) * fi as f32 / frames.max(1) as f32);
        }
        let frame = &x[fi * HOP..fi * HOP + w];
        let mut e = 0.0f64;
        for i in 0..w {
            prefix[i + 1] = prefix[i] + (frame[i] as f64) * (frame[i] as f64);
        }
        for &v in &frame[w / 4..w * 3 / 4] {
            e += (v as f64) * (v as f64);
        }
        let rms = (e / (w / 2) as f64).sqrt();
        db[fi] = 20.0 * (rms + 1e-9).log10() as f32;
        if rms < 1e-5 {
            continue;
        }
        for i in 0..fft_n {
            a[i] = Complex32::new(if i < w { frame[i] } else { 0.0 }, 0.0);
            b[i] = Complex32::new(if i < nwin { frame[i] } else { 0.0 }, 0.0);
        }
        fwd.process(&mut a);
        fwd.process(&mut b);
        for i in 0..fft_n {
            a[i] *= b[i].conj();
        }
        inv.process(&mut a);
        let e1 = prefix[nwin];
        d[0] = 0.0;
        for tau in 1..=tau_max {
            let r = a[tau].re as f64 / fft_n as f64;
            let e2 = prefix[tau + nwin] - prefix[tau];
            d[tau] = (e1 + e2 - 2.0 * r).max(0.0) as f32;
        }
        // cumulative mean normalised difference
        let mut run = 0.0f32;
        let mut cm = vec![1.0f32; tau_max + 1];
        for tau in 1..=tau_max {
            run += d[tau];
            cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
        }
        let mut best = None;
        let mut tau = tau_min;
        while tau <= tau_max {
            if cm[tau] < s.yin_threshold {
                while tau < tau_max && cm[tau + 1] < cm[tau] {
                    tau += 1;
                }
                best = Some(tau);
                break;
            }
            tau += 1;
        }
        let tau = match best {
            Some(t) => t,
            None => {
                let mut bt = tau_min;
                for t in tau_min..=tau_max {
                    if cm[t] < cm[bt] {
                        bt = t;
                    }
                }
                conf[fi] = 1.0 - cm[bt];
                continue;
            }
        };
        let mut t = tau as f32;
        if tau > 1 && tau < tau_max {
            let (y0, y1, y2) = (cm[tau - 1], cm[tau], cm[tau + 1]);
            let den = y0 - 2.0 * y1 + y2;
            if den.abs() > 1e-9 {
                t += 0.5 * (y0 - y2) / den;
            }
        }
        let f = sr / t;
        let m = 69.0 + 12.0 * (f / 440.0).log2();
        conf[fi] = 1.0 - cm[tau];
        if m >= s.min_midi - 1.0 && m <= s.max_midi + 1.0 {
            midi[fi] = m;
        }
    }
    // energy gate
    let max_db = db.iter().cloned().fold(-120.0f32, f32::max);
    for i in 0..frames {
        if db[i] < max_db - s.energy_gate_db {
            midi[i] = f32::NAN;
        }
    }
    // median smoothing (5 frames) over voiced values, remove octave glitches
    let raw = midi.clone();
    for i in 0..frames {
        if raw[i].is_nan() {
            continue;
        }
        let mut v: Vec<f32> = (i.saturating_sub(2)..(i + 3).min(frames)).map(|k| raw[k]).filter(|x| !x.is_nan()).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let med = v[v.len() / 2];
        let mut val = raw[i];
        if (val - med).abs() > 9.0 {
            val = med;
        }
        midi[i] = val;
    }
    // remove isolated voiced blips (< 3 frames)
    let mut i = 0;
    while i < frames {
        if midi[i].is_nan() {
            i += 1;
            continue;
        }
        let s0 = i;
        while i < frames && !midi[i].is_nan() {
            i += 1;
        }
        if i - s0 < 3 {
            for m in &mut midi[s0..i] {
                *m = f32::NAN;
            }
        }
    }
    PitchTrack { midi, conf, db }
}

// ---------------------------------------------------------------- tempo

pub fn onset_envelope(x: &[f32]) -> Vec<f32> {
    let n = 1024usize;
    let frames = if x.len() > n { (x.len() - n) / HOP + 1 } else { 0 };
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()).collect();
    let mut prev = vec![0.0f32; n / 2];
    let mut env = vec![0.0f32; frames];
    let mut buf = vec![Complex32::new(0.0, 0.0); n];
    for fi in 0..frames {
        let fr = &x[fi * HOP..fi * HOP + n];
        for i in 0..n {
            buf[i] = Complex32::new(fr[i] * win[i], 0.0);
        }
        fft.process(&mut buf);
        let mut flux = 0.0;
        for k in 1..n / 2 {
            let m = (1.0 + 100.0 * buf[k].norm()).ln();
            let dlt = m - prev[k];
            if dlt > 0.0 {
                flux += dlt;
            }
            prev[k] = m;
        }
        env[fi] = flux;
    }
    // subtract local mean
    let w = 30;
    let mut out = vec![0.0f32; frames];
    let mut sum = 0.0f32;
    let mut q = std::collections::VecDeque::new();
    for i in 0..frames + w {
        if i < frames {
            sum += env[i];
            q.push_back(env[i]);
        }
        if q.len() > 2 * w + 1 {
            sum -= q.pop_front().unwrap();
        }
        if i >= w {
            let c = i - w;
            let mean = sum / q.len() as f32;
            out[c] = (env[c] - mean).max(0.0);
        }
    }
    out
}

/// Returns (tempo in quarter-notes per minute, phase of first beat in seconds).
pub fn estimate_tempo(env: &[f32], tempo_override: Option<f64>) -> (f64, f64) {
    let fps = 1.0 / HOP_S;
    let tempo = if let Some(t) = tempo_override {
        t
    } else {
        // candidate tempos 70..180; autocorrelation computed up to 4x the longest lag
        let lag_min = (fps * 60.0 / 180.0) as usize;
        let lag_max = (fps * 60.0 / 70.0) as usize;
        let ac_max = (lag_max * 4 + 2).min(env.len().saturating_sub(1));
        let mut ac = vec![0.0f64; ac_max + 2];
        for lag in 1..=ac_max {
            let mut s = 0.0f64;
            for i in 0..env.len().saturating_sub(lag) {
                s += (env[i] * env[i + lag]) as f64;
            }
            ac[lag] = s / (env.len().saturating_sub(lag).max(1)) as f64;
        }
        let get = |l: usize| -> f64 { ac.get(l).cloned().unwrap_or(0.0) };
        let mut best = lag_min;
        let mut best_score = f64::MIN;
        for lag in lag_min..=lag_max {
            let bpm = 60.0 * fps / lag as f64;
            let wgt = (-0.5 * ((bpm / 110.0).log2() / 0.7).powi(2)).exp();
            // a real beat period also repeats at 2x and 4x (bars)
            let score = (get(lag) + 0.6 * get(2 * lag) + 0.4 * get(4 * lag)) * (0.6 + 0.4 * wgt);
            if score > best_score {
                best_score = score;
                best = lag;
            }
        }
        let mut lag = best as f64;
        if best > lag_min && best < lag_max {
            let (y0, y1, y2) = (ac[best - 1], ac[best], ac[best + 1]);
            let den = y0 - 2.0 * y1 + y2;
            if den.abs() > 1e-12 {
                lag += (0.5 * (y0 - y2) / den).clamp(-0.5, 0.5);
            }
        }
        if best_score <= 0.0 {
            120.0
        } else {
            60.0 * fps / lag
        }
    };
    let period = fps * 60.0 / tempo;
    let mut best_phase = 0.0;
    let mut best = f64::MIN;
    let steps = (period * 4.0) as usize;
    for k in 0..steps.max(1) {
        let ph = k as f64 / 4.0;
        let mut s = 0.0f64;
        let mut t = ph;
        while (t as usize) < env.len() {
            s += env[t as usize] as f64;
            t += period;
        }
        if s > best {
            best = s;
            best_phase = ph;
        }
    }
    (tempo, best_phase * HOP_S + FRAME_OFFSET_S)
}

// ---------------------------------------------------------------- notes

#[derive(Clone, Debug)]
pub struct Segment {
    pub t0: f64,
    pub t1: f64,
    pub midi: f32,
    /// started after silence or a loudness dip (a new syllable), not just a pitch change
    pub hard: bool,
}

pub fn segment_notes(track: &PitchTrack, s: &AnalysisSettings) -> Vec<Segment> {
    let m = &track.midi;
    let n = m.len();
    let mut segs = vec![];
    let mut i = 0;
    while i < n {
        if m[i].is_nan() {
            i += 1;
            continue;
        }
        // voiced run (allow 2-frame dropouts)
        let s0 = i;
        let mut e = i;
        let mut miss = 0;
        while e < n {
            if m[e].is_nan() {
                miss += 1;
                if miss > 2 {
                    break;
                }
            } else {
                miss = 0;
            }
            e += 1;
        }
        let e = e - miss.min(e - s0);
        // split run by pitch changes
        let mut cur_start = s0;
        let mut k = s0;
        let mut dev_start: Option<usize> = None;
        let mut hard_next = false;
        while k < e {
            // syllable boundary: a clear dip in loudness inside the voiced run
            if k >= cur_start + 6 && k + 3 < e && is_energy_dip(&track.db, k) {
                segs.push(mk_seg(m, cur_start, k, cur_start == s0 || hard_next));
                hard_next = true;
                cur_start = k + 1;
                dev_start = None;
                k += 1;
                continue;
            }
            let v = m[k];
            if !v.is_nan() {
                let ref_p = median(&m[cur_start..k.max(cur_start + 1)]);
                if !ref_p.is_nan() && (v - ref_p).abs() > s.split_semitones && k - cur_start >= 4 {
                    if dev_start.is_none() {
                        dev_start = Some(k);
                    }
                    if k - dev_start.unwrap() >= 4 {
                        let ds = dev_start.unwrap();
                        segs.push(mk_seg(m, cur_start, ds, cur_start == s0 || hard_next));
                        hard_next = false;
                        cur_start = ds;
                        dev_start = None;
                    }
                } else {
                    dev_start = None;
                }
            }
            k += 1;
        }
        segs.push(mk_seg(m, cur_start, e, cur_start == s0 || hard_next));
        i = e.max(s0 + 1);
    }
    let min_s = s.min_note_ms as f64 / 1000.0;
    // merge too-short segments into neighbours with similar pitch, else drop
    let mut out: Vec<Segment> = vec![];
    for sg in segs {
        if sg.midi.is_nan() {
            continue;
        }
        if sg.t1 - sg.t0 < min_s {
            if let Some(last) = out.last_mut() {
                if (sg.t0 - last.t1) < 0.02 && (sg.midi - last.midi).abs() < 2.5 {
                    last.t1 = sg.t1;
                    continue;
                }
            }
            if sg.t1 - sg.t0 < min_s * 0.6 {
                continue;
            }
        }
        out.push(sg);
    }
    // re-join pieces of one sustained note that a drum hit or vibrato split apart
    let mut merged: Vec<Segment> = vec![];
    for sg in out {
        if let Some(last) = merged.last_mut() {
            if !sg.hard && sg.t0 - last.t1 < 0.09 && (sg.midi.round() - last.midi.round()).abs() < 0.5 {
                let (a, b) = (last.t1 - last.t0, sg.t1 - sg.t0);
                last.midi = (last.midi * a as f32 + sg.midi * b as f32) / (a + b).max(1e-6) as f32;
                last.t1 = sg.t1;
                continue;
            }
        }
        merged.push(sg);
    }
    filter_false_notes(track, merged, s.strictness)
}

/// Drop segments that are probably not singing: much quieter than the voice, with a pitch that
/// wanders (noise, breaths, instruments bleeding through), mostly unvoiced, or short and alone.
pub fn filter_false_notes(track: &PitchTrack, segs: Vec<Segment>, strictness: f32) -> Vec<Segment> {
    let st = strictness.clamp(0.0, 1.0);
    if st <= 0.0 || segs.is_empty() {
        return segs;
    }
    let m = &track.midi;
    let mut voiced_db: Vec<f32> = (0..m.len()).filter(|&i| !m[i].is_nan() && i < track.db.len()).map(|i| track.db[i]).collect();
    if voiced_db.len() < 10 {
        return segs;
    }
    voiced_db.sort_by(|a, b| a.total_cmp(b));
    let loud = voiced_db[voiced_db.len() * 9 / 10];
    let quiet_limit = loud - (34.0 - 24.0 * st);
    let wobble_limit = 0.8 + (1.0 - st) * 1.8;
    let voiced_min = 0.35 + 0.4 * st;
    let lone_len = 0.08 + 0.17 * st as f64;
    let lone_gap = 0.7 - 0.3 * st as f64;
    let frame = |t: f64| frame_at(t, m.len());
    let keep: Vec<bool> = segs
        .iter()
        .enumerate()
        .map(|(k, sg)| {
            let (a, b) = (frame(sg.t0), frame(sg.t1).max(frame(sg.t0) + 1).min(m.len()));
            if a >= b {
                return false;
            }
            let voiced: Vec<usize> = (a..b).filter(|&i| !m[i].is_nan()).collect();
            if (voiced.len() as f32) < voiced_min * (b - a) as f32 {
                return false;
            }
            let db = voiced.iter().filter(|&&i| i < track.db.len()).map(|&i| track.db[i]).sum::<f32>() / voiced.len().max(1) as f32;
            if db < quiet_limit {
                return false;
            }
            // a few frames that jump far away (a drum hit, an octave error) don't make a held note
            // «wobbly»: measure the wobble on the frames near the note's pitch, if most of them are
            let near: Vec<f32> = voiced.iter().map(|&i| m[i] - sg.midi).filter(|d| d.abs() <= 3.0).collect();
            let dev = if near.len() as f32 >= 0.8 * voiced.len() as f32 {
                (near.iter().map(|d| d * d).sum::<f32>() / near.len().max(1) as f32).sqrt()
            } else {
                (voiced.iter().map(|&i| (m[i] - sg.midi).powi(2)).sum::<f32>() / voiced.len().max(1) as f32).sqrt()
            };
            if dev > wobble_limit {
                return false;
            }
            let len = sg.t1 - sg.t0;
            let before = if k > 0 { sg.t0 - segs[k - 1].t1 } else { f64::MAX };
            let after = if k + 1 < segs.len() { segs[k + 1].t0 - sg.t1 } else { f64::MAX };
            !(len < lone_len && before > lone_gap && after > lone_gap)
        })
        .collect();
    segs.into_iter().zip(keep).filter(|(_, k)| *k).map(|(s, _)| s).collect()
}

fn is_energy_dip(db: &[f32], k: usize) -> bool {
    let n = db.len();
    if k == 0 || k + 1 >= n {
        return false;
    }
    if !(db[k] <= db[k - 1] && db[k] <= db[k + 1]) {
        return false;
    }
    let left = db[k.saturating_sub(8)..k].iter().cloned().fold(f32::MIN, f32::max);
    let right = db[k + 1..(k + 9).min(n)].iter().cloned().fold(f32::MIN, f32::max);
    db[k] < left.min(right) - 6.0
}

fn mk_seg(m: &[f32], a: usize, b: usize, hard: bool) -> Segment {
    Segment {
        hard, t0: frame_time(a), t1: frame_time(b), midi: median(&m[a..b.max(a + 1)]) }
}

fn median(v: &[f32]) -> f32 {
    let mut x: Vec<f32> = v.iter().cloned().filter(|a| !a.is_nan()).collect();
    if x.is_empty() {
        return f32::NAN;
    }
    x.sort_by(|a, b| a.total_cmp(b));
    x[x.len() / 2]
}

/// Quantise segments to the UltraStar beat grid.
pub fn quantize(segs: &[Segment], bpm: f64, gap_ms: f64, s: &AnalysisSettings) -> Vec<Note> {
    let bd = 15.0 / bpm;
    let gap = gap_ms / 1000.0;
    let mut notes: Vec<Note> = vec![];
    for sg in segs {
        let mut b0 = ((sg.t0 - gap) / bd).round() as i32;
        let b1 = ((sg.t1 - gap) / bd).round() as i32;
        if let Some(last) = notes.last() {
            if b0 < last.end() {
                b0 = last.end();
            }
        }
        let len = b1 - b0;
        if len < 1 {
            if b1 - b0 == 0 && b0 >= notes.last().map(|n| n.end()).unwrap_or(i32::MIN) {
                notes.push(Note::new(b0, 1, sg.midi.round() as i32 - 60, "~"));
            }
            continue;
        }
        notes.push(Note::new(b0, len, sg.midi.round() as i32 - 60, "~"));
    }
    // close 1-beat holes between notes of the same phrase
    if s.fill_small_gaps {
        for i in 0..notes.len().saturating_sub(1) {
            let g = notes[i + 1].start - notes[i].end();
            if g == 1 && notes[i].len >= 2 {
                // leave a 1-beat breath; only stretch tiny notes
            } else if g == 1 {
                notes[i].len += 1;
            }
        }
    }
    // phrases
    let phrase_beats = (s.phrase_gap_s as f64 / bd).max(2.0) as i32;
    let mut count = 0;
    for i in 0..notes.len() {
        count += 1;
        if i + 1 < notes.len() {
            let g = notes[i + 1].start - notes[i].end();
            if g >= phrase_beats || (count >= s.max_line_notes && g >= 2) || count >= s.max_line_notes + 8 {
                notes[i].line_break_after = true;
                count = 0;
            }
        }
    }
    if s.golden_long_notes && !notes.is_empty() {
        let mut lens: Vec<i32> = notes.iter().map(|n| n.len).collect();
        lens.sort();
        let thr = lens[(lens.len() * 9 / 10).min(lens.len() - 1)].max(6);
        for n in notes.iter_mut() {
            if n.len >= thr {
                n.kind = crate::song::NoteKind::Golden;
            }
        }
    }
    notes
}

/// Choose GAP so beat 0 sits on the detected beat grid just before the first note.
pub fn choose_gap(segs: &[Segment], tempo: f64, phase_s: f64) -> f64 {
    let q = 60.0 / tempo;
    let first = segs.first().map(|s| s.t0).unwrap_or(phase_s);
    let k = ((first - phase_s) / q).floor();
    let g = phase_s + k * q;
    (g.max(0.0)) * 1000.0
}

pub fn estimate_key(track: &PitchTrack) -> String {
    let mut hist = [0.0f64; 12];
    for &m in &track.midi {
        if !m.is_nan() {
            hist[(m.round() as i32).rem_euclid(12) as usize] += 1.0;
        }
    }
    let major = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    let minor = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut best = (f64::MIN, 0, true);
    for root in 0..12 {
        for (prof, maj) in [(&major, true), (&minor, false)] {
            let s: f64 = (0..12).map(|i| hist[(i + root) % 12] * prof[i]).sum();
            if s > best.0 {
                best = (s, root, maj);
            }
        }
    }
    if hist.iter().sum::<f64>() == 0.0 {
        return "—".into();
    }
    format!("{} {}", crate::song::note_name(best.1), if best.2 { crate::i18n::t("mayor") } else { crate::i18n::t("menor") })
}

#[allow(dead_code)]
pub fn analyze(
    channels: &[Vec<f32>],
    sr: u32,
    vocal: Option<(&[Vec<f32>], u32)>,
    s: &AnalysisSettings,
    progress: &Progress,
) -> AnalysisResult {
    analyze_with(channels, sr, vocal, s, progress, None)
}

/// Replace the pitch of the built-in tracker with another one (CREPE), keeping its loudness:
/// frames that are silent, or where the other tracker isn't sure, stay without pitch.
pub fn use_external_pitch(track: &mut PitchTrack, ext: &crate::tools::CrepePitch, s: &AnalysisSettings) {
    const MIN_PERIODICITY: f32 = 0.45;
    let max_db = track.db.iter().cloned().fold(-120.0f32, f32::max);
    for i in 0..track.midi.len() {
        let t = FRAME_OFFSET_S + i as f64 * HOP_S;
        let j = (t / ext.hop).round() as usize;
        let (hz, per) = match (ext.hz.get(j), ext.periodicity.get(j)) {
            (Some(&h), Some(&p)) => (h, p),
            _ => (0.0, 0.0),
        };
        let quiet = track.db.get(i).map(|&d| d < max_db - s.energy_gate_db).unwrap_or(true);
        let m = if hz > 0.0 { 69.0 + 12.0 * (hz / 440.0).log2() } else { f32::NAN };
        track.midi[i] = if quiet || per < MIN_PERIODICITY || !(m >= s.min_midi - 1.0 && m <= s.max_midi + 1.0) { f32::NAN } else { m };
        if let Some(c) = track.conf.get_mut(i) {
            *c = per;
        }
    }
}

/// Like `analyze`, with an optional pitch from CREPE instead of the built-in tracker.
pub fn analyze_with(
    channels: &[Vec<f32>],
    sr: u32,
    vocal: Option<(&[Vec<f32>], u32)>,
    s: &AnalysisSettings,
    progress: &Progress,
    ext: Option<&crate::tools::CrepePitch>,
) -> AnalysisResult {
    progress.set(0.02);
    let mono: Vec<f32> = {
        let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        (0..len).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() / channels.len() as f32).collect()
    };
    let mix16 = resample_to(&mono, sr, ANALYSIS_SR);
    progress.set(0.1);
    let voice16 = match vocal {
        Some((vch, vsr)) => {
            let len = vch.iter().map(|c| c.len()).min().unwrap_or(0);
            let m: Vec<f32> = (0..len).map(|i| vch.iter().map(|c| c[i]).sum::<f32>() / vch.len() as f32).collect();
            resample_to(&m, vsr, ANALYSIS_SR)
        }
        None if s.vocal_focus => resample_to(&vocal_focus(channels, sr), sr, ANALYSIS_SR),
        None => mix16.clone(),
    };
    progress.set(0.2);
    let mut track = track_pitch(&voice16, s, progress, 0.2, 0.75);
    if let Some(e) = ext {
        use_external_pitch(&mut track, e, s);
    }
    progress.set(0.78);
    let onset = onset_envelope(&mix16);
    progress.set(0.88);
    let (tempo, phase) =estimate_tempo(&onset, s.tempo_override);
    let segs = segment_notes(&track, s);
    let gap = choose_gap(&segs, tempo, phase);
    let bpm = tempo * s.bpm_multiplier;
    let notes = quantize(&segs, bpm, gap, s);
    let key_name = estimate_key(&track);
    progress.set(1.0);
    AnalysisResult { track, tempo, bpm, gap_ms: gap, notes, key_name }
}

/// How well notes (start/end seconds, MIDI) match the sung voice if all of them are moved by `shift` seconds.
/// Voiced frames inside a note count half; frames sung at the note's pitch (any octave) count fully.
fn match_score(track: &PitchTrack, notes: &[(f64, f64, f32)], shift: f64) -> f64 {
    let mut got = 0.0;
    let mut total = 0.0;
    for &(t0, t1, m) in notes {
        let a = ((t0 + shift - FRAME_OFFSET_S) / HOP_S).round();
        let b = ((t1 + shift - FRAME_OFFSET_S) / HOP_S).round();
        total += (b - a).max(1.0);
        if b <= 0.0 {
            continue;
        }
        let a = a.max(0.0) as usize;
        let b = (b as usize).min(track.midi.len());
        for &v in track.midi.get(a..b).unwrap_or(&[]) {
            if v.is_nan() {
                continue;
            }
            let d = (v - m).rem_euclid(12.0);
            let d = d.min(12.0 - d);
            got += if d <= 1.0 { 1.0 } else { 0.5 };
        }
    }
    if total > 0.0 {
        got / total
    } else {
        0.0
    }
}

/// Find the shift (seconds, within ±`range`) that makes the notes line up best with the voice.
/// Returns (shift, score before, score after), scores from 0 to 1.
pub fn best_shift(track: &PitchTrack, notes: &[(f64, f64, f32)], range: f64) -> Option<(f64, f64, f64)> {
    if notes.is_empty() || track.midi.is_empty() {
        return None;
    }
    let before = match_score(track, notes, 0.0);
    // coarse search every 20 ms, then refine every 5 ms around the best
    let mut best: (f64, f64) = (0.0, before);
    let steps = (range / 0.02) as i32;
    for k in -steps..=steps {
        let s = k as f64 * 0.02;
        let sc = match_score(track, notes, s);
        // prefer the smaller move when scores tie
        if sc > best.1 + 1e-6 || ((sc - best.1).abs() <= 1e-6 && s.abs() < best.0.abs()) {
            best = (s, sc);
        }
    }
    let centre = best.0;
    for k in -4..=4 {
        let s = centre + k as f64 * 0.005;
        let sc = match_score(track, notes, s);
        if sc > best.1 + 1e-6 {
            best = (s, sc);
        }
    }
    Some((best.0, before, best.1))
}

/// Only the pitch of the voice (no tempo, no notes): used to line up notes that already exist.
pub fn voice_track(channels: &[Vec<f32>], sr: u32, s: &AnalysisSettings, progress: &Progress) -> PitchTrack {
    let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let x = if s.vocal_focus && channels.len() > 1 {
        resample_to(&vocal_focus(channels, sr), sr, ANALYSIS_SR)
    } else {
        let m: Vec<f32> = (0..len).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() / channels.len() as f32).collect();
        resample_to(&m, sr, ANALYSIS_SR)
    };
    track_pitch(&x, s, progress, 0.05, 0.95)
}

/// Notes for one singer from a voice-only track, placed on an existing BPM/GAP grid.
pub fn notes_on_grid(channels: &[Vec<f32>], sr: u32, bpm: f64, gap_ms: f64, s: &AnalysisSettings, progress: &Progress) -> (PitchTrack, Vec<Note>) {
    let mut s2 = s.clone();
    s2.vocal_focus = false;
    let track = voice_track(channels, sr, &s2, progress);
    let segs = segment_notes(&track, s);
    let notes = quantize(&segs, bpm, gap_ms, s);
    (track, notes)
}

/// Median detected pitch (MIDI) between two times, if voiced.
pub fn pitch_between(track: &PitchTrack, t0: f64, t1: f64) -> Option<f32> {
    let a = (((t0 - FRAME_OFFSET_S) / HOP_S).max(0.0)) as usize;
    let b = (((t1 - FRAME_OFFSET_S) / HOP_S).max(0.0) as usize).min(track.midi.len());
    if a >= b {
        return None;
    }
    let m = median(&track.midi[a..b]);
    if m.is_nan() {
        None
    } else {
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn false_note_filter_drops_quiet_wobbly_and_lonely_blips() {
        // 10 ms frames: a steady loud sung note, a quiet one, a wobbly one and a lonely blip
        let n = 600;
        let mut midi = vec![f32::NAN; n];
        let mut db = vec![-80.0f32; n];
        for i in 50..150 {
            midi[i] = 60.0;
            db[i] = -10.0;
        }
        for i in 160..220 {
            midi[i] = 62.0;
            db[i] = -45.0; // much quieter than the voice
        }
        for i in 240..300 {
            midi[i] = 64.0 + if i % 2 == 0 { 3.0 } else { -3.0 }; // pitch all over the place
            db[i] = -12.0;
        }
        for i in 450..457 {
            midi[i] = 67.0; // 70 ms, nothing around it
            db[i] = -12.0;
        }
        let track = PitchTrack { midi: midi.clone(), conf: vec![1.0; n], db };
        let seg = |a: usize, b: usize, m: f32| Segment { t0: frame_time(a), t1: frame_time(b), midi: m, hard: true };
        let segs = vec![seg(50, 150, 60.0), seg(160, 220, 62.0), seg(240, 300, 64.0), seg(450, 457, 67.0)];
        assert_eq!(filter_false_notes(&track, segs.clone(), 0.0).len(), 4);
        let kept = filter_false_notes(&track, segs.clone(), 0.5);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(kept[0].midi, 60.0);
    }

    #[test]
    fn finds_how_far_the_notes_are_from_the_voice() {
        let d = crate::audio::make_demo();
        let p = Progress::new();
        let r = analyze(&d.audio.channels, d.audio.sr, None, &AnalysisSettings::default(), &p);
        let mut s = crate::song::Song::default();
        s.bpm = r.bpm;
        s.gap = r.gap_ms + 400.0; // notes 0.4 s too late
        let notes: Vec<(f64, f64, f32)> = r.notes.iter().map(|n| (s.beat_to_sec(n.start as f64), s.beat_to_sec(n.end() as f64), (n.pitch + 60) as f32)).collect();
        let (shift, before, after) = best_shift(&r.track, &notes, 3.0).unwrap();
        println!("shift {shift} before {before} after {after}");
        assert!((shift + 0.4).abs() < 0.04, "shift {shift}");
        assert!(after > before + 0.2);
        // already right: no move
        s.gap = r.gap_ms;
        let notes: Vec<(f64, f64, f32)> = r.notes.iter().map(|n| (s.beat_to_sec(n.start as f64), s.beat_to_sec(n.end() as f64), (n.pitch + 60) as f32)).collect();
        let (shift, ..) = best_shift(&r.track, &notes, 3.0).unwrap();
        assert!(shift.abs() < 0.04, "shift {shift}");
    }

    #[test]
    fn external_pitch_replaces_the_built_in_one() {
        let d = crate::audio::make_demo();
        let s = AnalysisSettings::default();
        let a = analyze(&d.audio.channels, d.audio.sr, None, &s, &Progress::new());
        // a stand-in for CREPE: the same melody two semitones up, sure only where the voice is
        let n = (d.audio.channels[0].len() as f64 / d.audio.sr as f64 / 0.01) as usize + 1;
        let mut hz = vec![0.0f32; n];
        let mut per = vec![0.0f32; n];
        for (i, &m) in a.track.midi.iter().enumerate() {
            let j = ((FRAME_OFFSET_S + i as f64 * HOP_S) / 0.01).round() as usize;
            if !m.is_nan() && j < n {
                hz[j] = crate::audio::midi_to_hz(m as f64 + 2.0) as f32;
                per[j] = 0.9;
            }
        }
        let ext = crate::tools::CrepePitch { hz, periodicity: per, hop: 0.01 };
        let b = analyze_with(&d.audio.channels, d.audio.sr, None, &s, &Progress::new(), Some(&ext));
        assert!((b.notes.len() as i32 - a.notes.len() as i32).abs() <= 3, "{} vs {}", b.notes.len(), a.notes.len());
        let up = a.notes.iter().zip(&b.notes).filter(|(x, y)| y.pitch - x.pitch == 2).count();
        assert!(up * 10 >= a.notes.len() * 9, "{up} of {}", a.notes.len());
    }

    #[test]
    fn demo_tempo_and_notes() {
        let d = crate::audio::make_demo();
        let p = Progress::new();
        let r = analyze(&d.audio.channels, d.audio.sr, None, &AnalysisSettings::default(), &p);
        println!("tempo {} gap {} notes {}", r.tempo, r.gap_ms, r.notes.len());
        // «Asturias, patria querida» at 96 quarters per minute, 100 sung notes, voice from 3.1 s
        assert!((r.tempo - 96.0).abs() < 3.0, "tempo {}", r.tempo);
        assert!(r.notes.len() >= 85, "notes {}", r.notes.len());
        assert!((r.gap_ms - 3125.0).abs() < 150.0, "gap {}", r.gap_ms);
        // the melody stays between C4 and E5 (UltraStar 0 = C4)
        assert!(r.notes.iter().all(|n| (0..=16).contains(&n.pitch)), "{:?}", r.notes.iter().map(|n| n.pitch).collect::<Vec<_>>());
        let mut s = crate::song::Song::default();
        s.bpm = r.bpm;
        s.gap = r.gap_ms;
        s.notes = r.notes;
        println!("{}", s.to_txt(crate::song::FormatVersion::Classic).lines().take(14).collect::<Vec<_>>().join("\n"));
    }
}

use std::f64::consts::{PI, SQRT_2};

use crate::dsp::preamp_610b::ln_cosh;
use crate::params::{FetRatio, ScHpfFreq};

#[inline]
pub(crate) fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1.0e-25 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
pub fn sc_hpf_hz(freq: ScHpfFreq) -> Option<f64> {
    match freq {
        ScHpfFreq::Off => None,
        ScHpfFreq::Hz60 => Some(60.0),
        ScHpfFreq::Hz90 => Some(90.0),
        ScHpfFreq::Hz150 => Some(150.0),
    }
}

/// 2nd-order Butterworth 12 dB/oct Cytomic ZDF/TPT high-pass filter for internal sidechain.
#[derive(Debug, Clone, Copy)]
pub struct ScHpf {
    sample_rate: f64,
    last_freq: ScHpfFreq,
    enabled: bool,
    ic1eq: f64,
    ic2eq: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    m0: f64,
    m1: f64,
    m2: f64,
}

impl Default for ScHpf {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            last_freq: ScHpfFreq::Off,
            enabled: false,
            ic1eq: 0.0,
            ic2eq: 0.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            m0: 1.0,
            m1: 0.0,
            m2: 0.0,
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl ScHpf {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        let freq = self.last_freq;
        self.update_coefficients(freq);
    }

    pub fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    #[inline]
    pub fn set_freq(&mut self, freq: ScHpfFreq) {
        if freq != self.last_freq {
            self.update_coefficients(freq);
        }
    }

    fn update_coefficients(&mut self, freq: ScHpfFreq) {
        self.last_freq = freq;
        match sc_hpf_hz(freq) {
            Some(hz) => {
                self.enabled = true;
                let fc = hz.clamp(10.0, self.sample_rate * 0.45);
                let g = (PI * fc / self.sample_rate).tan();
                let k = SQRT_2;
                self.a1 = 1.0 / (1.0 + g * (g + k));
                self.a2 = g * self.a1;
                self.a3 = g * self.a2;
                self.m0 = 1.0;
                self.m1 = -k;
                self.m2 = -1.0;
            }
            None => {
                self.enabled = false;
                self.reset();
            }
        }
    }

    #[inline]
    pub fn process(&mut self, v0: f64) -> f64 {
        if !self.enabled {
            return v0;
        }
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);
        self.m0 * v0 + self.m1 * v1 + self.m2 * v2
    }
}

/// Smooth quadratic soft-knee overshoot and derivative wrt detector dB.
#[inline]
pub(crate) fn soft_knee_overshoot(det_db: f64, thresh_db: f64, knee_db: f64) -> (f64, f64) {
    if knee_db <= 1.0e-6 {
        if det_db > thresh_db {
            (det_db - thresh_db, 1.0)
        } else {
            (0.0, 0.0)
        }
    } else {
        let half_w = 0.5 * knee_db;
        let diff = det_db - thresh_db;
        if diff <= -half_w {
            (0.0, 0.0)
        } else if diff >= half_w {
            (diff, 1.0)
        } else {
            let x = diff + half_w;
            let over = (x * x) / (2.0 * knee_db);
            let deriv = x / knee_db;
            (over, deriv)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FetParams {
    pub input_db: f32,
    pub output_db: f32,
    pub attack: f32,
    pub release: f32,
    pub ratio: FetRatio,
    pub sc_hpf: ScHpfFreq,
}

#[derive(Debug, Clone, Copy)]
struct RatioProfile {
    slope_fb: f64,
    thresh_db: f64,
    knee_db: f64,
    is_all: bool,
}

#[inline]
fn ratio_profile(ratio: FetRatio) -> RatioProfile {
    match ratio {
        FetRatio::R1 => RatioProfile {
            slope_fb: 0.0,
            thresh_db: 0.0,
            knee_db: 6.0,
            is_all: false,
        },
        FetRatio::R4 => RatioProfile {
            slope_fb: 3.0,
            thresh_db: -6.0,
            knee_db: 6.0,
            is_all: false,
        },
        FetRatio::R8 => RatioProfile {
            slope_fb: 7.0,
            thresh_db: -6.0,
            knee_db: 4.5,
            is_all: false,
        },
        FetRatio::R12 => RatioProfile {
            slope_fb: 11.0,
            thresh_db: -6.0,
            knee_db: 3.5,
            is_all: false,
        },
        FetRatio::R20 => RatioProfile {
            slope_fb: 19.0,
            thresh_db: -6.0,
            knee_db: 2.0,
            is_all: false,
        },
        FetRatio::All => RatioProfile {
            slope_fb: 22.0,
            thresh_db: -9.5,
            knee_db: 1.5,
            is_all: true,
        },
    }
}

/// 1176LN Feedback FET Compressor (`f64` precision, zero heap allocation).
#[derive(Debug, Clone)]
pub struct Comp1176 {
    sample_rate: f64,
    fb_prev: [f64; 2],
    sc_hpf: [ScHpf; 2],
    gr_db: [f64; 2],
    all_lag: [f64; 2],
    all_lag_alpha: f64,

    // ADAA FET & output transformer coloration + 10 Hz DC blocker
    adaa_x_prev: [f64; 2],
    dc_r: f64,
    dc_gain: f64,
    dc_x1: [f64; 2],
    dc_y1: [f64; 2],
}

impl Default for Comp1176 {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            fb_prev: [0.0; 2],
            sc_hpf: [ScHpf::default(); 2],
            gr_db: [0.0; 2],
            all_lag: [0.0; 2],
            all_lag_alpha: 0.02,
            adaa_x_prev: [0.0; 2],
            dc_r: 0.998,
            dc_gain: 0.999,
            dc_x1: [0.0; 2],
            dc_y1: [0.0; 2],
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl Comp1176 {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        self.sc_hpf[0].set_sample_rate(sr);
        self.sc_hpf[1].set_sample_rate(sr);
        // ~1.2 ms pre-lag for All-Buttons transient overshoot behavior
        self.all_lag_alpha = 1.0 - (-1.0 / (0.0012 * sr)).exp();
        self.dc_r = (-2.0 * PI * 10.0 / sr).exp();
        self.dc_gain = 0.5 * (1.0 + self.dc_r);
    }

    pub fn reset(&mut self) {
        self.fb_prev = [0.0; 2];
        self.sc_hpf[0].reset();
        self.sc_hpf[1].reset();
        self.gr_db = [0.0; 2];
        self.all_lag = [0.0; 2];
        self.adaa_x_prev = [0.0; 2];
        self.dc_x1 = [0.0; 2];
        self.dc_y1 = [0.0; 2];
    }

    #[inline]
    fn fet_f(x: f64, drive: f64, bias: f64) -> f64 {
        (drive * x + bias).tanh() - bias.tanh()
    }

    #[inline]
    fn fet_f1(x: f64, drive: f64, bias: f64) -> f64 {
        ln_cosh(drive * x + bias) / drive - x * bias.tanh()
    }

    #[inline]
    fn update_channel_gr(
        &mut self,
        ch: usize,
        det_abs: f64,
        profile: RatioProfile,
        alpha_atk: f64,
        alpha_rel: f64,
    ) {
        if profile.slope_fb <= 0.0 {
            self.gr_db[ch] = 0.0;
            self.all_lag[ch] = 0.0;
            return;
        }

        // In ALL-buttons mode, momentarily lag upward bursts via a ~0.4 ms envelope so
        // fast transients overshoot slightly without attenuating steady-state harmonic level.
        let det_used = if profile.is_all {
            if det_abs > self.all_lag[ch] {
                self.all_lag[ch] = flush_denormal(
                    self.all_lag[ch] + self.all_lag_alpha * (det_abs - self.all_lag[ch]),
                );
            } else {
                // Slow peak-hold decay (~15 ms) keeps steady-state sine peaks unattenuated
                let hold_decay = 1.0 - (-1.0 / (0.015 * self.sample_rate)).exp();
                self.all_lag[ch] =
                    flush_denormal(self.all_lag[ch] + hold_decay * (det_abs - self.all_lag[ch]));
            }
            self.all_lag[ch]
        } else {
            self.all_lag[ch] = det_abs;
            det_abs
        };

        let det_db = 20.0 * det_used.max(1.0e-9).log10();
        let (over_db, knee_deriv) =
            soft_knee_overshoot(det_db, profile.thresh_db, profile.knee_db);
        let target_gr = profile.slope_fb * over_db;

        let alpha = if target_gr > self.gr_db[ch] {
            alpha_atk
        } else {
            alpha_rel
        };
        // Implicit backward-Euler feedback denominator guarantees unconditional loop stability
        // even at 20 us attack and 22:1 feedback slope.
        let denom = 1.0 + alpha * profile.slope_fb * knee_deriv;
        let step = alpha * (target_gr - self.gr_db[ch]) / denom;
        self.gr_db[ch] = flush_denormal((self.gr_db[ch] + step).clamp(0.0, 40.0));
    }

    #[inline]
    fn apply_output_stage(&mut self, ch: usize, y_gr: f64, is_all: bool, out_gain: f64) -> f64 {
        let gr_norm = (self.gr_db[ch] / 20.0).clamp(0.0, 1.0);
        let drive = if is_all {
            0.38 + 0.18 * gr_norm
        } else {
            0.22 + 0.08 * gr_norm
        };
        let bias = if is_all { 0.085 } else { 0.035 };

        let dx = y_gr - self.adaa_x_prev[ch];
        let y_sat = if dx.abs() < 1.0e-5 {
            Self::fet_f(0.5 * (y_gr + self.adaa_x_prev[ch]), drive, bias)
        } else {
            (Self::fet_f1(y_gr, drive, bias) - Self::fet_f1(self.adaa_x_prev[ch], drive, bias))
                / dx
        };
        self.adaa_x_prev[ch] = y_gr;

        // Normalize small-signal unity slope so ratio 1:1 / low-level audio stays unity gain
        let tb = bias.tanh();
        let norm_scale = 1.0 / (drive * (1.0 - tb * tb)).max(1.0e-3);
        let y_norm = y_sat * norm_scale;

        // 10 Hz DC blocker
        let y_dc = self.dc_gain * (y_norm - self.dc_x1[ch]) + self.dc_r * self.dc_y1[ch];
        let y_dc = flush_denormal(y_dc);
        self.dc_x1[ch] = y_norm;
        self.dc_y1[ch] = y_dc;

        let out = y_dc * out_gain;
        if out.is_finite() {
            out
        } else {
            0.0
        }
    }

    #[inline]
    fn time_alphas(&self, p: FetParams) -> (f64, f64) {
        let atk_norm = ((p.attack as f64 - 1.0) / 6.0).clamp(0.0, 1.0);
        let rel_norm = ((p.release as f64 - 1.0) / 6.0).clamp(0.0, 1.0);
        // 1 -> 800 us (slowest), 7 -> 20 us (fastest)
        let tau_atk = 800.0e-6 * (20.0_f64 / 800.0).powf(atk_norm);
        // 1 -> 1100 ms (slowest), 7 -> 50 ms (fastest)
        let tau_rel = 1.100 * (0.050_f64 / 1.100).powf(rel_norm);

        let alpha_atk = 1.0 - (-1.0 / (tau_atk * self.sample_rate)).exp();
        let alpha_rel = 1.0 - (-1.0 / (tau_rel * self.sample_rate)).exp();
        (alpha_atk, alpha_rel)
    }

    /// Processes a stereo pair of oversampled calibrated samples.
    /// Returns `(out0, out1, gr_db)` where `gr_db <= 0.0`.
    #[inline]
    pub fn process_stereo(
        &mut self,
        in0: f32,
        in1: f32,
        p: FetParams,
        linked: bool,
    ) -> (f32, f32, f32) {
        let in_gain = db_to_gain((p.input_db as f64).clamp(-24.0, 24.0));
        let out_gain = db_to_gain((p.output_db as f64).clamp(-24.0, 24.0));
        let profile = ratio_profile(p.ratio);
        let (alpha_atk, alpha_rel) = self.time_alphas(p);

        self.sc_hpf[0].set_freq(p.sc_hpf);
        self.sc_hpf[1].set_freq(p.sc_hpf);

        let x0 = if in0.is_finite() { in0 as f64 * in_gain } else { 0.0 };
        let x1 = if in1.is_finite() { in1 as f64 * in_gain } else { 0.0 };

        // Feedback topology: filter 1-sample-delayed post-GR feedback through internal SC HPF
        let sc0 = self.sc_hpf[0].process(self.fb_prev[0]).abs();
        let sc1 = self.sc_hpf[1].process(self.fb_prev[1]).abs();

        if linked {
            let det = sc0.max(sc1);
            self.update_channel_gr(0, det, profile, alpha_atk, alpha_rel);
            self.gr_db[1] = self.gr_db[0];
        } else {
            self.update_channel_gr(0, sc0, profile, alpha_atk, alpha_rel);
            self.update_channel_gr(1, sc1, profile, alpha_atk, alpha_rel);
        }

        let y_gr0 = x0 * db_to_gain(-self.gr_db[0]);
        let y_gr1 = x1 * db_to_gain(-self.gr_db[1]);
        self.fb_prev[0] = y_gr0;
        self.fb_prev[1] = y_gr1;

        let out0 = self.apply_output_stage(0, y_gr0, profile.is_all, out_gain) as f32;
        let out1 = self.apply_output_stage(1, y_gr1, profile.is_all, out_gain) as f32;
        let gr_db = -(self.gr_db[0].max(self.gr_db[1]) as f32);

        (out0, out1, gr_db)
    }

    /// Processes a single channel (0 = Mid, 1 = Side) in `MidOnly`/`SideOnly` modes.
    /// Returns `(out, gr_db)` where `gr_db <= 0.0`.
    #[inline]
    pub fn process_mono(&mut self, ch: usize, input: f32, p: FetParams) -> (f32, f32) {
        let ch = ch.min(1);
        let in_gain = db_to_gain((p.input_db as f64).clamp(-24.0, 24.0));
        let out_gain = db_to_gain((p.output_db as f64).clamp(-24.0, 24.0));
        let profile = ratio_profile(p.ratio);
        let (alpha_atk, alpha_rel) = self.time_alphas(p);

        self.sc_hpf[ch].set_freq(p.sc_hpf);

        let x = if input.is_finite() {
            input as f64 * in_gain
        } else {
            0.0
        };
        let sc = self.sc_hpf[ch].process(self.fb_prev[ch]).abs();
        self.update_channel_gr(ch, sc, profile, alpha_atk, alpha_rel);

        let y_gr = x * db_to_gain(-self.gr_db[ch]);
        self.fb_prev[ch] = y_gr;

        let out = self.apply_output_stage(ch, y_gr, profile.is_all, out_gain) as f32;
        let gr_db = -(self.gr_db[ch] as f32);
        (out, gr_db)
    }
}

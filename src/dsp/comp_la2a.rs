use std::f64::consts::PI;

use crate::dsp::comp_1176::{flush_denormal, soft_knee_overshoot, ScHpf};
use crate::dsp::preamp_610b::ln_cosh;
use crate::params::{OptoMode, ScHpfFreq};

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

/// Cytomic ZDF high-shelf filter used for the LA-2A R37 Emphasis detector control
/// (boosts high frequencies up to +6 dB around 2 kHz in the sidechain only).
#[derive(Debug, Clone, Copy)]
struct R37EmphasisShelf {
    sample_rate: f64,
    last_emphasis: f64,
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

impl Default for R37EmphasisShelf {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            last_emphasis: -1.0,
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

impl R37EmphasisShelf {
    fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.last_emphasis = -1.0;
    }

    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    #[inline]
    fn update_if_needed(&mut self, emphasis: f64) {
        let emp = emphasis.clamp(0.0, 1.0);
        if (emp - self.last_emphasis).abs() > 1.0e-4 {
            self.last_emphasis = emp;
            if emp <= 1.0e-4 {
                self.enabled = false;
                self.reset();
            } else {
                self.enabled = true;
                let gain_db = 6.0 * emp;
                let fc = 2_000.0_f64.clamp(20.0, self.sample_rate * 0.45);
                let a = 10.0_f64.powf(gain_db / 40.0);
                let g = (PI * fc / self.sample_rate).tan() * a.sqrt();
                let k = std::f64::consts::SQRT_2; // Q = 0.707
                self.a1 = 1.0 / (1.0 + g * (g + k));
                self.a2 = g * self.a1;
                self.a3 = g * self.a2;
                self.m0 = a * a;
                self.m1 = k * (1.0 - a) * a;
                self.m2 = 1.0 - a * a;
            }
        }
    }

    #[inline]
    fn process(&mut self, v0: f64) -> f64 {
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

#[derive(Debug, Clone, Copy)]
pub struct OptoParams {
    pub gain: f32,
    pub peak_red: f32,
    pub mode: OptoMode,
    pub emphasis: f32,
    pub sc_hpf: ScHpfFreq,
}

/// LA-2A T4B Optical Leveling Amplifier (`f64` precision, zero heap allocation).
#[derive(Debug, Clone)]
pub struct CompLa2a {
    sample_rate: f64,
    fb_prev: [f64; 2],
    sc_hpf: [ScHpf; 2],
    r37: [R37EmphasisShelf; 2],

    // Dual-stage T4B optical cell state per channel
    gr_fast: [f64; 2],
    gr_slow: [f64; 2],
    mem_charge: [f64; 2],

    // Cached base-rate coefficients for T4B stages
    alpha_fast_rel: f64,
    alpha_mem_charge: f64,
    alpha_mem_discharge: f64,

    // Mild tube make-up stage (ADAA + 10 Hz DC blocker)
    adaa_x_prev: [f64; 2],
    dc_r: f64,
    dc_gain: f64,
    dc_x1: [f64; 2],
    dc_y1: [f64; 2],
}

impl Default for CompLa2a {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            fb_prev: [0.0; 2],
            sc_hpf: [ScHpf::default(); 2],
            r37: [R37EmphasisShelf::default(); 2],
            gr_fast: [0.0; 2],
            gr_slow: [0.0; 2],
            mem_charge: [0.0; 2],
            alpha_fast_rel: 0.001,
            alpha_mem_charge: 0.0001,
            alpha_mem_discharge: 0.00001,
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

impl CompLa2a {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        self.sc_hpf[0].set_sample_rate(sr);
        self.sc_hpf[1].set_sample_rate(sr);
        self.r37[0].set_sample_rate(sr);
        self.r37[1].set_sample_rate(sr);

        // Stage 1 fast initial T4B release (~55 ms -> >50% initial GR releases in <200 ms)
        self.alpha_fast_rel = 1.0 - (-1.0 / (0.055 * sr)).exp();
        // Leaky optical memory integrator (~300 ms charge, ~2.5 s slow memory decay)
        self.alpha_mem_charge = 1.0 - (-1.0 / (0.300 * sr)).exp();
        self.alpha_mem_discharge = 1.0 - (-1.0 / (2.500 * sr)).exp();

        self.dc_r = (-2.0 * PI * 10.0 / sr).exp();
        self.dc_gain = 0.5 * (1.0 + self.dc_r);
    }

    pub fn reset(&mut self) {
        self.fb_prev = [0.0; 2];
        self.sc_hpf[0].reset();
        self.sc_hpf[1].reset();
        self.r37[0].reset();
        self.r37[1].reset();
        self.gr_fast = [0.0; 2];
        self.gr_slow = [0.0; 2];
        self.mem_charge = [0.0; 2];
        self.adaa_x_prev = [0.0; 2];
        self.dc_x1 = [0.0; 2];
        self.dc_y1 = [0.0; 2];
    }

    #[inline]
    fn tube_f(x: f64) -> f64 {
        const DRIVE: f64 = 0.28;
        const BIAS: f64 = 0.09;
        (DRIVE * x + BIAS).tanh() - BIAS.tanh()
    }

    #[inline]
    fn tube_f1(x: f64) -> f64 {
        const DRIVE: f64 = 0.28;
        const BIAS: f64 = 0.09;
        ln_cosh(DRIVE * x + BIAS) / DRIVE - x * BIAS.tanh()
    }

    #[inline]
    fn update_channel_t4b(
        &mut self,
        ch: usize,
        det_abs: f64,
        peak_red: f64,
        mode: OptoMode,
    ) {
        let total_prev = self.gr_fast[ch] + self.gr_slow[ch];

        // Program-dependent target GR from Peak Reduction (0..100)
        let (target_gr, slope_fb, knee_deriv, over_db) = if peak_red <= 0.01 {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            // Map Peak Reduction 0..100 smoothly onto detector drive (-28..+28 dB)
            let drive_db = -28.0 + 0.56 * peak_red;
            let det_db = 20.0 * det_abs.max(1.0e-9).log10() + drive_db;
            let (slope_fb, thresh_db, knee_db) = match mode {
                OptoMode::Comp => (2.0, -4.0, 10.0),
                OptoMode::Limit => (11.0, -4.0, 4.0),
            };
            let (over, deriv) = soft_knee_overshoot(det_db, thresh_db, knee_db);
            (slope_fb * over, slope_fb, deriv, over)
        };

        // Smooth optical attack (~10 ms, mildly level-dependent)
        let tau_atk = 0.010 / (1.0 + 0.35 * (over_db / 12.0).clamp(0.0, 2.0));
        let alpha_atk = 1.0 - (-1.0 / (tau_atk * self.sample_rate)).exp();

        // Charge/discharge optical photoresistor memory based on total GR depth & duration
        let charge_target = (total_prev / 12.0).clamp(0.0, 1.0);
        let mem_alpha = if charge_target > self.mem_charge[ch] {
            self.alpha_mem_charge
        } else {
            self.alpha_mem_discharge
        };
        self.mem_charge[ch] = flush_denormal(
            (self.mem_charge[ch] + mem_alpha * (charge_target - self.mem_charge[ch]))
                .clamp(0.0, 1.0),
        );

        // Slow memory tail release: 0.5 s to 4.5 s depending on accumulated T4B charge
        let tau_slow = 0.5 + 4.0 * self.mem_charge[ch];
        let alpha_slow_rel = 1.0 - (-1.0 / (tau_slow * self.sample_rate)).exp();

        // Split total GR between fast initial (~62%) and slow memory tail (~38%)
        let fast_target = 0.62 * target_gr;
        let slow_target = 0.38 * target_gr;

        let alpha_fast = if fast_target > self.gr_fast[ch] {
            alpha_atk
        } else {
            self.alpha_fast_rel
        };
        let denom_fast = 1.0 + alpha_fast * (0.62 * slope_fb) * knee_deriv;
        let step_fast = alpha_fast * (fast_target - self.gr_fast[ch]) / denom_fast;
        self.gr_fast[ch] = flush_denormal((self.gr_fast[ch] + step_fast).clamp(0.0, 26.0));

        let alpha_slow = if slow_target > self.gr_slow[ch] {
            alpha_atk
        } else {
            alpha_slow_rel
        };
        let denom_slow = 1.0 + alpha_slow * (0.38 * slope_fb) * knee_deriv;
        let step_slow = alpha_slow * (slow_target - self.gr_slow[ch]) / denom_slow;
        self.gr_slow[ch] = flush_denormal((self.gr_slow[ch] + step_slow).clamp(0.0, 18.0));
    }

    #[inline]
    fn apply_tube_makeup(&mut self, ch: usize, y_gr: f64, makeup_gain: f64) -> f64 {
        const DRIVE: f64 = 0.28;
        const BIAS: f64 = 0.09;

        let x = y_gr * makeup_gain;
        let dx = x - self.adaa_x_prev[ch];
        let y_sat = if dx.abs() < 1.0e-5 {
            Self::tube_f(0.5 * (x + self.adaa_x_prev[ch]))
        } else {
            (Self::tube_f1(x) - Self::tube_f1(self.adaa_x_prev[ch])) / dx
        };
        self.adaa_x_prev[ch] = x;

        let tb = BIAS.tanh();
        let norm_scale = 1.0 / (DRIVE * (1.0 - tb * tb));
        let y_norm = y_sat * norm_scale;

        let y_dc = self.dc_gain * (y_norm - self.dc_x1[ch]) + self.dc_r * self.dc_y1[ch];
        let y_dc = flush_denormal(y_dc);
        self.dc_x1[ch] = y_norm;
        self.dc_y1[ch] = y_dc;

        if y_dc.is_finite() {
            y_dc
        } else {
            0.0
        }
    }

    #[inline]
    fn makeup_linear(gain_knob: f32) -> f64 {
        // 0..100 maps smoothly over a 40 dB span (-14..+26 dB); default 35.0 == exact 0.0 dB unity
        let makeup_db = (gain_knob as f64).clamp(0.0, 100.0) * 0.4 - 14.0;
        db_to_gain(makeup_db)
    }

    /// Processes a stereo pair of oversampled calibrated samples.
    /// Returns `(out0, out1, gr_db)` where `gr_db <= 0.0`.
    #[inline]
    pub fn process_stereo(
        &mut self,
        in0: f32,
        in1: f32,
        p: OptoParams,
        linked: bool,
    ) -> (f32, f32, f32) {
        let peak_red = (p.peak_red as f64).clamp(0.0, 100.0);
        let makeup = Self::makeup_linear(p.gain);

        self.sc_hpf[0].set_freq(p.sc_hpf);
        self.sc_hpf[1].set_freq(p.sc_hpf);
        self.r37[0].update_if_needed(p.emphasis as f64);
        self.r37[1].update_if_needed(p.emphasis as f64);

        let x0 = if in0.is_finite() { in0 as f64 } else { 0.0 };
        let x1 = if in1.is_finite() { in1 as f64 } else { 0.0 };

        // Detector sidechain: feedback -> SC HPF -> R37 high-shelf emphasis
        let sc0 = self.r37[0].process(self.sc_hpf[0].process(self.fb_prev[0])).abs();
        let sc1 = self.r37[1].process(self.sc_hpf[1].process(self.fb_prev[1])).abs();

        if linked {
            let det = sc0.max(sc1);
            self.update_channel_t4b(0, det, peak_red, p.mode);
            self.gr_fast[1] = self.gr_fast[0];
            self.gr_slow[1] = self.gr_slow[0];
            self.mem_charge[1] = self.mem_charge[0];
        } else {
            self.update_channel_t4b(0, sc0, peak_red, p.mode);
            self.update_channel_t4b(1, sc1, peak_red, p.mode);
        }

        let gr0 = self.gr_fast[0] + self.gr_slow[0];
        let gr1 = self.gr_fast[1] + self.gr_slow[1];

        let y_gr0 = x0 * db_to_gain(-gr0);
        let y_gr1 = x1 * db_to_gain(-gr1);
        self.fb_prev[0] = y_gr0;
        self.fb_prev[1] = y_gr1;

        let out0 = self.apply_tube_makeup(0, y_gr0, makeup) as f32;
        let out1 = self.apply_tube_makeup(1, y_gr1, makeup) as f32;
        let gr_db = -(gr0.max(gr1) as f32);

        (out0, out1, gr_db)
    }

    /// Processes a single channel (0 = Mid, 1 = Side) in `MidOnly`/`SideOnly` modes.
    /// Returns `(out, gr_db)` where `gr_db <= 0.0`.
    #[inline]
    pub fn process_mono(&mut self, ch: usize, input: f32, p: OptoParams) -> (f32, f32) {
        let ch = ch.min(1);
        let peak_red = (p.peak_red as f64).clamp(0.0, 100.0);
        let makeup = Self::makeup_linear(p.gain);

        self.sc_hpf[ch].set_freq(p.sc_hpf);
        self.r37[ch].update_if_needed(p.emphasis as f64);

        let x = if input.is_finite() { input as f64 } else { 0.0 };
        let sc = self.r37[ch]
            .process(self.sc_hpf[ch].process(self.fb_prev[ch]))
            .abs();
        self.update_channel_t4b(ch, sc, peak_red, p.mode);

        let gr = self.gr_fast[ch] + self.gr_slow[ch];
        let y_gr = x * db_to_gain(-gr);
        self.fb_prev[ch] = y_gr;

        let out = self.apply_tube_makeup(ch, y_gr, makeup) as f32;
        let gr_db = -(gr as f32);
        (out, gr_db)
    }
}

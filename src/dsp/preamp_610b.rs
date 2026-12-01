use std::f64::consts::{FRAC_1_SQRT_2, LN_2, PI};

use crate::params::PreImpedance;

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1.0e-25 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// Overflow-safe `ln(cosh(x))` for 1st-order ADAA:
/// `ln_cosh(x) = |x| + ln(1 + exp(-2|x|)) - ln(2)`
#[inline]
pub fn ln_cosh(x: f64) -> f64 {
    let ax = x.abs();
    ax + (-2.0 * ax).exp().ln_1p() - LN_2
}

/// Asymmetric triode transfer curve: prominent 2nd harmonic + smooth 3rd harmonic.
#[inline]
fn triode_f(x: f64, drive: f64, bias: f64) -> f64 {
    (drive * x + bias).tanh() - bias.tanh()
}

/// Analytical first antiderivative `F1(x) = integral of f(x) dx`.
#[inline]
fn triode_f1(x: f64, drive: f64, bias: f64) -> f64 {
    ln_cosh(drive * x + bias) / drive - x * bias.tanh()
}

/// Lightweight Cytomic ZDF shelf filter used for 500 Ohm input transformer voicing.
#[derive(Debug, Clone, Copy, Default)]
struct VoicingShelf {
    ic1eq: f64,
    ic2eq: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    m0: f64,
    m1: f64,
    m2: f64,
}

impl VoicingShelf {
    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    fn set_low_shelf(&mut self, sample_rate: f64, freq_hz: f64, q: f64, gain_db: f64) {
        let fc = freq_hz.clamp(10.0, sample_rate * 0.45);
        let a = 10.0_f64.powf(gain_db / 40.0);
        let g = (PI * fc / sample_rate).tan() / a.sqrt();
        let k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.m0 = 1.0;
        self.m1 = k * (a - 1.0);
        self.m2 = a * a - 1.0;
    }

    fn set_high_shelf(&mut self, sample_rate: f64, freq_hz: f64, q: f64, gain_db: f64) {
        let fc = freq_hz.clamp(10.0, sample_rate * 0.45);
        let a = 10.0_f64.powf(gain_db / 40.0);
        let g = (PI * fc / sample_rate).tan() * a.sqrt();
        let k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.m0 = a * a;
        self.m1 = k * (1.0 - a) * a;
        self.m2 = 1.0 - a * a;
    }

    #[inline]
    fn process(&mut self, v0: f64) -> f64 {
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);
        self.m0 * v0 + self.m1 * v1 + self.m2 * v2
    }
}

/// Per-channel 610-B Tube Preamp & Input Transformer model (f64 internal precision).
#[derive(Debug, Clone)]
pub struct Preamp610B {
    sample_rate: f64,

    // Input transformer <180 Hz split LP
    tf_lp_alpha: f64,
    tf_lp_state: f64,

    // 500 Ohm voicing shelves (+0.4 dB @ 100 Hz, -0.5 dB @ 18 kHz)
    imp_low_shelf: VoicingShelf,
    imp_high_shelf: VoicingShelf,
    imp_blend: f64,

    // Dual-triode ADAA state & slow tube-sag envelope
    adaa_x_prev: f64,
    sag_env: f64,
    sag_atk_coeff: f64,
    sag_rel_coeff: f64,

    // Post-tube 1-pole DC blocker (~10 Hz)
    dc_r: f64,
    dc_gain: f64,
    dc_x1: f64,
    dc_y1: f64,

    // Smoothers for clickless bypass, impedance switch, and auto-gain toggle
    bypass_mix: f64,
    auto_gain_mix: f64,
    switch_alpha: f64,
}

impl Default for Preamp610B {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            tf_lp_alpha: 0.0,
            tf_lp_state: 0.0,
            imp_low_shelf: VoicingShelf::default(),
            imp_high_shelf: VoicingShelf::default(),
            imp_blend: 0.0,
            adaa_x_prev: 0.0,
            sag_env: 0.0,
            sag_atk_coeff: 0.0,
            sag_rel_coeff: 0.0,
            dc_r: 0.998,
            dc_gain: 0.999,
            dc_x1: 0.0,
            dc_y1: 0.0,
            bypass_mix: 1.0,
            auto_gain_mix: 1.0,
            switch_alpha: 0.01,
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl Preamp610B {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;

        // 1-pole LP at 180 Hz for transformer LF core saturation split
        self.tf_lp_alpha = 1.0 - (-2.0 * PI * 180.0 / sr).exp();

        // 500 Ohm impedance voicing (+0.4 dB @ 100 Hz, -0.5 dB @ 18 kHz)
        self.imp_low_shelf.set_low_shelf(sr, 100.0, 0.707, 0.4);
        self.imp_high_shelf.set_high_shelf(sr, 18_000.0, 0.707, -0.5);

        // Slow tube sag envelope (~25 ms attack, ~180 ms release)
        self.sag_atk_coeff = 1.0 - (-1.0 / (0.025 * sr)).exp();
        self.sag_rel_coeff = 1.0 - (-1.0 / (0.180 * sr)).exp();

        // 1-pole DC blocker at ~10 Hz
        self.dc_r = (-2.0 * PI * 10.0 / sr).exp();
        self.dc_gain = 0.5 * (1.0 + self.dc_r);

        // ~7 ms crossfade time constant for clickless bypass & switches
        self.switch_alpha = 1.0 - (-1.0 / (0.007 * sr)).exp();
    }

    pub fn reset(&mut self) {
        self.tf_lp_state = 0.0;
        self.imp_low_shelf.reset();
        self.imp_high_shelf.reset();
        self.adaa_x_prev = 0.0;
        self.sag_env = 0.0;
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;
    }

    /// Snaps switch states on initialization so there is no initial ramp artifact.
    pub fn snap_switches(&mut self, pre_in: bool, auto_gain: bool, imp: PreImpedance) {
        self.bypass_mix = if pre_in { 1.0 } else { 0.0 };
        self.auto_gain_mix = if auto_gain { 1.0 } else { 0.0 };
        self.imp_blend = match imp {
            PreImpedance::Ohm500 => 1.0,
            PreImpedance::Ohm2k => 0.0,
        };
    }

    /// Processes a single oversampled sample (already scaled into internal 0 VU calibration).
    #[inline]
    pub fn process_sample(
        &mut self,
        input: f32,
        pre_in: bool,
        pre_gain: f32,
        pre_level_db: f32,
        pre_auto_gain: bool,
        pre_imp: PreImpedance,
    ) -> f32 {
        let dry = if input.is_finite() { input as f64 } else { 0.0 };

        // Smooth clickless bypass crossfade (~7 ms)
        let target_bypass = if pre_in { 1.0 } else { 0.0 };
        self.bypass_mix += self.switch_alpha * (target_bypass - self.bypass_mix);
        self.bypass_mix = flush_denormal(self.bypass_mix);

        // Smooth impedance voicing blend
        let target_imp = match pre_imp {
            PreImpedance::Ohm500 => 1.0,
            PreImpedance::Ohm2k => 0.0,
        };
        self.imp_blend += self.switch_alpha * (target_imp - self.imp_blend);
        self.imp_blend = flush_denormal(self.imp_blend);

        // Smooth auto-gain blend
        let target_ag = if pre_auto_gain { 1.0 } else { 0.0 };
        self.auto_gain_mix += self.switch_alpha * (target_ag - self.auto_gain_mix);
        self.auto_gain_mix = flush_denormal(self.auto_gain_mix);

        let gain_knob = (pre_gain as f64).clamp(0.0, 10.0);

        // 1. Input Transformer: split LF (<180 Hz) for soft iron-core saturation + recombine
        self.tf_lp_state = flush_denormal(
            self.tf_lp_state + self.tf_lp_alpha * (dry - self.tf_lp_state),
        );
        let lf = self.tf_lp_state;
        let hf = dry - lf;
        let tf_drive = 0.45 + 0.10 * gain_knob;
        let lf_sat = (lf * tf_drive).tanh() / tf_drive;
        let x_tf = lf_sat + hf;

        // 500 Ohm impedance voicing (+0.4 dB @ 100 Hz, -0.5 dB @ 18 kHz) vs flat 2 kOhm
        let voiced = self.imp_high_shelf.process(self.imp_low_shelf.process(x_tf));
        let x_in = x_tf + self.imp_blend * (voiced - x_tf);

        // 2. Slow tube-sag envelope gently shifting triode operating bias
        let abs_in = x_in.abs().min(8.0);
        let env_coeff = if abs_in > self.sag_env {
            self.sag_atk_coeff
        } else {
            self.sag_rel_coeff
        };
        self.sag_env = flush_denormal(self.sag_env + env_coeff * (abs_in - self.sag_env));

        // 3. Dual Triode 1st-order ADAA Waveshaper (f64, overflow-safe ln_cosh)
        // Musical Class-A triode voicing: bias nears the 3*tanh^2(b) ~ 1 sweet spot as drive
        // rises, keeping 2nd harmonic prominent and 3rd harmonic smooth/musical.
        let drive = 0.45 * 1.18_f64.powf(gain_knob);
        let base_bias = 0.20 + 0.055 * gain_knob;
        let bias = base_bias + 0.08 * self.sag_env.min(1.5);

        let dx = x_in - self.adaa_x_prev;
        let y_tube = if dx.abs() < 1.0e-5 {
            triode_f(0.5 * (x_in + self.adaa_x_prev), drive, bias)
        } else {
            (triode_f1(x_in, drive, bias) - triode_f1(self.adaa_x_prev, drive, bias)) / dx
        };
        self.adaa_x_prev = x_in;

        // 4. 1-pole DC Blocker (~10 Hz) right after asymmetric tube stage
        let y_dc = self.dc_gain * (y_tube - self.dc_x1) + self.dc_r * self.dc_y1;
        let y_dc = flush_denormal(y_dc);
        self.dc_x1 = y_tube;
        self.dc_y1 = y_dc;

        // 5. Auto-Gain compensation (keeps 0 VU RMS within ~±0.5 dB across pre_gain 0..10)
        let tb = base_bias.tanh();
        let sech2 = (1.0 - tb * tb).max(0.2);
        let small_sig_slope = drive * sech2;
        let sat_rms = 0.88 * (1.0 - 0.55 * tb * tb).sqrt();
        let est_rms = sat_rms * (FRAC_1_SQRT_2 * small_sig_slope / sat_rms).tanh();
        let ag_comp = (FRAC_1_SQRT_2 / est_rms.max(0.08)).clamp(0.15, 5.0);
        // When Auto-Gain is off, normalize around default pre_gain = 2.0 so level tracks knob
        let default_tb = (0.20 + 0.055 * 2.0_f64).tanh();
        let manual_scale =
            1.0 / (0.45 * 1.18_f64.powf(2.0) * (1.0 - default_tb * default_tb));
        let comp = manual_scale + self.auto_gain_mix * (ag_comp - manual_scale);

        // 6. Output Level trim (-18..+18 dB)
        let level_gain = 10.0_f64.powf((pre_level_db as f64).clamp(-18.0, 18.0) / 20.0);
        let wet = y_dc * comp * level_gain;

        // Clickless dry/wet bypass crossfade
        let out = dry + self.bypass_mix * (wet - dry);
        if out.is_finite() {
            out as f32
        } else {
            0.0
        }
    }
}

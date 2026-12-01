use std::f64::consts::{PI, SQRT_2};

use crate::params::{HighFreq, LowCutFreq, LowFreq};

const SHELF_Q: f64 = 0.55;

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1.0e-25 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

#[inline]
pub fn low_freq_hz(f: LowFreq) -> f64 {
    match f {
        LowFreq::Hz70 => 70.0,
        LowFreq::Hz100 => 100.0,
        LowFreq::Hz200 => 200.0,
    }
}

#[inline]
pub fn high_freq_hz(f: HighFreq) -> f64 {
    match f {
        HighFreq::Khz4_5 => 4_500.0,
        HighFreq::Khz7 => 7_000.0,
        HighFreq::Khz10 => 10_000.0,
        HighFreq::Khz16 => 16_000.0,
    }
}

#[inline]
pub fn low_cut_freq_hz(f: LowCutFreq) -> Option<f64> {
    match f {
        LowCutFreq::Off => None,
        LowCutFreq::Hz40 => Some(40.0),
        LowCutFreq::Hz75 => Some(75.0),
        LowCutFreq::Hz120 => Some(120.0),
    }
}

/// Cytomic Linear Trapezoidal Integrated State Variable Filter (ZDF/TPT SVF) in f64.
#[derive(Debug, Clone, Copy)]
struct CytomicSvf {
    ic1eq: f64,
    ic2eq: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    m0: f64,
    m1: f64,
    m2: f64,
}

impl Default for CytomicSvf {
    fn default() -> Self {
        Self {
            ic1eq: 0.0,
            ic2eq: 0.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            m0: 1.0,
            m1: 0.0,
            m2: 0.0,
        }
    }
}

impl CytomicSvf {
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

    /// 2nd-order Butterworth high-pass filter (12 dB/oct, Q = 1/sqrt(2), k = sqrt(2)).
    fn set_butterworth_hp(&mut self, sample_rate: f64, freq_hz: f64) {
        let fc = freq_hz.clamp(10.0, sample_rate * 0.45);
        let g = (PI * fc / sample_rate).tan();
        let k = SQRT_2;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.m0 = 1.0;
        self.m1 = -k;
        self.m2 = -1.0;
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

/// Per-channel 610-B ZDF/TPT Shelving EQ & independent Butterworth 12 dB/oct Low Cut.
#[derive(Debug, Clone)]
pub struct Eq610B {
    sample_rate: f64,

    low_shelf: CytomicSvf,
    high_shelf: CytomicSvf,
    low_cut: CytomicSvf,

    // Smoothed effective parameters (snapped to 1.5 dB BEFORE smoothing when eq_stepped is true)
    low_gain_cur: f64,
    high_gain_cur: f64,
    low_freq_cur: f64,
    high_freq_cur: f64,
    low_cut_freq_cur: f64,

    // Cached last-computed filter parameters to skip redundant trig/pow when static
    last_low_gain: f64,
    last_low_freq: f64,
    last_high_gain: f64,
    last_high_freq: f64,
    last_low_cut_freq: f64,

    // Clickless crossfade smoothers
    eq_in_mix: f64,
    low_cut_mix: f64,
    gain_smooth_alpha: f64,
    switch_alpha: f64,
}

impl Default for Eq610B {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            low_shelf: CytomicSvf::default(),
            high_shelf: CytomicSvf::default(),
            low_cut: CytomicSvf::default(),
            low_gain_cur: 0.0,
            high_gain_cur: 0.0,
            low_freq_cur: 100.0,
            high_freq_cur: 10_000.0,
            low_cut_freq_cur: 75.0,
            last_low_gain: f64::NAN,
            last_low_freq: f64::NAN,
            last_high_gain: f64::NAN,
            last_high_freq: f64::NAN,
            last_low_cut_freq: f64::NAN,
            eq_in_mix: 1.0,
            low_cut_mix: 0.0,
            gain_smooth_alpha: 0.01,
            switch_alpha: 0.01,
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl Eq610B {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        // ~15 ms smoothing for stepped/continuous EQ gain & frequency transitions
        self.gain_smooth_alpha = 1.0 - (-1.0 / (0.015 * sr)).exp();
        // ~7 ms clickless bypass crossfade
        self.switch_alpha = 1.0 - (-1.0 / (0.007 * sr)).exp();
        // Force coefficient refresh on next sample
        self.last_low_gain = f64::NAN;
        self.last_high_gain = f64::NAN;
        self.last_low_cut_freq = f64::NAN;
    }

    pub fn reset(&mut self) {
        self.low_shelf.reset();
        self.high_shelf.reset();
        self.low_cut.reset();
    }

    /// Snaps internal smoothers directly to target values (used on initialization or unit tests).
    #[allow(clippy::too_many_arguments)]
    pub fn snap_parameters(
        &mut self,
        eq_in: bool,
        eq_stepped: bool,
        low_freq: LowFreq,
        low_gain_db: f32,
        high_freq: HighFreq,
        high_gain_db: f32,
        low_cut: LowCutFreq,
    ) {
        self.eq_in_mix = if eq_in { 1.0 } else { 0.0 };
        self.low_gain_cur = Self::effective_gain_db(low_gain_db as f64, eq_stepped);
        self.high_gain_cur = Self::effective_gain_db(high_gain_db as f64, eq_stepped);
        self.low_freq_cur = low_freq_hz(low_freq);
        self.high_freq_cur = high_freq_hz(high_freq);
        match low_cut_freq_hz(low_cut) {
            Some(hz) => {
                self.low_cut_freq_cur = hz;
                self.low_cut_mix = 1.0;
            }
            None => {
                self.low_cut_mix = 0.0;
            }
        }
        self.update_coefficients(true);
    }

    #[inline]
    pub fn effective_gain_db(raw_db: f64, stepped: bool) -> f64 {
        let clamped = raw_db.clamp(-9.0, 9.0);
        if stepped {
            (clamped / 1.5).round() * 1.5
        } else {
            clamped
        }
    }

    #[inline]
    fn update_coefficients(&mut self, force: bool) {
        if force
            || (self.low_gain_cur - self.last_low_gain).abs() > 1.0e-5
            || (self.low_freq_cur - self.last_low_freq).abs() > 1.0e-3
        {
            self.low_shelf.set_low_shelf(
                self.sample_rate,
                self.low_freq_cur,
                SHELF_Q,
                self.low_gain_cur,
            );
            self.last_low_gain = self.low_gain_cur;
            self.last_low_freq = self.low_freq_cur;
        }

        if force
            || (self.high_gain_cur - self.last_high_gain).abs() > 1.0e-5
            || (self.high_freq_cur - self.last_high_freq).abs() > 1.0e-2
        {
            self.high_shelf.set_high_shelf(
                self.sample_rate,
                self.high_freq_cur,
                SHELF_Q,
                self.high_gain_cur,
            );
            self.last_high_gain = self.high_gain_cur;
            self.last_high_freq = self.high_freq_cur;
        }

        if force || (self.low_cut_freq_cur - self.last_low_cut_freq).abs() > 1.0e-3 {
            self.low_cut
                .set_butterworth_hp(self.sample_rate, self.low_cut_freq_cur);
            self.last_low_cut_freq = self.low_cut_freq_cur;
        }
    }

    /// Processes a single oversampled sample through the 610-B Shelving EQ and
    /// independent 12 dB/oct Butterworth Low Cut.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn process_sample(
        &mut self,
        input: f32,
        eq_in: bool,
        eq_stepped: bool,
        low_freq: LowFreq,
        raw_low_gain_db: f32,
        high_freq: HighFreq,
        raw_high_gain_db: f32,
        low_cut: LowCutFreq,
    ) -> f32 {
        let x = if input.is_finite() { input as f64 } else { 0.0 };

        // Snap to 1.5 dB steps BEFORE smoothing when Stepped mode is enabled
        let target_low_gain = Self::effective_gain_db(raw_low_gain_db as f64, eq_stepped);
        let target_high_gain = Self::effective_gain_db(raw_high_gain_db as f64, eq_stepped);
        let target_low_freq = low_freq_hz(low_freq);
        let target_high_freq = high_freq_hz(high_freq);

        self.low_gain_cur += self.gain_smooth_alpha * (target_low_gain - self.low_gain_cur);
        self.high_gain_cur += self.gain_smooth_alpha * (target_high_gain - self.high_gain_cur);
        self.low_freq_cur += self.gain_smooth_alpha * (target_low_freq - self.low_freq_cur);
        self.high_freq_cur += self.gain_smooth_alpha * (target_high_freq - self.high_freq_cur);

        let target_eq_in = if eq_in { 1.0 } else { 0.0 };
        self.eq_in_mix = flush_denormal(
            self.eq_in_mix + self.switch_alpha * (target_eq_in - self.eq_in_mix),
        );

        let target_lc_mix = match low_cut_freq_hz(low_cut) {
            Some(hz) => {
                self.low_cut_freq_cur += self.gain_smooth_alpha * (hz - self.low_cut_freq_cur);
                1.0
            }
            None => 0.0,
        };
        self.low_cut_mix = flush_denormal(
            self.low_cut_mix + self.switch_alpha * (target_lc_mix - self.low_cut_mix),
        );

        self.update_coefficients(false);

        // 1. Low Cut (Butterworth 12 dB/oct): active independently of eq_in
        let hp = self.low_cut.process(x);
        let after_lc = x + self.low_cut_mix * (hp - x);

        // 2. Low Shelf + High Shelf (governed by clickless eq_in bypass)
        let eq_wet = self.high_shelf.process(self.low_shelf.process(after_lc));
        let out = after_lc + self.eq_in_mix * (eq_wet - after_lc);

        if out.is_finite() {
            out as f32
        } else {
            0.0
        }
    }
}

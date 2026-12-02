use crate::params::VuMode;

/// Minimum dB floor for VU output readouts (needle at left rest stop).
pub const VU_MIN_DB: f32 = -60.0;
/// Maximum dB ceiling for VU readouts.
pub const VU_MAX_DB: f32 = 12.0;

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1.0e-25 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// Standard ANSI/IEC analog VU meter ballistics (~300 ms integration time to 99% of 0 VU).
///
/// Uses a two-stage cascaded envelope (RMS/integrator + mechanical needle damping)
/// calibrated so an internal `0 VU` (`1.0` RMS in calibrated space) reads `0.0 VU` in `OUT`
/// mode, and `0.0 dB` gain reduction rests at `0.0 VU` in `GR` mode.
#[derive(Debug, Clone)]
pub struct VuBallistics {
    sample_rate: f64,
    /// Stage 1: RMS / GR integration (~65 ms tau -> ~99% in 300 ms).
    rms_alpha: f64,
    /// Stage 2: Mechanical needle damping (~45 ms tau for smooth inertia).
    needle_alpha: f64,

    rms_sq_state: f64,
    needle_out_vu: f64,
    gr_stage1: f64,
    needle_gr_db: f64,
}

impl Default for VuBallistics {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            rms_alpha: 0.0,
            needle_alpha: 0.0,
            rms_sq_state: 0.0,
            needle_out_vu: VU_MIN_DB as f64,
            gr_stage1: 0.0,
            needle_gr_db: 0.0,
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl VuBallistics {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        // Two cascaded 1-pole time constants (~65 ms + ~45 ms) approximate the classic
        // ~300 ms rise/fall integration of an electromechanical VU meter cleanly and cheaply.
        self.rms_alpha = 1.0 - (-1.0 / (0.065 * sr)).exp();
        self.needle_alpha = 1.0 - (-1.0 / (0.045 * sr)).exp();
    }

    pub fn reset(&mut self) {
        self.rms_sq_state = 0.0;
        self.needle_out_vu = VU_MIN_DB as f64;
        self.gr_stage1 = 0.0;
        self.needle_gr_db = 0.0;
    }

    /// Feeds one stereo pair already scaled into calibrated `0 VU = 1.0` internal space,
    /// along with instantaneous gain reduction (`gr_db <= 0.0`), updating ~300 ms ballistics.
    #[inline]
    pub fn process_calibrated_sample(
        &mut self,
        left: f32,
        right: f32,
        gr_db: f32,
        mode: VuMode,
    ) -> f32 {
        let l = if left.is_finite() { left as f64 } else { 0.0 };
        let r = if right.is_finite() { right as f64 } else { 0.0 };
        let power = 0.5 * (l * l + r * r);

        self.rms_sq_state = flush_denormal(
            self.rms_sq_state + self.rms_alpha * (power - self.rms_sq_state),
        );

        let rms = self.rms_sq_state.sqrt();
        // In calibrated space (0 VU = 1.0 RMS = headroom_db dBFS), 20*log10(rms) is already in VU.
        let raw_vu_db = if rms > 1.0e-6 {
            (20.0 * rms.log10()).clamp(VU_MIN_DB as f64, VU_MAX_DB as f64)
        } else {
            VU_MIN_DB as f64
        };
        self.needle_out_vu = flush_denormal(
            self.needle_out_vu + self.needle_alpha * (raw_vu_db - self.needle_out_vu),
        );

        let target_gr = if gr_db.is_finite() {
            (gr_db as f64).clamp(-40.0, 0.0)
        } else {
            0.0
        };
        self.gr_stage1 =
            flush_denormal(self.gr_stage1 + self.rms_alpha * (target_gr - self.gr_stage1));
        self.needle_gr_db = flush_denormal(
            self.needle_gr_db + self.needle_alpha * (self.gr_stage1 - self.needle_gr_db),
        );

        match mode {
            VuMode::Output => self.needle_out_vu as f32,
            VuMode::GainReduction => self.needle_gr_db as f32,
        }
    }

    #[inline]
    pub fn current_value(&self, mode: VuMode) -> f32 {
        match mode {
            VuMode::Output => self.needle_out_vu as f32,
            VuMode::GainReduction => self.needle_gr_db as f32,
        }
    }
}

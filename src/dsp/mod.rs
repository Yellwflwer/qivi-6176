pub mod comp_1176;
pub mod comp_la2a;
pub mod dynamics;
pub mod eq_610b;
pub mod oversampling;
pub mod preamp_610b;
pub mod vu_meter;

use crate::params::{ChainOrder, ChannelMode, ChannelStripParams};

use comp_1176::FetParams;
use comp_la2a::OptoParams;
use dynamics::{DynamicsOut, DynamicsParams, DynamicsSection};
use eq_610b::Eq610B;
use oversampling::{DryDelayLine, OversamplingFactor, StereoOversampler, OS_CHUNK_SIZE};
use preamp_610b::{ln_cosh, Preamp610B};
use vu_meter::VuBallistics;

/// Soft-knee 1st-order ADAA output clipper (linear below threshold, smoothly limits
/// hot peaks below 0 dBFS with overflow-safe `ln_cosh` antiderivative).
#[derive(Debug, Clone)]
pub struct OutputSoftClipper {
    x_prev: f64,
    bypass_mix: f64,
    switch_alpha: f64,
}

impl Default for OutputSoftClipper {
    fn default() -> Self {
        let mut s = Self {
            x_prev: 0.0,
            bypass_mix: 0.0,
            switch_alpha: 0.01,
        };
        s.set_sample_rate(48_000.0);
        s
    }
}

impl OutputSoftClipper {
    /// Linear region up to -3.1 dBFS; smooth asymptotic ceiling at -0.17 dBFS.
    const THRESH: f64 = 0.70;
    const CEILING: f64 = 0.98;
    const KNEE_WIDTH: f64 = Self::CEILING - Self::THRESH;

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.switch_alpha = 1.0 - (-1.0 / (0.005 * sr)).exp();
    }

    pub fn reset(&mut self) {
        self.x_prev = 0.0;
    }

    pub fn snap_enabled(&mut self, enabled: bool) {
        self.bypass_mix = if enabled { 1.0 } else { 0.0 };
    }

    #[inline]
    fn clip_f(x: f64) -> f64 {
        let ax = x.abs();
        if ax <= Self::THRESH {
            x
        } else {
            let u = (ax - Self::THRESH) / Self::KNEE_WIDTH;
            x.signum() * (Self::THRESH + Self::KNEE_WIDTH * u.tanh())
        }
    }

    #[inline]
    fn clip_f1(x: f64) -> f64 {
        let ax = x.abs();
        if ax <= Self::THRESH {
            0.5 * ax * ax
        } else {
            let d = ax - Self::THRESH;
            let u = d / Self::KNEE_WIDTH;
            0.5 * Self::THRESH * Self::THRESH
                + Self::THRESH * d
                + Self::KNEE_WIDTH * Self::KNEE_WIDTH * ln_cosh(u)
        }
    }

    #[inline]
    pub fn process_sample(&mut self, input: f32, enabled: bool) -> f32 {
        let x = if input.is_finite() { input as f64 } else { 0.0 };

        let target = if enabled { 1.0 } else { 0.0 };
        self.bypass_mix += self.switch_alpha * (target - self.bypass_mix);
        if self.bypass_mix < 1.0e-20 {
            self.bypass_mix = 0.0;
        }

        let dx = x - self.x_prev;
        let clipped = if dx.abs() < 1.0e-5 {
            Self::clip_f(0.5 * (x + self.x_prev))
        } else {
            (Self::clip_f1(x) - Self::clip_f1(self.x_prev)) / dx
        };
        self.x_prev = x;

        let out = x + self.bypass_mix * (clipped - x);
        if out.is_finite() {
            out as f32
        } else {
            0.0
        }
    }
}

/// Telemetry values returned by the DSP engine after processing a block.
#[derive(Debug, Clone, Copy, Default)]
pub struct BlockTelemetry {
    pub fet_vu_db: f32,
    pub opto_vu_db: f32,
    #[allow(dead_code)]
    pub fet_gr_db: f32,
    #[allow(dead_code)]
    pub opto_gr_db: f32,
    pub latency_samples: u32,
    pub latency_changed: bool,
}

/// Complete Phase 3 QIVI 6176 channel strip DSP engine.
///
/// Signal chain:
/// `Input` -> `ChannelMode Encode` -> `Calibration` -> `Oversampling [610-B Preamp <->
/// 610-B EQ <-> Dynamics (1176LN & LA-2A per chain_order & dyn_mode)]` ->
/// `Inverse Calibration` -> `Output Soft Clipper (ADAA)` -> `ChannelMode Decode` ->
/// `Phase-Aligned Mix`.
pub struct ChannelStripDsp {
    base_sample_rate: f64,
    is_offline: bool,
    last_channel_mode: ChannelMode,

    oversampler: StereoOversampler,
    dry_delay: [DryDelayLine; 2],
    ms_bypass_delay: DryDelayLine,

    preamp: [Preamp610B; 2],
    eq: [Eq610B; 2],
    dynamics: DynamicsSection,
    soft_clipper: [OutputSoftClipper; 2],

    fet_vu: VuBallistics,
    opto_vu: VuBallistics,
}

impl Default for ChannelStripDsp {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelStripDsp {
    pub fn new() -> Self {
        Self {
            base_sample_rate: 48_000.0,
            is_offline: false,
            last_channel_mode: ChannelMode::Stereo,
            oversampler: StereoOversampler::new(),
            dry_delay: [DryDelayLine::new(), DryDelayLine::new()],
            ms_bypass_delay: DryDelayLine::new(),
            preamp: [Preamp610B::default(), Preamp610B::default()],
            eq: [Eq610B::default(), Eq610B::default()],
            dynamics: DynamicsSection::default(),
            soft_clipper: [OutputSoftClipper::default(), OutputSoftClipper::default()],
            fet_vu: VuBallistics::default(),
            opto_vu: VuBallistics::default(),
        }
    }

    /// Initializes sample rates, offline flag, pre-allocated delay lines, and returns initial latency.
    pub fn initialize(
        &mut self,
        sample_rate: f32,
        is_offline: bool,
        params: &ChannelStripParams,
    ) -> u32 {
        self.base_sample_rate = (sample_rate as f64).max(8_000.0);
        self.is_offline = is_offline;
        self.last_channel_mode = params.ch_mode.value();

        let factor = OversamplingFactor::from_mode(params.oversampling.value(), self.is_offline);
        self.oversampler.set_factor(factor);
        self.update_rates_and_delays(factor);
        self.reset();
        self.snap_switches(params);

        factor.latency_samples() as u32
    }

    pub fn reset(&mut self) {
        self.oversampler.reset();
        self.dry_delay[0].reset();
        self.dry_delay[1].reset();
        self.ms_bypass_delay.reset();
        self.preamp[0].reset();
        self.preamp[1].reset();
        self.eq[0].reset();
        self.eq[1].reset();
        self.dynamics.reset();
        self.soft_clipper[0].reset();
        self.soft_clipper[1].reset();
        self.fet_vu.reset();
        self.opto_vu.reset();
    }

    /// Snaps switch/EQ smoothers directly to current params (useful on init and deterministic tests).
    pub fn snap_switches(&mut self, params: &ChannelStripParams) {
        let pre_in = params.pre_in.value();
        let pre_ag = params.pre_auto_gain.value();
        let pre_imp = params.pre_imp.value();
        let eq_in = params.eq_in.value();
        let eq_stepped = params.eq_stepped.value();
        let low_freq = params.eq_low_freq.value();
        let low_gain = params.eq_low_gain.value();
        let high_freq = params.eq_high_freq.value();
        let high_gain = params.eq_high_gain.value();
        let low_cut = params.eq_low_cut.value();
        let soft_clip = params.soft_clip.value();

        for ch in 0..2 {
            self.preamp[ch].snap_switches(pre_in, pre_ag, pre_imp);
            self.eq[ch].snap_parameters(
                eq_in, eq_stepped, low_freq, low_gain, high_freq, high_gain, low_cut,
            );
            self.soft_clipper[ch].snap_enabled(soft_clip);
        }
        self.dynamics.snap_mode(params.dyn_mode.value());
    }

    fn update_rates_and_delays(&mut self, factor: OversamplingFactor) {
        let os_sr = self.base_sample_rate * (factor.as_usize() as f64);
        let lat = factor.latency_samples();

        self.dry_delay[0].set_delay(lat);
        self.dry_delay[1].set_delay(lat);
        self.ms_bypass_delay.set_delay(lat);

        for ch in 0..2 {
            self.preamp[ch].set_sample_rate(os_sr);
            self.eq[ch].set_sample_rate(os_sr);
            self.soft_clipper[ch].set_sample_rate(self.base_sample_rate);
        }

        self.dynamics.set_sample_rate(os_sr);
        self.fet_vu.set_sample_rate(self.base_sample_rate);
        self.opto_vu.set_sample_rate(self.base_sample_rate);
    }

    #[inline]
    pub fn current_latency_samples(&self) -> u32 {
        self.oversampler.current_factor().latency_samples() as u32
    }

    /// Processes stereo buffers in-place with zero heap allocation and fixed stack sub-blocks.
    pub fn process_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        params: &ChannelStripParams,
    ) -> BlockTelemetry {
        let total_len = left.len().min(right.len());

        // Check oversampling mode (including Auto -> 8x when offline)
        let target_factor =
            OversamplingFactor::from_mode(params.oversampling.value(), self.is_offline);
        let latency_changed = self.oversampler.set_factor(target_factor);
        if latency_changed {
            self.update_rates_and_delays(target_factor);
            self.dry_delay[0].reset();
            self.dry_delay[1].reset();
            self.ms_bypass_delay.reset();
        }

        let ch_mode = params.ch_mode.value();
        if ch_mode != self.last_channel_mode {
            self.ms_bypass_delay.reset();
            self.dynamics.reset();
            self.last_channel_mode = ch_mode;
        }

        // Snapshot discrete parameters for this block
        let pre_in = params.pre_in.value();
        let pre_auto_gain = params.pre_auto_gain.value();
        let pre_imp = params.pre_imp.value();
        let eq_in = params.eq_in.value();
        let eq_stepped = params.eq_stepped.value();
        let eq_low_freq = params.eq_low_freq.value();
        let eq_high_freq = params.eq_high_freq.value();
        let eq_low_cut = params.eq_low_cut.value();

        let fet_ratio = params.fet_ratio.value();
        let opto_mode = params.opto_mode.value();
        let dyn_mode = params.dyn_mode.value();
        let chain_order = params.chain_order.value();
        let sc_hpf = params.sc_hpf.value();
        let soft_clip_on = params.soft_clip.value();
        let fet_meter_mode = params.fet_meter.value();
        let opto_meter_mode = params.opto_meter.value();

        // Raw targets for Stepped EQ mode (quantized to 1.5 dB BEFORE smoothing in Eq610B)
        let raw_low_gain_db = params.eq_low_gain.value();
        let raw_high_gain_db = params.eq_high_gain.value();

        let mut last_fet_gr = 0.0_f32;
        let mut last_opto_gr = 0.0_f32;

        let mut offset = 0;
        while offset < total_len {
            let chunk_len = (total_len - offset).min(OS_CHUNK_SIZE);

            // Stack-allocated per-sample smoothed parameter chunks
            let mut pre_gain_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut pre_level_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut eq_low_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut eq_high_buf = [0.0_f32; OS_CHUNK_SIZE];

            let mut fet_in_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut fet_out_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut fet_atk_buf = [3.0_f32; OS_CHUNK_SIZE];
            let mut fet_rel_buf = [5.0_f32; OS_CHUNK_SIZE];

            let mut opto_gain_buf = [35.0_f32; OS_CHUNK_SIZE];
            let mut opto_pr_buf = [0.0_f32; OS_CHUNK_SIZE];
            let mut opto_emp_buf = [0.0_f32; OS_CHUNK_SIZE];

            let mut cal_out_buf = [1.0_f32; OS_CHUNK_SIZE];
            let mut mix_buf = [1.0_f32; OS_CHUNK_SIZE];

            let mut dry_delayed_l = [0.0_f32; OS_CHUNK_SIZE];
            let mut dry_delayed_r = [0.0_f32; OS_CHUNK_SIZE];
            let mut ch0 = [0.0_f32; OS_CHUNK_SIZE];
            let mut ch1 = [0.0_f32; OS_CHUNK_SIZE];

            // Decimated per-base-sample dynamics telemetry for VU ballistics
            let mut dyn_fet_gr = [0.0_f32; OS_CHUNK_SIZE];
            let mut dyn_fet_out0 = [0.0_f32; OS_CHUNK_SIZE];
            let mut dyn_fet_out1 = [0.0_f32; OS_CHUNK_SIZE];
            let mut dyn_opto_gr = [0.0_f32; OS_CHUNK_SIZE];
            let mut dyn_opto_out0 = [0.0_f32; OS_CHUNK_SIZE];
            let mut dyn_opto_out1 = [0.0_f32; OS_CHUNK_SIZE];

            for i in 0..chunk_len {
                let in_l = left[offset + i];
                let in_r = right[offset + i];

                // Advance nih-plug smoothers at exact base sample rate
                pre_gain_buf[i] = params.pre_gain.smoothed.next();
                pre_level_buf[i] = params.pre_level.smoothed.next();
                let smoothed_eq_low = params.eq_low_gain.smoothed.next();
                let smoothed_eq_high = params.eq_high_gain.smoothed.next();
                eq_low_buf[i] = if eq_stepped {
                    raw_low_gain_db
                } else {
                    smoothed_eq_low
                };
                eq_high_buf[i] = if eq_stepped {
                    raw_high_gain_db
                } else {
                    smoothed_eq_high
                };

                fet_in_buf[i] = params.fet_input.smoothed.next();
                fet_out_buf[i] = params.fet_output.smoothed.next();
                fet_atk_buf[i] = params.fet_attack.smoothed.next();
                fet_rel_buf[i] = params.fet_release.smoothed.next();

                opto_gain_buf[i] = params.opto_gain.smoothed.next();
                opto_pr_buf[i] = params.opto_peak_red.smoothed.next();
                opto_emp_buf[i] = params.opto_emphasis.smoothed.next();

                let h_db = params.headroom_db.smoothed.next();
                let c_in = 10.0_f32.powf(-h_db / 20.0);
                cal_out_buf[i] = 1.0 / c_in;
                mix_buf[i] = params.mix.smoothed.next();

                // Delay raw dry signal by exact Wet latency for comb-free Mix
                dry_delayed_l[i] = self.dry_delay[0].process_sample(in_l);
                dry_delayed_r[i] = self.dry_delay[1].process_sample(in_r);

                // ChannelMode Encode + Calibration (0 VU = 1.0 RMS inside analog core)
                match ch_mode {
                    ChannelMode::Stereo | ChannelMode::DualMono => {
                        ch0[i] = in_l * c_in;
                        ch1[i] = in_r * c_in;
                    }
                    ChannelMode::MidSide => {
                        let m = 0.5 * (in_l + in_r);
                        let s = 0.5 * (in_l - in_r);
                        ch0[i] = m * c_in;
                        ch1[i] = s * c_in;
                    }
                    ChannelMode::MidOnly => {
                        let m = 0.5 * (in_l + in_r);
                        let s = 0.5 * (in_l - in_r);
                        ch0[i] = m * c_in;
                        ch1[i] = self.ms_bypass_delay.process_sample(s);
                    }
                    ChannelMode::SideOnly => {
                        let m = 0.5 * (in_l + in_r);
                        let s = 0.5 * (in_l - in_r);
                        ch0[i] = self.ms_bypass_delay.process_sample(m);
                        ch1[i] = s * c_in;
                    }
                }
            }

            let make_dyn_params = |b: usize| DynamicsParams {
                dyn_mode,
                fet: FetParams {
                    input_db: fet_in_buf[b],
                    output_db: fet_out_buf[b],
                    attack: fet_atk_buf[b],
                    release: fet_rel_buf[b],
                    ratio: fet_ratio,
                    sc_hpf,
                },
                opto: OptoParams {
                    gain: opto_gain_buf[b],
                    peak_red: opto_pr_buf[b],
                    mode: opto_mode,
                    emphasis: opto_emp_buf[b],
                    sc_hpf,
                },
            };

            // Oversampled analog block: 610-B Preamp -> (EQ <-> Dynamics per chain_order)
            match ch_mode {
                ChannelMode::Stereo | ChannelMode::DualMono | ChannelMode::MidSide => {
                    let linked = ch_mode == ChannelMode::Stereo;
                    let preamp = &mut self.preamp;
                    let eq = &mut self.eq;
                    let dynamics = &mut self.dynamics;

                    self.oversampler.process_chunk(
                        &mut ch0[..chunk_len],
                        &mut ch1[..chunk_len],
                        |os0, os1, factor| {
                            for k in 0..os0.len() {
                                let b = k / factor;
                                let pg = pre_gain_buf[b];
                                let pl = pre_level_buf[b];
                                let el = eq_low_buf[b];
                                let eh = eq_high_buf[b];
                                let dp = make_dyn_params(b);

                                let mut s0 = preamp[0].process_sample(
                                    os0[k],
                                    pre_in,
                                    pg,
                                    pl,
                                    pre_auto_gain,
                                    pre_imp,
                                );
                                let mut s1 = preamp[1].process_sample(
                                    os1[k],
                                    pre_in,
                                    pg,
                                    pl,
                                    pre_auto_gain,
                                    pre_imp,
                                );

                                let dout: DynamicsOut = match chain_order {
                                    ChainOrder::PreEqDyn => {
                                        s0 = eq[0].process_sample(
                                            s0,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            el,
                                            eq_high_freq,
                                            eh,
                                            eq_low_cut,
                                        );
                                        s1 = eq[1].process_sample(
                                            s1,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            el,
                                            eq_high_freq,
                                            eh,
                                            eq_low_cut,
                                        );
                                        let d = dynamics.process_stereo(s0, s1, dp, linked);
                                        s0 = d.out0;
                                        s1 = d.out1;
                                        d
                                    }
                                    ChainOrder::PreDynEq => {
                                        let d = dynamics.process_stereo(s0, s1, dp, linked);
                                        s0 = eq[0].process_sample(
                                            d.out0,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            el,
                                            eq_high_freq,
                                            eh,
                                            eq_low_cut,
                                        );
                                        s1 = eq[1].process_sample(
                                            d.out1,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            el,
                                            eq_high_freq,
                                            eh,
                                            eq_low_cut,
                                        );
                                        d
                                    }
                                };

                                os0[k] = s0;
                                os1[k] = s1;

                                // Decimate telemetry onto base sample index
                                dyn_fet_gr[b] = dout.fet_gr_db;
                                dyn_fet_out0[b] = dout.fet_out0;
                                dyn_fet_out1[b] = dout.fet_out1;
                                dyn_opto_gr[b] = dout.opto_gr_db;
                                dyn_opto_out0[b] = dout.opto_out0;
                                dyn_opto_out1[b] = dout.opto_out1;
                            }
                        },
                    );
                }
                ChannelMode::MidOnly => {
                    let preamp = &mut self.preamp[0];
                    let eq = &mut self.eq[0];
                    let dynamics = &mut self.dynamics;

                    self.oversampler
                        .process_mono_chunk(0, &mut ch0[..chunk_len], |os0, factor| {
                            for (k, sample) in os0.iter_mut().enumerate() {
                                let b = k / factor;
                                let dp = make_dyn_params(b);
                                let mut s = preamp.process_sample(
                                    *sample,
                                    pre_in,
                                    pre_gain_buf[b],
                                    pre_level_buf[b],
                                    pre_auto_gain,
                                    pre_imp,
                                );

                                let dout = match chain_order {
                                    ChainOrder::PreEqDyn => {
                                        s = eq.process_sample(
                                            s,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            eq_low_buf[b],
                                            eq_high_freq,
                                            eq_high_buf[b],
                                            eq_low_cut,
                                        );
                                        let d = dynamics.process_mono(0, s, dp);
                                        s = d.out0;
                                        d
                                    }
                                    ChainOrder::PreDynEq => {
                                        let d = dynamics.process_mono(0, s, dp);
                                        s = eq.process_sample(
                                            d.out0,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            eq_low_buf[b],
                                            eq_high_freq,
                                            eq_high_buf[b],
                                            eq_low_cut,
                                        );
                                        d
                                    }
                                };
                                *sample = s;

                                dyn_fet_gr[b] = dout.fet_gr_db;
                                dyn_fet_out0[b] = dout.fet_out0;
                                dyn_fet_out1[b] = dout.fet_out1;
                                dyn_opto_gr[b] = dout.opto_gr_db;
                                dyn_opto_out0[b] = dout.opto_out0;
                                dyn_opto_out1[b] = dout.opto_out1;
                            }
                        });
                }
                ChannelMode::SideOnly => {
                    let preamp = &mut self.preamp[1];
                    let eq = &mut self.eq[1];
                    let dynamics = &mut self.dynamics;

                    self.oversampler
                        .process_mono_chunk(1, &mut ch1[..chunk_len], |os1, factor| {
                            for (k, sample) in os1.iter_mut().enumerate() {
                                let b = k / factor;
                                let dp = make_dyn_params(b);
                                let mut s = preamp.process_sample(
                                    *sample,
                                    pre_in,
                                    pre_gain_buf[b],
                                    pre_level_buf[b],
                                    pre_auto_gain,
                                    pre_imp,
                                );

                                let dout = match chain_order {
                                    ChainOrder::PreEqDyn => {
                                        s = eq.process_sample(
                                            s,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            eq_low_buf[b],
                                            eq_high_freq,
                                            eq_high_buf[b],
                                            eq_low_cut,
                                        );
                                        let d = dynamics.process_mono(1, s, dp);
                                        s = d.out0;
                                        d
                                    }
                                    ChainOrder::PreDynEq => {
                                        let d = dynamics.process_mono(1, s, dp);
                                        s = eq.process_sample(
                                            d.out0,
                                            eq_in,
                                            eq_stepped,
                                            eq_low_freq,
                                            eq_low_buf[b],
                                            eq_high_freq,
                                            eq_high_buf[b],
                                            eq_low_cut,
                                        );
                                        d
                                    }
                                };
                                *sample = s;

                                dyn_fet_gr[b] = dout.fet_gr_db;
                                dyn_fet_out0[b] = dout.fet_out0;
                                dyn_fet_out1[b] = dout.fet_out1;
                                dyn_opto_gr[b] = dout.opto_gr_db;
                                dyn_opto_out0[b] = dout.opto_out0;
                                dyn_opto_out1[b] = dout.opto_out1;
                            }
                        });
                }
            }

            // Inverse Calibration -> Output Soft Clipper -> ChannelMode Decode -> Phase-Aligned Mix -> VU
            for i in 0..chunk_len {
                let c_out = cal_out_buf[i];
                let (w0, w1) = match ch_mode {
                    ChannelMode::Stereo | ChannelMode::DualMono | ChannelMode::MidSide => (
                        self.soft_clipper[0].process_sample(ch0[i] * c_out, soft_clip_on),
                        self.soft_clipper[1].process_sample(ch1[i] * c_out, soft_clip_on),
                    ),
                    ChannelMode::MidOnly => (
                        self.soft_clipper[0].process_sample(ch0[i] * c_out, soft_clip_on),
                        ch1[i],
                    ),
                    ChannelMode::SideOnly => (
                        ch0[i],
                        self.soft_clipper[1].process_sample(ch1[i] * c_out, soft_clip_on),
                    ),
                };

                let (wet_l, wet_r) = match ch_mode {
                    ChannelMode::Stereo | ChannelMode::DualMono => (w0, w1),
                    ChannelMode::MidSide | ChannelMode::MidOnly | ChannelMode::SideOnly => {
                        (w0 + w1, w0 - w1)
                    }
                };

                let m = mix_buf[i];
                let out_l = dry_delayed_l[i] + m * (wet_l - dry_delayed_l[i]);
                let out_r = dry_delayed_r[i] + m * (wet_r - dry_delayed_r[i]);

                let out_l = if out_l.is_finite() { out_l } else { 0.0 };
                let out_r = if out_r.is_finite() { out_r } else { 0.0 };

                left[offset + i] = out_l;
                right[offset + i] = out_r;

                // Update ~300 ms ballistic VU #1 (1176LN) and VU #2 (LA-2A) in calibrated space
                self.fet_vu.process_calibrated_sample(
                    dyn_fet_out0[i],
                    dyn_fet_out1[i],
                    dyn_fet_gr[i],
                    fet_meter_mode,
                );
                self.opto_vu.process_calibrated_sample(
                    dyn_opto_out0[i],
                    dyn_opto_out1[i],
                    dyn_opto_gr[i],
                    opto_meter_mode,
                );

                last_fet_gr = dyn_fet_gr[i];
                last_opto_gr = dyn_opto_gr[i];
            }

            offset += chunk_len;
        }

        BlockTelemetry {
            fet_vu_db: self.fet_vu.current_value(fet_meter_mode),
            opto_vu_db: self.opto_vu.current_value(opto_meter_mode),
            fet_gr_db: last_fet_gr,
            opto_gr_db: last_opto_gr,
            latency_samples: self.current_latency_samples(),
            latency_changed,
        }
    }

    /// Processes a mono buffer in-place using a fixed stack scratch channel (zero allocation).
    pub fn process_mono(
        &mut self,
        mono: &mut [f32],
        params: &ChannelStripParams,
    ) -> BlockTelemetry {
        let total_len = mono.len();
        let mut dummy = [0.0_f32; OS_CHUNK_SIZE];
        let mut last_telemetry = BlockTelemetry {
            fet_vu_db: self.fet_vu.current_value(params.fet_meter.value()),
            opto_vu_db: self.opto_vu.current_value(params.opto_meter.value()),
            fet_gr_db: 0.0,
            opto_gr_db: 0.0,
            latency_samples: self.current_latency_samples(),
            latency_changed: false,
        };
        let mut any_latency_changed = false;

        let mut offset = 0;
        while offset < total_len {
            let chunk_len = (total_len - offset).min(OS_CHUNK_SIZE);
            dummy[..chunk_len].copy_from_slice(&mono[offset..offset + chunk_len]);
            let t = self.process_stereo(
                &mut mono[offset..offset + chunk_len],
                &mut dummy[..chunk_len],
                params,
            );
            any_latency_changed |= t.latency_changed;
            last_telemetry = t;
            offset += chunk_len;
        }

        last_telemetry.latency_changed = any_latency_changed;
        last_telemetry
    }
}

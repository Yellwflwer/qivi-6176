use nih_plug::prelude::*;
use std::sync::{atomic::Ordering, Arc};

mod dsp;
mod editor;
mod params;

use dsp::ChannelStripDsp;
use params::ChannelStripParams;

pub struct Qivi6176 {
    params: Arc<ChannelStripParams>,
    dsp: ChannelStripDsp,
    /// Lock-free telemetry for the 1176LN VU meter (dB relative to 0 VU).
    fet_vu_meter: Arc<AtomicF32>,
    /// Lock-free telemetry for the LA-2A VU meter (dB relative to 0 VU).
    opto_vu_meter: Arc<AtomicF32>,
}

impl Default for Qivi6176 {
    fn default() -> Self {
        Self {
            params: Arc::new(ChannelStripParams::default()),
            dsp: ChannelStripDsp::new(),
            fet_vu_meter: Arc::new(AtomicF32::new(0.0)),
            opto_vu_meter: Arc::new(AtomicF32::new(0.0)),
        }
    }
}

impl Plugin for Qivi6176 {
    const NAME: &'static str = "QIVI 6176";
    const VENDOR: &'static str = "QIVI Audio";
    const URL: &'static str = "https://github.com/qivi-audio/qivi-6176";
    const EMAIL: &'static str = "info@qiviaudio.local";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(
            self.params.clone(),
            self.fet_vu_meter.clone(),
            self.opto_vu_meter.clone(),
        )
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        let is_offline = buffer_config.process_mode == ProcessMode::Offline;
        let latency = self
            .dsp
            .initialize(buffer_config.sample_rate, is_offline, &self.params);
        context.set_latency_samples(latency);
        true
    }

    fn reset(&mut self) {
        self.dsp.reset();
        self.dsp.snap_switches(&self.params);
        let fet_rest = match self.params.fet_meter.value() {
            params::VuMode::GainReduction => 0.0,
            params::VuMode::Output => dsp::vu_meter::VU_MIN_DB,
        };
        let opto_rest = match self.params.opto_meter.value() {
            params::VuMode::GainReduction => 0.0,
            params::VuMode::Output => dsp::vu_meter::VU_MIN_DB,
        };
        self.fet_vu_meter.store(fet_rest, Ordering::Relaxed);
        self.opto_vu_meter.store(opto_rest, Ordering::Relaxed);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let channels = buffer.channels();
        if channels == 0 || buffer.samples() == 0 {
            return ProcessStatus::Normal;
        }

        let slices = buffer.as_slice();
        let telemetry = if channels >= 2 {
            let (first, rest) = slices.split_at_mut(1);
            self.dsp.process_stereo(first[0], rest[0], &self.params)
        } else {
            self.dsp.process_mono(slices[0], &self.params)
        };

        if telemetry.latency_changed {
            context.set_latency_samples(telemetry.latency_samples);
        }

        self.fet_vu_meter
            .store(telemetry.fet_vu_db, Ordering::Relaxed);
        self.opto_vu_meter
            .store(telemetry.opto_vu_db, Ordering::Relaxed);

        ProcessStatus::Normal
    }
}

impl Vst3Plugin for Qivi6176 {
    const VST3_CLASS_ID: [u8; 16] = *b"Qivi6176ChanStrp";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Dynamics,
        Vst3SubCategory::Eq,
        Vst3SubCategory::Tools,
    ];
}

#[allow(semicolon_in_expressions_from_non_local_macros)]
mod vst3_export {
    use super::Qivi6176;
    use nih_plug::nih_export_vst3;

    nih_export_vst3!(Qivi6176);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{
        ChannelMode, DynRouting, FetRatio, HighFreq, LowFreq, OptoMode, OversamplingMode,
        ScHpfFreq,
    };
    use std::f64::consts::{PI, SQRT_2};

    fn float_p(val: f32, min: f32, max: f32) -> FloatParam {
        FloatParam::new("test", val, FloatRange::Linear { min, max })
    }

    /// Mimics nih-plug's VST3 wrapper smoother initialization for direct DSP unit tests.
    fn init_test_smoothers(params: &ChannelStripParams) {
        params.pre_gain.smoothed.reset(params.pre_gain.value());
        params.pre_level.smoothed.reset(params.pre_level.value());
        params
            .eq_low_gain
            .smoothed
            .reset(params.eq_low_gain.value());
        params
            .eq_high_gain
            .smoothed
            .reset(params.eq_high_gain.value());
        params.fet_input.smoothed.reset(params.fet_input.value());
        params.fet_output.smoothed.reset(params.fet_output.value());
        params.fet_attack.smoothed.reset(params.fet_attack.value());
        params
            .fet_release
            .smoothed
            .reset(params.fet_release.value());
        params.opto_gain.smoothed.reset(params.opto_gain.value());
        params
            .opto_peak_red
            .smoothed
            .reset(params.opto_peak_red.value());
        params
            .opto_emphasis
            .smoothed
            .reset(params.opto_emphasis.value());
        params
            .headroom_db
            .smoothed
            .reset(params.headroom_db.value());
        params.mix.smoothed.reset(params.mix.value());
    }

    fn rms(samples: &[f32]) -> f64 {
        let sum_sq: f64 = samples.iter().map(|&x| (x as f64) * (x as f64)).sum();
        (sum_sq / samples.len().max(1) as f64).sqrt()
    }

    /// Single-frequency DFT magnitude (Goertzel/complex correlation) on steady-state window.
    fn dft_magnitude(samples: &[f32], freq_hz: f64, sample_rate: f64) -> f64 {
        let n = samples.len() as f64;
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        for (i, &s) in samples.iter().enumerate() {
            let angle = 2.0 * PI * freq_hz * (i as f64) / sample_rate;
            re += (s as f64) * angle.cos();
            im -= (s as f64) * angle.sin();
        }
        2.0 * (re * re + im * im).sqrt() / n
    }

    #[test]
    fn params_default_initializes_31_parameters() {
        let params = ChannelStripParams::default();
        assert_eq!(params.param_map().len(), 31);
    }

    /// Test 1: Numerical stability with +24 dBFS sine and pre_gain = 10.0 across all oversampling modes.
    #[test]
    fn numerical_stability_hot_signal_all_oversampling_modes() {
        let sr = 48_000.0_f32;
        let amp_plus_24_dbfs = 10.0_f32.powf(24.0 / 20.0); // ~15.85
        let modes = [
            (OversamplingMode::X1, false),
            (OversamplingMode::X2, false),
            (OversamplingMode::X4, false),
            (OversamplingMode::Auto, false), // 2x real-time
            (OversamplingMode::Auto, true),  // 8x offline
        ];

        for (mode, is_offline) in modes {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", true),
                pre_gain: float_p(10.0, 0.0, 10.0),
                soft_clip: BoolParam::new("Soft Clip", true),
                oversampling: EnumParam::new("Oversampling", mode),
                ..ChannelStripParams::default()
            };

            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr, is_offline, &params);

            let len = 4096;
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let s = amp_plus_24_dbfs * (2.0 * PI * 1000.0 * i as f64 / sr as f64).sin() as f32;
                left[i] = s;
                right[i] = s;
            }

            dsp.process_stereo(&mut left, &mut right, &params);

            for (idx, (&l, &r)) in left.iter().zip(right.iter()).enumerate() {
                assert!(
                    l.is_finite() && r.is_finite(),
                    "Non-finite output at sample {idx} for mode={mode:?}, offline={is_offline}: l={l}, r={r}"
                );
            }
        }
    }

    /// Test 2: 610-B harmonic profile — prominent 2nd harmonic (asymmetric saturation) when pre_gain >= 6.0.
    #[test]
    fn preamp_610b_generates_prominent_second_harmonic() {
        let sr = 48_000.0_f64;
        let freq = 1_000.0_f64;
        let params = ChannelStripParams {
            pre_in: BoolParam::new("Pre In", true),
            pre_gain: float_p(7.5, 0.0, 10.0),
            eq_in: BoolParam::new("EQ In", false),
            dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::Off),
            oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
            ..ChannelStripParams::default()
        };

        let mut dsp = ChannelStripDsp::new();
        init_test_smoothers(&params);
        dsp.initialize(sr as f32, false, &params);

        let len = 9600; // 200 ms = exact integer cycles at 1 kHz / 48 kHz
        let amp = 10.0_f64.powf(-18.0 / 20.0) * SQRT_2; // 0 VU RMS sine (-18 dBFS)
        let mut left = vec![0.0_f32; len];
        let mut right = vec![0.0_f32; len];
        for i in 0..len {
            let s = (amp * (2.0 * PI * freq * i as f64 / sr).sin()) as f32;
            left[i] = s;
            right[i] = s;
        }

        dsp.process_stereo(&mut left, &mut right, &params);

        // Analyze last 4800 samples (steady state, exact 100 cycles of 1 kHz)
        let steady = &left[4800..];
        let h1 = dft_magnitude(steady, freq, sr);
        let h2 = dft_magnitude(steady, 2.0 * freq, sr);
        let h3 = dft_magnitude(steady, 3.0 * freq, sr);

        let h2_db = 20.0 * (h2 / h1).log10();
        let h3_db = 20.0 * (h3 / h1).log10();

        assert!(
            h2_db > -35.0,
            "Expected prominent 2nd harmonic (> -35 dBc) at pre_gain=7.5, got H2={h2_db:.2} dBc (H3={h3_db:.2} dBc)"
        );
        assert!(
            h2 > h3 * 0.5,
            "Expected rich even harmonic presence relative to 3rd harmonic: H2={h2_db:.2} dBc, H3={h3_db:.2} dBc"
        );
    }

    /// Test 3: 610-B ZDF Shelving EQ frequency response (+6 dB at 100 Hz Low Shelf and 10 kHz High Shelf).
    #[test]
    fn eq_610b_shelf_frequency_response_accuracy() {
        let sr = 48_000.0_f64;

        let measure_gain_db = |low_gain: f32, high_gain: f32, test_freq: f64| -> f64 {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", false),
                eq_in: BoolParam::new("EQ In", true),
                eq_stepped: BoolParam::new("EQ Stepped", false),
                eq_low_freq: EnumParam::new("Low Freq", LowFreq::Hz100),
                eq_low_gain: float_p(low_gain, -9.0, 9.0),
                eq_high_freq: EnumParam::new("High Freq", HighFreq::Khz10),
                eq_high_gain: float_p(high_gain, -9.0, 9.0),
                dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::Off),
                oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
                ..ChannelStripParams::default()
            };

            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr as f32, false, &params);

            let len = 14_400; // 300 ms
            let amp = 0.25_f64;
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let s = (amp * (2.0 * PI * test_freq * i as f64 / sr).sin()) as f32;
                left[i] = s;
                right[i] = s;
            }
            dsp.process_stereo(&mut left, &mut right, &params);

            let steady = &left[4800..];
            let out_mag = dft_magnitude(steady, test_freq, sr);
            20.0 * (out_mag / amp).log10()
        };

        // Low Shelf +6 dB @ 100 Hz:
        // - At corner frequency (100 Hz), analog/Cytomic shelf gain is exact half-gain (+3.0 dB).
        // - Deep in passband (20 Hz), shelf approaches full +6.0 dB (~+5.75 dB for Q=0.55).
        let low_at_fc = measure_gain_db(6.0, 0.0, 100.0);
        let low_plateau = measure_gain_db(6.0, 0.0, 20.0);
        assert!(
            (low_at_fc - 3.0).abs() < 0.5,
            "Low shelf +6 dB @ 100 Hz corner expected ~+3.0 dB, got {low_at_fc:.2} dB"
        );
        assert!(
            (low_plateau - 5.8).abs() < 0.5,
            "Low shelf +6 dB @ 20 Hz plateau expected ~+5.8 dB, got {low_plateau:.2} dB"
        );

        // High Shelf +6 dB @ 10 kHz:
        // - At corner frequency (10 kHz), analog/Cytomic shelf gain is exact half-gain (+3.0 dB).
        let high_at_fc = measure_gain_db(0.0, 6.0, 10_000.0);
        let mid_flat = measure_gain_db(6.0, 6.0, 1_000.0);
        assert!(
            (high_at_fc - 3.0).abs() < 0.5,
            "High shelf +6 dB @ 10 kHz corner expected ~+3.0 dB, got {high_at_fc:.2} dB"
        );
        assert!(
            mid_flat.abs() < 0.5,
            "Midrange (1 kHz) should stay near 0 dB with shelves at 100 Hz / 10 kHz, got {mid_flat:.2} dB"
        );
    }

    /// Test 4: M/S channel independence — MidOnly with pure Side signal (L = +x, R = -x)
    /// must not alter the Side signal through Preamp or EQ.
    #[test]
    fn mid_only_preserves_pure_side_signal_untouched() {
        let sr = 48_000.0_f64;
        let params = ChannelStripParams {
            ch_mode: EnumParam::new("Channel Mode", ChannelMode::MidOnly),
            pre_in: BoolParam::new("Pre In", true),
            pre_gain: float_p(10.0, 0.0, 10.0),
            pre_level: float_p(12.0, -18.0, 18.0),
            eq_in: BoolParam::new("EQ In", true),
            eq_low_gain: float_p(9.0, -9.0, 9.0),
            eq_high_gain: float_p(-9.0, -9.0, 9.0),
            oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
            ..ChannelStripParams::default()
        };

        let mut dsp = ChannelStripDsp::new();
        init_test_smoothers(&params);
        let latency = dsp.initialize(sr as f32, false, &params) as usize;

        let len = 2048;
        let mut orig_l = vec![0.0_f32; len];
        let mut orig_r = vec![0.0_f32; len];
        for i in 0..len {
            let x = 0.4 * (2.0 * PI * 440.0 * i as f64 / sr).sin() as f32;
            orig_l[i] = x;
            orig_r[i] = -x; // Pure Side: M = 0, S = x
        }

        let mut left = orig_l.clone();
        let mut right = orig_r.clone();
        dsp.process_stereo(&mut left, &mut right, &params);

        // Compare after latency samples: output must match delayed pure-Side input identically
        for i in latency..len {
            let err_l = (left[i] - orig_l[i - latency]).abs();
            let err_r = (right[i] - orig_r[i - latency]).abs();
            assert!(
                err_l < 1.0e-5 && err_r < 1.0e-5,
                "Pure Side signal was altered in MidOnly mode at sample {i}: err_l={err_l}, err_r={err_r}"
            );
        }
    }

    /// Test 5: Mix phase alignment — at mix = 0.0 across 1x/2x/4x, output is clean and matches
    /// the original input amplitude and waveform (delayed by reported latency).
    #[test]
    fn mix_zero_phase_aligned_across_oversampling_modes() {
        let sr = 48_000.0_f64;

        for mode in [
            OversamplingMode::X1,
            OversamplingMode::X2,
            OversamplingMode::X4,
        ] {
            let params = ChannelStripParams {
                mix: float_p(0.0, 0.0, 1.0),
                pre_in: BoolParam::new("Pre In", true),
                pre_gain: float_p(9.0, 0.0, 10.0),
                eq_low_gain: float_p(9.0, -9.0, 9.0),
                oversampling: EnumParam::new("Oversampling", mode),
                ..ChannelStripParams::default()
            };

            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            let latency = dsp.initialize(sr as f32, false, &params) as usize;

            let len = 2048;
            let mut orig_l = vec![0.0_f32; len];
            let mut orig_r = vec![0.0_f32; len];
            for i in 0..len {
                let s = 0.5 * (2.0 * PI * 1000.0 * i as f64 / sr).sin() as f32
                    + 0.2 * (2.0 * PI * 6500.0 * i as f64 / sr).sin() as f32;
                orig_l[i] = s;
                orig_r[i] = -0.7 * s;
            }

            let mut left = orig_l.clone();
            let mut right = orig_r.clone();
            dsp.process_stereo(&mut left, &mut right, &params);

            for i in latency..len {
                assert!(
                    (left[i] - orig_l[i - latency]).abs() < 1.0e-6,
                    "mix=0.0 mismatch L in {mode:?} at {i}"
                );
                assert!(
                    (right[i] - orig_r[i - latency]).abs() < 1.0e-6,
                    "mix=0.0 mismatch R in {mode:?} at {i}"
                );
            }

            let in_rms = rms(&orig_l[..len - latency]);
            let out_rms = rms(&left[latency..]);
            let db_diff = 20.0 * (out_rms / in_rms).log10();
            assert!(
                db_diff.abs() < 1.0e-4,
                "mix=0.0 RMS amplitude mismatch in {mode:?}: {db_diff:.6} dB"
            );
        }
    }

    /// Test 6 (Phase 3): 1176LN Ratios (1:1 == 0 dB GR; 4:1 < 20:1 < ALL progressive GR).
    #[test]
    fn comp_1176_ratio_progression_and_all_buttons() {
        let sr = 48_000.0_f64;

        let measure_gr = |ratio: FetRatio| -> f32 {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", false),
                eq_in: BoolParam::new("EQ In", false),
                dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::FetOnly),
                fet_input: float_p(12.0, -24.0, 24.0),
                fet_output: float_p(0.0, -24.0, 24.0),
                fet_attack: float_p(6.0, 1.0, 7.0),
                fet_release: float_p(4.0, 1.0, 7.0),
                fet_ratio: EnumParam::new("1176 Ratio", ratio),
                oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
                ..ChannelStripParams::default()
            };
            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr as f32, false, &params);

            let len = 9600; // 200 ms steady tone (well settled after attack)
            let amp = 0.25_f64;
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let s = (amp * (2.0 * PI * 1_000.0 * i as f64 / sr).sin()) as f32;
                left[i] = s;
                right[i] = s;
            }
            dsp.process_stereo(&mut left, &mut right, &params).fet_gr_db
        };

        let gr_r1 = measure_gr(FetRatio::R1);
        let gr_r4 = measure_gr(FetRatio::R4);
        let gr_r20 = measure_gr(FetRatio::R20);
        let gr_all = measure_gr(FetRatio::All);

        assert!(
            gr_r1.abs() < 1.0e-4,
            "1176 1:1 ratio must produce 0 dB GR, got {gr_r1:.4} dB"
        );
        assert!(
            gr_r4 < -1.0 && gr_r20 < gr_r4 - 1.0 && gr_all < gr_r20 - 1.0,
            "Expected progressive GR (ALL < 20:1 < 4:1 < -1 dB): R4={gr_r4:.2}, R20={gr_r20:.2}, ALL={gr_all:.2}"
        );
    }

    /// Test 7 (Phase 3): LA-2A T4B dual-stage program-dependent release.
    /// First ~50%+ releases fast (< 200 ms), while optical memory tail lingers (> 500 ms).
    #[test]
    fn comp_la2a_t4b_dual_stage_release() {
        let sr = 48_000.0_f64;
        let params = ChannelStripParams {
            pre_in: BoolParam::new("Pre In", false),
            eq_in: BoolParam::new("EQ In", false),
            dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::OptoOnly),
            opto_gain: float_p(35.0, 0.0, 100.0),
            opto_peak_red: float_p(70.0, 0.0, 100.0),
            opto_mode: EnumParam::new("LA-2A Mode", OptoMode::Comp),
            oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
            ..ChannelStripParams::default()
        };

        let mut dsp = ChannelStripDsp::new();
        init_test_smoothers(&params);
        dsp.initialize(sr as f32, false, &params);

        // 1. Feed 1.0 second steady burst
        let burst_len = 48_000;
        let amp = 0.25_f64;
        let mut left = vec![0.0_f32; burst_len];
        let mut right = vec![0.0_f32; burst_len];
        for i in 0..burst_len {
            let s = (amp * (2.0 * PI * 1_000.0 * i as f64 / sr).sin()) as f32;
            left[i] = s;
            right[i] = s;
        }
        let gr_peak = dsp
            .process_stereo(&mut left, &mut right, &params)
            .opto_gr_db;
        assert!(
            gr_peak < -4.0,
            "Expected significant LA-2A GR on 1s burst, got {gr_peak:.2} dB"
        );

        // 2. Drop input to silence and measure at 180 ms (< 200 ms)
        let len_180ms = (0.180 * sr) as usize;
        let mut sil_l1 = vec![0.0_f32; len_180ms];
        let mut sil_r1 = vec![0.0_f32; len_180ms];
        let gr_180ms = dsp
            .process_stereo(&mut sil_l1, &mut sil_r1, &params)
            .opto_gr_db;

        // 3. Continue silence out to 600 ms total (> 500 ms)
        let len_420ms = (0.420 * sr) as usize;
        let mut sil_l2 = vec![0.0_f32; len_420ms];
        let mut sil_r2 = vec![0.0_f32; len_420ms];
        let gr_600ms = dsp
            .process_stereo(&mut sil_l2, &mut sil_r2, &params)
            .opto_gr_db;

        assert!(
            gr_180ms.abs() < 0.50 * gr_peak.abs(),
            "Expected >50% initial GR release within 180 ms: peak={gr_peak:.2}, 180ms={gr_180ms:.2}"
        );
        assert!(
            gr_600ms.abs() > 0.10 * gr_peak.abs() && gr_600ms.abs() < gr_180ms.abs(),
            "Expected slow T4B optical tail still holding past 600 ms: peak={gr_peak:.2}, 180ms={gr_180ms:.2}, 600ms={gr_600ms:.2}"
        );
    }

    /// Test 8 (Phase 3): Internal Sidechain HPF (150 Hz) significantly reduces GR on 40 Hz sub-bass.
    #[test]
    fn internal_sidechain_hpf_reduces_sub_bass_gr() {
        let sr = 48_000.0_f64;

        let measure_40hz_gr = |sc_hpf: ScHpfFreq| -> f32 {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", false),
                eq_in: BoolParam::new("EQ In", false),
                dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::FetOnly),
                fet_input: float_p(6.0, -24.0, 24.0),
                fet_ratio: EnumParam::new("1176 Ratio", FetRatio::R8),
                sc_hpf: EnumParam::new("SC HPF", sc_hpf),
                oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
                ..ChannelStripParams::default()
            };
            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr as f32, false, &params);

            let len = 9600; // 200 ms = 8 full cycles of 40 Hz
            let amp = 0.14_f64; // ~0 VU calibrated level
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let s = (amp * (2.0 * PI * 40.0 * i as f64 / sr).sin()) as f32;
                left[i] = s;
                right[i] = s;
            }
            dsp.process_stereo(&mut left, &mut right, &params).fet_gr_db
        };

        let gr_off = measure_40hz_gr(ScHpfFreq::Off);
        let gr_150 = measure_40hz_gr(ScHpfFreq::Hz150);

        assert!(
            gr_off < -6.0 && gr_150.abs() < gr_off.abs() - 5.0,
            "Expected 150 Hz SC HPF to strongly reduce 40 Hz GR: Off={gr_off:.2} dB, 150Hz={gr_150:.2} dB"
        );
    }

    /// Test 9 (Phase 3): Dual-Comp routing (FetToOpto & OptoToFet) stability + Stereo detector linking vs DualMono.
    #[test]
    fn dual_comp_routing_and_stereo_detector_linking() {
        let sr = 48_000.0_f64;

        // 1. Both serial Dual-Comp modes run cleanly with zero NaN/Inf and active GR on both stages
        for routing in [DynRouting::FetToOpto, DynRouting::OptoToFet] {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", true),
                pre_gain: float_p(5.0, 0.0, 10.0),
                dyn_mode: EnumParam::new("Dynamics Mode", routing),
                fet_input: float_p(9.0, -24.0, 24.0),
                fet_ratio: EnumParam::new("1176 Ratio", FetRatio::R4),
                opto_peak_red: float_p(60.0, 0.0, 100.0),
                oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
                ..ChannelStripParams::default()
            };
            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr as f32, false, &params);

            let len = 9600;
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let s = (0.35 * (2.0 * PI * 1_000.0 * i as f64 / sr).sin()) as f32;
                left[i] = s;
                right[i] = s;
            }
            let tel = dsp.process_stereo(&mut left, &mut right, &params);
            for (&l, &r) in left.iter().zip(right.iter()) {
                assert!(l.is_finite() && r.is_finite(), "Non-finite sample in {routing:?}");
            }
            assert!(
                tel.fet_gr_db < -0.5 && tel.opto_gr_db < -0.5,
                "Expected active GR on both compressors in {routing:?}: fet={:.2}, opto={:.2}",
                tel.fet_gr_db,
                tel.opto_gr_db
            );
        }

        // 2. Stereo linking vs DualMono independence: hot Left, quiet probe Right
        let run_asymmetric = |ch_mode: ChannelMode| -> (f64, f64) {
            let params = ChannelStripParams {
                pre_in: BoolParam::new("Pre In", false),
                eq_in: BoolParam::new("EQ In", false),
                dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::FetOnly),
                ch_mode: EnumParam::new("Channel Mode", ch_mode),
                fet_input: float_p(6.0, -24.0, 24.0),
                fet_output: float_p(-6.0, -24.0, 24.0), // Keep overall linear path at 0 dB when unreduced
                fet_ratio: EnumParam::new("1176 Ratio", FetRatio::R12),
                oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
                ..ChannelStripParams::default()
            };
            let mut dsp = ChannelStripDsp::new();
            init_test_smoothers(&params);
            dsp.initialize(sr as f32, false, &params);

            let len = 9600;
            let amp_l = 0.50_f64;
            let amp_r = 0.015_f64; // Well below threshold even with +6 dB input
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let phase = (2.0 * PI * 1_000.0 * i as f64 / sr).sin();
                left[i] = (amp_l * phase) as f32;
                right[i] = (amp_r * phase) as f32;
            }
            dsp.process_stereo(&mut left, &mut right, &params);

            let steady_l = rms(&left[4800..]);
            let steady_r = rms(&right[4800..]);
            let gain_l_db = 20.0 * (steady_l / (amp_l * std::f64::consts::FRAC_1_SQRT_2)).log10();
            let gain_r_db = 20.0 * (steady_r / (amp_r * std::f64::consts::FRAC_1_SQRT_2)).log10();
            (gain_l_db, gain_r_db)
        };

        let (st_l, st_r) = run_asymmetric(ChannelMode::Stereo);
        let (dm_l, dm_r) = run_asymmetric(ChannelMode::DualMono);

        assert!(
            st_l < -4.0 && (st_l - st_r).abs() < 0.5,
            "Stereo linking must apply identical GR to quiet R channel: L={st_l:.2} dB, R={st_r:.2} dB"
        );
        assert!(
            dm_l < -4.0 && dm_r.abs() < 0.5,
            "DualMono must keep quiet R channel uncompressed: L={dm_l:.2} dB, R={dm_r:.2} dB"
        );
    }
}

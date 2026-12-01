use nih_plug::prelude::*;
use std::sync::{atomic::Ordering, Arc};

mod dsp;
mod params;

use params::ChannelStripParams;

pub struct Qivi6176 {
    params: Arc<ChannelStripParams>,
    /// Lock-free telemetry for the 1176LN VU meter (GR or Output level).
    fet_vu_meter: Arc<AtomicF32>,
    /// Lock-free telemetry for the LA-2A VU meter (GR or Output level).
    opto_vu_meter: Arc<AtomicF32>,
}

impl Default for Qivi6176 {
    fn default() -> Self {
        Self {
            params: Arc::new(ChannelStripParams::default()),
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

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        _buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        context.set_latency_samples(0);
        true
    }

    fn reset(&mut self) {
        self.fet_vu_meter.store(0.0, Ordering::Relaxed);
        self.opto_vu_meter.store(0.0, Ordering::Relaxed);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut block_peak: f32 = 0.0;

        for channel_samples in buffer.iter_samples() {
            for sample in channel_samples {
                let abs_sample = sample.abs();
                if abs_sample.is_finite() && abs_sample > block_peak {
                    block_peak = abs_sample;
                }
            }
        }

        // Flush tiny denormal magnitudes to zero before publishing telemetry.
        if block_peak < 1.0e-20 {
            block_peak = 0.0;
        }

        // Pass-through stage: publish block peak to both lock-free VU atomics.
        self.fet_vu_meter.store(block_peak, Ordering::Relaxed);
        self.opto_vu_meter.store(block_peak, Ordering::Relaxed);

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

    #[test]
    fn params_default_initializes_31_parameters() {
        let params = ChannelStripParams::default();
        assert_eq!(params.param_map().len(), 31);
    }
}

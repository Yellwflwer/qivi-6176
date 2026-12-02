use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

pub const EDITOR_WIDTH: u32 = 1080;
pub const EDITOR_HEIGHT: u32 = 380;

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum PreImpedance {
    #[name = "500 Ω"]
    Ohm500,
    #[name = "2 kΩ"]
    Ohm2k,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum LowFreq {
    #[name = "70 Hz"]
    Hz70,
    #[name = "100 Hz"]
    Hz100,
    #[name = "200 Hz"]
    Hz200,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum HighFreq {
    #[name = "4.5 kHz"]
    Khz4_5,
    #[name = "7 kHz"]
    Khz7,
    #[name = "10 kHz"]
    Khz10,
    #[name = "16 kHz"]
    Khz16,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum LowCutFreq {
    #[name = "Off"]
    Off,
    #[name = "40 Hz"]
    Hz40,
    #[name = "75 Hz"]
    Hz75,
    #[name = "120 Hz"]
    Hz120,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum FetRatio {
    #[name = "1:1"]
    R1,
    #[name = "4:1"]
    R4,
    #[name = "8:1"]
    R8,
    #[name = "12:1"]
    R12,
    #[name = "20:1"]
    R20,
    #[name = "ALL"]
    All,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum OptoMode {
    #[name = "COMP"]
    Comp,
    #[name = "LIMIT"]
    Limit,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum VuMode {
    #[name = "GR"]
    GainReduction,
    #[name = "OUT"]
    Output,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum DynRouting {
    #[name = "OFF"]
    Off,
    #[name = "1176"]
    FetOnly,
    #[name = "LA-2A"]
    OptoOnly,
    #[name = "1176 -> 2A"]
    FetToOpto,
    #[name = "2A -> 1176"]
    OptoToFet,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum ChainOrder {
    #[name = "PRE -> EQ -> DYN"]
    PreEqDyn,
    #[name = "PRE -> DYN -> EQ"]
    PreDynEq,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum ScHpfFreq {
    #[name = "Off"]
    Off,
    #[name = "60 Hz"]
    Hz60,
    #[name = "90 Hz"]
    Hz90,
    #[name = "150 Hz"]
    Hz150,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum ChannelMode {
    #[name = "ST"]
    Stereo,
    #[name = "DUAL"]
    DualMono,
    #[name = "M/S"]
    MidSide,
    #[name = "MID"]
    MidOnly,
    #[name = "SIDE"]
    SideOnly,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum OversamplingMode {
    #[name = "1x"]
    X1,
    #[name = "2x"]
    X2,
    #[name = "4x"]
    X4,
    #[name = "AUTO"]
    Auto,
}

#[derive(Params)]
pub struct ChannelStripParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    // === KHOANG 1: 610-B PREAMP & EQ (12 params) ===
    #[id = "pre_in"]
    pub pre_in: BoolParam,
    #[id = "pre_gain"]
    pub pre_gain: FloatParam,
    #[id = "pre_level"]
    pub pre_level: FloatParam,
    #[id = "pre_auto_gain"]
    pub pre_auto_gain: BoolParam,
    #[id = "pre_imp"]
    pub pre_imp: EnumParam<PreImpedance>,

    #[id = "eq_in"]
    pub eq_in: BoolParam,
    #[id = "eq_stepped"]
    pub eq_stepped: BoolParam,
    #[id = "eq_low_freq"]
    pub eq_low_freq: EnumParam<LowFreq>,
    #[id = "eq_low_gain"]
    pub eq_low_gain: FloatParam,
    #[id = "eq_high_freq"]
    pub eq_high_freq: EnumParam<HighFreq>,
    #[id = "eq_high_gain"]
    pub eq_high_gain: FloatParam,
    #[id = "eq_low_cut"]
    pub eq_low_cut: EnumParam<LowCutFreq>,

    // === KHOANG 2: 1176LN FET (6 params) ===
    #[id = "fet_input"]
    pub fet_input: FloatParam,
    #[id = "fet_output"]
    pub fet_output: FloatParam,
    #[id = "fet_attack"]
    pub fet_attack: FloatParam,
    #[id = "fet_release"]
    pub fet_release: FloatParam,
    #[id = "fet_ratio"]
    pub fet_ratio: EnumParam<FetRatio>,
    #[id = "fet_meter"]
    pub fet_meter: EnumParam<VuMode>,

    // === KHOANG 3: LA-2A OPTO (5 params) ===
    #[id = "opto_gain"]
    pub opto_gain: FloatParam,
    #[id = "opto_peak_red"]
    pub opto_peak_red: FloatParam,
    #[id = "opto_mode"]
    pub opto_mode: EnumParam<OptoMode>,
    #[id = "opto_emphasis"]
    pub opto_emphasis: FloatParam,
    #[id = "opto_meter"]
    pub opto_meter: EnumParam<VuMode>,

    // === THANH UTILITY ĐÁY (8 params) ===
    #[id = "dyn_mode"]
    pub dyn_mode: EnumParam<DynRouting>,
    #[id = "chain_order"]
    pub chain_order: EnumParam<ChainOrder>,
    #[id = "sc_hpf"]
    pub sc_hpf: EnumParam<ScHpfFreq>,
    #[id = "ch_mode"]
    pub ch_mode: EnumParam<ChannelMode>,
    #[id = "headroom_db"]
    pub headroom_db: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "soft_clip"]
    pub soft_clip: BoolParam,
    #[id = "oversampling"]
    pub oversampling: EnumParam<OversamplingMode>,
}

impl Default for ChannelStripParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(EDITOR_WIDTH, EDITOR_HEIGHT),

            // --- 610-B ---
            pre_in: BoolParam::new("Pre In", true),
            pre_gain: FloatParam::new(
                "Pre Gain",
                2.0,
                FloatRange::Linear { min: 0.0, max: 10.0 },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            pre_level: FloatParam::new(
                "Pre Level",
                0.0,
                FloatRange::Linear {
                    min: -18.0,
                    max: 18.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            pre_auto_gain: BoolParam::new("Auto Gain", true),
            pre_imp: EnumParam::new("Impedance", PreImpedance::Ohm2k),

            eq_in: BoolParam::new("EQ In", true),
            eq_stepped: BoolParam::new("EQ Stepped", false),
            eq_low_freq: EnumParam::new("Low Freq", LowFreq::Hz100),
            eq_low_gain: FloatParam::new(
                "Low Gain",
                0.0,
                FloatRange::Linear {
                    min: -9.0,
                    max: 9.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            eq_high_freq: EnumParam::new("High Freq", HighFreq::Khz10),
            eq_high_gain: FloatParam::new(
                "High Gain",
                0.0,
                FloatRange::Linear {
                    min: -9.0,
                    max: 9.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            eq_low_cut: EnumParam::new("Low Cut", LowCutFreq::Off),

            // --- 1176LN ---
            fet_input: FloatParam::new(
                "1176 Input",
                0.0,
                FloatRange::Linear {
                    min: -24.0,
                    max: 24.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            fet_output: FloatParam::new(
                "1176 Output",
                0.0,
                FloatRange::Linear {
                    min: -24.0,
                    max: 24.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            fet_attack: FloatParam::new(
                "1176 Attack",
                3.0,
                FloatRange::Linear { min: 1.0, max: 7.0 },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            fet_release: FloatParam::new(
                "1176 Release",
                5.0,
                FloatRange::Linear { min: 1.0, max: 7.0 },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            fet_ratio: EnumParam::new("1176 Ratio", FetRatio::R4),
            fet_meter: EnumParam::new("1176 VU", VuMode::GainReduction),

            // --- LA-2A ---
            opto_gain: FloatParam::new(
                "LA-2A Gain",
                35.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 100.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            opto_peak_red: FloatParam::new(
                "Peak Reduction",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 100.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            opto_mode: EnumParam::new("LA-2A Mode", OptoMode::Comp),
            opto_emphasis: FloatParam::new(
                "R37 Emphasis",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_value_to_string(formatters::v2s_f32_percentage(0)),
            opto_meter: EnumParam::new("LA-2A VU", VuMode::GainReduction),

            // --- UTILITY BAR ---
            dyn_mode: EnumParam::new("Dynamics Mode", DynRouting::FetToOpto),
            chain_order: EnumParam::new("Chain Order", ChainOrder::PreEqDyn),
            sc_hpf: EnumParam::new("SC HPF", ScHpfFreq::Off),
            ch_mode: EnumParam::new("Channel Mode", ChannelMode::Stereo),
            headroom_db: FloatParam::new(
                "Calibration",
                -18.0,
                FloatRange::Linear {
                    min: -24.0,
                    max: -6.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dBFS")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(15.0))
                .with_value_to_string(formatters::v2s_f32_percentage(0)),
            soft_clip: BoolParam::new("Soft Clip", false),
            oversampling: EnumParam::new("Oversampling", OversamplingMode::X2),
        }
    }
}

pub mod widgets;

use std::sync::{atomic::Ordering, Arc};

use nih_plug::prelude::{AtomicF32, Editor, ParamSetter};
use nih_plug_egui::{
    create_egui_editor,
    egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Ui, Vec2},
};

use crate::params::{
    ChannelStripParams, DynRouting, FetRatio, OptoMode, PreImpedance, VuMode, EDITOR_HEIGHT,
    EDITOR_WIDTH,
};
use widgets::{
    analog_knob, cycle_selector_enum, draw_led, led_bypass_button, metal_toggle_bool,
    metal_toggle_enum, ratio_button, trimpot_screw, utility_drag_value, vu_meter, BG_FACEPLATE,
    BG_UTILITY, BRAND_GOLD, GROOVE_DARK, GROOVE_LIGHT, TEXT_MUTED, TEXT_SILK, UTILITY_DIVIDER,
};

struct EditorUiState {
    fet_needle_db: f32,
    opto_needle_db: f32,
}

impl Default for EditorUiState {
    fn default() -> Self {
        Self {
            fet_needle_db: -20.0,
            opto_needle_db: -20.0,
        }
    }
}

pub fn create(
    params: Arc<ChannelStripParams>,
    fet_vu_meter: Arc<AtomicF32>,
    opto_vu_meter: Arc<AtomicF32>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();

    create_egui_editor(
        egui_state,
        EditorUiState::default(),
        |egui_ctx, _state| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG_FACEPLATE;
            visuals.window_fill = BG_FACEPLATE;
            egui_ctx.set_visuals(visuals);

            egui_ctx.style_mut(|style| {
                style.spacing.item_spacing = Vec2::ZERO;
                style.spacing.window_margin = egui::Margin::ZERO;
            });
        },
        move |egui_ctx, setter, ui_state| {
            // Keep 60fps repainting active so both VU meter needles animate continuously.
            egui_ctx.request_repaint();

            let raw_fet_vu = fet_vu_meter.load(Ordering::Relaxed);
            let raw_opto_vu = opto_vu_meter.load(Ordering::Relaxed);

            let fet_target = if raw_fet_vu.is_finite() {
                raw_fet_vu.clamp(-20.0, 3.0)
            } else {
                -20.0
            };
            let opto_target = if raw_opto_vu.is_finite() {
                raw_opto_vu.clamp(-20.0, 3.0)
            } else {
                -20.0
            };

            ui_state.fet_needle_db += 0.35 * (fet_target - ui_state.fet_needle_db);
            ui_state.opto_needle_db += 0.35 * (opto_target - ui_state.opto_needle_db);

            let dyn_mode = params.dyn_mode.value();
            let fet_active = matches!(
                dyn_mode,
                DynRouting::FetOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );
            let opto_active = matches!(
                dyn_mode,
                DynRouting::OptoOnly | DynRouting::FetToOpto | DynRouting::OptoToFet
            );

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(egui_ctx, |ui| {
                    let canvas_rect = Rect::from_min_size(
                        Pos2::ZERO,
                        Vec2::new(EDITOR_WIDTH as f32, EDITOR_HEIGHT as f32),
                    );
                    ui.set_clip_rect(canvas_rect);

                    draw_faceplate_chrome(ui);
                    draw_bay_610b(ui, &params, setter);
                    draw_bay_1176(ui, &params, setter, ui_state.fet_needle_db, fet_active);
                    draw_bay_la2a(ui, &params, setter, ui_state.opto_needle_db, opto_active);
                    draw_utility_bar(ui, &params, setter);
                });
        },
    )
}

/// Paints the `#1A1C1F` faceplate, `#111214` bottom utility bar, and recessed double grooves.
fn draw_faceplate_chrome(ui: &Ui) {
    let painter = ui.painter();

    // Main faceplate (Y: 0..336)
    let faceplate_rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1080.0, 336.0));
    painter.rect_filled(faceplate_rect, 0.0, BG_FACEPLATE);

    // Subtle top brushed bezel highlight
    painter.line_segment(
        [Pos2::new(0.0, 0.5), Pos2::new(1080.0, 0.5)],
        Stroke::new(1.0_f32, GROOVE_LIGHT),
    );

    // Double vertical grooves between the 3 bays (X = 360 and X = 750)
    for x in [360.0_f32, 750.0_f32] {
        painter.line_segment(
            [Pos2::new(x - 0.5, 8.0), Pos2::new(x - 0.5, 328.0)],
            Stroke::new(1.0_f32, GROOVE_DARK),
        );
        painter.line_segment(
            [Pos2::new(x + 0.5, 8.0), Pos2::new(x + 0.5, 328.0)],
            Stroke::new(1.0_f32, GROOVE_LIGHT),
        );
    }

    // Horizontal double seam separating faceplate from bottom utility bar (Y = 336)
    painter.line_segment(
        [Pos2::new(0.0, 335.5), Pos2::new(1080.0, 335.5)],
        Stroke::new(1.0_f32, GROOVE_DARK),
    );

    // Bottom utility bar (Y: 336..380)
    let utility_rect = Rect::from_min_max(Pos2::new(0.0, 336.0), Pos2::new(1080.0, 380.0));
    painter.rect_filled(utility_rect, 0.0, BG_UTILITY);
    painter.line_segment(
        [Pos2::new(0.0, 336.5), Pos2::new(1080.0, 336.5)],
        Stroke::new(1.0_f32, Color32::from_rgb(0x23, 0x26, 0x2B)),
    );
}

/// Bay 1: `610-B` Tube Preamp & Shelving EQ (`X: 0..360`).
fn draw_bay_610b(ui: &mut Ui, params: &ChannelStripParams, setter: &ParamSetter) {
    // Header + bypass LED button
    led_bypass_button(
        ui,
        Rect::from_min_size(Pos2::new(16.0, 10.0), Vec2::new(72.0, 22.0)),
        "610-B",
        11.5,
        &params.pre_in,
        setter,
    );
    ui.painter().text(
        Pos2::new(344.0, 21.0),
        Align2::RIGHT_CENTER,
        "TUBE PREAMP",
        FontId::proportional(9.5),
        TEXT_MUTED,
    );

    // Upper half: GAIN (72px), LEVEL (56px), IMP & AUTO metal toggles
    analog_knob(
        ui,
        Pos2::new(82.0, 96.0),
        72.0,
        "GAIN",
        &params.pre_gain,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(202.0, 100.0),
        56.0,
        "LEVEL",
        &params.pre_level,
        setter,
    );

    metal_toggle_enum(
        ui,
        Pos2::new(306.0, 74.0),
        "2kΩ",
        "500Ω",
        PreImpedance::Ohm2k,
        PreImpedance::Ohm500,
        &params.pre_imp,
        setter,
    );
    metal_toggle_bool(
        ui,
        Pos2::new(306.0, 134.0),
        "AUTO",
        "",
        true,
        &params.pre_auto_gain,
        setter,
    );

    // Horizontal double groove dividing Preamp & EQ (Y = 176)
    ui.painter().line_segment(
        [Pos2::new(16.0, 175.5), Pos2::new(344.0, 175.5)],
        Stroke::new(1.0_f32, GROOVE_DARK),
    );
    ui.painter().line_segment(
        [Pos2::new(16.0, 176.5), Pos2::new(344.0, 176.5)],
        Stroke::new(1.0_f32, GROOVE_LIGHT),
    );

    // Lower half: EQ bypass LED, LOW & HIGH (56px), and switch row
    led_bypass_button(
        ui,
        Rect::from_min_size(Pos2::new(16.0, 184.0), Vec2::new(50.0, 20.0)),
        "EQ",
        10.5,
        &params.eq_in,
        setter,
    );
    ui.painter().text(
        Pos2::new(344.0, 194.0),
        Align2::RIGHT_CENTER,
        "SHELVING EQ",
        FontId::proportional(9.0),
        TEXT_MUTED,
    );

    analog_knob(
        ui,
        Pos2::new(112.0, 238.0),
        56.0,
        "LOW",
        &params.eq_low_gain,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(248.0, 238.0),
        56.0,
        "HIGH",
        &params.eq_high_gain,
        setter,
    );

    // Bottom switch row: LO Hz, HI kHz, HPF, STEP
    let row_y = 294.0;
    let row_h = 30.0;
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(16.0, row_y), Vec2::new(76.0, row_h)),
        "LO Hz",
        &params.eq_low_freq,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(100.0, row_y), Vec2::new(76.0, row_h)),
        "HI kHz",
        &params.eq_high_freq,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(184.0, row_y), Vec2::new(76.0, row_h)),
        "HPF",
        &params.eq_low_cut,
        setter,
    );
    led_bypass_button(
        ui,
        Rect::from_min_size(Pos2::new(268.0, row_y), Vec2::new(76.0, row_h)),
        "STEP",
        10.0,
        &params.eq_stepped,
        setter,
    );
}

/// Bay 2: `1176LN` FET Compressor (`X: 360..750`).
fn draw_bay_1176(
    ui: &mut Ui,
    params: &ChannelStripParams,
    setter: &ParamSetter,
    vu_db: f32,
    active: bool,
) {
    // Header + active status LED
    {
        let painter = ui.painter();
        draw_led(painter, Pos2::new(382.0, 21.0), 3.2, active);
        painter.text(
            Pos2::new(392.0, 21.0),
            Align2::LEFT_CENTER,
            "1176LN",
            FontId::proportional(12.0),
            if active { TEXT_SILK } else { TEXT_MUTED },
        );
        painter.text(
            Pos2::new(734.0, 21.0),
            Align2::RIGHT_CENTER,
            "FET LIMITING AMPLIFIER",
            FontId::proportional(9.5),
            TEXT_MUTED,
        );
    }

    // Top row: VU #1 (176x104) + GR/OUT toggle
    let vu_rect = Rect::from_min_size(Pos2::new(432.0, 38.0), Vec2::new(176.0, 104.0));
    let is_gr = params.fet_meter.value() == VuMode::GainReduction;
    vu_meter(ui, vu_rect, vu_db, is_gr, !active);

    metal_toggle_enum(
        ui,
        Pos2::new(676.0, 90.0),
        "GR",
        "OUT",
        VuMode::GainReduction,
        VuMode::Output,
        &params.fet_meter,
        setter,
    );

    // Middle row: 4 knobs (54px)
    let knob_y = 204.0;
    analog_knob(
        ui,
        Pos2::new(418.0, knob_y),
        54.0,
        "INPUT",
        &params.fet_input,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(509.0, knob_y),
        54.0,
        "OUTPUT",
        &params.fet_output,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(600.0, knob_y),
        54.0,
        "ATTACK",
        &params.fet_attack,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(691.0, knob_y),
        54.0,
        "RELEASE",
        &params.fet_release,
        setter,
    );

    // Bottom row: 6 illuminated ratio pushbuttons (1:1 | 4 | 8 | 12 | 20 | ALL)
    ui.painter().text(
        Pos2::new(555.0, 272.0),
        Align2::CENTER_CENTER,
        "RATIO",
        FontId::proportional(9.0),
        TEXT_MUTED,
    );

    let ratios = [
        (FetRatio::R1, "1:1"),
        (FetRatio::R4, "4"),
        (FetRatio::R8, "8"),
        (FetRatio::R12, "12"),
        (FetRatio::R20, "20"),
        (FetRatio::All, "ALL"),
    ];
    let current_ratio = params.fet_ratio.value();
    let btn_w = 50.0;
    let btn_h = 30.0;
    let gap = 7.0;
    let start_x = 389.0;
    let btn_y = 286.0;

    for (idx, (variant, label)) in ratios.into_iter().enumerate() {
        let x = start_x + idx as f32 * (btn_w + gap);
        let rect = Rect::from_min_size(Pos2::new(x, btn_y), Vec2::new(btn_w, btn_h));
        let tip = format!("1176 Ratio: {label}");
        if ratio_button(ui, rect, label, current_ratio == variant, &tip) {
            setter.begin_set_parameter(&params.fet_ratio);
            setter.set_parameter(&params.fet_ratio, variant);
            setter.end_set_parameter(&params.fet_ratio);
        }
    }
}

/// Bay 3: `LA-2A` Optical Compressor (`X: 750..1080`).
fn draw_bay_la2a(
    ui: &mut Ui,
    params: &ChannelStripParams,
    setter: &ParamSetter,
    vu_db: f32,
    active: bool,
) {
    // Header + active status LED
    {
        let painter = ui.painter();
        draw_led(painter, Pos2::new(772.0, 21.0), 3.2, active);
        painter.text(
            Pos2::new(782.0, 21.0),
            Align2::LEFT_CENTER,
            "LA-2A",
            FontId::proportional(12.0),
            if active { TEXT_SILK } else { TEXT_MUTED },
        );
        painter.text(
            Pos2::new(1064.0, 21.0),
            Align2::RIGHT_CENTER,
            "OPTICAL LEVELER",
            FontId::proportional(9.5),
            TEXT_MUTED,
        );
    }

    // Top row: VU #2 (176x104, exact same Y=38 as VU #1) + GR/OUT toggle
    let vu_rect = Rect::from_min_size(Pos2::new(778.0, 38.0), Vec2::new(176.0, 104.0));
    let is_gr = params.opto_meter.value() == VuMode::GainReduction;
    vu_meter(ui, vu_rect, vu_db, is_gr, !active);

    metal_toggle_enum(
        ui,
        Pos2::new(1018.0, 90.0),
        "GR",
        "OUT",
        VuMode::GainReduction,
        VuMode::Output,
        &params.opto_meter,
        setter,
    );

    // Middle row: COMP / LIMIT toggle (left) & R37 Emphasis screw (right)
    metal_toggle_enum(
        ui,
        Pos2::new(836.0, 178.0),
        "LIMIT",
        "COMP",
        OptoMode::Limit,
        OptoMode::Comp,
        &params.opto_mode,
        setter,
    );
    trimpot_screw(
        ui,
        Pos2::new(994.0, 178.0),
        26.0,
        "R37",
        &params.opto_emphasis,
        setter,
    );

    // Bottom row: 2 large knobs (76px) GAIN (left) and PEAK REDUCTION (right)
    let knob_y = 262.0;
    analog_knob(
        ui,
        Pos2::new(836.0, knob_y),
        76.0,
        "GAIN",
        &params.opto_gain,
        setter,
    );
    analog_knob(
        ui,
        Pos2::new(994.0, knob_y),
        76.0,
        "PEAK REDUCTION",
        &params.opto_peak_red,
        setter,
    );
}

/// Bottom Utility Bar (`Y: 336..380`, `#111214`): Brand + DYN / ORDER / SC HPF / CH / CAL / MIX / CLIP / OS.
fn draw_utility_bar(ui: &mut Ui, params: &ChannelStripParams, setter: &ParamSetter) {
    // Left corner brand label & vertical dividers
    {
        let painter = ui.painter();
        painter.text(
            Pos2::new(16.0, 358.0),
            Align2::LEFT_CENTER,
            "QIVI 6176",
            FontId::proportional(14.5),
            BRAND_GOLD,
        );
        for x in [112.0_f32, 242.0, 392.0, 502.0, 606.0, 728.0, 834.0, 938.0] {
            painter.line_segment(
                [Pos2::new(x, 342.0), Pos2::new(x, 374.0)],
                Stroke::new(1.0_f32, UTILITY_DIVIDER),
            );
        }
    }

    let bar_y = 342.0;
    let bar_h = 32.0;

    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(122.0, bar_y), Vec2::new(112.0, bar_h)),
        "DYN",
        &params.dyn_mode,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(252.0, bar_y), Vec2::new(132.0, bar_h)),
        "ORDER",
        &params.chain_order,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(402.0, bar_y), Vec2::new(92.0, bar_h)),
        "SC HPF",
        &params.sc_hpf,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(512.0, bar_y), Vec2::new(86.0, bar_h)),
        "CH",
        &params.ch_mode,
        setter,
    );
    utility_drag_value(
        ui,
        Rect::from_min_size(Pos2::new(616.0, bar_y), Vec2::new(104.0, bar_h)),
        "CAL",
        &params.headroom_db,
        setter,
    );
    utility_drag_value(
        ui,
        Rect::from_min_size(Pos2::new(738.0, bar_y), Vec2::new(88.0, bar_h)),
        "MIX",
        &params.mix,
        setter,
    );
    led_bypass_button(
        ui,
        Rect::from_min_size(Pos2::new(844.0, bar_y), Vec2::new(86.0, bar_h)),
        "CLIP",
        10.5,
        &params.soft_clip,
        setter,
    );
    cycle_selector_enum(
        ui,
        Rect::from_min_size(Pos2::new(948.0, bar_y), Vec2::new(116.0, bar_h)),
        "OS",
        &params.oversampling,
        setter,
    );
}

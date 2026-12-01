use nih_plug::prelude::{BoolParam, Enum, EnumParam, FloatParam, Param, ParamSetter};
use nih_plug_egui::egui::{
    self, epaint::Vertex, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

#[inline]
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

// === Mastering Blackface Color Palette ===
pub const BG_FACEPLATE: Color32 = Color32::from_rgb(0x1A, 0x1C, 0x1F);
pub const BG_UTILITY: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
pub const GROOVE_DARK: Color32 = Color32::from_rgb(0x0D, 0x0E, 0x10);
pub const GROOVE_LIGHT: Color32 = Color32::from_rgb(0x2B, 0x2F, 0x35);
pub const UTILITY_DIVIDER: Color32 = Color32::from_rgb(0x2A, 0x2D, 0x32);

pub const TEXT_SILK: Color32 = Color32::from_rgb(0xD8, 0xD4, 0xCC);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8A, 0x87, 0x80);
pub const BRAND_GOLD: Color32 = Color32::from_rgb(0xD9, 0xA4, 0x41);

pub const LED_ON: Color32 = Color32::from_rgb(0xF5, 0xA6, 0x23);
pub const LED_OFF: Color32 = Color32::from_rgb(0x3A, 0x2B, 0x18);

pub const VU_TOP: Color32 = Color32::from_rgb(0xF2, 0xC9, 0x7D);
pub const VU_BOTTOM: Color32 = Color32::from_rgb(0xB5, 0x82, 0x3B);
pub const VU_RED: Color32 = Color32::from_rgb(0xB8, 0x3B, 0x32);

pub const VU_DIM_TOP: Color32 = Color32::from_rgb(0x4A, 0x3C, 0x27);
pub const VU_DIM_BOTTOM: Color32 = Color32::from_rgb(0x2D, 0x24, 0x18);
pub const VU_DIM_RED: Color32 = Color32::from_rgb(0x5E, 0x28, 0x24);

const KNOB_MIN_DEG: f32 = -135.0;
const KNOB_MAX_DEG: f32 = 135.0;
const BASE_DRAG_SENS: f32 = 0.0045;
const FINE_DRAG_SENS: f32 = 0.00075;

#[inline]
fn knob_angle_rad(norm: f32) -> f32 {
    let deg = KNOB_MIN_DEG + norm.clamp(0.0, 1.0) * (KNOB_MAX_DEG - KNOB_MIN_DEG);
    (deg - 90.0).to_radians()
}

/// Draws a status LED with subtle outer glow when active.
pub fn draw_led(painter: &egui::Painter, center: Pos2, radius: f32, active: bool) {
    if active {
        painter.circle_filled(
            center,
            radius * 2.2,
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 38),
        );
        painter.circle_filled(center, radius, LED_ON);
        painter.circle_filled(
            center - Vec2::new(radius * 0.28, radius * 0.28),
            radius * 0.35,
            Color32::from_rgb(0xFF, 0xDF, 0x9E),
        );
        painter.circle_stroke(
            center,
            radius,
            stroke(0.8, Color32::from_rgb(0xFF, 0xC8, 0x64)),
        );
    } else {
        painter.circle_filled(center, radius, LED_OFF);
        painter.circle_stroke(
            center,
            radius,
            stroke(0.8, Color32::from_rgb(0x1E, 0x18, 0x10)),
        );
    }
}

/// Handles standard DAW vertical drag + Shift fine adjust + double-click reset on a `FloatParam`.
fn handle_float_drag(
    ui: &Ui,
    response: &Response,
    param: &FloatParam,
    setter: &ParamSetter,
    label: &str,
) {
    if response.drag_started() {
        setter.begin_set_parameter(param);
    }

    if response.dragged() {
        let dy = -response.drag_delta().y;
        if dy.abs() > 0.0 {
            let sens = if ui.input(|i| i.modifiers.shift) {
                FINE_DRAG_SENS
            } else {
                BASE_DRAG_SENS
            };
            let current = param.unmodulated_normalized_value();
            let next = (current + dy * sens).clamp(0.0, 1.0);
            setter.set_parameter_normalized(param, next);
        }
    }

    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }

    // Active drag readout pill or hover tooltip
    if response.dragged() {
        let value_text = param.to_string();
        let painter = ui.painter();
        let pill_center = Pos2::new(response.rect.center().x, response.rect.top() - 12.0);
        let pill_rect = Rect::from_center_size(pill_center, Vec2::new(72.0, 18.0));
        painter.rect(
            pill_rect,
            CornerRadius::same(3),
            Color32::from_rgba_unmultiplied(0x0D, 0x0E, 0x10, 235),
            stroke(1.0, Color32::from_rgb(0x45, 0x4A, 0x52)),
            StrokeKind::Middle,
        );
        painter.text(
            pill_center,
            Align2::CENTER_CENTER,
            value_text,
            FontId::monospace(10.0),
            BRAND_GOLD,
        );
    } else if response.hovered() {
        response.clone().on_hover_text(format!("{label}: {param}"));
    }
}

/// Custom vector analog rotary knob with static drop shadow, radial scale ticks,
/// gunmetal bevel, matte black cap, and ivory pointer.
pub fn analog_knob(
    ui: &mut Ui,
    center: Pos2,
    diameter: f32,
    label: &str,
    param: &FloatParam,
    setter: &ParamSetter,
) {
    let radius = diameter * 0.5;
    let tick_outer = radius + 6.5;
    let interact_size = Vec2::splat(diameter + 16.0);
    let rect = Rect::from_center_size(center, interact_size);
    let response = ui.allocate_rect(rect, Sense::click_and_drag());

    let painter = ui.painter();

    // 1. Static scale ticks (-135 deg to +135 deg)
    let tick_count = 11;
    for i in 0..tick_count {
        let frac = i as f32 / (tick_count - 1) as f32;
        let angle = knob_angle_rad(frac);
        let dir = Vec2::new(angle.cos(), angle.sin());
        let is_major = i == 0 || i == 5 || i == 10;
        let r0 = radius + 2.5;
        let r1 = if is_major { tick_outer } else { radius + 4.8 };
        let color = if is_major { TEXT_SILK } else { TEXT_MUTED };
        let width = if is_major { 1.4 } else { 1.0 };
        painter.line_segment([center + dir * r0, center + dir * r1], stroke(width, color));
    }

    // 2. Static drop shadow (never rotates)
    let shadow_center = center + Vec2::new(0.0, diameter * 0.065);
    painter.circle_filled(
        shadow_center,
        radius + 1.0,
        Color32::from_black_alpha(145),
    );

    // 3. Outer metallic bezel + silver rim + matte black cap
    painter.circle_filled(center, radius, Color32::from_rgb(0x28, 0x2C, 0x32));
    let rim_color = if response.hovered() || response.dragged() {
        Color32::from_rgb(0x7B, 0x82, 0x8F)
    } else {
        Color32::from_rgb(0x5B, 0x61, 0x6B)
    };
    painter.circle_stroke(center, radius - 0.5, stroke(1.4, rim_color));

    let cap_radius = radius * 0.84;
    painter.circle_filled(center, cap_radius, Color32::from_rgb(0x14, 0x16, 0x19));
    painter.circle_stroke(
        center,
        cap_radius - 1.0,
        stroke(0.8, Color32::from_rgb(0x25, 0x29, 0x30)),
    );
    // Subtle inner specular ring
    painter.circle_stroke(
        center,
        cap_radius * 0.52,
        stroke(0.7, Color32::from_rgb(0x1E, 0x21, 0x26)),
    );

    // 4. Ivory indicator pointer
    let norm = param.modulated_normalized_value();
    let angle = knob_angle_rad(norm);
    let dir = Vec2::new(angle.cos(), angle.sin());
    let p_start = center + dir * (cap_radius * 0.22);
    let p_end = center + dir * (cap_radius * 0.90);
    painter.line_segment(
        [p_start, p_end],
        stroke(2.3, Color32::from_rgb(0xED, 0xE9, 0xE0)),
    );

    // 5. Silkscreen label below knob
    painter.text(
        Pos2::new(center.x, center.y + radius + 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        TEXT_SILK,
    );

    handle_float_drag(ui, &response, param, setter, label);
}

/// Compact slotted metallic trimpot screw (used for LA-2A R37 Emphasis).
pub fn trimpot_screw(
    ui: &mut Ui,
    center: Pos2,
    diameter: f32,
    label: &str,
    param: &FloatParam,
    setter: &ParamSetter,
) {
    let radius = diameter * 0.5;
    let rect = Rect::from_center_size(center, Vec2::splat(diameter + 10.0));
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter();

    // Recessed socket
    painter.circle_filled(center, radius + 2.0, Color32::from_rgb(0x0B, 0x0C, 0x0E));
    painter.circle_stroke(center, radius + 2.0, stroke(1.0, GROOVE_LIGHT));

    // Metallic screw head
    let head_color = if response.hovered() || response.dragged() {
        Color32::from_rgb(0x88, 0x8E, 0x98)
    } else {
        Color32::from_rgb(0x6E, 0x74, 0x7E)
    };
    painter.circle_filled(center, radius, head_color);
    painter.circle_stroke(
        center,
        radius - 0.5,
        stroke(1.0, Color32::from_rgb(0x9C, 0xA2, 0xAC)),
    );

    // Rotating screwdriver slot
    let angle = knob_angle_rad(param.modulated_normalized_value());
    let dir = Vec2::new(angle.cos(), angle.sin());
    painter.line_segment(
        [center - dir * (radius * 0.72), center + dir * (radius * 0.72)],
        stroke(2.2, Color32::from_rgb(0x16, 0x18, 0x1B)),
    );

    // Label to the left of the screw
    painter.text(
        Pos2::new(center.x - radius - 8.0, center.y),
        Align2::RIGHT_CENTER,
        label,
        FontId::proportional(10.0),
        TEXT_SILK,
    );

    handle_float_drag(ui, &response, param, setter, label);
}

/// Core 2-state hardware metal bat toggle switch with optional amber status LED.
fn draw_metal_toggle(
    ui: &mut Ui,
    center: Pos2,
    top_label: &str,
    bottom_label: &str,
    is_up: bool,
    show_led: bool,
    tooltip: &str,
) -> Response {
    let rect = Rect::from_center_size(center, Vec2::new(34.0, 44.0));
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    // Labels above and below toggle
    if !top_label.is_empty() {
        painter.text(
            Pos2::new(center.x, center.y - 20.0),
            Align2::CENTER_CENTER,
            top_label,
            FontId::proportional(9.5),
            if is_up { TEXT_SILK } else { TEXT_MUTED },
        );
    }
    if !bottom_label.is_empty() {
        painter.text(
            Pos2::new(center.x, center.y + 20.0),
            Align2::CENTER_CENTER,
            bottom_label,
            FontId::proportional(9.5),
            if !is_up { TEXT_SILK } else { TEXT_MUTED },
        );
    }

    // Recessed dark bushing & hex nut
    let bushing_rect = Rect::from_center_size(center, Vec2::new(14.0, 22.0));
    painter.rect(
        bushing_rect,
        CornerRadius::same(3),
        Color32::from_rgb(0x0D, 0x0E, 0x10),
        stroke(1.0, Color32::from_rgb(0x36, 0x3A, 0x42)),
        StrokeKind::Middle,
    );
    painter.circle_filled(center, 5.5, Color32::from_rgb(0x4E, 0x54, 0x5E));
    painter.circle_stroke(
        center,
        5.5,
        stroke(1.0, Color32::from_rgb(0x76, 0x7D, 0x88)),
    );
    painter.circle_filled(center, 2.5, Color32::from_rgb(0x12, 0x14, 0x17));

    // Metallic toggle bat flipping UP or DOWN
    let tip_y = if is_up {
        center.y - 10.5
    } else {
        center.y + 10.5
    };
    let tip = Pos2::new(center.x, tip_y);
    let bat_color = if response.hovered() {
        Color32::from_rgb(0xC8, 0xCE, 0xD8)
    } else {
        Color32::from_rgb(0xA4, 0xAA, 0xB4)
    };
    painter.line_segment([center, tip], stroke(4.2, bat_color));
    painter.circle_filled(tip, 2.6, Color32::from_rgb(0xDC, 0xE0, 0xE8));

    if show_led {
        draw_led(painter, Pos2::new(center.x + 15.0, center.y), 3.2, is_up);
    }

    if response.hovered() {
        response.clone().on_hover_text(tooltip);
    }
    response
}

pub fn metal_toggle_bool(
    ui: &mut Ui,
    center: Pos2,
    top_label: &str,
    bottom_label: &str,
    show_led: bool,
    param: &BoolParam,
    setter: &ParamSetter,
) {
    let val = param.value();
    let tip = format!("{}: {}", param.name(), if val { "ON" } else { "OFF" });
    let response = draw_metal_toggle(ui, center, top_label, bottom_label, val, show_led, &tip);
    if response.clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, !val);
        setter.end_set_parameter(param);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn metal_toggle_enum<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut Ui,
    center: Pos2,
    top_label: &str,
    bottom_label: &str,
    up_variant: T,
    down_variant: T,
    param: &EnumParam<T>,
    setter: &ParamSetter,
) {
    let current = param.value();
    let is_up = current == up_variant;
    let tip = format!("{}: {param}", param.name());
    let response = draw_metal_toggle(ui, center, top_label, bottom_label, is_up, false, &tip);
    if response.clicked() {
        let next = if is_up { down_variant } else { up_variant };
        setter.begin_set_parameter(param);
        setter.set_parameter(param, next);
        setter.end_set_parameter(param);
    }
}

/// Clickable section bypass title + amber LED (`610-B`, `EQ`, `CLIP`, `STEP`).
pub fn led_bypass_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    font_size: f32,
    param: &BoolParam,
    setter: &ParamSetter,
) {
    let active = param.value();
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    let bg = if response.hovered() {
        Color32::from_rgb(0x26, 0x29, 0x2E)
    } else {
        Color32::from_rgb(0x16, 0x18, 0x1B)
    };
    let border = if active {
        Color32::from_rgb(0x75, 0x57, 0x24)
    } else {
        Color32::from_rgb(0x32, 0x36, 0x3E)
    };
    painter.rect(rect, CornerRadius::same(3), bg, stroke(1.0, border), StrokeKind::Middle);

    let led_pos = Pos2::new(rect.left() + 10.0, rect.center().y);
    draw_led(painter, led_pos, 3.0, active);

    painter.text(
        Pos2::new(rect.left() + 19.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(font_size),
        if active { TEXT_SILK } else { TEXT_MUTED },
    );

    if response.clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, !active);
        setter.end_set_parameter(param);
    }
    if response.hovered() {
        response.on_hover_text(format!("{}: {}", param.name(), if active { "ON" } else { "BYPASSED" }));
    }
}

/// Illuminated square hardware pushbutton for the 1176LN Ratio row (`1:1 | 4 | 8 | 12 | 20 | ALL`).
pub fn ratio_button(ui: &mut Ui, rect: Rect, label: &str, active: bool, tooltip: &str) -> bool {
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    if active {
        painter.rect_filled(
            rect.expand(1.5),
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 35),
        );
        painter.rect(
            rect,
            CornerRadius::same(3),
            LED_ON,
            stroke(1.2, Color32::from_rgb(0xFF, 0xD4, 0x7E)),
            StrokeKind::Middle,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            Color32::from_rgb(0x16, 0x12, 0x0B),
        );
    } else {
        let fill = if response.hovered() {
            Color32::from_rgb(0x2D, 0x31, 0x38)
        } else {
            Color32::from_rgb(0x22, 0x25, 0x2A)
        };
        painter.rect(
            rect,
            CornerRadius::same(3),
            fill,
            stroke(1.0, Color32::from_rgb(0x3B, 0x40, 0x48)),
            StrokeKind::Middle,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            TEXT_SILK,
        );
    }

    if response.hovered() {
        response.clone().on_hover_text(tooltip);
    }
    response.clicked()
}

/// Compact recessed hardware cycle selector for enum parameters (EQ freq/HPF & Utility bar).
pub fn cycle_selector_enum<T: Enum + PartialEq + Copy>(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    param: &EnumParam<T>,
    setter: &ParamSetter,
) {
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    let fill = if response.hovered() {
        Color32::from_rgb(0x1F, 0x22, 0x27)
    } else {
        Color32::from_rgb(0x15, 0x17, 0x1A)
    };
    painter.rect(
        rect,
        CornerRadius::same(3),
        fill,
        stroke(1.0, Color32::from_rgb(0x33, 0x37, 0x3E)),
        StrokeKind::Middle,
    );

    painter.text(
        Pos2::new(rect.center().x, rect.top() + 8.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(8.5),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 9.0),
        Align2::CENTER_CENTER,
        param.to_string(),
        FontId::proportional(10.0),
        TEXT_SILK,
    );

    let variants = T::variants();
    let count = variants.len();
    if count > 0 {
        let cur_idx = param.modulated_plain_value().to_index();
        let next_idx = if response.clicked() {
            Some((cur_idx + 1) % count)
        } else if response.secondary_clicked() {
            Some((cur_idx + count - 1) % count)
        } else {
            None
        };

        if let Some(idx) = next_idx {
            let next_val = T::from_index(idx);
            setter.begin_set_parameter(param);
            setter.set_parameter(param, next_val);
            setter.end_set_parameter(param);
        }
    }

    if response.hovered() {
        response.on_hover_text(format!("{}: {param} (Click to cycle)", param.name()));
    }
}

/// Compact draggable readout in the bottom Utility bar (for `CAL` and `MIX`).
pub fn utility_drag_value(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    param: &FloatParam,
    setter: &ParamSetter,
) {
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter();

    let fill = if response.hovered() || response.dragged() {
        Color32::from_rgb(0x1F, 0x22, 0x27)
    } else {
        Color32::from_rgb(0x15, 0x17, 0x1A)
    };
    let border = if response.dragged() {
        BRAND_GOLD
    } else {
        Color32::from_rgb(0x33, 0x37, 0x3E)
    };
    painter.rect(rect, CornerRadius::same(3), fill, stroke(1.0, border), StrokeKind::Middle);

    painter.text(
        Pos2::new(rect.center().x, rect.top() + 8.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(8.5),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 9.0),
        Align2::CENTER_CENTER,
        param.to_string(),
        FontId::monospace(10.0),
        TEXT_SILK,
    );

    if response.drag_started() {
        setter.begin_set_parameter(param);
    }
    if response.dragged() {
        let dy = -response.drag_delta().y;
        if dy.abs() > 0.0 {
            let sens = if ui.input(|i| i.modifiers.shift) {
                FINE_DRAG_SENS
            } else {
                BASE_DRAG_SENS
            };
            let next = (param.unmodulated_normalized_value() + dy * sens).clamp(0.0, 1.0);
            setter.set_parameter_normalized(param, next);
        }
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }
    if response.hovered() {
        response.on_hover_text(format!("{}: {param} (Drag / Double-click reset)", param.name()));
    }
}

/// Maps a VU reading (-20..+3 dB) onto nonlinear normalized scale position [0.0, 1.0],
/// placing `0 VU` at ~72% of the arc (classic Weston/Simpson analog VU scale).
#[inline]
fn vu_db_to_t(vu_db: f32) -> f32 {
    let db = vu_db.clamp(-20.0, 3.0);
    if db <= -10.0 {
        // -20..-10 dB -> 0.00..0.18
        ((db + 20.0) / 10.0) * 0.18
    } else if db <= -3.0 {
        // -10..-3 dB -> 0.18..0.46
        0.18 + ((db + 10.0) / 7.0) * 0.28
    } else if db <= 0.0 {
        // -3..0 dB -> 0.46..0.72
        0.46 + ((db + 3.0) / 3.0) * 0.26
    } else {
        // 0..+3 dB -> 0.72..1.00
        0.72 + (db / 3.0) * 0.28
    }
}

/// Custom vector Analog VU Meter (`176 x 104`) with warm amber gradient, `-20..+3 dB`
/// scale (`#B83B32` red zone above 0 dB), dimmed state when compressor is off, and smooth
/// clipped needle pivoting below the lower meter edge.
pub fn vu_meter(ui: &mut Ui, rect: Rect, vu_db: f32, is_gr_mode: bool, dimmed: bool) {
    let painter = ui.painter();

    // Outer recessed bezel
    painter.rect(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x0A, 0x0B, 0x0D),
        stroke(1.2, Color32::from_rgb(0x38, 0x3C, 0x44)),
        StrokeKind::Middle,
    );

    let glass_rect = rect.shrink(4.0);
    let top_color = if dimmed { VU_DIM_TOP } else { VU_TOP };
    let bottom_color = if dimmed { VU_DIM_BOTTOM } else { VU_BOTTOM };
    let red_color = if dimmed { VU_DIM_RED } else { VU_RED };
    let ink_color = if dimmed {
        Color32::from_rgb(0x1A, 0x16, 0x12)
    } else {
        Color32::from_rgb(0x1C, 0x16, 0x0F)
    };

    // Vertical backlit gradient via Mesh
    let mesh = Mesh {
        vertices: vec![
            Vertex {
                pos: glass_rect.left_top(),
                uv: Pos2::ZERO,
                color: top_color,
            },
            Vertex {
                pos: glass_rect.right_top(),
                uv: Pos2::ZERO,
                color: top_color,
            },
            Vertex {
                pos: glass_rect.right_bottom(),
                uv: Pos2::ZERO,
                color: bottom_color,
            },
            Vertex {
                pos: glass_rect.left_bottom(),
                uv: Pos2::ZERO,
                color: bottom_color,
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    painter.add(egui::Shape::mesh(mesh));

    // Geometry for scale arc & needle pivot below bottom edge
    let pivot = Pos2::new(glass_rect.center().x, glass_rect.bottom() + 26.0);
    let arc_radius = glass_rect.height() + 4.0;
    let min_deg = -44.0_f32;
    let max_deg = 44.0_f32;
    let zero_t = vu_db_to_t(0.0);

    let deg_to_rad = |deg: f32| (deg - 90.0).to_radians();
    let t_to_deg = |t: f32| min_deg + t.clamp(0.0, 1.0) * (max_deg - min_deg);

    let glass_painter = painter.with_clip_rect(glass_rect);

    // Draw scale arc segments (-20..0 in dark ink, 0..+3 in thick red)
    let segments = 32;
    let zero_deg = t_to_deg(zero_t);
    for i in 0..segments {
        let f0 = i as f32 / segments as f32;
        let f1 = (i + 1) as f32 / segments as f32;
        let d0 = min_deg + f0 * (max_deg - min_deg);
        let d1 = min_deg + f1 * (max_deg - min_deg);
        let a0 = deg_to_rad(d0);
        let a1 = deg_to_rad(d1);
        let p0 = pivot + Vec2::new(a0.cos(), a0.sin()) * arc_radius;
        let p1 = pivot + Vec2::new(a1.cos(), a1.sin()) * arc_radius;
        let is_red = 0.5 * (d0 + d1) > zero_deg;
        let stroke = if is_red {
            stroke(2.8, red_color)
        } else {
            stroke(1.3, ink_color)
        };
        glass_painter.line_segment([p0, p1], stroke);
    }

    // Scale ticks and labels (-20 .. +3 dB)
    let marks: &[(f32, Option<&str>, bool)] = &[
        (-20.0, Some("20"), true),
        (-10.0, Some("10"), true),
        (-7.0, Some("7"), true),
        (-5.0, Some("5"), true),
        (-3.0, Some("3"), true),
        (-2.0, None, false),
        (-1.0, Some("1"), true),
        (0.0, Some("0"), true),
        (1.0, None, false),
        (2.0, None, false),
        (3.0, Some("+3"), true),
    ];

    for &(db, label_opt, major) in marks {
        let deg = t_to_deg(vu_db_to_t(db));
        let ang = deg_to_rad(deg);
        let dir = Vec2::new(ang.cos(), ang.sin());
        let is_red = db > 0.0;
        let color = if is_red { red_color } else { ink_color };
        let tick_len = if major { 8.0 } else { 5.0 };
        let p_in = pivot + dir * (arc_radius - 1.0);
        let p_out = pivot + dir * (arc_radius + tick_len);
        glass_painter.line_segment(
            [p_in, p_out],
            stroke(if major { 1.4 } else { 1.0 }, color),
        );

        if let Some(txt) = label_opt {
            let txt_pos = pivot + dir * (arc_radius + 16.5);
            glass_painter.text(
                txt_pos,
                Align2::CENTER_CENTER,
                txt,
                FontId::proportional(8.5),
                color,
            );
        }
    }

    // Center badge ("VU" + mode tag)
    glass_painter.text(
        Pos2::new(glass_rect.center().x, glass_rect.bottom() - 26.0),
        Align2::CENTER_CENTER,
        "VU",
        FontId::proportional(11.0),
        ink_color,
    );
    glass_painter.text(
        Pos2::new(glass_rect.center().x, glass_rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        if is_gr_mode { "GR" } else { "OUT" },
        FontId::monospace(8.5),
        ink_color.linear_multiply(0.85),
    );

    // Needle angle:
    // - In OUT mode: vu_db directly maps -20..+3 VU.
    // - In GR mode: 0 dB reduction rests at 0 VU, negative GR deflects left toward -20.
    let needle_deg = t_to_deg(vu_db_to_t(vu_db));
    let needle_ang = deg_to_rad(needle_deg);
    let needle_dir = Vec2::new(needle_ang.cos(), needle_ang.sin());
    let needle_tip = pivot + needle_dir * (arc_radius + 5.0);

    // Subtle needle shadow + sharp black needle
    glass_painter.line_segment(
        [pivot + Vec2::new(1.5, 1.5), needle_tip + Vec2::new(1.5, 1.5)],
        stroke(1.8, Color32::from_black_alpha(65)),
    );
    glass_painter.line_segment(
        [pivot, needle_tip],
        stroke(1.5, Color32::from_rgb(0x11, 0x11, 0x11)),
    );

    // Pivot cap dome at bottom center edge
    glass_painter.circle_filled(
        Pos2::new(glass_rect.center().x, glass_rect.bottom() + 2.0),
        9.0,
        Color32::from_rgb(0x18, 0x1A, 0x1D),
    );

    // Inner glass frame shadow & top specular reflection
    glass_painter.line_segment(
        [
            Pos2::new(glass_rect.left() + 2.0, glass_rect.top() + 1.5),
            Pos2::new(glass_rect.right() - 2.0, glass_rect.top() + 1.5),
        ],
        stroke(1.0, Color32::from_white_alpha(if dimmed { 10 } else { 32 })),
    );
    painter.rect_stroke(
        glass_rect,
        CornerRadius::same(2),
        stroke(1.0, Color32::from_black_alpha(150)),
        StrokeKind::Inside,
    );
}

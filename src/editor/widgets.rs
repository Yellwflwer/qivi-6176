use nih_plug::prelude::{BoolParam, Enum, EnumParam, FloatParam, Param, ParamSetter};
use nih_plug_egui::egui::{
    self, epaint::Vertex, Align2, Color32, CornerRadius, FontId, Id, LayerId, Mesh, Order, Pos2,
    Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

// === Mastering Blackface Color Palette ===
pub const BG_FACEPLATE: Color32 = Color32::from_rgb(0x1A, 0x1C, 0x1F);
pub const BG_UTILITY: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
pub const GROOVE_DARK: Color32 = Color32::from_rgb(0x0D, 0x0E, 0x10);
pub const GROOVE_LIGHT: Color32 = Color32::from_rgb(0x2B, 0x2F, 0x35);
pub const UTILITY_DIVIDER: Color32 = Color32::from_rgb(0x2A, 0x2D, 0x32);

pub const TEXT_SILK: Color32 = Color32::from_rgb(0xD8, 0xD4, 0xCC);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8A, 0x87, 0x80);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x66, 0x64, 0x5F);
pub const BRAND_GOLD: Color32 = Color32::from_rgb(0xD9, 0xA4, 0x41);

pub const LED_ON: Color32 = Color32::from_rgb(0xF5, 0xA6, 0x23);
pub const LED_OFF: Color32 = Color32::from_rgb(0x2E, 0x22, 0x14);

pub const VU_RED: Color32 = Color32::from_rgb(0xB8, 0x3B, 0x32);
pub const VU_DIM_RED: Color32 = Color32::from_rgb(0x5A, 0x27, 0x23);

const KNOB_MIN_DEG: f32 = -135.0;
const KNOB_MAX_DEG: f32 = 135.0;
const BASE_DRAG_SENS: f32 = 0.0045;
const FINE_DRAG_SENS: f32 = 0.00075;
const BASE_WHEEL_STEP: f32 = 0.025;
const FINE_WHEEL_STEP: f32 = 0.005;

#[derive(Clone, Copy)]
pub enum KnobScale<'a> {
    Plain,
    Numbered(&'a [(f32, &'a str)]),
}

#[inline]
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

#[inline]
fn knob_angle_rad(norm: f32) -> f32 {
    let deg = KNOB_MIN_DEG + norm.clamp(0.0, 1.0) * (KNOB_MAX_DEG - KNOB_MIN_DEG);
    (deg - 90.0).to_radians()
}

/// Draws a subtle machined chassis screw (4-way cross / recessed countersink) at faceplate corners.
pub fn draw_chassis_screw(painter: &egui::Painter, center: Pos2, radius: f32) {
    // Countersink shadow well
    painter.circle_filled(center, radius + 1.4, Color32::from_rgb(0x0A, 0x0B, 0x0D));
    painter.circle_stroke(
        center,
        radius + 1.4,
        stroke(0.9, Color32::from_rgb(0x33, 0x38, 0x40)),
    );

    // Brushed steel screw head
    painter.circle_filled(center, radius, Color32::from_rgb(0x46, 0x4B, 0x54));
    // Subtle top-left rim catch-light
    let hl_dir = Vec2::new(-0.707, -0.707);
    painter.circle_filled(
        center + hl_dir * (radius * 0.25),
        radius * 0.55,
        Color32::from_rgba_unmultiplied(0x9A, 0xA2, 0xAF, 35),
    );
    painter.circle_stroke(
        center,
        radius - 0.3,
        stroke(0.8, Color32::from_rgb(0x6C, 0x73, 0x7E)),
    );

    // Recessed Phillips cross slot
    let slot = radius * 0.54;
    painter.line_segment(
        [center - Vec2::new(slot, 0.0), center + Vec2::new(slot, 0.0)],
        stroke(1.3, Color32::from_rgb(0x14, 0x16, 0x19)),
    );
    painter.line_segment(
        [center - Vec2::new(0.0, slot), center + Vec2::new(0.0, slot)],
        stroke(1.3, Color32::from_rgb(0x14, 0x16, 0x19)),
    );
}

/// Draws an amber status LED with multi-layer soft radial halo when lit, or recessed dark lens when off.
pub fn draw_led(painter: &egui::Painter, center: Pos2, radius: f32, active: bool) {
    // Dark recessed bezel seat
    painter.circle_filled(center, radius + 1.1, Color32::from_rgb(0x0B, 0x0C, 0x0E));

    if active {
        // Multi-layer soft radial halo
        painter.circle_filled(
            center,
            radius * 3.1,
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 18),
        );
        painter.circle_filled(
            center,
            radius * 2.15,
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 38),
        );
        painter.circle_filled(
            center,
            radius * 1.45,
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, 75),
        );
        painter.circle_filled(center, radius, LED_ON);
        painter.circle_filled(
            center - Vec2::new(radius * 0.28, radius * 0.28),
            radius * 0.42,
            Color32::from_rgb(0xFF, 0xE8, 0xB3),
        );
        painter.circle_stroke(
            center,
            radius,
            stroke(0.8, Color32::from_rgb(0xFF, 0xC9, 0x66)),
        );
    } else {
        painter.circle_filled(center, radius, LED_OFF);
        painter.circle_filled(
            center - Vec2::new(radius * 0.25, radius * 0.25),
            radius * 0.28,
            Color32::from_rgba_unmultiplied(0xA0, 0x7A, 0x48, 28),
        );
        painter.circle_stroke(
            center,
            radius,
            stroke(0.8, Color32::from_rgb(0x19, 0x14, 0x0E)),
        );
    }
}

/// Paints a crisp dark floating tooltip on the Tooltip layer so it never clips under adjacent bays.
fn draw_value_tooltip(ui: &Ui, anchor_rect: Rect, text: &str) {
    let tooltip_painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, Id::new("qivi_param_tooltip")));
    let font = FontId::monospace(10.0);
    let galley = tooltip_painter.layout_no_wrap(text.to_owned(), font, BRAND_GOLD);
    let size = galley.size() + Vec2::new(14.0, 8.0);
    let center_x = anchor_rect.center().x.clamp(size.x * 0.5 + 4.0, 1080.0 - size.x * 0.5 - 4.0);
    let top_y = if anchor_rect.top() > size.y + 8.0 {
        anchor_rect.top() - size.y * 0.5 - 5.0
    } else {
        anchor_rect.bottom() + size.y * 0.5 + 5.0
    };
    let pill_rect = Rect::from_center_size(Pos2::new(center_x, top_y), size);
    tooltip_painter.rect(
        pill_rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(0x0C, 0x0D, 0x10, 240),
        stroke(1.0, Color32::from_rgb(0x4C, 0x52, 0x5C)),
        StrokeKind::Middle,
    );
    tooltip_painter.galley(
        pill_rect.center() - galley.size() * 0.5,
        galley,
        BRAND_GOLD,
    );
}

/// Handles DAW vertical drag + Shift fine adjust + scroll wheel + double-click reset + tooltip.
fn handle_float_interaction(
    ui: &Ui,
    response: &Response,
    param: &FloatParam,
    setter: &ParamSetter,
    label: &str,
) {
    let shift_held = ui.input(|i| i.modifiers.shift);

    if response.drag_started() {
        setter.begin_set_parameter(param);
    }

    if response.dragged() {
        let dy = -response.drag_delta().y;
        if dy.abs() > 0.0 {
            let sens = if shift_held {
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

    if response.hovered() && !response.dragged() {
        let scroll_y = ui.input(|i| {
            if i.raw_scroll_delta.y.abs() > 0.0 {
                i.raw_scroll_delta.y
            } else {
                i.smooth_scroll_delta.y
            }
        });
        if scroll_y.abs() > 0.1 {
            let step = if shift_held {
                FINE_WHEEL_STEP
            } else {
                BASE_WHEEL_STEP
            };
            let delta = (scroll_y / 40.0).clamp(-3.0, 3.0) * step;
            let next = (param.unmodulated_normalized_value() + delta).clamp(0.0, 1.0);
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, next);
            setter.end_set_parameter(param);
        }
    }

    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }

    if response.dragged() || response.hovered() {
        draw_value_tooltip(ui, response.rect, &format!("{label}: {param}"));
    }
}

/// Custom procedural Fluted Bakelite Rotary Knob with brushed silver aluminum center cap,
/// static non-rotating drop shadow, optional numbered scale, and highlighted stepped detents.
#[allow(clippy::too_many_arguments)]
pub fn analog_knob(
    ui: &mut Ui,
    center: Pos2,
    diameter: f32,
    label: &str,
    param: &FloatParam,
    setter: &ParamSetter,
    scale: KnobScale<'_>,
    stepped_detents: Option<usize>,
    dimmed: bool,
) {
    let radius = diameter * 0.5;
    let interact_size = Vec2::splat(diameter + 22.0);
    let rect = Rect::from_center_size(center, interact_size);
    let response = ui.allocate_rect(rect, Sense::click_and_drag());

    let painter = ui.painter();
    let tick_major_color = if dimmed { TEXT_DIM } else { TEXT_SILK };
    let tick_minor_color = if dimmed {
        Color32::from_rgb(0x4B, 0x4A, 0x46)
    } else {
        TEXT_MUTED
    };

    // 1. Scale ticks / stepped detents / optional scale numbers (-135 deg .. +135 deg)
    if let Some(detents) = stepped_detents {
        let count = detents.max(2);
        for i in 0..count {
            let frac = i as f32 / (count - 1) as f32;
            let angle = knob_angle_rad(frac);
            let dir = Vec2::new(angle.cos(), angle.sin());
            let is_center = i * 2 == count - 1;
            let dot_pos = center + dir * (radius + 5.5);
            let dot_r = if is_center { 2.1 } else { 1.65 };
            let dot_col = if dimmed {
                TEXT_DIM
            } else {
                Color32::from_rgb(0xE8, 0xB4, 0x54)
            };
            painter.circle_filled(dot_pos, dot_r, dot_col);
        }
    } else {
        let tick_count = 11;
        for i in 0..tick_count {
            let frac = i as f32 / (tick_count - 1) as f32;
            let angle = knob_angle_rad(frac);
            let dir = Vec2::new(angle.cos(), angle.sin());
            let is_major = i == 0 || i == 5 || i == 10;
            let r0 = radius + 2.6;
            let r1 = if is_major {
                radius + 6.8
            } else {
                radius + 4.8
            };
            let color = if is_major {
                tick_major_color
            } else {
                tick_minor_color
            };
            painter.line_segment(
                [center + dir * r0, center + dir * r1],
                stroke(if is_major { 1.3 } else { 0.9 }, color),
            );
        }
    }

    if let KnobScale::Numbered(marks) = scale {
        let label_r = radius + 11.5;
        for &(frac, text) in marks {
            let angle = knob_angle_rad(frac);
            let dir = Vec2::new(angle.cos(), angle.sin());
            painter.text(
                center + dir * label_r,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(7.5),
                tick_minor_color,
            );
        }
    }

    // 2. Static non-rotating drop shadow beneath knob body
    painter.circle_filled(
        center + Vec2::new(0.0, diameter * 0.085),
        radius + 1.5,
        Color32::from_black_alpha(105),
    );
    painter.circle_filled(
        center + Vec2::new(0.0, diameter * 0.045),
        radius + 0.5,
        Color32::from_black_alpha(150),
    );

    // 3. Fluted Bakelite body (rotating flutes + recessed dark skirt)
    let norm = param.modulated_normalized_value();
    let angle = knob_angle_rad(norm);
    let dir = Vec2::new(angle.cos(), angle.sin());

    painter.circle_filled(center, radius, Color32::from_rgb(0x10, 0x12, 0x15));
    let rim_col = if response.hovered() || response.dragged() {
        Color32::from_rgb(0x46, 0x4C, 0x56)
    } else {
        Color32::from_rgb(0x2A, 0x2E, 0x35)
    };
    painter.circle_stroke(center, radius - 0.5, stroke(1.1, rim_col));

    // 12 sculpted Bakelite flutes rotating around the skirt
    let flute_count = 12;
    let flute_inner = radius * 0.66;
    let flute_outer = radius * 0.96;
    for i in 0..flute_count {
        let f_ang = angle + (i as f32) * (std::f32::consts::TAU / flute_count as f32);
        let f_dir = Vec2::new(f_ang.cos(), f_ang.sin());
        let p0 = center + f_dir * flute_inner;
        let p1 = center + f_dir * flute_outer;
        // Upper-left facing flutes catch subtle ambient light; lower flutes stay darker
        let shade = if f_dir.y < 0.0 {
            Color32::from_rgba_unmultiplied(0x42, 0x47, 0x52, 95)
        } else {
            Color32::from_rgba_unmultiplied(0x06, 0x07, 0x09, 175)
        };
        painter.line_segment([p0, p1], stroke(diameter * 0.055, shade));
    }

    // 4. Brushed silver aluminum center cap (concentric lathe rings + top-left metallic highlight)
    let cap_r = radius * 0.62;
    // Dark chamfered seat between Bakelite skirt and aluminum inlay
    painter.circle_filled(center, cap_r + 1.8, Color32::from_rgb(0x0B, 0x0C, 0x0E));
    painter.circle_stroke(
        center,
        cap_r + 1.2,
        stroke(0.9, Color32::from_rgb(0x3D, 0x42, 0x4C)),
    );

    // Base spun silver aluminum gradient rings
    painter.circle_filled(center, cap_r, Color32::from_rgb(0x88, 0x8F, 0x9A));
    painter.circle_filled(center, cap_r * 0.86, Color32::from_rgb(0xA4, 0xAB, 0xB6));
    painter.circle_filled(center, cap_r * 0.66, Color32::from_rgb(0xB4, 0xBB, 0xC6));
    painter.circle_filled(center, cap_r * 0.42, Color32::from_rgb(0x96, 0x9D, 0xA8));
    painter.circle_stroke(
        center,
        cap_r * 0.76,
        stroke(0.6, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 45)),
    );
    painter.circle_stroke(
        center,
        cap_r * 0.50,
        stroke(0.6, Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x1F, 55)),
    );

    // Top-left specular sheen & bottom-right edge bevel on the aluminum cap
    let sheen_pos = center + Vec2::new(-cap_r * 0.24, -cap_r * 0.24);
    painter.circle_filled(
        sheen_pos,
        cap_r * 0.48,
        Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 42),
    );
    painter.circle_stroke(
        center,
        cap_r - 0.5,
        stroke(1.0, Color32::from_rgb(0xD0, 0xD6, 0xDF)),
    );

    // 5. Crisp ivory pointer line (across cap edge to Bakelite rim)
    let p_start = center + dir * (cap_r * 0.28);
    let p_end = center + dir * (radius * 0.93);
    let perp = Vec2::new(-dir.y, dir.x);
    painter.line_segment(
        [p_start + perp * 0.9, p_end + perp * 0.9],
        stroke(2.4, Color32::from_black_alpha(110)),
    );
    let pointer_col = if dimmed {
        Color32::from_rgb(0xB2, 0xAE, 0xA5)
    } else {
        Color32::from_rgb(0xF4, 0xF0, 0xE8)
    };
    painter.line_segment([p_start, p_end], stroke(2.2, pointer_col));

    // 6. Silkscreen label below knob
    let label_offset = if matches!(scale, KnobScale::Numbered(_)) {
        radius + 17.5
    } else {
        radius + 14.0
    };
    painter.text(
        Pos2::new(center.x, center.y + label_offset),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        tick_major_color,
    );

    handle_float_interaction(ui, &response, param, setter, label);
}

/// Brushed brass trim screw with rotating slot (used for LA-2A R37 Emphasis).
pub fn trimpot_screw(
    ui: &mut Ui,
    center: Pos2,
    diameter: f32,
    label: &str,
    param: &FloatParam,
    setter: &ParamSetter,
    dimmed: bool,
) {
    let radius = diameter * 0.5;
    let rect = Rect::from_center_size(center, Vec2::splat(diameter + 12.0));
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter();

    // Deep recessed chassis well + dark shadow
    painter.circle_filled(center, radius + 2.5, Color32::from_rgb(0x09, 0x0A, 0x0C));
    painter.circle_stroke(
        center,
        radius + 2.5,
        stroke(1.0, Color32::from_rgb(0x36, 0x3B, 0x44)),
    );

    // Warm brushed brass body
    let brass_base = if response.hovered() || response.dragged() {
        Color32::from_rgb(0xC9, 0xA2, 0x54)
    } else if dimmed {
        Color32::from_rgb(0x88, 0x6D, 0x38)
    } else {
        Color32::from_rgb(0xB4, 0x8F, 0x47)
    };
    painter.circle_filled(center, radius, brass_base);
    painter.circle_filled(
        center + Vec2::new(-radius * 0.22, -radius * 0.22),
        radius * 0.55,
        Color32::from_rgba_unmultiplied(0xFF, 0xE6, 0x9C, if dimmed { 25 } else { 58 }),
    );
    painter.circle_stroke(
        center,
        radius * 0.72,
        stroke(0.7, Color32::from_rgba_unmultiplied(0x7A, 0x5D, 0x26, 120)),
    );
    painter.circle_stroke(
        center,
        radius - 0.5,
        stroke(1.0, Color32::from_rgb(0xDF, 0xC0, 0x78)),
    );

    // Rotating slotted screwdriver groove + inner brass highlight lip
    let angle = knob_angle_rad(param.modulated_normalized_value());
    let dir = Vec2::new(angle.cos(), angle.sin());
    let perp = Vec2::new(-dir.y, dir.x);
    let p0 = center - dir * (radius * 0.76);
    let p1 = center + dir * (radius * 0.76);
    painter.line_segment(
        [p0 + perp * 0.9, p1 + perp * 0.9],
        stroke(1.0, Color32::from_rgba_unmultiplied(0xFF, 0xEA, 0xAE, 100)),
    );
    painter.line_segment([p0, p1], stroke(2.3, Color32::from_rgb(0x1E, 0x16, 0x0A)));

    // Silkscreen label to the left of the brass screw
    painter.text(
        Pos2::new(center.x - radius - 8.0, center.y),
        Align2::RIGHT_CENTER,
        label,
        FontId::proportional(10.0),
        if dimmed { TEXT_DIM } else { TEXT_SILK },
    );

    handle_float_interaction(ui, &response, param, setter, label);
}

/// Core 2-state hardware hex-nut toggle switch with directional bat shading & multi-layer LED.
fn draw_metal_toggle(
    ui: &mut Ui,
    center: Pos2,
    top_label: &str,
    bottom_label: &str,
    is_up: bool,
    show_led: bool,
    tooltip: &str,
) -> Response {
    let rect = Rect::from_center_size(center, Vec2::new(36.0, 46.0));
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    if !top_label.is_empty() {
        painter.text(
            Pos2::new(center.x, center.y - 21.0),
            Align2::CENTER_CENTER,
            top_label,
            FontId::proportional(9.5),
            if is_up { TEXT_SILK } else { TEXT_MUTED },
        );
    }
    if !bottom_label.is_empty() {
        painter.text(
            Pos2::new(center.x, center.y + 21.0),
            Align2::CENTER_CENTER,
            bottom_label,
            FontId::proportional(9.5),
            if !is_up { TEXT_SILK } else { TEXT_MUTED },
        );
    }

    // Recessed circular mounting plate + shadow
    painter.circle_filled(center, 9.5, Color32::from_rgb(0x0B, 0x0C, 0x0E));
    painter.circle_stroke(
        center,
        9.5,
        stroke(0.9, Color32::from_rgb(0x32, 0x36, 0x3E)),
    );

    // 6-sided hexagonal metallic mounting nut
    let nut_r = 7.4_f32;
    let mut hex_pts = Vec::with_capacity(6);
    for i in 0..6 {
        let a = (i as f32) * (std::f32::consts::TAU / 6.0);
        hex_pts.push(center + Vec2::new(a.cos() * nut_r, a.sin() * nut_r));
    }
    painter.add(Shape::convex_polygon(
        hex_pts,
        Color32::from_rgb(0x5B, 0x62, 0x6D),
        stroke(1.0, Color32::from_rgb(0x88, 0x90, 0x9C)),
    ));
    // Dark threaded inner collar
    painter.circle_filled(center, 3.8, Color32::from_rgb(0x16, 0x18, 0x1C));
    painter.circle_stroke(
        center,
        3.8,
        stroke(0.8, Color32::from_rgb(0x30, 0x34, 0x3C)),
    );

    // Directional tapered chrome bat lever flipping UP (ON) or DOWN (OFF)
    let tip_y = if is_up {
        center.y - 12.0
    } else {
        center.y + 12.0
    };
    let tip = Pos2::new(center.x, tip_y);

    // Lever cast shadow on panel below/beside pivot
    let shadow_off = if is_up {
        Vec2::new(2.0, 1.5)
    } else {
        Vec2::new(2.0, 2.8)
    };
    painter.line_segment(
        [center + shadow_off, tip + shadow_off],
        stroke(4.4, Color32::from_black_alpha(115)),
    );

    // Shade side + highlight side of metallic bat
    let base_col = if response.hovered() {
        Color32::from_rgb(0x9E, 0xA6, 0xB2)
    } else {
        Color32::from_rgb(0x7D, 0x84, 0x90)
    };
    painter.line_segment([center, tip], stroke(4.4, base_col));
    let hl_shift = if is_up {
        Vec2::new(-1.0, 0.0)
    } else {
        Vec2::new(-1.0, 0.4)
    };
    painter.line_segment(
        [center + hl_shift, tip + hl_shift],
        stroke(1.6, Color32::from_rgb(0xDF, 0xE5, 0xEE)),
    );

    // Polished chrome tip cap with directional catch-light
    painter.circle_filled(tip, 3.0, Color32::from_rgb(0xB8, 0xBF, 0xCA));
    painter.circle_filled(
        tip + Vec2::new(-0.9, -0.9),
        1.4,
        Color32::from_rgb(0xF2, 0xF5, 0xFA),
    );

    if show_led {
        draw_led(painter, Pos2::new(center.x + 17.0, center.y), 3.3, is_up);
    }

    if response.hovered() {
        draw_value_tooltip(ui, rect, tooltip);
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

/// Clickable section bypass / toggle switch with recessed bezel and multi-layer halo LED.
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
        Color32::from_rgb(0x25, 0x29, 0x2F)
    } else if active {
        Color32::from_rgb(0x18, 0x1A, 0x1E)
    } else {
        Color32::from_rgb(0x13, 0x15, 0x18)
    };
    let border = if response.hovered() {
        Color32::from_rgb(0x62, 0x69, 0x75)
    } else if active {
        Color32::from_rgb(0x78, 0x58, 0x23)
    } else {
        Color32::from_rgb(0x2E, 0x32, 0x3A)
    };
    painter.rect(rect, CornerRadius::same(3), bg, stroke(1.0, border), StrokeKind::Middle);

    if active {
        painter.line_segment(
            [
                Pos2::new(rect.left() + 2.0, rect.top() + 1.0),
                Pos2::new(rect.right() - 2.0, rect.top() + 1.0),
            ],
            stroke(0.8, Color32::from_rgba_unmultiplied(0xFF, 0xCF, 0x7A, 40)),
        );
    }

    let led_pos = Pos2::new(rect.left() + 10.5, rect.center().y);
    draw_led(painter, led_pos, 3.0, active);

    painter.text(
        Pos2::new(rect.left() + 19.5, rect.center().y),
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
        draw_value_tooltip(
            ui,
            rect,
            &format!("{}: {}", param.name(), if active { "ON" } else { "BYPASSED" }),
        );
    }
}

/// Recessed incandescent hardware pushbutton for 1176LN Ratio (`1:1 | 4 | 8 | 12 | 20 | ALL`).
/// Active button glows warmly from center filament outward with subtle bezel spill.
pub fn ratio_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    active: bool,
    dimmed: bool,
    tooltip: &str,
) -> bool {
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter();

    // Recessed chassis mounting pocket
    let well_rect = rect.expand(1.5);
    painter.rect(
        well_rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x0B, 0x0C, 0x0E),
        stroke(1.0, Color32::from_rgb(0x2D, 0x31, 0x39)),
        StrokeKind::Middle,
    );

    if active {
        let spill_alpha = if dimmed { 14 } else { 42 };
        // Warm outer incandescent light spill onto frame pocket
        painter.rect_filled(
            rect.expand(3.0),
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(0xF5, 0xA6, 0x23, spill_alpha),
        );

        // Burnt-amber translucent keycap perimeter
        let edge_col = if dimmed {
            Color32::from_rgb(0x74, 0x50, 0x1A)
        } else {
            Color32::from_rgb(0xD4, 0x82, 0x16)
        };
        painter.rect(
            rect,
            CornerRadius::same(3),
            edge_col,
            stroke(1.1, if dimmed {
                Color32::from_rgb(0x9A, 0x72, 0x2E)
            } else {
                Color32::from_rgb(0xFF, 0xD7, 0x84)
            }),
            StrokeKind::Middle,
        );

        // Warm incandescent center glow layers radiating outward
        let mid_col = if dimmed {
            Color32::from_rgb(0x8C, 0x62, 0x22)
        } else {
            Color32::from_rgb(0xFA, 0xB4, 0x35)
        };
        let core_col = if dimmed {
            Color32::from_rgb(0xA4, 0x76, 0x2D)
        } else {
            Color32::from_rgb(0xFF, 0xDD, 0x88)
        };
        painter.rect_filled(rect.shrink(2.5), CornerRadius::same(2), mid_col);
        painter.rect_filled(rect.shrink(6.0), CornerRadius::same(2), core_col);

        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            Color32::from_rgb(0x16, 0x10, 0x06),
        );
    } else {
        let fill = if response.hovered() {
            Color32::from_rgb(0x2B, 0x2F, 0x36)
        } else {
            Color32::from_rgb(0x20, 0x23, 0x28)
        };
        let border = if response.hovered() {
            Color32::from_rgb(0x52, 0x58, 0x64)
        } else {
            Color32::from_rgb(0x38, 0x3D, 0x46)
        };
        painter.rect(
            rect,
            CornerRadius::same(3),
            fill,
            stroke(1.0, border),
            StrokeKind::Middle,
        );
        // Subtle top bevel highlight
        painter.line_segment(
            [
                Pos2::new(rect.left() + 2.0, rect.top() + 1.2),
                Pos2::new(rect.right() - 2.0, rect.top() + 1.2),
            ],
            stroke(0.9, Color32::from_white_alpha(20)),
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if dimmed { TEXT_DIM } else { TEXT_SILK },
        );
    }

    if response.hovered() {
        draw_value_tooltip(ui, rect, tooltip);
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
        Color32::from_rgb(0x21, 0x24, 0x2A)
    } else {
        Color32::from_rgb(0x15, 0x17, 0x1B)
    };
    let border = if response.hovered() {
        Color32::from_rgb(0x5A, 0x60, 0x6B)
    } else {
        Color32::from_rgb(0x31, 0x35, 0x3D)
    };
    painter.rect(
        rect,
        CornerRadius::same(3),
        fill,
        stroke(1.0, border),
        StrokeKind::Middle,
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + 2.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 2.0, rect.top() + 1.0),
        ],
        stroke(0.8, Color32::from_white_alpha(if response.hovered() { 26 } else { 12 })),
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
        if response.hovered() {
            Color32::from_rgb(0xF0, 0xEC, 0xE4)
        } else {
            TEXT_SILK
        },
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
        draw_value_tooltip(ui, rect, &format!("{}: {param}", param.name()));
    }
}

/// Compact draggable + scroll-wheel numeric readout in the Utility bar (for `CAL` and `MIX`).
pub fn utility_drag_value(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    param: &FloatParam,
    setter: &ParamSetter,
) {
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter();

    let active_or_hover = response.hovered() || response.dragged();
    let fill = if active_or_hover {
        Color32::from_rgb(0x21, 0x24, 0x2A)
    } else {
        Color32::from_rgb(0x15, 0x17, 0x1B)
    };
    let border = if response.dragged() {
        BRAND_GOLD
    } else if response.hovered() {
        Color32::from_rgb(0x5A, 0x60, 0x6B)
    } else {
        Color32::from_rgb(0x31, 0x35, 0x3D)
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
        if response.dragged() { BRAND_GOLD } else { TEXT_SILK },
    );

    handle_float_interaction(ui, &response, param, setter, param.name());
}

/// Maps a VU reading (-20..+3 dB) onto nonlinear normalized scale position [0.0, 1.0],
/// placing `0 VU` at 72% of the arc (classic Weston/Simpson analog VU scale).
#[inline]
fn vu_db_to_t(vu_db: f32) -> f32 {
    let db = vu_db.clamp(-20.0, 3.0);
    if db <= -10.0 {
        ((db + 20.0) / 10.0) * 0.18
    } else if db <= -3.0 {
        0.18 + ((db + 10.0) / 7.0) * 0.28
    } else if db <= 0.0 {
        0.46 + ((db + 3.0) / 3.0) * 0.26
    } else {
        0.72 + (db / 3.0) * 0.28
    }
}

/// Custom vector Analog VU Meter (`176 x 104`) with deep beveled black frame, radial lamp
/// vignette (bright warm amber center -> shaded corners), curved `-20..+3 dB` scale (`#B83B32`
/// red zone above 0 dB), black needle with soft cast shadow, and ultra-thin diagonal glass glare.
pub fn vu_meter(ui: &mut Ui, rect: Rect, vu_db: f32, is_gr_mode: bool, dimmed: bool) {
    let painter = ui.painter();

    // Deep recessed outer black bezel + inset chamfer
    painter.rect(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x08, 0x09, 0x0B),
        stroke(1.2, Color32::from_rgb(0x3A, 0x3F, 0x48)),
        StrokeKind::Middle,
    );
    painter.rect_stroke(
        rect.shrink(1.5),
        CornerRadius::same(3),
        stroke(1.2, Color32::from_rgb(0x13, 0x15, 0x18)),
        StrokeKind::Inside,
    );

    let glass_rect = rect.shrink(4.5);

    // Radial lamp vignette via 8-triangle fan centered at warm bulb hotspot
    let (center_col, edge_col, corner_col) = if dimmed {
        (
            Color32::from_rgb(0x3E, 0x33, 0x22),
            Color32::from_rgb(0x2B, 0x23, 0x17),
            Color32::from_rgb(0x1E, 0x18, 0x10),
        )
    } else {
        (
            Color32::from_rgb(0xFC, 0xE2, 0xA2),
            Color32::from_rgb(0xDC, 0xA9, 0x57),
            Color32::from_rgb(0x98, 0x66, 0x26),
        )
    };

    let lamp_center = Pos2::new(
        glass_rect.center().x,
        glass_rect.top() + glass_rect.height() * 0.42,
    );
    let lt = glass_rect.left_top();
    let mt = Pos2::new(glass_rect.center().x, glass_rect.top());
    let rt = glass_rect.right_top();
    let rm = Pos2::new(glass_rect.right(), glass_rect.center().y);
    let rb = glass_rect.right_bottom();
    let mb = Pos2::new(glass_rect.center().x, glass_rect.bottom());
    let lb = glass_rect.left_bottom();
    let lm = Pos2::new(glass_rect.left(), glass_rect.center().y);

    let mesh = Mesh {
        vertices: vec![
            Vertex { pos: lamp_center, uv: Pos2::ZERO, color: center_col }, // 0
            Vertex { pos: lt, uv: Pos2::ZERO, color: corner_col },          // 1
            Vertex { pos: mt, uv: Pos2::ZERO, color: edge_col },            // 2
            Vertex { pos: rt, uv: Pos2::ZERO, color: corner_col },          // 3
            Vertex { pos: rm, uv: Pos2::ZERO, color: edge_col },            // 4
            Vertex { pos: rb, uv: Pos2::ZERO, color: corner_col },          // 5
            Vertex { pos: mb, uv: Pos2::ZERO, color: edge_col },            // 6
            Vertex { pos: lb, uv: Pos2::ZERO, color: corner_col },          // 7
            Vertex { pos: lm, uv: Pos2::ZERO, color: edge_col },            // 8
        ],
        indices: vec![
            0, 1, 2,
            0, 2, 3,
            0, 3, 4,
            0, 4, 5,
            0, 5, 6,
            0, 6, 7,
            0, 7, 8,
            0, 8, 1,
        ],
        ..Default::default()
    };
    painter.add(Shape::mesh(mesh));

    let red_color = if dimmed { VU_DIM_RED } else { VU_RED };
    let ink_color = if dimmed {
        Color32::from_rgb(0x16, 0x13, 0x0F)
    } else {
        Color32::from_rgb(0x1B, 0x15, 0x0E)
    };

    // Geometry for scale arc & needle pivot below bottom edge
    let pivot = Pos2::new(glass_rect.center().x, glass_rect.bottom() + 26.0);
    let arc_radius = glass_rect.height() + 4.0;
    let min_deg = -44.0_f32;
    let max_deg = 44.0_f32;
    let zero_t = vu_db_to_t(0.0);

    let deg_to_rad = |deg: f32| (deg - 90.0).to_radians();
    let t_to_deg = |t: f32| min_deg + t.clamp(0.0, 1.0) * (max_deg - min_deg);

    let glass_painter = painter.with_clip_rect(glass_rect);

    // Draw scale arc segments (-20..0 in dark ink, 0..+3 in thick deep red)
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
        let arc_stroke = if is_red {
            stroke(2.8, red_color)
        } else {
            stroke(1.3, ink_color)
        };
        glass_painter.line_segment([p0, p1], arc_stroke);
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
    // - In OUT mode: -20..+3 VU (rests left at -20, deflects right toward 0/+3).
    // - In GR mode: 0 dB rests at the 0 mark, negative GR deflects LEFT toward -10/-20.
    let needle_db = if is_gr_mode {
        vu_db.clamp(-20.0, 0.0)
    } else {
        vu_db.clamp(-20.0, 3.0)
    };
    let needle_deg = t_to_deg(vu_db_to_t(needle_db));
    let needle_ang = deg_to_rad(needle_deg);
    let needle_dir = Vec2::new(needle_ang.cos(), needle_ang.sin());
    let needle_tip = pivot + needle_dir * (arc_radius + 5.5);

    // Soft cast needle shadow on meter dial + sharp black needle
    glass_painter.line_segment(
        [pivot + Vec2::new(2.4, 2.8), needle_tip + Vec2::new(2.4, 2.8)],
        stroke(2.6, Color32::from_black_alpha(if dimmed { 20 } else { 32 })),
    );
    glass_painter.line_segment(
        [pivot + Vec2::new(1.3, 1.6), needle_tip + Vec2::new(1.3, 1.6)],
        stroke(1.8, Color32::from_black_alpha(if dimmed { 35 } else { 58 })),
    );
    glass_painter.line_segment(
        [pivot, needle_tip],
        stroke(1.5, Color32::from_rgb(0x10, 0x10, 0x10)),
    );

    // Pivot cap dome at bottom center edge
    glass_painter.circle_filled(
        Pos2::new(glass_rect.center().x, glass_rect.bottom() + 2.0),
        9.5,
        Color32::from_rgb(0x14, 0x16, 0x19),
    );
    glass_painter.circle_stroke(
        Pos2::new(glass_rect.center().x, glass_rect.bottom() + 2.0),
        9.5,
        stroke(0.9, Color32::from_rgb(0x32, 0x36, 0x3E)),
    );

    // Ultra-thin diagonal glass reflection strip (low opacity)
    let glare_pts = vec![
        Pos2::new(glass_rect.left() + 18.0, glass_rect.top()),
        Pos2::new(glass_rect.left() + 46.0, glass_rect.top()),
        Pos2::new(glass_rect.left() + 14.0, glass_rect.bottom()),
        Pos2::new(glass_rect.left() - 8.0, glass_rect.bottom()),
    ];
    glass_painter.add(Shape::convex_polygon(
        glare_pts,
        Color32::from_white_alpha(if dimmed { 5 } else { 15 }),
        Stroke::NONE,
    ));

    // Inner recessed glass shadow around perimeter
    painter.rect_stroke(
        glass_rect,
        CornerRadius::same(2),
        stroke(1.4, Color32::from_black_alpha(135)),
        StrokeKind::Inside,
    );
}

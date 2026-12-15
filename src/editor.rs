use crate::dsp::ChannelDsp;
use crate::{configure_channel_filters, HiZRescueParams, InstrumentMode};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2,
};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::Arc;

const BG_DARK: Color32 = Color32::from_rgb(16, 18, 23);
const PANEL_BG: Color32 = Color32::from_rgb(24, 27, 35);
const PANEL_BORDER: Color32 = Color32::from_rgb(44, 49, 62);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 150, 168);

const GUITAR_ACCENT: Color32 = Color32::from_rgb(245, 158, 11); // Warm amber
const BASS_ACCENT: Color32 = Color32::from_rgb(6, 182, 212); // Electric cyan

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(720, 420)
}

pub fn create(params: Arc<HiZRescueParams>) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    create_egui_editor(
        egui_state,
        (),
        |ctx, _| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG_DARK;
            visuals.window_fill = BG_DARK;
            ctx.set_visuals(visuals);
        },
        move |ctx, setter, _state| {
            let mode = params.mode.value();
            let accent = match mode {
                InstrumentMode::Guitar => GUITAR_ACCENT,
                InstrumentMode::Bass => BASS_ACCENT,
            };

            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(BG_DARK).inner_margin(16.0))
                .show(ctx, |ui| {
                    // Header bar: Title + Guitar / Bass mode selector
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("HI-Z RESCUE")
                                    .size(20.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                egui::RichText::new("PASSIVE PICKUP & IMPEDANCE RECOVERY")
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            draw_mode_button(
                                ui,
                                setter,
                                &params.mode,
                                InstrumentMode::Bass,
                                "BASS",
                                BASS_ACCENT,
                            );
                            ui.add_space(6.0);
                            draw_mode_button(
                                ui,
                                setter,
                                &params.mode,
                                InstrumentMode::Guitar,
                                "GUITAR",
                                GUITAR_ACCENT,
                            );
                        });
                    });

                    ui.add_space(12.0);

                    // Live EQ / Compensation Curve Display
                    draw_eq_graph(ui, &params, accent);

                    ui.add_space(14.0);

                    // Knob strip
                    egui::Frame::none()
                        .fill(PANEL_BG)
                        .stroke(Stroke::new(1.0, PANEL_BORDER))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(12.0, 14.0))
                        .show(ui, |ui| {
                            ui.columns(7, |cols| {
                                draw_knob(
                                    &mut cols[0],
                                    setter,
                                    &params.amount,
                                    "LOAD COMP",
                                    accent,
                                    false,
                                );
                                draw_knob(
                                    &mut cols[1],
                                    setter,
                                    &params.resonance,
                                    "PICKUP PEAK",
                                    accent,
                                    false,
                                );
                                draw_knob(
                                    &mut cols[2],
                                    setter,
                                    &params.tone_shift,
                                    "PEAK SHIFT",
                                    accent,
                                    true,
                                );
                                draw_knob(
                                    &mut cols[3],
                                    setter,
                                    &params.treble,
                                    "TREBLE / AIR",
                                    accent,
                                    false,
                                );
                                draw_knob(
                                    &mut cols[4],
                                    setter,
                                    &params.exciter,
                                    "EXCITER",
                                    accent,
                                    false,
                                );
                                draw_knob(
                                    &mut cols[5],
                                    setter,
                                    &params.de_hiss,
                                    "DE-HISS",
                                    accent,
                                    false,
                                );
                                draw_knob(
                                    &mut cols[6],
                                    setter,
                                    &params.output_gain,
                                    "OUTPUT",
                                    accent,
                                    true,
                                );
                            });
                        });
                });
        },
    )
}

fn draw_mode_button(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<InstrumentMode>,
    target: InstrumentMode,
    label: &str,
    accent: Color32,
) {
    let active = param.value() == target;
    let fill = if active {
        accent
    } else {
        Color32::from_rgb(30, 34, 44)
    };
    let text_color = if active {
        Color32::from_rgb(15, 17, 22)
    } else {
        TEXT_MUTED
    };
    let stroke = if active {
        Stroke::new(1.0, accent)
    } else {
        Stroke::new(1.0, PANEL_BORDER)
    };

    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(12.5)
            .strong()
            .color(text_color),
    )
    .fill(fill)
    .stroke(stroke)
    .rounding(6.0)
    .min_size(Vec2::new(88.0, 32.0));

    if ui.add(btn).clicked() && !active {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, target);
        setter.end_set_parameter(param);
    }
}

fn draw_eq_graph(ui: &mut egui::Ui, params: &HiZRescueParams, accent: Color32) {
    let desired_size = Vec2::new(ui.available_width(), 155.0);
    let (rect, _response) = ui.allocate_exact_size(desired_size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 8.0, PANEL_BG);
    painter.rect_stroke(rect, 8.0, Stroke::new(1.0, PANEL_BORDER));

    let pad_l = 36.0;
    let pad_r = 14.0;
    let pad_t = 14.0;
    let pad_b = 22.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.min.x + pad_l, rect.min.y + pad_t),
        Pos2::new(rect.max.x - pad_r, rect.max.y - pad_b),
    );

    let min_freq = 25.0_f32;
    let max_freq = 18000.0_f32;
    let min_db = -9.0_f32;
    let max_db = 16.0_f32;

    let freq_to_x = |f: f32| -> f32 {
        let norm = (f.ln() - min_freq.ln()) / (max_freq.ln() - min_freq.ln());
        plot.min.x + norm * plot.width()
    };
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db - min_db) / (max_db - min_db)).clamp(0.0, 1.0);
        plot.max.y - norm * plot.height()
    };

    // Grid lines: dB
    for &(db, label) in &[(-6.0, "-6"), (0.0, "0 dB"), (6.0, "+6"), (12.0, "+12")] {
        let y = db_to_y(db);
        let color = if db == 0.0 {
            Color32::from_rgb(65, 72, 90)
        } else {
            Color32::from_rgb(33, 37, 48)
        };
        painter.line_segment(
            [Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)],
            Stroke::new(1.0, color),
        );
        painter.text(
            Pos2::new(plot.min.x - 6.0, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(9.5),
            TEXT_MUTED,
        );
    }

    // Grid lines: Frequency
    for &(f, label) in &[
        (50.0, "50"),
        (100.0, "100"),
        (250.0, "250"),
        (500.0, "500"),
        (1000.0, "1k"),
        (2000.0, "2k"),
        (5000.0, "5k"),
        (10000.0, "10k"),
    ] {
        let x = freq_to_x(f);
        painter.line_segment(
            [Pos2::new(x, plot.min.y), Pos2::new(x, plot.max.y)],
            Stroke::new(1.0, Color32::from_rgb(33, 37, 48)),
        );
        painter.text(
            Pos2::new(x, plot.max.y + 4.0),
            Align2::CENTER_TOP,
            label,
            FontId::proportional(9.5),
            TEXT_MUTED,
        );
    }

    // Compute exact filter curve using a temporary ChannelDsp
    let sr = 48000.0_f32;
    let mode = params.mode.value();
    let amount = params.amount.value();
    let resonance = params.resonance.value();
    let tone_shift = params.tone_shift.value();
    let treble = params.treble.value();
    let de_hiss = params.de_hiss.value();

    let mut ch = ChannelDsp::default();
    let peak_freq = configure_channel_filters(
        &mut ch,
        sr,
        mode,
        amount,
        resonance,
        tone_shift,
        treble,
        de_hiss,
    );

    let steps = 128;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let f = min_freq * (max_freq / min_freq).powf(t);
        let total_db = ch.input_hpf.magnitude_db(f, sr)
            + ch.body_shelf.magnitude_db(f, sr)
            + ch.resonance_bell.magnitude_db(f, sr)
            + ch.treble_shelf.magnitude_db(f, sr)
            + ch.hiss_lpf.magnitude_db(f, sr);
        points.push(Pos2::new(freq_to_x(f), db_to_y(total_db)));
    }

    // Subtle glow + main curve
    let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45);
    painter.add(egui::Shape::line(points.clone(), Stroke::new(6.0, glow)));
    painter.add(egui::Shape::line(points, Stroke::new(2.2, accent)));

    // Peak frequency badge
    let peak_text = if peak_freq >= 1000.0 {
        format!("Resonance Peak: {:.2} kHz", peak_freq / 1000.0)
    } else {
        format!("Resonance Peak: {:.0} Hz", peak_freq)
    };
    painter.text(
        Pos2::new(plot.max.x - 4.0, plot.min.y + 2.0),
        Align2::RIGHT_TOP,
        peak_text,
        FontId::proportional(10.5),
        accent,
    );
}

fn draw_knob<P: Param>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &P,
    label: &str,
    accent: Color32,
    bipolar: bool,
) {
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(10.5)
                .strong()
                .color(TEXT_MUTED),
        );
        ui.add_space(4.0);

        let knob_size = 56.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::splat(knob_size), Sense::click_and_drag());

        if response.double_clicked() {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, param.default_normalized_value());
            setter.end_set_parameter(param);
        } else if response.drag_started() {
            setter.begin_set_parameter(param);
        }

        if response.dragged() {
            let sensitivity = if ui.input(|i| i.modifiers.shift) {
                0.0015
            } else {
                0.0045
            };
            let delta = -response.drag_delta().y * sensitivity;
            let current = param.unmodulated_normalized_value();
            setter.set_parameter_normalized(param, (current + delta).clamp(0.0, 1.0));
        }

        if response.drag_stopped() {
            setter.end_set_parameter(param);
        }

        let norm = param.modulated_normalized_value().clamp(0.0, 1.0);
        let painter = ui.painter_at(rect);
        let center = rect.center();
        let radius = knob_size * 0.42;

        // Angles: 225 deg (bottom-left) to -45 deg (bottom-right), sweeping clockwise in screen coords
        let start_angle = 135.0_f32.to_radians();
        let total_sweep = 270.0_f32.to_radians();

        let point_at = |angle: f32, r: f32| -> Pos2 {
            Pos2::new(center.x + r * angle.cos(), center.y + r * angle.sin())
        };

        // Background track arc
        let track_pts: Vec<Pos2> = (0..=36)
            .map(|i| {
                let a = start_angle + total_sweep * (i as f32 / 36.0);
                point_at(a, radius)
            })
            .collect();
        painter.add(egui::Shape::line(
            track_pts,
            Stroke::new(3.5, Color32::from_rgb(42, 47, 60)),
        ));

        // Active value arc
        let (arc_start, arc_end) = if bipolar {
            let mid = 0.5_f32;
            if norm >= mid {
                (mid, norm)
            } else {
                (norm, mid)
            }
        } else {
            (0.0, norm)
        };

        if (arc_end - arc_start).abs() > 0.003 {
            let segs = ((arc_end - arc_start) * 36.0).ceil().max(2.0) as usize;
            let active_pts: Vec<Pos2> = (0..=segs)
                .map(|i| {
                    let t = arc_start + (arc_end - arc_start) * (i as f32 / segs as f32);
                    let a = start_angle + total_sweep * t;
                    point_at(a, radius)
                })
                .collect();
            painter.add(egui::Shape::line(active_pts, Stroke::new(3.5, accent)));
        }

        // Inner knob cap
        let cap_r = radius * 0.72;
        let cap_fill = if response.hovered() || response.dragged() {
            Color32::from_rgb(38, 43, 55)
        } else {
            Color32::from_rgb(29, 33, 43)
        };
        painter.circle_filled(center, cap_r, cap_fill);
        painter.circle_stroke(center, cap_r, Stroke::new(1.0, Color32::from_rgb(58, 65, 82)));

        // Pointer line
        let pointer_angle = start_angle + total_sweep * norm;
        let p_inner = point_at(pointer_angle, cap_r * 0.28);
        let p_outer = point_at(pointer_angle, cap_r * 0.85);
        painter.line_segment([p_inner, p_outer], Stroke::new(2.2, TEXT_PRIMARY));

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(param.to_string())
                .size(11.0)
                .color(TEXT_PRIMARY),
        );
    });
                          }

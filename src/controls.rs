//! UI layout edits parameters only. Navigation runs once per content frame,
//! after the host has routed canvas input separately from egui widgets.

use crate::{
    palette::{MAX_STOPS, Palette},
    settings::{MAX_ITERATIONS, Settings},
    view::View,
};
use wgame_egui::egui::{self, Color32};

pub struct Controls {
    pub expanded: bool,
    pub progress: String,
    pub canvas_height: u32,
    view_editor: ViewEditor,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            expanded: true,
            progress: String::new(),
            canvas_height: 800,
            view_editor: ViewEditor::default(),
        }
    }
}

impl Controls {
    /// Call at the end of layout, when the focused widget is known. Only the
    /// first pass has input events; later layout passes must not toggle again.
    pub fn handle_shortcut(&mut self, context: &egui::Context) {
        if context.current_pass_index() != 0 {
            return;
        }
        let editing_text = context
            .memory(|memory| memory.focused())
            .is_some_and(|id| egui::TextEdit::load_state(context, id).is_some());
        if editing_text {
            return;
        }
        let toggle = context.input(|input| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key {
                    key: egui::Key::P,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !modifiers.ctrl && !modifiers.alt && !modifiers.command)
            })
        });
        if toggle {
            self.expanded = !self.expanded;
            context.request_repaint();
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, view: &mut View, settings: &mut Settings) {
        if !self.expanded {
            return;
        }
        let before = (view.clone(), settings.clone());
        egui::Panel::left("controls")
            .default_size(320.0)
            .min_size(280.0)
            .max_size(480.0)
            .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Mandelbrot");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Hide <").on_hover_text("Hide controls (P)").clicked() {
                        self.expanded = false;
                        ui.ctx().request_repaint();
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                rendering_controls(ui, settings);
                quality_controls(ui, &mut settings.quality);
                ui.small(&self.progress);
                ui.add_space(12.0);
                self.view_editor.show(ui, view, self.canvas_height, 3_u32.pow(settings.quality.max_lod.max(0) as u32));
                ui.add_space(12.0);
                palette_editor(ui, &mut settings.palette);
                ui.add_space(12.0);
                ui.separator();
                ui.small("Drag the canvas to pan. Scroll to zoom.\nP hides or shows controls.\nR / Home resets the view when the canvas is focused.");
            });
            });
        if *view != before.0 || *settings != before.1 {
            // Preview and numeric labels can precede the editor that changed
            // their values. Refresh them once even when input immediately stops.
            ui.ctx().request_repaint();
        }
    }
}

fn rendering_controls(ui: &mut egui::Ui, settings: &mut Settings) {
    ui.strong("Rendering");
    ui.horizontal(|ui| {
        ui.label("Arithmetic");
        egui::ComboBox::from_id_salt("arithmetic")
            .selected_text(settings.arithmetic.label())
            .show_ui(ui, |ui| {
                use crate::settings::Arithmetic;
                for mode in [
                    Arithmetic::Auto,
                    Arithmetic::Direct,
                    Arithmetic::Perturbation,
                ] {
                    ui.selectable_value(&mut settings.arithmetic, mode, mode.label());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Max depth")
            .on_hover_text("Maximum iterations per sample");
        ui.add(
            egui::DragValue::new(&mut settings.max_iterations)
                .range(1..=MAX_ITERATIONS)
                .speed(16),
        );
    });
    ui.horizontal(|ui| {
        ui.label("Interior color")
            .on_hover_text("Points that have not escaped at the current depth");
        ui.color_edit_button_srgb(&mut settings.interior);
    });
}

fn quality_controls(ui: &mut egui::Ui, quality: &mut crate::progressive::Quality) {
    use crate::progressive::{MAX_LOD, MIN_LOD, label};
    ui.add_space(8.0);
    ui.strong("Progressive rendering");
    ui.horizontal(|ui| {
        ui.label("First LoD");
        ui.add(egui::DragValue::new(&mut quality.min_lod).range(MIN_LOD..=quality.max_lod));
        ui.label(label(quality.min_lod));
    });
    ui.horizontal(|ui| {
        ui.label("Last LoD");
        ui.add(egui::DragValue::new(&mut quality.max_lod).range(quality.min_lod..=MAX_LOD));
        ui.label(label(quality.max_lod));
    });
    ui.horizontal(|ui| {
        ui.label("Batch budget")
            .on_hover_text("Adaptive submission-to-completion target, not a hard deadline");
        ui.add(
            egui::DragValue::new(&mut quality.budget_ms)
                .range(1.0..=16.0)
                .speed(0.25)
                .suffix(" ms"),
        );
    });
    *quality = quality.normalized();
}

#[derive(Default)]
struct ViewEditor {
    snapshot: Option<View>,
    fields: [String; 3],
    original: [String; 3],
    editing: [bool; 3],
    dirty: [bool; 3],
    error: Option<String>,
}

impl ViewEditor {
    fn show(&mut self, ui: &mut egui::Ui, view: &mut View, height: u32, samples: u32) {
        if self.snapshot.as_ref() != Some(view) {
            for field in 0..3 {
                if !self.editing[field] {
                    self.fields[field] = coordinate_preview(view, field);
                    self.original[field] = self.fields[field].clone();
                }
            }
            self.snapshot = Some(view.clone());
            self.error = None;
        }
        ui.strong("View");
        egui::Grid::new("coordinates")
            .num_columns(2)
            .show(ui, |ui| {
                for (field, label) in ["Center · real", "Center · imaginary", "Vertical span"]
                    .into_iter()
                    .enumerate()
                {
                    ui.label(label);
                    let id = ui.make_persistent_id(("coordinate", field));
                    if ui.memory(|memory| memory.has_focus(id)) && !self.editing[field] {
                        self.begin_edit(view, field);
                    }
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.fields[field])
                            .id(id)
                            .desired_width(120.0)
                            .char_limit(20_000),
                    );
                    if response.gained_focus() && !self.editing[field] {
                        // A click initially hits the compact preview. Expand it
                        // once, but preserve text explicitly entered in that same
                        // input batch (e.g. click/select-all/paste).
                        if !response.changed() {
                            self.begin_edit(view, field);
                        } else {
                            self.editing[field] = true;
                        }
                        ui.ctx().request_repaint();
                    }
                    self.dirty[field] |= response.changed();
                    if response.lost_focus() && self.editing[field] {
                        // Focus/blur alone must never parse a rounded preview or
                        // re-import a generated decimal and inflate precision.
                        let result =
                            if self.dirty[field] && self.fields[field] != self.original[field] {
                                view.edit(field, &self.fields[field], height.max(1), samples)
                            } else {
                                Ok(())
                            };
                        self.editing[field] = false;
                        self.dirty[field] = false;
                        match result {
                            Ok(()) => {
                                self.snapshot = Some(view.clone());
                                self.fields[field] = coordinate_preview(view, field);
                                self.original[field] = self.fields[field].clone();
                                self.error = None;
                            }
                            Err(error) => self.error = Some(error.to_string()),
                        }
                        ui.ctx().request_repaint();
                    }
                    ui.end_row();
                }
            });
        ui.small(format!(
            "{}-bit camera · Enter applies edits",
            view.precision()
        ));
        ui.small("Compact coordinates · focus for full precision.");
        if let Some(error) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        if ui.button("Reset view").clicked() {
            *view = View::default();
            *self = Self::default();
        }
    }

    fn begin_edit(&mut self, view: &View, field: usize) {
        self.fields[field] = fractals::camera::format_decimal(coordinate(view, field));
        self.original[field] = self.fields[field].clone();
        self.editing[field] = true;
        self.dirty[field] = false;
    }
}

fn coordinate(view: &View, field: usize) -> &fractals::camera::Float {
    [&view.center().re, &view.center().im, view.vertical_span()][field]
}

/// Bound both conversion and text layout during navigation, preserving the
/// exponent for spans below f64 range. Only an explicit edit can change a view.
fn coordinate_preview(view: &View, field: usize) -> String {
    let value = coordinate(view, field).clone().with_precision(64).value();
    format!("{:e}", value.with_base_and_precision::<10>(18).value())
}

fn palette_editor(ui: &mut egui::Ui, palette: &mut Palette) {
    ui.strong("Palette");
    gradient_preview(ui, palette);
    ui.horizontal(|ui| {
        ui.label("Colors");
        let mut count = palette.stops().len();
        if ui
            .add(egui::DragValue::new(&mut count).range(2..=MAX_STOPS))
            .changed()
        {
            palette.set_count(count);
        }
        if ui
            .add_enabled(count < MAX_STOPS, egui::Button::new("+ Add"))
            .clicked()
        {
            palette.add();
        }
        if ui.button("Reset").clicked() {
            *palette = Palette::default();
        }
    });
    ui.checkbox(&mut palette.repeat, "Repeat gradient")
        .on_hover_text(
            "Repeat between the first and last stop; otherwise hold the endpoint colors",
        );
    ui.small("Positions are smooth iteration steps.");
    let mut remove = None;
    egui::Grid::new("palette-stops")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.label("Step");
            ui.label("Color");
            ui.label("");
            ui.end_row();
            for index in 0..palette.stops().len() {
                let stop = palette.stops()[index];
                let mut position = stop.position;
                let mut color = stop.color;
                ui.push_id((stop.id, "position"), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut position)
                            .range(palette.position_range(index))
                            .speed(0.1)
                            .max_decimals(2),
                    )
                    .on_hover_text("Positions stay ordered; equal positions create a hard edge");
                });
                ui.push_id((stop.id, "color"), |ui| {
                    ui.color_edit_button_srgb(&mut color)
                });
                if ui
                    .push_id((stop.id, "remove"), |ui| {
                        ui.add_enabled(palette.stops().len() > 2, egui::Button::new("Remove"))
                            .clicked()
                    })
                    .inner
                {
                    remove = Some(index);
                }
                palette.edit(index, position, color);
                ui.end_row();
            }
        });
    if let Some(index) = remove {
        palette.remove(index);
    }
}

fn gradient_preview(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::hover());
    let first = palette.stops()[0].position;
    let last = palette.stops()[palette.stops().len() - 1].position;
    // Sampling also displays equal-position stops and degenerate ranges without
    // dividing by a zero-width gradient segment.
    let mut mesh = egui::Mesh::default();
    for index in 0..=128 {
        let t = index as f32 / 128.0;
        let [r, g, b] = palette
            .sample_clamped(first + t * (last - first))
            .map(|c| (255.0 * c).round() as u8);
        let x = egui::lerp(rect.x_range(), t);
        mesh.colored_vertex(egui::pos2(x, rect.top()), Color32::from_rgb(r, g, b));
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), Color32::from_rgb(r, g, b));
        if index > 0 {
            let i = index * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i, i - 1, i + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.horizontal(|ui| {
        ui.small(format!("{first}"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(format!("{last}"));
        });
    });
}

#[cfg(test)]
mod tests;

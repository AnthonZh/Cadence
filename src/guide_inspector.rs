//! Inspector controls for the selected formation guide.

use super::*;
use inspector::{form_grid, point_row, yard_drag};

#[derive(Clone, Copy)]
pub enum GuideCommand {
    Delete,
    Project,
    CompassMatch,
    Transform { mirror_x: bool, mirror_y: bool },
    OffsetCopy,
    ConvertToSpline,
    Split,
    JoinNearest,
    SavePrefab,
    InsertPrefab,
}

impl DrillApp {
    pub(super) fn guide_controls(
        &mut self,
        ui: &mut egui::Ui,
        guide: &mut FormationGuide,
    ) -> Option<GuideCommand> {
        let mut command = None;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(guide.kind.label());
            if ui.button("Delete Guide").clicked() {
                command = Some(GuideCommand::Delete);
            }
        });
        form_grid("guide_grid").show(ui, |ui| {
            shape_rows(ui, &mut guide.kind);
            spot_rows(ui, guide);
        });

        ui.horizontal(|ui| {
            let has_selection = !self.selected.is_empty();
            if ui
                .add_enabled(has_selection, egui::Button::new("Project"))
                .on_hover_text("Place selected performers uniformly on the configured guide spots")
                .clicked()
            {
                command = Some(GuideCommand::Project);
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Compass Match"))
                .on_hover_text("Match selected performers to guide spots with minimum total travel")
                .clicked()
            {
                command = Some(GuideCommand::CompassMatch);
            }
        });
        ui.separator();
        self.guide_transform_rows(ui);

        let mirror = |mirror_x, mirror_y| GuideCommand::Transform { mirror_x, mirror_y };
        let transform_buttons = [
            ("Apply Transform", mirror(false, false)),
            ("Mirror X", mirror(true, false)),
            ("Mirror Y", mirror(false, true)),
            ("Offset Copy", GuideCommand::OffsetCopy),
        ];
        let path_buttons = [
            ("Convert to Spline", GuideCommand::ConvertToSpline),
            ("Split Path", GuideCommand::Split),
            ("Join Nearest", GuideCommand::JoinNearest),
        ];
        let prefab_buttons = [
            ("Save Prefab", GuideCommand::SavePrefab),
            ("Insert Prefab", GuideCommand::InsertPrefab),
        ];
        for buttons in [&transform_buttons[..], &path_buttons, &prefab_buttons] {
            ui.horizontal_wrapped(|ui| {
                for (label, button_command) in buttons {
                    if ui.button(*label).clicked() {
                        command = Some(*button_command);
                    }
                }
            });
        }
        command
    }

    fn guide_transform_rows(&mut self, ui: &mut egui::Ui) {
        form_grid("guide_transform_grid")
            .num_columns(4)
            .show(ui, |ui| {
                ui.label("Offset X / Y");
                for offset in [
                    &mut self.guide_offset_x_yards,
                    &mut self.guide_offset_y_yards,
                ] {
                    ui.add(egui::DragValue::new(offset).speed(0.25).suffix(" yd"));
                }
                ui.end_row();

                ui.label("Rotate / scale");
                ui.add(
                    egui::DragValue::new(&mut self.guide_rotation_degrees)
                        .speed(1.0)
                        .suffix("°"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.guide_scale)
                        .speed(0.05)
                        .range(0.05..=20.0),
                );
                ui.end_row();
            });
    }

    pub(super) fn run_guide_command(&mut self, command: GuideCommand) {
        match command {
            GuideCommand::Delete => self.delete_selected_guide(),
            GuideCommand::Project => self.project_selected_to_guide(),
            GuideCommand::CompassMatch => self.distribute_selected_on_guide(),
            GuideCommand::Transform { mirror_x, mirror_y } => {
                self.apply_selected_guide_transform(mirror_x, mirror_y);
            }
            GuideCommand::OffsetCopy => self.duplicate_selected_guide(),
            GuideCommand::ConvertToSpline => self.convert_selected_guide_to_spline(),
            GuideCommand::Split => self.split_selected_guide(),
            GuideCommand::JoinNearest => self.join_selected_to_nearest(),
            GuideCommand::SavePrefab => self.save_selected_prefab(),
            GuideCommand::InsertPrefab => self.insert_saved_prefab(),
        }
    }

    fn delete_selected_guide(&mut self) {
        let Some(id) = self.selected_guide else {
            return;
        };
        self.snapshot();
        self.current_set_mut().guides.retain(|guide| guide.id != id);
        self.selected_guide = None;
        self.status = "Deleted formation guide".into();
    }
}

fn count_drag(ui: &mut egui::Ui, count: &mut usize, range: std::ops::RangeInclusive<usize>) {
    ui.add(egui::DragValue::new(count).range(range));
}

fn angle_drag(ui: &mut egui::Ui, degrees: &mut f32, name: &str) {
    ui.add(egui::DragValue::new(degrees).suffix(format!("° {name}")));
}

/// Adds the rows that describe the shape itself.
fn shape_rows(ui: &mut egui::Ui, kind: &mut GuideKind) {
    match kind {
        GuideKind::Line { start, end } => {
            point_row(ui, "Start X / Y (yd)", start);
            point_row(ui, "End X / Y (yd)", end);
        }
        GuideKind::Circle { center, radius } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Radius (yd)");
            yard_drag(ui, radius, field::LENGTH_YARDS);
            *radius = (*radius).max(0.25);
            ui.end_row();
        }
        GuideKind::Spline {
            start,
            control_1,
            control_2,
            end,
        } => {
            point_row(ui, "Start X / Y (yd)", start);
            point_row(ui, "Control 1 X / Y", control_1);
            point_row(ui, "Control 2 X / Y", control_2);
            point_row(ui, "End X / Y (yd)", end);
        }
        GuideKind::Arc {
            center,
            radius,
            start_degrees,
            sweep_degrees,
        } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Radius / angles");
            yard_drag(ui, radius, field::LENGTH_YARDS);
            angle_drag(ui, start_degrees, "start");
            angle_drag(ui, sweep_degrees, "sweep");
            ui.end_row();
        }
        GuideKind::ThreePointArc {
            start,
            through,
            end,
        } => {
            point_row(ui, "Start X / Y (yd)", start);
            point_row(ui, "Through X / Y", through);
            point_row(ui, "End X / Y (yd)", end);
        }
        GuideKind::Block {
            center,
            width,
            height,
            rows,
            columns,
            stagger,
            rotation_degrees,
        } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Width / height");
            yard_drag(ui, width, field::LENGTH_YARDS);
            yard_drag(ui, height, field::WIDTH_YARDS);
            ui.end_row();
            ui.label("Rows / columns");
            count_drag(ui, rows, 1..=64);
            count_drag(ui, columns, 1..=64);
            ui.end_row();
            ui.label("Block options");
            ui.checkbox(stagger, "Stagger rows");
            angle_drag(ui, rotation_degrees, "rotate");
            ui.end_row();
        }
        GuideKind::Polygon {
            center,
            radius,
            sides,
            rotation_degrees,
            filled,
        } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Radius / sides");
            yard_drag(ui, radius, field::LENGTH_YARDS);
            count_drag(ui, sides, 3..=32);
            ui.end_row();
            ui.label("Polygon options");
            ui.checkbox(filled, "Filled");
            angle_drag(ui, rotation_degrees, "rotate");
            ui.end_row();
        }
        GuideKind::Spiral {
            center,
            start_radius,
            end_radius,
            turns,
            rotation_degrees,
        } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Start / end radius");
            yard_drag(ui, start_radius, field::LENGTH_YARDS);
            yard_drag(ui, end_radius, field::LENGTH_YARDS);
            ui.end_row();
            ui.label("Turns / rotation");
            ui.add(egui::DragValue::new(turns).range(-12.0..=12.0));
            angle_drag(ui, rotation_degrees, "rotate");
            ui.end_row();
        }
        GuideKind::Polyline { points, closed } | GuideKind::ImportedPath { points, closed } => {
            polyline_rows(ui, points, closed);
        }
        GuideKind::Fan {
            pivot,
            radius,
            start_degrees,
            sweep_degrees,
            rays,
            spots_per_ray,
        } => {
            point_row(ui, "Pivot X / Y (yd)", pivot);
            ui.label("Radius / angles");
            yard_drag(ui, radius, field::LENGTH_YARDS);
            angle_drag(ui, start_degrees, "start");
            angle_drag(ui, sweep_degrees, "sweep");
            ui.end_row();
            ui.label("Rays / spots per ray");
            count_drag(ui, rays, 1..=64);
            count_drag(ui, spots_per_ray, 1..=64);
            ui.end_row();
        }
        GuideKind::Concentric {
            center,
            start_radius,
            ring_spacing,
            rings,
            spots_per_ring,
        } => {
            point_row(ui, "Center X / Y (yd)", center);
            ui.label("Start / ring spacing");
            yard_drag(ui, start_radius, field::LENGTH_YARDS);
            yard_drag(ui, ring_spacing, field::LENGTH_YARDS);
            ui.end_row();
            ui.label("Rings / spots per ring");
            count_drag(ui, rings, 1..=32);
            count_drag(ui, spots_per_ring, 1..=128);
            ui.end_row();
        }
        GuideKind::Chevron { left, pivot, right } => {
            point_row(ui, "Left X / Y", left);
            point_row(ui, "Pivot X / Y", pivot);
            point_row(ui, "Right X / Y", right);
        }
        GuideKind::Text {
            origin,
            text,
            cell_size,
        } => {
            point_row(ui, "Origin X / Y (yd)", origin);
            ui.label("Text / cell size");
            ui.text_edit_singleline(text);
            yard_drag(ui, cell_size, 10.0);
            ui.end_row();
        }
    }
}

fn polyline_rows(ui: &mut egui::Ui, points: &mut Vec<Point>, closed: &mut bool) {
    let mut point_count = points.len().max(2);
    ui.label("Point count / closed");
    if ui
        .add(egui::DragValue::new(&mut point_count).range(2..=64))
        .changed()
    {
        // New points start on top of the last one.
        let last = points.last().copied().unwrap_or_default();
        points.resize(point_count, last);
    }
    ui.checkbox(closed, "Closed");
    ui.end_row();
    for (index, point) in points.iter_mut().enumerate() {
        point_row(ui, &format!("Point {} X / Y", index + 1), point);
    }
}

/// Adds the rows that control how performer spots fill the guide.
fn spot_rows(ui: &mut egui::Ui, guide: &mut FormationGuide) {
    if guide.uses_spot_count() {
        ui.label("Spot count");
        ui.add(
            egui::DragValue::new(&mut guide.spot_count)
                .speed(1)
                .range(1..=256),
        );
    } else {
        ui.label("Generated spots");
        ui.label(guide.spots().len().to_string());
    }
    ui.end_row();

    ui.label("Dot spacing");
    ui.checkbox(&mut guide.fill_guide, "Fill guide");
    ui.add_enabled(
        !guide.fill_guide,
        egui::DragValue::new(&mut guide.spacing_steps)
            .speed(0.1)
            .range(0.25..=32.0)
            .suffix(" st"),
    )
    .on_hover_text("Turn off Fill guide to use this exact step interval");
    ui.end_row();

    ui.label("Actual interval");
    ui.label(format!("{:.2} st", guide.average_interval()));
    ui.end_row();

    ui.label("Spot order");
    ui.checkbox(&mut guide.reverse_spots, "Reverse");
    ui.end_row();
}

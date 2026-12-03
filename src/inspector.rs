use super::*;
use guide_inspector::GuideCommand;

const INSTRUMENTS: &[&str] = &[
    "Piccolo",
    "Flute",
    "Clarinet",
    "Bass Clarinet",
    "Alto Saxophone",
    "Tenor Saxophone",
    "Baritone Saxophone",
    "Trumpet",
    "Mellophone",
    "Trombone",
    "Baritone",
    "Euphonium",
    "Tuba",
    "Sousaphone",
    "Snare Drum",
    "Tenor Drums",
    "Bass Drum",
    "Cymbals",
    "Front Ensemble",
    "Color Guard",
    "Drum Major",
];
const SMALLEST_SUBSET_OFFSET: f32 = 0.125;

/// A performer position written as offsets from a yard line and a hash or sideline.
#[derive(Clone, Copy, PartialEq)]
pub struct ReferenceEditor {
    performer_id: u32,
    source_point: Point,
    x_reference_yards: f32,
    x_offset_steps: f32,
    y_reference: field::VerticalReference,
    y_offset_steps: f32,
}

impl ReferenceEditor {
    fn from_point(performer_id: u32, point: Point) -> Self {
        let x_reference_yards = field::nearest_yard_line(point.x);
        let y_reference = field::nearest_vertical_reference(point.y);
        Self {
            performer_id,
            source_point: point,
            x_reference_yards,
            x_offset_steps: point.x - field::yards_to_steps(x_reference_yards),
            y_reference,
            y_offset_steps: point.y - field::yards_to_steps(y_reference.yards()),
        }
    }

    fn point(self) -> Point {
        Point::new(
            field::yards_to_steps(self.x_reference_yards) + self.x_offset_steps,
            field::yards_to_steps(self.y_reference.yards()) + self.y_offset_steps,
        )
    }
}

/// Values the inspector edits. Changes are applied after the window is drawn.
#[derive(Clone)]
struct InspectorValues {
    /// Missing on the last set, which has no transition.
    transition_counts: Option<u32>,
    subset: Option<Subset>,
    performer: Option<PerformerValues>,
    axis: Option<SymmetryAxis>,
    guide: Option<FormationGuide>,
}

#[derive(Clone)]
struct PerformerValues {
    id: u32,
    label: String,
    position: Option<Point>,
    reference: Option<ReferenceEditor>,
}

enum InspectorCommand {
    AssignInstrument(&'static str),
    DeleteAxis,
    Guide(GuideCommand),
}

impl DrillApp {
    fn selected_coordinate(&self) -> String {
        let Some(id) = self.selected.first() else {
            return "No selection".into();
        };
        let Some(point) = self.editable_position(*id) else {
            return "No position".into();
        };
        format!(
            "X {:.2} yd / Y {:.2} yd",
            field::steps_to_yards(point.x),
            field::steps_to_yards(point.y)
        )
    }

    fn selected_drill_terms(&self) -> String {
        let Some(id) = self.selected.first() else {
            return "No selection".into();
        };
        let Some(point) = self.editable_position(*id) else {
            return "No position".into();
        };
        let coordinate = field::DrillCoordinate::new(point.x, point.y);
        let yard_line = coordinate.yard_line;
        let horizontal = match coordinate.yard_line_offset() {
            Some((steps, direction)) => format!("{steps:.1} {direction} {yard_line:.0} yd"),
            None => format!("on {yard_line:.0} yd"),
        };
        let vertical = coordinate.vertical_description(1);
        format!("Side {} / {horizontal} / {vertical}", coordinate.side)
    }

    fn selected_instrument(&self) -> String {
        let mut instruments = self
            .selected
            .iter()
            .filter_map(|id| self.show.performer(*id))
            .map(|performer| performer.section.as_str());
        let Some(first) = instruments.next() else {
            return "No selection".into();
        };
        if instruments.all(|instrument| instrument == first) {
            first.into()
        } else {
            "Mixed".into()
        }
    }

    /// Keeps the chosen references until the performer moves some other way.
    fn sync_reference_editor(&mut self) -> Option<ReferenceEditor> {
        if self.selected.len() != 1 {
            self.reference_editor = None;
            return None;
        }
        let id = *self.selected.first()?;
        let point = self.editable_position(id)?;
        let is_current = self
            .reference_editor
            .is_some_and(|editor| editor.performer_id == id && editor.source_point == point);
        if !is_current {
            self.reference_editor = Some(ReferenceEditor::from_point(id, point));
        }
        self.reference_editor
    }

    fn inspector_values(&mut self) -> InspectorValues {
        let reference = self.sync_reference_editor();
        let performer = if self.selected.len() == 1 {
            self.selected
                .first()
                .and_then(|id| self.show.performer(*id))
                .map(|performer| PerformerValues {
                    id: performer.id,
                    label: performer.label.clone(),
                    position: self.editable_position(performer.id),
                    reference,
                })
        } else {
            None
        };
        InspectorValues {
            transition_counts: self
                .has_next_set()
                .then_some(self.current_set().counts_to_next),
            subset: self.active_subset().cloned(),
            performer,
            axis: self.selected_symmetry_axis(),
            guide: self.selected_guide(),
        }
    }

    pub(super) fn inspector_palette(&mut self, ctx: &egui::Context) {
        if !self.show_inspector {
            return;
        }
        let original = self.inspector_values();
        let mut edited = original.clone();
        let mut command = None;
        let bounds = self.palette_bounds(ctx);
        egui::Window::new("Performer / Set Inspector")
            .constrain_to(bounds)
            .default_pos([
                bounds.right() - theme::PANEL_WIDTH - theme::PALETTE_RIGHT_GAP,
                theme::MENU_HEIGHT
                    + theme::TOOLBAR_HEIGHT
                    + theme::OPTIONS_HEIGHT
                    + theme::PALETTE_TOP_GAP,
            ])
            .default_size([theme::PANEL_WIDTH, theme::PANEL_HEIGHT])
            .frame(theme::palette_frame())
            .title_bar(false)
            .drag_area(egui::WindowDrag::Anywhere)
            .resizable(true)
            .vscroll(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if palettes::palette_title(ui, "Performer / Set Inspector") {
                    self.show_inspector = false;
                }
                form_grid("inspector_grid").show(ui, |ui| {
                    self.set_rows(ui, &mut edited);
                    self.selection_rows(ui);
                    if let Some(instrument) = self.instrument_row(ui) {
                        command = Some(InspectorCommand::AssignInstrument(instrument));
                    }
                    if let Some(performer) = &mut edited.performer {
                        performer_rows(ui, performer);
                    }
                });
                if let Some(axis) = &mut edited.axis
                    && symmetry_axis_controls(ui, axis)
                {
                    command = Some(InspectorCommand::DeleteAxis);
                }
                if let Some(guide) = &mut edited.guide
                    && let Some(guide_command) = self.guide_controls(ui, guide)
                {
                    command = Some(InspectorCommand::Guide(guide_command));
                }
            });

        self.apply_inspector_edits(original, edited);
        match command {
            Some(InspectorCommand::AssignInstrument(instrument)) => {
                self.assign_instrument(instrument);
            }
            Some(InspectorCommand::DeleteAxis) => self.delete_selected_axis(),
            Some(InspectorCommand::Guide(command)) => self.run_guide_command(command),
            None => {}
        }
    }

    fn set_rows(&self, ui: &mut egui::Ui, values: &mut InspectorValues) {
        ui.label("Set");
        ui.label(format!("{} / {}", self.current + 1, self.show.sets.len()));
        ui.end_row();

        ui.label("Counts to next");
        if let Some(counts) = &mut values.transition_counts {
            // The transition must stay longer than its last subset.
            let minimum = self
                .current_set()
                .subsets
                .iter()
                .map(|subset| subset.offset_count.floor() as u32 + 1)
                .max()
                .unwrap_or(1);
            ui.add(egui::DragValue::new(counts).speed(1).range(minimum..=1024))
                .on_hover_text("Length of this set-to-set transition");
        } else {
            ui.label("—");
        }
        ui.end_row();

        ui.label("Count");
        ui.label(format!(
            "{:.2} / {}",
            self.playhead,
            self.show.total_counts()
        ));
        ui.end_row();

        if let Some(subset) = &mut values.subset {
            let maximum = self.current_set().counts_to_next as f32 - SMALLEST_SUBSET_OFFSET;
            ui.label("Subset");
            ui.text_edit_singleline(&mut subset.name);
            ui.add(
                egui::DragValue::new(&mut subset.offset_count)
                    .speed(0.125)
                    .range(SMALLEST_SUBSET_OFFSET..=maximum.max(SMALLEST_SUBSET_OFFSET))
                    .fixed_decimals(3),
            );
            ui.end_row();
        }
    }

    fn selection_rows(&mut self, ui: &mut egui::Ui) {
        ui.label("Selected");
        ui.label(self.selected.len().to_string());
        ui.end_row();

        ui.label("Coordinate");
        ui.label(self.selected_coordinate());
        ui.end_row();

        ui.label("Drill terms");
        ui.label(self.selected_drill_terms());
        ui.end_row();

        ui.label("Nudge steps");
        ui.add(
            egui::DragValue::new(&mut self.nudge_steps)
                .speed(0.1)
                .range(0.1..=16.0)
                .suffix(" st"),
        );
        ui.end_row();

        ui.label("Grid snap");
        ui.checkbox(&mut self.snap_to_grid, "Enabled");
        ui.add(
            egui::DragValue::new(&mut self.grid_snap_steps)
                .speed(0.125)
                .range(0.125..=8.0)
                .suffix(" st"),
        );
        ui.end_row();
    }

    fn instrument_row(&self, ui: &mut egui::Ui) -> Option<&'static str> {
        let current = self.selected_instrument();
        let mut chosen = None;
        ui.label("Instrument");
        ui.add_enabled_ui(!self.selected.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("selected_instrument")
                .selected_text(&current)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for instrument in INSTRUMENTS {
                        let hint = format!(
                            "Set instrument and relabel {} selected performer(s)",
                            self.selected.len()
                        );
                        if ui
                            .selectable_label(current == *instrument, *instrument)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            chosen = Some(*instrument);
                            ui.close();
                        }
                    }
                });
        });
        ui.end_row();
        chosen
    }

    fn apply_inspector_edits(&mut self, original: InspectorValues, edited: InspectorValues) {
        if let (Some(before), Some(after)) = (original.performer, edited.performer) {
            self.apply_performer_edit(before, after);
        }
        if edited.axis != original.axis
            && let Some(axis) = edited.axis
        {
            self.snapshot();
            if let Some(saved) = self.current_set_mut().symmetry_axis_mut(axis.id) {
                *saved = axis;
            }
        }
        if edited.transition_counts != original.transition_counts
            && let Some(counts) = edited.transition_counts
        {
            self.resize_transition(counts);
        }
        if edited.subset != original.subset
            && let Some(subset) = edited.subset
        {
            self.save_subset(subset);
        }
        if edited.guide != original.guide
            && let Some(guide) = edited.guide
        {
            self.snapshot();
            self.save_guide(guide);
        }
    }

    fn apply_performer_edit(&mut self, before: PerformerValues, after: PerformerValues) {
        if after.label != before.label {
            self.snapshot();
            if let Some(performer) = self.show.performer_mut(after.id) {
                performer.label = after.label;
            }
        }
        if after.position != before.position
            && let Some(point) = after.position
        {
            self.snapshot();
            self.set_editable_position(after.id, point);
        }
        if after.reference != before.reference
            && let Some(mut reference) = after.reference
        {
            let point = reference.point().clamped_to_field();
            self.snapshot();
            self.set_editable_position(after.id, point);
            reference.source_point = point;
            self.reference_editor = Some(reference);
            self.status = "Positioned performer from field references".into();
        }
    }

    /// Changes the transition length and scales individual move timing to match.
    fn resize_transition(&mut self, counts: u32) {
        self.snapshot();
        let set = self.current_set_mut();
        let timing_ratio = counts as f32 / set.counts_to_next as f32;
        for timing in set.timing.values_mut() {
            timing.delay *= timing_ratio;
            timing.move_counts *= timing_ratio;
        }
        set.counts_to_next = counts;

        let transition_end = self.show.set_start(self.current) + counts as f32;
        if self.playhead > transition_end {
            self.playhead = transition_end;
            self.follow_playhead();
        }
        self.status = format!("Set {}: {counts} counts", self.current + 1);
    }

    fn save_subset(&mut self, subset: Subset) {
        self.snapshot();
        self.playhead = self.show.set_start(self.current) + subset.offset_count;
        self.status = format!("{} at count {:.3}", subset.name, subset.offset_count);
        let set = self.current_set_mut();
        if let Some(saved) = set.subset_mut(subset.id) {
            *saved = subset;
        }
        set.sort_subsets();
    }

    fn assign_instrument(&mut self, instrument: &str) {
        self.snapshot();
        self.show.assign_instrument(&self.selected, instrument);
        self.status = format!(
            "Assigned {instrument} to {} performer(s)",
            self.selected.len()
        );
    }

    fn delete_selected_axis(&mut self) {
        let Some(id) = self.selected_symmetry_axis else {
            return;
        };
        self.snapshot();
        self.current_set_mut()
            .symmetry_axes
            .retain(|axis| axis.id != id);
        self.selected_symmetry_axis = None;
        self.status = "Deleted symmetry construction axis".into();
    }
}

pub fn form_grid(id: &str) -> egui::Grid {
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([theme::GRID_FORM_X_SPACING, theme::GRID_FORM_Y_SPACING])
}

/// Edits a length that is stored in steps and shown in yards.
pub fn yard_drag(ui: &mut egui::Ui, steps: &mut f32, maximum_yards: f32) {
    let mut yards = field::steps_to_yards(*steps);
    let response = ui.add(
        egui::DragValue::new(&mut yards)
            .speed(0.1)
            .range(0.0..=maximum_yards)
            .suffix(" yd"),
    );
    if response.changed() {
        *steps = field::yards_to_steps(yards);
    }
}

pub fn point_row(ui: &mut egui::Ui, label: &str, point: &mut Point) {
    ui.label(label);
    yard_drag(ui, &mut point.x, field::LENGTH_YARDS);
    yard_drag(ui, &mut point.y, field::WIDTH_YARDS);
    ui.end_row();
}

fn performer_rows(ui: &mut egui::Ui, performer: &mut PerformerValues) {
    ui.label("Label");
    ui.text_edit_singleline(&mut performer.label);
    ui.end_row();
    if let Some(position) = &mut performer.position {
        point_row(ui, "Dot X / Y (yd)", position);
    } else {
        ui.label("Dot X / Y (yd)");
        ui.end_row();
    }
    if let Some(reference) = &mut performer.reference {
        reference_rows(ui, reference);
    }
}

fn reference_rows(ui: &mut egui::Ui, reference: &mut ReferenceEditor) {
    let yard_label = |yards: f32| format!("{yards:.0} yd line");
    ui.label("X reference");
    egui::ComboBox::from_id_salt("x_coordinate_reference")
        .selected_text(yard_label(reference.x_reference_yards))
        .show_ui(ui, |ui| {
            for line in 0..=field::YARD_LINE_COUNT {
                let yards = line as f32 * field::YARD_LINE_SPACING;
                ui.selectable_value(&mut reference.x_reference_yards, yards, yard_label(yards));
            }
        });
    ui.add(
        egui::DragValue::new(&mut reference.x_offset_steps)
            .speed(0.25)
            .range(-FIELD_W..=FIELD_W)
            .suffix(" st"),
    )
    .on_hover_text("Positive is toward the 100-yard end; negative toward the 0-yard end");
    ui.end_row();

    ui.label("Y reference");
    egui::ComboBox::from_id_salt("y_coordinate_reference")
        .selected_text(reference.y_reference.label())
        .show_ui(ui, |ui| {
            for option in field::VerticalReference::ALL {
                ui.selectable_value(&mut reference.y_reference, option, option.label());
            }
        });
    ui.add(
        egui::DragValue::new(&mut reference.y_offset_steps)
            .speed(0.25)
            .range(-FIELD_H..=FIELD_H)
            .suffix(" st"),
    )
    .on_hover_text("Positive is toward the back sideline; negative toward the front sideline");
    ui.end_row();
}

/// Returns whether the user asked to delete the axis.
fn symmetry_axis_controls(ui: &mut egui::Ui, axis: &mut SymmetryAxis) -> bool {
    let mut delete = false;
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Symmetry construction axis");
        delete = ui.button("Delete").clicked();
    });
    form_grid("symmetry_axis_grid").show(ui, |ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut axis.name);
        ui.end_row();
        point_row(ui, "Start X / Y (yd)", &mut axis.start);
        point_row(ui, "End X / Y (yd)", &mut axis.end);

        ui.label("Mode");
        let mode_label = |mode: SymmetryMode| match mode {
            SymmetryMode::Perfect => "Perfect",
            SymmetryMode::Try => "Try",
        };
        egui::ComboBox::from_id_salt("symmetry_mode")
            .selected_text(mode_label(axis.mode))
            .show_ui(ui, |ui| {
                for mode in [SymmetryMode::Perfect, SymmetryMode::Try] {
                    ui.selectable_value(&mut axis.mode, mode, mode_label(mode));
                }
            });
        ui.end_row();

        ui.label("Threshold");
        ui.add_enabled(
            axis.mode == SymmetryMode::Try,
            egui::DragValue::new(&mut axis.threshold_steps)
                .speed(0.25)
                .range(0.0..=32.0)
                .suffix(" st"),
        );
        ui.end_row();
    });
    delete
}

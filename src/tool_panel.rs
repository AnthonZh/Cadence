use super::*;
use icons::Icon;
use inspector::yard_drag;
use motion::FollowRoute;

#[derive(Clone, Copy, PartialEq)]
pub enum ToolPage {
    Transform,
    Rotate,
    Follow,
    Timing,
    Gate,
    Constraints,
}

impl ToolPage {
    pub const ALL: [Self; 6] = [
        Self::Transform,
        Self::Rotate,
        Self::Follow,
        Self::Timing,
        Self::Gate,
        Self::Constraints,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Rotate => "Rotate",
            Self::Follow => "Follow",
            Self::Timing => "Timing",
            Self::Gate => "Gate",
            Self::Constraints => "Constraints",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Rotate => "Rotate performers",
            Self::Follow => "Follow leader",
            Self::Timing => "Timing",
            Self::Gate => "Gate / float",
            Self::Constraints => "Constraints",
        }
    }

    pub const fn icon(self) -> Icon {
        match self {
            Self::Transform => Icon::Transform,
            Self::Rotate | Self::Gate => Icon::Rotate,
            Self::Follow => Icon::Follow,
            Self::Timing => Icon::Timing,
            Self::Constraints => Icon::Constraint,
        }
    }
}

impl DrillApp {
    pub(super) fn component_tools_panel(&mut self, ui: &mut egui::Ui) {
        self.synchronize_follow_order();
        if palettes::palette_title(ui, "Tool Properties") {
            self.show_component_tools = false;
        }
        ui.horizontal_wrapped(|ui| {
            for page in ToolPage::ALL {
                ui.selectable_value(&mut self.tool_page, page, page.label());
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("tool_properties_scroll")
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                match self.tool_page {
                    ToolPage::Transform => self.transform_controls(ui),
                    ToolPage::Rotate => self.rotation_controls(ui),
                    ToolPage::Follow => self.follow_controls(ui),
                    ToolPage::Timing => {
                        open_section(ui, "Transition timing", |ui| self.timing_controls(ui));
                    }
                    ToolPage::Gate => self.gate_controls(ui),
                    ToolPage::Constraints => {
                        open_section(ui, "Sketch constraints", |ui| self.constraint_controls(ui));
                    }
                }
            });
    }

    fn pivot_controls(&mut self, ui: &mut egui::Ui) {
        let mut custom = self.component_pivot_override.is_some();
        if ui.checkbox(&mut custom, "Custom pivot").changed() {
            self.component_pivot_override =
                custom.then(|| self.component_pivot().unwrap_or_default());
        }
        if let Some(pivot) = &mut self.component_pivot_override {
            ui.horizontal(|ui| {
                ui.label("Pivot X");
                yard_drag(ui, &mut pivot.x, field::LENGTH_YARDS);
                ui.label("Y");
                yard_drag(ui, &mut pivot.y, field::WIDTH_YARDS);
            });
        }
    }

    fn pivot_label(&self, ui: &mut egui::Ui) {
        if let Some(pivot) = self.component_pivot() {
            ui.label(format!(
                "Pivot  X {:.2} yd   Y {:.2} yd",
                field::steps_to_yards(pivot.x),
                field::steps_to_yards(pivot.y)
            ));
        }
    }

    fn movement_controls(&mut self, ui: &mut egui::Ui) {
        self.pivot_controls(ui);
        ui.horizontal(|ui| {
            ui.label("Move X");
            ui.add(egui::DragValue::new(&mut self.component_translation.x).suffix(" yd"));
            ui.label("Y");
            ui.add(egui::DragValue::new(&mut self.component_translation.y).suffix(" yd"));
        });
        self.pivot_label(ui);
        ui.horizontal(|ui| {
            ui.label("Scale");
            ui.add(
                egui::DragValue::new(&mut self.component_scale)
                    .range(0.01..=100.0)
                    .speed(0.01),
            );
            ui.label("Angle");
            ui.add(egui::DragValue::new(&mut self.component_angle).suffix("°"));
        });
    }

    fn transform_controls(&mut self, ui: &mut egui::Ui) {
        self.movement_controls(ui);
        let has_selection = !self.selected.is_empty() || self.selected_guide.is_some();
        if ui
            .add_enabled(has_selection, egui::Button::new("Apply"))
            .clicked()
        {
            self.transform_components();
        }
    }

    fn gate_controls(&mut self, ui: &mut egui::Ui) {
        self.movement_controls(ui);
        open_section(ui, "Gate / Pinwheel / Float", |ui| {
            if ui.button("Gate / pinwheel → next keyframe").clicked() {
                self.gate_maneuver();
            }
            if ui.button("Float → next keyframe").clicked() {
                self.float_maneuver();
            }
        });
    }

    fn rotation_controls(&mut self, ui: &mut egui::Ui) {
        self.pivot_controls(ui);
        self.pivot_label(ui);
        ui.checkbox(&mut self.rotation_use_path, "Travel along a route");
        if self.rotation_use_path {
            self.route_input_controls(ui);
            ui.horizontal(|ui| {
                ui.label("Path travel");
                ui.add(
                    egui::DragValue::new(&mut self.rotation_fraction)
                        .speed(0.01)
                        .range(-4.0..=4.0)
                        .suffix(" × route length"),
                );
            });
        } else {
            ui.horizontal(|ui| {
                ui.label("Rotation");
                ui.add(egui::DragValue::new(&mut self.rotation_degrees).suffix("°"));
            });
        }
        if ui
            .add_enabled(
                !self.selected.is_empty(),
                egui::Button::new("Generate rotation"),
            )
            .clicked()
        {
            self.rotation_drill();
        }
    }

    fn follow_controls(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("follow_route_source")
            .selected_text(self.follow_route.label())
            .show_ui(ui, |ui| {
                for route in FollowRoute::ALL {
                    ui.selectable_value(&mut self.follow_route, route, route.label());
                }
            });
        if self.follow_route == FollowRoute::Drawn {
            self.route_input_controls(ui);
        }
        self.follow_order_controls(ui);
        ui.horizontal(|ui| {
            ui.label("Travel");
            ui.add(
                egui::DragValue::new(&mut self.follow_travel_steps)
                    .range(0.125..=1600.0)
                    .suffix(" steps"),
            );
            ui.checkbox(&mut self.follow_reverse, "Reverse path");
        });
        if ui
            .add_enabled(
                self.selected.len() >= 2,
                egui::Button::new("Generate follow motion"),
            )
            .on_hover_text(
                "Creates movement into the next subset or set. \
                 Space previews; Undo restores the previous move.",
            )
            .clicked()
        {
            self.follow_the_leader();
        }
    }

    fn follow_order_controls(&mut self, ui: &mut egui::Ui) {
        let mut swap = None;
        egui::ScrollArea::vertical()
            .id_salt("follow_order")
            .max_height(theme::WINDOW_HEIGHT * 0.15)
            .show(ui, |ui| {
                let last_rank = self.follow_order.len().saturating_sub(1);
                for (rank, id) in self.follow_order.iter().enumerate() {
                    let performer = self.show.performer(*id);
                    let label = performer.map_or("?", |performer| performer.label.as_str());
                    let role = if rank == 0 { " (leader)" } else { "" };
                    ui.horizontal(|ui| {
                        ui.label(format!("{}  {label}{role}", rank + 1));
                        if ui.add_enabled(rank > 0, egui::Button::new("Up")).clicked() {
                            swap = Some((rank, rank - 1));
                        }
                        if ui
                            .add_enabled(rank < last_rank, egui::Button::new("Down"))
                            .clicked()
                        {
                            swap = Some((rank, rank + 1));
                        }
                    });
                }
            });
        if let Some((first, second)) = swap {
            self.follow_order.swap(first, second);
        }
    }

    fn timing_controls(&mut self, ui: &mut egui::Ui) {
        ui.label("Current set → next set");
        ui.horizontal(|ui| {
            ui.label("Hold");
            ui.add(
                egui::DragValue::new(&mut self.move_delay)
                    .range(0.0..=1024.0)
                    .suffix(" counts"),
            );
            ui.label("Move");
            ui.add(
                egui::DragValue::new(&mut self.move_duration)
                    .range(0.125..=1024.0)
                    .suffix(" counts"),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Stagger / performer");
            ui.add(
                egui::DragValue::new(&mut self.move_stagger)
                    .range(0.0..=128.0)
                    .suffix(" counts"),
            );
            egui::ComboBox::from_id_salt("move_pace")
                .selected_text(format!("{}× pace", self.move_pace))
                .show_ui(ui, |ui| {
                    for (pace, label) in
                        [(0.5, "Half time"), (1.0, "Regular"), (2.0, "Double time")]
                    {
                        ui.selectable_value(&mut self.move_pace, pace, label);
                    }
                });
        });
        ui.horizontal(|ui| {
            if ui.button("Apply timing").clicked() {
                self.apply_move_timing();
            }
            if ui.button("Reset timing").clicked() {
                self.reset_move_timing();
            }
            if ui.button("Hold entire transition").clicked() {
                self.hold_transition();
            }
        });
    }
}

fn open_section(ui: &mut egui::Ui, title: &str, controls: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(title)
        .default_open(true)
        .show(ui, controls);
}

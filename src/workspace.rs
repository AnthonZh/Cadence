use super::*;
use icons::{Icon, icon_button};
use tool_panel::ToolPage;

struct ToolbarGroup {
    name: &'static str,
    commands: &'static [(Icon, Action)],
}

const TOOLBAR_GROUPS: &[ToolbarGroup] = &[
    ToolbarGroup {
        name: "File",
        commands: &[
            (Icon::New, Action::NewDrill),
            (Icon::Open, Action::OpenDrill),
            (Icon::Save, Action::SaveDrill),
        ],
    },
    ToolbarGroup {
        name: "Edit",
        commands: &[
            (Icon::Undo, Action::Undo),
            (Icon::Redo, Action::Redo),
            (Icon::Copy, Action::CopyComponents),
            (Icon::Paste, Action::PasteComponents),
        ],
    },
    ToolbarGroup {
        name: "Place",
        commands: &[
            (Icon::Select, Action::SelectTool),
            (Icon::Pan, Action::PanTool),
            (Icon::Dot, Action::PlaceTool),
            (Icon::Line, Action::LineGuideTool),
            (Icon::Circle, Action::CircleGuideTool),
            (Icon::Spline, Action::SplineGuideTool),
            (Icon::Shape, Action::OpenShapePalette),
            (Icon::Axis, Action::AddSymmetryAxis),
        ],
    },
    ToolbarGroup {
        name: "Match",
        commands: &[
            (Icon::Project, Action::ProjectToGuide),
            (Icon::Compass, Action::DistributeOnGuide),
        ],
    },
    ToolbarGroup {
        name: "View",
        commands: &[
            (Icon::Fit, Action::ZoomToFit),
            (Icon::Grid, Action::ToggleGrid),
            (Icon::Snap, Action::ToggleGridSnap),
        ],
    },
    ToolbarGroup {
        name: "Set",
        commands: &[
            (Icon::Set, Action::AddSet),
            (Icon::Subset, Action::AddSubset),
        ],
    },
];

impl DrillApp {
    /// Returns the area that floating palettes may cover.
    pub(super) fn palette_bounds(&self, ctx: &egui::Context) -> Rect {
        let mut bounds = ctx.content_rect();
        bounds.min.y += theme::MENU_HEIGHT + theme::TOOLBAR_HEIGHT + theme::OPTIONS_HEIGHT;
        bounds.max.y -= theme::TIMELINE_HEIGHT + theme::STATUS_HEIGHT;
        if self.show_component_tools {
            bounds.max.x -= theme::COMMAND_PANEL_WIDTH;
        }
        bounds
    }

    pub(super) fn workspace_toolbar(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::horizontal()
            .id_salt("command_toolbar")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (index, group) in TOOLBAR_GROUPS.iter().enumerate() {
                        if index > 0 {
                            ui.separator();
                            ui.add_space(theme::GROUP_GAP);
                        }
                        ui.label(egui::RichText::new(group.name).color(theme::MUTED));
                        for (icon, action) in group.commands {
                            self.toolbar_command(ui, *icon, *action);
                        }
                    }
                    ui.separator();
                    self.tool_page_buttons(ui);
                    ui.separator();
                    self.transport_buttons(ui);
                    self.output_controls(ui);
                });
            });
    }

    fn toolbar_command(&mut self, ui: &mut egui::Ui, icon: Icon, action: Action) {
        let tip = self.shortcut_tip(action.label(), action);
        let active = self.is_action_active(action);
        let clicked = ui
            .add_enabled_ui(self.is_action_enabled(action), |ui| {
                icon_button(ui, icon, &tip, active)
            })
            .inner;
        if clicked {
            self.run_action(action, ui.ctx());
        }
    }

    fn is_action_active(&self, action: Action) -> bool {
        match action {
            Action::SelectTool => self.tool == Tool::Select,
            Action::PlaceTool => self.tool == Tool::Place,
            Action::PanTool => self.tool == Tool::Pan,
            Action::LineGuideTool => self.tool == Tool::LineGuide,
            Action::CircleGuideTool => self.tool == Tool::CircleGuide,
            Action::SplineGuideTool => self.tool == Tool::SplineGuide,
            Action::ToggleGrid => self.show_grid,
            Action::ToggleGridSnap => self.snap_to_grid,
            _ => false,
        }
    }

    fn is_action_enabled(&self, action: Action) -> bool {
        match action {
            Action::Undo => !self.undo.is_empty(),
            Action::Redo => !self.redo.is_empty(),
            Action::CopyComponents => !self.selected.is_empty() || self.selected_guide.is_some(),
            Action::PasteComponents => self.component_clipboard.is_some(),
            Action::ProjectToGuide | Action::DistributeOnGuide => {
                !self.selected.is_empty() && self.selected_guide.is_some()
            }
            _ => true,
        }
    }

    fn tool_page_buttons(&mut self, ui: &mut egui::Ui) {
        for page in ToolPage::ALL {
            let active = self.show_component_tools && self.tool_page == page;
            if icon_button(ui, page.icon(), page.description(), active) {
                self.tool_page = page;
                self.show_component_tools = true;
            }
        }
    }

    fn transport_buttons(&mut self, ui: &mut egui::Ui) {
        let play_icon = if self.playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        for (icon, action) in [
            (Icon::Previous, Action::PreviousSet),
            (play_icon, Action::PlayPause),
            (Icon::Next, Action::NextSet),
        ] {
            if icon_button(ui, icon, &self.shortcut_tip(action.label(), action), false) {
                self.run_action(action, ui.ctx());
            }
        }
    }

    fn output_controls(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Output", |ui| {
            if ui.button("Chart PNG…").clicked() {
                self.export();
                ui.close();
            }
            if ui.button("Performer packets…").clicked() {
                self.export_performer_packets();
                ui.close();
            }
        });
        if ui.button("Music").clicked() {
            self.show_music_setup = true;
        }
    }

    pub(super) fn workspace_options(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong(self.document_name());
            if self.dirty {
                ui.label("*");
            }
            ui.separator();
            ui.label(format!("Set {}", self.current + 1));
            let selected = format!("{} selected", self.selected.len());
            ui.label(egui::RichText::new(selected).color(theme::MUTED));
            ui.separator();
            ui.checkbox(&mut self.snap_to_grid, "Snap");
            ui.add(
                egui::DragValue::new(&mut self.grid_snap_steps)
                    .range(0.125..=16.0)
                    .suffix(" st"),
            );
            ui.label("Nudge");
            ui.add(
                egui::DragValue::new(&mut self.nudge_steps)
                    .range(0.125..=16.0)
                    .suffix(" st"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.toggle_value(&mut self.show_component_tools, "Properties");
                ui.toggle_value(&mut self.show_inspector, "Inspector");
                ui.toggle_value(&mut self.show_preview, "Preview");
            });
        });
    }
}

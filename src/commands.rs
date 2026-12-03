use super::*;

impl DrillApp {
    pub(super) fn run_action(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::NewDrill => self.request_new_drill(),
            Action::OpenDrill => self.open(),
            Action::SaveDrill => self.save(),
            Action::ExportChart => self.export(),
            Action::Undo => self.undo(),
            Action::CopyComponents => self.copy_components(),
            Action::PasteComponents => self.paste_components(),
            Action::ComponentTools => self.show_component_tools = true,
            Action::Redo => self.redo(),
            Action::DeleteSelected => self.delete_selected(),
            Action::SelectAll => {
                self.selected = self.show.performers.iter().map(|dot| dot.id).collect();
            }
            Action::ClearSelection => self.selected.clear(),
            Action::SelectTool => self.tool = Tool::Select,
            Action::PlaceTool => self.tool = Tool::Place,
            Action::PanTool => self.tool = Tool::Pan,
            Action::LineGuideTool => self.tool = Tool::LineGuide,
            Action::CircleGuideTool => self.tool = Tool::CircleGuide,
            Action::SplineGuideTool => self.tool = Tool::SplineGuide,
            Action::ProjectToGuide => self.project_selected_to_guide(),
            Action::DistributeOnGuide => self.distribute_selected_on_guide(),
            Action::AddSymmetryAxis => self.add_symmetry_axis(),
            Action::ToggleGridSnap => self.snap_to_grid = !self.snap_to_grid,
            Action::OpenShapePalette => self.show_shape_palette = true,
            Action::AddSubset => self.add_subset_at_playhead(),
            Action::DeleteSubset => self.delete_active_subset(),
            Action::ZoomToFit => self.fit_view(),
            Action::ToggleGrid => self.show_grid = !self.show_grid,
            Action::ToggleLabels => self.show_labels = !self.show_labels,
            Action::TogglePreview => self.show_preview = !self.show_preview,
            Action::ToggleInspector => self.show_inspector = !self.show_inspector,
            Action::AddSet => self.add_set(),
            Action::PreviousSet if self.current > 0 => self.set_current(self.current - 1),
            Action::NextSet if self.has_next_set() => self.set_current(self.current + 1),
            Action::PreviousSet | Action::NextSet => {}
            Action::PlayPause => self.toggle_play(ctx),
            Action::Rewind => {
                self.playhead = 0.0;
                self.playing = false;
                self.follow_playhead();
            }
            Action::NudgeLeft => self.nudge(Point::new(-self.nudge_steps, 0.0)),
            Action::NudgeRight => self.nudge(Point::new(self.nudge_steps, 0.0)),
            Action::NudgeUp => self.nudge(Point::new(0.0, -self.nudge_steps)),
            Action::NudgeDown => self.nudge(Point::new(0.0, self.nudge_steps)),
            Action::NudgeLeftLarge => self.nudge(Point::new(-self.nudge_steps * 4.0, 0.0)),
            Action::NudgeRightLarge => self.nudge(Point::new(self.nudge_steps * 4.0, 0.0)),
            Action::NudgeUpLarge => self.nudge(Point::new(0.0, -self.nudge_steps * 4.0)),
            Action::NudgeDownLarge => self.nudge(Point::new(0.0, self.nudge_steps * 4.0)),
        }
    }

    pub(super) fn key_commands(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if self.tool == Tool::MotionRoute {
            self.motion_route_keys(ctx);
            return;
        }
        if self.recording_shortcut.is_some() {
            return;
        }
        let action = ctx.input(|input| {
            input
                .events
                .iter()
                .find_map(|event| self.shortcuts.action_for_event(event))
        });
        if let Some(action) = action {
            self.run_action(action, ctx);
        }
    }

    fn motion_route_keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.motion_route.clear();
            self.tool = Tool::Select;
            self.status = "Route cancelled".into();
        } else if ctx.input(|input| input.key_pressed(egui::Key::Enter)) {
            self.tool = Tool::Select;
            self.status = "Route ready".into();
        }
    }

    pub(super) fn shortcut_tip(&self, label: &str, action: Action) -> String {
        format!("{} ({})", label, self.shortcuts.display(action))
    }

    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.file_menu(ui));
            ui.menu_button("Edit", |ui| self.edit_menu(ui));
            ui.menu_button("View", |ui| {
                self.menu_item(ui, "Zoom to fit", Action::ZoomToFit);
                ui.separator();
                self.menu_item(ui, "Toggle grid", Action::ToggleGrid);
                self.menu_item(ui, "Toggle labels", Action::ToggleLabels);
                self.menu_item(ui, "Toggle grid snap", Action::ToggleGridSnap);
            });
            ui.menu_button("Set", |ui| self.set_menu(ui));
            ui.menu_button("Perform", |ui| {
                self.menu_item(ui, "Play / pause", Action::PlayPause);
                if ui.button("Music Setup…").clicked() {
                    self.show_music_setup = true;
                }
                if ui.button("Attach Music…").clicked() {
                    self.attach_music();
                }
            });
            ui.menu_button("Performers", |ui| {
                self.menu_item(ui, "Place performer", Action::PlaceTool);
                self.menu_item(ui, "Delete selected", Action::DeleteSelected);
            });
            ui.menu_button("Tools", |ui| self.tools_menu(ui));
            ui.menu_button("Window", |ui| {
                self.menu_item(ui, "Preview", Action::TogglePreview);
                self.menu_item(ui, "Inspector", Action::ToggleInspector);
            });
            ui.menu_button("Help", |ui| {
                ui.label(concat!("Cadence ", env!("CARGO_PKG_VERSION")));
                ui.label("Shortcuts appear in tooltips.");
            });
        });
    }

    fn menu_item(&mut self, ui: &mut egui::Ui, label: &str, action: Action) {
        self.menu_item_if(ui, true, label, action);
    }

    fn menu_item_if(&mut self, ui: &mut egui::Ui, enabled: bool, label: &str, action: Action) {
        let text = format!("{label:<26}{}", self.shortcuts.display(action));
        if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
            self.run_action(action, ui.ctx());
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        self.menu_item(ui, "New", Action::NewDrill);
        self.menu_item(ui, "Open…", Action::OpenDrill);
        self.menu_item(ui, "Save", Action::SaveDrill);
        if ui.button("Save As…").clicked() {
            self.save_as();
        }
        ui.separator();
        self.menu_item(ui, "Export chart…", Action::ExportChart);
        if ui.button("Export Performer Packets…").clicked() {
            self.export_performer_packets();
        }
        ui.separator();
        if ui.button("Project Hub").clicked() {
            self.playing = false;
            self.stop_audio();
            self.show_project_hub = true;
        }
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        self.menu_item(ui, "Copy", Action::CopyComponents);
        self.menu_item(ui, "Paste", Action::PasteComponents);
        self.menu_item(ui, "Transform / Rotation Drill…", Action::ComponentTools);
        ui.separator();
        self.menu_item(ui, "Undo", Action::Undo);
        self.menu_item(ui, "Redo", Action::Redo);
        ui.separator();
        self.menu_item(ui, "Delete selected", Action::DeleteSelected);
        self.menu_item(ui, "Select all", Action::SelectAll);
        self.menu_item(ui, "Clear selection", Action::ClearSelection);
        ui.separator();
        if ui.button("Keyboard Shortcuts…").clicked() {
            self.show_shortcut_editor = true;
        }
    }

    fn set_menu(&mut self, ui: &mut egui::Ui) {
        let has_subset = self.active_subset.is_some();
        let has_previous = self.current > 0;
        let has_next = self.has_next_set();
        self.menu_item(ui, "Add set", Action::AddSet);
        ui.separator();
        self.menu_item(ui, "Add subset here", Action::AddSubset);
        self.menu_item_if(ui, has_subset, "Delete active subset", Action::DeleteSubset);
        ui.separator();
        self.menu_item_if(ui, has_previous, "Previous set", Action::PreviousSet);
        self.menu_item_if(ui, has_next, "Next set", Action::NextSet);
    }

    fn tools_menu(&mut self, ui: &mut egui::Ui) {
        self.menu_item(ui, "Select", Action::SelectTool);
        self.menu_item(ui, "Pan", Action::PanTool);
        ui.separator();
        self.menu_item(ui, "Draw line guide", Action::LineGuideTool);
        self.menu_item(ui, "Draw circle guide", Action::CircleGuideTool);
        self.menu_item(ui, "Draw spline guide", Action::SplineGuideTool);
        if ui.button("Add Shape…").clicked() {
            self.show_shape_palette = true;
        }
        ui.separator();
        self.menu_item(ui, "Project to guide", Action::ProjectToGuide);
        self.menu_item(ui, "Distribute on guide", Action::DistributeOnGuide);
        ui.separator();
        self.menu_item(ui, "Add symmetry axis", Action::AddSymmetryAxis);
    }
}

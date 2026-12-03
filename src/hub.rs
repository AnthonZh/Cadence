use super::*;

enum HubCommand {
    NewDrill,
    Browse,
    Resume,
    ClearRecent,
    OpenRecent(PathBuf),
}

impl DrillApp {
    pub(super) fn project_hub(&mut self, ui: &mut egui::Ui) {
        let mut command = None;
        ui.vertical_centered(|ui| {
            ui.set_max_width(theme::HUB_CONTENT_WIDTH);
            ui.add_space(theme::TOOLBAR_HEIGHT);
            ui.horizontal(|ui| {
                hub_mark(ui);
                ui.vertical(|ui| {
                    ui.heading("Cadence");
                    ui.label("Project Hub");
                });
            });
            ui.add_space(theme::TOOLBAR_HEIGHT);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(theme::HUB_SIDEBAR_WIDTH, ui.available_height()),
                    Layout::top_down(Align::Min),
                    |ui| self.hub_sidebar(ui, &mut command),
                );
                ui.separator();
                ui.vertical(|ui| self.recent_projects(ui, &mut command));
            });
        });

        match command {
            Some(HubCommand::NewDrill) => self.request_new_drill(),
            Some(HubCommand::Browse) => self.open(),
            Some(HubCommand::Resume) => self.show_project_hub = false,
            Some(HubCommand::ClearRecent) => self.clear_recent_files(),
            Some(HubCommand::OpenRecent(path)) => self.request_open(path),
            None => {}
        }
    }

    fn hub_sidebar(&self, ui: &mut egui::Ui, command: &mut Option<HubCommand>) {
        let hub_button = |ui: &mut egui::Ui, label: &str| {
            let size = [ui.available_width(), theme::HUB_COMMAND_HEIGHT];
            ui.add_sized(size, egui::Button::new(label)).clicked()
        };
        ui.label("PROJECT");
        ui.separator();
        if hub_button(ui, "New Drill") {
            *command = Some(HubCommand::NewDrill);
        }
        if hub_button(ui, "Open Drill…") {
            *command = Some(HubCommand::Browse);
        }
        let has_drill = self.file_path.is_some() || self.dirty;
        if has_drill && hub_button(ui, "Return to Workspace") {
            *command = Some(HubCommand::Resume);
        }

        ui.add_space(theme::TOOLBAR_HEIGHT);
        ui.label("DOCUMENT FORMAT");
        ui.separator();
        ui.label(format!("*.{FILE_EXTENSION}"));
        ui.label("Version 1");
        ui.label("Legacy JSON opens normally");
        if !self.recent_files.is_empty() {
            ui.add_space(theme::TOOLBAR_HEIGHT);
            if ui.button("Clear Recent Files").clicked() {
                *command = Some(HubCommand::ClearRecent);
            }
        }
    }

    fn recent_projects(&self, ui: &mut egui::Ui, command: &mut Option<HubCommand>) {
        ui.set_min_width(ui.available_width());
        ui.label("RECENT PROJECTS");
        ui.separator();
        if self.recent_files.is_empty() {
            ui.label("No recent projects");
        }
        for path_text in &self.recent_files {
            let path = Path::new(path_text);
            let name = path.file_name().and_then(|name| name.to_str());
            let exists = path.is_file();
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), theme::HUB_RECENT_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if ui
                        .add_enabled(exists, egui::Button::new(name.unwrap_or(path_text)))
                        .on_hover_text(path_text)
                        .clicked()
                    {
                        *command = Some(HubCommand::OpenRecent(path.into()));
                    }
                    ui.label(if exists { path_text } else { "Missing" });
                },
            );
        }
    }
}

/// Draws the Cadence mark: a letter on a small drill grid.
fn hub_mark(ui: &mut egui::Ui) {
    let (mark, _) = ui.allocate_exact_size(Vec2::splat(theme::HUB_MARK_SIZE), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(mark, theme::ZERO_RADIUS, theme::CANVAS);
    painter.rect_stroke(
        mark,
        theme::ZERO_RADIUS,
        Stroke::new(theme::BORDER_WIDTH, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    let grid_stroke = Stroke::new(theme::HAIRLINE_WIDTH, theme::GRID_MAJOR);
    for division in 1..4 {
        let x = egui::lerp(mark.left()..=mark.right(), division as f32 / 4.0);
        let y = egui::lerp(mark.top()..=mark.bottom(), division as f32 / 4.0);
        painter.line_segment(
            [Pos2::new(x, mark.top()), Pos2::new(x, mark.bottom())],
            grid_stroke,
        );
        painter.line_segment(
            [Pos2::new(mark.left(), y), Pos2::new(mark.right(), y)],
            grid_stroke,
        );
    }
    painter.text(
        mark.center(),
        Align2::CENTER_CENTER,
        "M",
        FontId::proportional(theme::FONT_FIELD),
        theme::ACCENT,
    );
}

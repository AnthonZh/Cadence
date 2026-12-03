use super::*;

/// A click that landed on a performer and a guide at the same time.
#[derive(Clone, Copy)]
pub struct PickChooser {
    pub position: Pos2,
    pub performer_id: u32,
    pub guide_id: u32,
}

#[derive(Clone, Copy)]
enum PickChoice {
    Performer,
    Guide,
    Both,
    Close,
}

/// Draws the palette heading and returns whether its close button was clicked.
pub fn palette_title(ui: &mut egui::Ui, title: &str) -> bool {
    let mut close = false;
    egui::Frame::new().fill(theme::CHROME_DARK).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(theme::PALETTE_TITLE_HEIGHT);
        ui.horizontal(|ui| {
            ui.label(title);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui
                    .add_sized(
                        Vec2::splat(theme::PALETTE_CLOSE_SIZE),
                        egui::Button::new("x"),
                    )
                    .on_hover_text("Close palette")
                    .clicked();
            });
        });
    });
    close
}

/// Creates the frame shared by small palettes that can be dragged but not resized.
fn palette_window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .title_bar(false)
        .frame(theme::palette_frame())
        .drag_area(egui::WindowDrag::Anywhere)
        .resizable(false)
}

impl DrillApp {
    pub(super) fn shape_palette(&mut self, ctx: &egui::Context) {
        if !self.show_shape_palette {
            return;
        }
        let mut close = false;
        let mut chosen = None;
        let mut import_outline = false;
        palette_window("Shapes").show(ctx, |ui| {
            close = palette_title(ui, "Shapes");
            egui::Grid::new("shape_palette_grid")
                .num_columns(2)
                .spacing([theme::GRID_FORM_X_SPACING, theme::GRID_FORM_Y_SPACING])
                .show(ui, |ui| {
                    let size = [theme::SHAPE_BUTTON_WIDTH, theme::INTERACT_HEIGHT];
                    for (index, preset) in ShapePreset::ALL.into_iter().enumerate() {
                        if ui
                            .add_sized(size, egui::Button::new(preset.label()))
                            .on_hover_text(preset.description())
                            .clicked()
                        {
                            chosen = Some(preset);
                        }
                        if index % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            let full_width = theme::SHAPE_BUTTON_WIDTH * 2.0 + theme::GRID_FORM_X_SPACING;
            import_outline = ui
                .add_sized(
                    [full_width, theme::INTERACT_HEIGHT],
                    egui::Button::new("Import…"),
                )
                .on_hover_text("Import X,Y yard pairs from formation-outline.txt")
                .clicked();
        });

        if let Some(preset) = chosen {
            self.add_shape(preset);
        }
        if import_outline {
            self.import_outline_file();
        }
        if close || chosen.is_some() || import_outline {
            self.show_shape_palette = false;
        }
    }

    pub(super) fn music_setup_window(&mut self, ctx: &egui::Context) {
        if !self.show_music_setup {
            return;
        }
        let mut edited = self.show.music.clone();
        let mut close = false;
        let mut choose = false;
        let mut remove = false;
        palette_window("Music Setup").show(ctx, |ui| {
            close = palette_title(ui, "Music Setup");
            egui::Grid::new("music_setup_grid")
                .num_columns(2)
                .spacing([theme::GRID_FORM_X_SPACING, theme::GRID_FORM_Y_SPACING])
                .show(ui, |ui| {
                    let file_name = edited
                        .path
                        .as_deref()
                        .and_then(|path| Path::new(path).file_name())
                        .and_then(|name| name.to_str());
                    ui.label("File");
                    ui.label(file_name.unwrap_or("None"));
                    ui.end_row();

                    ui.label("BPM");
                    ui.add(
                        egui::DragValue::new(&mut edited.bpm)
                            .speed(0.5)
                            .range(20.0..=300.0)
                            .fixed_decimals(2),
                    );
                    ui.end_row();

                    ui.label("Audio offset");
                    ui.add(
                        egui::DragValue::new(&mut edited.offset_seconds)
                            .speed(0.1)
                            .range(0.0..=600.0)
                            .suffix(" s"),
                    );
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                choose = ui.button("Choose…").clicked();
                remove = ui
                    .add_enabled(edited.path.is_some(), egui::Button::new("Remove"))
                    .clicked();
            });
        });

        if close {
            self.show_music_setup = false;
        }
        if edited != self.show.music {
            self.stop_playback();
            self.snapshot();
            self.show.music = edited;
            self.status = format!("Music timing: {:.2} BPM", self.show.music.bpm);
        }
        if choose {
            self.attach_music();
        } else if remove {
            self.stop_playback();
            self.snapshot();
            self.show.music.path = None;
            self.status = "Removed music track".into();
        }
    }

    pub(super) fn preview_palette(&mut self, ctx: &egui::Context) {
        if !self.show_preview {
            return;
        }
        egui::Window::new("3D Preview")
            .default_pos([
                theme::PREVIEW_START_X,
                theme::MENU_HEIGHT + theme::TOOLBAR_HEIGHT + theme::PALETTE_TOP_GAP,
            ])
            .default_size([theme::PREVIEW_WIDTH, theme::PREVIEW_HEIGHT])
            .frame(theme::palette_frame())
            .title_bar(false)
            .drag_area(egui::WindowDrag::Anywhere)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if palette_title(ui, "3D Preview") {
                    self.show_preview = false;
                }
                let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
                self.draw_preview(&painter, response.rect);
            });
    }

    fn draw_preview(&self, painter: &egui::Painter, area: Rect) {
        // The field narrows toward the top, which is the front sideline.
        let top_y = area.top() + theme::PREVIEW_TOP_INSET;
        let bottom_y = area.bottom() - theme::PREVIEW_BOTTOM_INSET;
        let top_left = area.left() + theme::PREVIEW_TOP_SIDE_INSET;
        let top_right = area.right() - theme::PREVIEW_TOP_SIDE_INSET;
        let bottom_left = area.left() + theme::PREVIEW_BOTTOM_SIDE_INSET;
        let bottom_right = area.right() - theme::PREVIEW_BOTTOM_SIDE_INSET;
        let project = |across: f32, depth: f32| {
            let left = egui::lerp(top_left..=bottom_left, depth);
            let right = egui::lerp(top_right..=bottom_right, depth);
            Pos2::new(
                egui::lerp(left..=right, across),
                egui::lerp(top_y..=bottom_y, depth),
            )
        };

        painter.rect_filled(area, theme::ZERO_RADIUS, theme::PREVIEW_SURROUND);
        painter.add(egui::Shape::convex_polygon(
            vec![
                project(0.0, 0.0),
                project(1.0, 0.0),
                project(1.0, 1.0),
                project(0.0, 1.0),
            ],
            theme::PREVIEW_FIELD,
            Stroke::new(theme::NORMAL_LINE_WIDTH, theme::PREVIEW_BORDER),
        ));
        for line in 0..=10 {
            let across = line as f32 / 10.0;
            painter.line_segment(
                [project(across, 0.0), project(across, 1.0)],
                Stroke::new(theme::HAIRLINE_WIDTH, theme::PREVIEW_LINE),
            );
        }
        for performer in &self.show.performers {
            if let Some(point) = self.show.position_at(performer.id, self.playhead) {
                painter.circle_filled(
                    project(point.x / FIELD_W, point.y / FIELD_H),
                    theme::PREVIEW_DOT_RADIUS,
                    canvas::section_color(&performer.section),
                );
            }
        }
    }

    pub(super) fn pick_chooser_window(&mut self, ctx: &egui::Context) {
        let Some(pick) = self.pick_chooser else {
            return;
        };
        let performer = self.show.performer(pick.performer_id);
        let label = performer.map_or("Performer", |performer| performer.label.as_str());
        let buttons = [
            (format!("Performer only: {label}"), PickChoice::Performer),
            ("Guide only".into(), PickChoice::Guide),
            ("Both".into(), PickChoice::Both),
            ("Close".into(), PickChoice::Close),
        ];
        let mut chosen = None;
        egui::Window::new("Choose Overlapping Item")
            .current_pos(pick.position + Vec2::splat(theme::PICKER_OFFSET))
            .title_bar(false)
            .resizable(false)
            .movable(false)
            .frame(theme::palette_frame())
            .show(ctx, |ui| {
                ui.label("Overlapping items");
                for (text, choice) in buttons {
                    if ui.button(text).clicked() {
                        chosen = Some(choice);
                    }
                }
            });

        match chosen {
            Some(PickChoice::Performer) => {
                self.select_only(pick.performer_id);
                self.selected_guide = None;
            }
            Some(PickChoice::Guide) => {
                self.selected.clear();
                self.selected_guide = Some(pick.guide_id);
            }
            Some(PickChoice::Both) => {
                self.select_only(pick.performer_id);
                self.selected_guide = Some(pick.guide_id);
            }
            Some(PickChoice::Close) => {}
            None => return,
        }
        self.pick_chooser = None;
    }
}

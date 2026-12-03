use super::*;

const COUNTS_PER_MAJOR_TICK: u32 = 8;
const SMALLEST_BEAT_SNAP: f32 = 0.125;

/// Converts between counts and horizontal screen positions.
#[derive(Clone, Copy)]
struct TimelineView {
    area: Rect,
    left: f32,
    right: f32,
    total_counts: f32,
}

impl TimelineView {
    fn new(area: Rect, total_counts: f32) -> Self {
        Self {
            area,
            left: area.left() + theme::TIMELINE_LEFT_INSET,
            right: area.right() - theme::TIMELINE_RIGHT_INSET,
            total_counts,
        }
    }

    fn x(self, count: f32) -> f32 {
        egui::lerp(self.left..=self.right, count / self.total_counts)
    }

    fn count(self, x: f32) -> f32 {
        let count = (x - self.left) / (self.right - self.left) * self.total_counts;
        count.clamp(0.0, self.total_counts)
    }

    fn draw_marker(self, painter: &egui::Painter, x: f32, stroke: Stroke) {
        painter.line_segment(
            [
                Pos2::new(x, self.area.top() + theme::TIMELINE_EDGE_GAP),
                Pos2::new(x, self.area.bottom() - theme::TIMELINE_EDGE_GAP),
            ],
            stroke,
        );
    }

    fn draw_counts(self, painter: &egui::Painter) {
        let y = self.area.center().y;
        painter.line_segment(
            [Pos2::new(self.left, y), Pos2::new(self.right, y)],
            Stroke::new(theme::NORMAL_LINE_WIDTH, theme::BORDER),
        );
        for count in 0..=self.total_counts.ceil() as u32 {
            let x = self.x(count as f32);
            let is_major = count.is_multiple_of(COUNTS_PER_MAJOR_TICK);
            let (half_height, color) = if is_major {
                (theme::TIMELINE_MAJOR_TICK, theme::TEXT)
            } else {
                (theme::TIMELINE_MINOR_TICK, theme::BORDER)
            };
            painter.line_segment(
                [Pos2::new(x, y - half_height), Pos2::new(x, y + half_height)],
                Stroke::new(theme::NORMAL_LINE_WIDTH, color),
            );
            if is_major {
                painter.text(
                    Pos2::new(x, y + theme::TIMELINE_LABEL_GAP),
                    Align2::CENTER_TOP,
                    count.to_string(),
                    FontId::proportional(theme::FONT_SMALL),
                    theme::MUTED,
                );
            }
        }
    }

    fn draw_playhead(self, painter: &egui::Painter, playhead: f32) {
        let x = self.x(playhead.clamp(0.0, self.total_counts));
        let top = self.area.top();
        painter.line_segment(
            [Pos2::new(x, top), Pos2::new(x, self.area.bottom())],
            Stroke::new(theme::EMPHASIS_LINE_WIDTH, theme::ACCENT),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(x - theme::TIMELINE_PLAYHEAD_HALF, top),
                Pos2::new(x + theme::TIMELINE_PLAYHEAD_HALF, top),
                Pos2::new(x, top + theme::TIMELINE_PLAYHEAD_POINT),
            ],
            theme::ACCENT,
            Stroke::NONE,
        ));
    }
}

impl DrillApp {
    pub(super) fn timeline(&mut self, ui: &mut egui::Ui) {
        let total_counts = self.show.total_counts().max(1) as f32;
        self.timeline_controls(ui, total_counts);

        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let view = TimelineView::new(response.rect, total_counts);
        painter.rect_filled(view.area, theme::ZERO_RADIUS, theme::CHROME_LIGHT);
        view.draw_counts(&painter);
        self.draw_set_markers(&painter, view);
        self.draw_subset_markers(&painter, view);
        view.draw_playhead(&painter, self.playhead);

        if (response.clicked() || response.dragged())
            && let Some(position) = response.interact_pointer_pos()
        {
            self.scrub_timeline(view, position.x);
        }
    }

    fn timeline_controls(&mut self, ui: &mut egui::Ui, total_counts: f32) {
        let mut beat_changed = false;
        ui.horizontal(|ui| {
            ui.label("Beat");
            beat_changed = ui
                .add(
                    egui::DragValue::new(&mut self.playhead)
                        .speed(0.25)
                        .range(0.0..=total_counts)
                        .fixed_decimals(2),
                )
                .changed();
            let transition_count = self.playhead - self.show.set_start(self.current);
            ui.label(format!("Transition count {transition_count:.2}"));
            ui.label(format!("{:.1} BPM", self.show.music.bpm));
            if self.show.music.path.is_some() {
                ui.label("MUSIC");
            }
            ui.checkbox(&mut self.snap_playhead, "Snap");
            ui.add_enabled(
                self.snap_playhead,
                egui::DragValue::new(&mut self.beat_snap)
                    .speed(0.25)
                    .range(SMALLEST_BEAT_SNAP..=8.0)
                    .suffix(" beat"),
            );
            if ui.button("Add Subset").clicked() {
                self.add_subset_at_playhead();
            }
            let has_subset = self.active_subset.is_some();
            if ui
                .add_enabled(has_subset, egui::Button::new("Delete Subset"))
                .clicked()
            {
                self.delete_active_subset();
            }
            if let Some(subset) = self.active_subset() {
                ui.label(format!("Active: {}", subset.name));
            }
        });
        if beat_changed {
            self.playing = false;
            self.playhead = self.playhead.clamp(0.0, total_counts);
            self.follow_playhead();
        }
    }

    fn draw_set_markers(&self, painter: &egui::Painter, view: TimelineView) {
        for index in 0..self.show.sets.len() {
            let x = view.x(self.show.set_start(index));
            let color = if index == self.current {
                theme::ACCENT
            } else {
                theme::DOT_PERCUSSION
            };
            view.draw_marker(painter, x, Stroke::new(theme::SET_MARKER_WIDTH, color));
            painter.text(
                Pos2::new(
                    x + theme::TIMELINE_EDGE_GAP,
                    view.area.top() + theme::NORMAL_LINE_WIDTH,
                ),
                Align2::LEFT_TOP,
                (index + 1).to_string(),
                FontId::proportional(theme::FONT_SMALL),
                theme::TEXT,
            );
        }
    }

    fn draw_subset_markers(&self, painter: &egui::Painter, view: TimelineView) {
        for (count, subset_id) in self.subset_counts() {
            let x = view.x(count);
            let stroke = if self.active_subset == Some(subset_id) {
                Stroke::new(theme::SET_MARKER_WIDTH, theme::SELECT)
            } else {
                Stroke::new(theme::NORMAL_LINE_WIDTH, theme::GUIDE)
            };
            view.draw_marker(painter, x, stroke);
            painter.text(
                Pos2::new(x + theme::TIMELINE_EDGE_GAP, view.area.top()),
                Align2::LEFT_TOP,
                format!("s{subset_id}"),
                FontId::proportional(theme::FONT_SMALL),
                theme::MUTED,
            );
        }
    }

    /// Lists the show count and ID of every subset.
    fn subset_counts(&self) -> impl Iterator<Item = (f32, u32)> {
        self.show.sets.iter().enumerate().flat_map(|(index, set)| {
            let start = self.show.set_start(index);
            set.subsets
                .iter()
                .map(move |subset| (start + subset.offset_count, subset.id))
        })
    }

    /// Moves the playhead to the pointer, or to a subset marker close to it.
    fn scrub_timeline(&mut self, view: TimelineView, pointer_x: f32) {
        let distance = |count: f32| (view.x(count) - pointer_x).abs();
        let nearest_subset = self
            .subset_counts()
            .filter(|(count, _)| distance(*count) <= theme::GUIDE_HIT_PIXELS)
            .min_by(|a, b| distance(a.0).total_cmp(&distance(b.0)));
        if let Some((count, subset_id)) = nearest_subset {
            self.playhead = count;
            self.active_subset = Some(subset_id);
        } else {
            let mut count = view.count(pointer_x);
            if self.snap_playhead {
                let interval = self.beat_snap.max(SMALLEST_BEAT_SNAP);
                count = (count / interval).round() * interval;
            }
            self.playhead = count.clamp(0.0, view.total_counts);
            self.follow_playhead();
        }
        self.playing = false;
    }

    pub(super) fn status_bar(&self, ui: &mut egui::Ui) {
        let cursor = match self.cursor_field {
            Some(point) => format!(
                "X {:>6.2} yd  Y {:>6.2} yd",
                field::steps_to_yards(point.x),
                field::steps_to_yards(point.y)
            ),
            None => "X   --    Y   --".into(),
        };
        let snap = if self.snap_to_grid {
            format!("Snap: {:.3} st", self.grid_snap_steps)
        } else {
            "Snap: Off".into()
        };
        ui.horizontal(|ui| {
            for text in [
                cursor,
                format!("Selected: {}", self.selected.len()),
                format!("Set {} / {}", self.current + 1, self.show.sets.len()),
                format!("Count {:.1} / {}", self.playhead, self.show.total_counts()),
                snap,
            ] {
                ui.label(text);
                ui.separator();
            }
            ui.label(&self.status);
        });
    }
}

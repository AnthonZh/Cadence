use super::*;

const YARD_LINE_STEPS: f32 = 8.0;
const HASH_INTERVAL_STEPS: f32 = 4.0;
const CURVE_PREVIEW_SEGMENTS: usize = 12;
const SMALLEST_GUIDE_STEPS: f32 = 0.25;
/// Moves longer than this per count are hard to march and receive a warning ring.
const LARGEST_COMFORTABLE_STEP: f32 = 1.0;

/// Converts between field steps and screen pixels.
#[derive(Clone, Copy)]
pub struct FieldView {
    origin: Pos2,
    scale: f32,
}

impl FieldView {
    pub fn screen(self, point: Point) -> Pos2 {
        self.origin + Vec2::new(point.x * self.scale, point.y * self.scale)
    }

    pub fn field(self, position: Pos2) -> Point {
        Point::new(
            (position.x - self.origin.x) / self.scale,
            (position.y - self.origin.y) / self.scale,
        )
    }

    pub fn line(self, painter: &egui::Painter, start: Point, end: Point, stroke: Stroke) {
        painter.line_segment([self.screen(start), self.screen(end)], stroke);
    }

    pub fn handle(self, painter: &egui::Painter, point: Point) {
        painter.circle_filled(
            self.screen(point),
            theme::GUIDE_HANDLE_RADIUS,
            theme::ACCENT,
        );
    }

    fn guide_tolerance(self) -> f32 {
        theme::GUIDE_HIT_PIXELS / self.scale
    }
}

pub fn draw_dashed_line(painter: &egui::Painter, start: Pos2, end: Pos2, stroke: Stroke) {
    let delta = end - start;
    let length = delta.length();
    if length <= f32::EPSILON {
        return;
    }
    let direction = delta / length;
    let mut distance = 0.0;
    while distance < length {
        let dash_end = (distance + theme::CONSTRUCTION_DASH).min(length);
        painter.line_segment(
            [start + direction * distance, start + direction * dash_end],
            stroke,
        );
        distance += theme::CONSTRUCTION_DASH + theme::CONSTRUCTION_GAP;
    }
}

pub fn section_color(section: &str) -> Color32 {
    const PERCUSSION: &[&str] = &["drum", "perc", "cymbal", "front ensemble"];
    const WINDS: &[&str] = &[
        "band",
        "wind",
        "brass",
        "flute",
        "piccolo",
        "clarinet",
        "saxophone",
        "trumpet",
        "mellophone",
        "horn",
        "trombone",
        "baritone",
        "euphonium",
        "tuba",
        "sousaphone",
    ];
    let section = section.to_ascii_lowercase();
    let contains_any = |names: &[&str]| names.iter().any(|name| section.contains(name));
    if contains_any(&["guard", "color"]) {
        theme::DOT_GUARD
    } else if contains_any(PERCUSSION) {
        theme::DOT_PERCUSSION
    } else if contains_any(WINDS) {
        theme::DOT_BAND
    } else {
        theme::DOT_OTHER
    }
}

impl DrillApp {
    pub(super) fn fit_view(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    fn field_view(&self, canvas: Rect) -> FieldView {
        let scale = ((canvas.width() - theme::CANVAS_INSET * 2.0) / FIELD_W)
            .min((canvas.height() - theme::CANVAS_INSET * 2.0) / FIELD_H)
            .max(1.0)
            * self.zoom;
        FieldView {
            origin: canvas.center() - Vec2::new(FIELD_W * scale, FIELD_H * scale) / 2.0 + self.pan,
            scale,
        }
    }

    fn hit_dot(&self, view: FieldView, position: Pos2) -> Option<u32> {
        self.show
            .performers
            .iter()
            .map(|performer| performer.id)
            .find(|id| {
                self.show
                    .position_at(*id, self.playhead)
                    .is_some_and(|dot| view.screen(dot).distance(position) < theme::HIT_RADIUS)
            })
    }

    fn hit_guide(&self, point: Point, tolerance: f32) -> Option<u32> {
        self.current_set()
            .guides
            .iter()
            .map(|guide| (guide.id, guide.project(point).distance(point)))
            .filter(|(_, distance)| *distance <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    fn hit_symmetry_axis(&self, point: Point, tolerance: f32) -> Option<u32> {
        self.current_set()
            .symmetry_axes
            .iter()
            .map(|axis| {
                let projected = project_to_segment(axis.start, axis.end, point);
                (axis.id, projected.distance(point))
            })
            .filter(|(_, distance)| *distance <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    pub(super) fn canvas(&mut self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let painter = painter.with_clip_rect(response.rect);
        self.draw_field(&painter, response.rect, self.field_view(response.rect));

        let view = self.zoom_and_pan(ui, &response);
        if self.motion_route_canvas(ui, &response, &painter, view) {
            return;
        }

        let pointer = response.interact_pointer_pos();
        if response.drag_started_by(PointerButton::Primary)
            && self.tool != Tool::Pan
            && let Some(position) = pointer
        {
            self.start_drag(ui, view, position);
        }
        self.continue_drag(ui, &painter, view);
        if response.drag_stopped_by(PointerButton::Primary) {
            self.finish_drag(view);
        }
        if response.clicked_by(PointerButton::Primary)
            && let Some(position) = pointer
        {
            match self.tool {
                Tool::Place => self.place_performer(view, position),
                Tool::Select => self.select_at(ui, view, position),
                _ => {}
            }
        }
    }

    fn zoom_and_pan(&mut self, ui: &egui::Ui, response: &egui::Response) -> FieldView {
        let mut view = self.field_view(response.rect);
        let hover = response.hover_pos();
        self.cursor_field = hover.map(|position| view.field(position));
        if !response.hovered() {
            return view;
        }

        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.01
            && let Some(cursor) = hover
        {
            // Keep the same field position under the cursor while zooming.
            let anchor = view.field(cursor);
            self.zoom = (self.zoom * (1.0 + scroll * 0.0025)).clamp(0.35, 8.0);
            self.pan += cursor - self.field_view(response.rect).screen(anchor);
            view = self.field_view(response.rect);
        }
        let is_panning = ui.input(|input| {
            input.pointer.secondary_down() || self.tool == Tool::Pan && input.pointer.primary_down()
        });
        if is_panning {
            self.pan += ui.input(|input| input.pointer.delta());
        }
        view
    }

    fn place_performer(&mut self, view: FieldView, position: Pos2) {
        let point = self.snap_point(view.field(position));
        self.snapshot();
        let id = self.show.add_performer(point);
        self.select_only(id);
    }

    fn start_drag(&mut self, ui: &egui::Ui, view: FieldView, position: Pos2) {
        let shift = ui.input(|input| input.modifiers.shift);
        match self.tool {
            Tool::LineGuide | Tool::CircleGuide | Tool::SplineGuide => {
                let point = self.snap_point(view.field(position));
                self.guide_start = Some(point);
                self.guide_current = Some(point);
            }
            Tool::Place => self.place_performer(view, position),
            _ => {
                if let Some(id) = self.hit_dot(view, position) {
                    if shift {
                        self.toggle_selected(id);
                    } else if !self.selected.contains(&id) {
                        self.select_only(id);
                    }
                    self.snapshot();
                    self.dragging_dots = true;
                } else {
                    if !shift {
                        self.selected.clear();
                    }
                    self.box_start = Some(position);
                    self.box_current = Some(position);
                }
            }
        }
    }

    fn continue_drag(&mut self, ui: &egui::Ui, painter: &egui::Painter, view: FieldView) {
        let primary_down = ui.input(|input| input.pointer.primary_down());
        let pointer = ui.input(|input| input.pointer.interact_pos());
        if self.guide_start.is_some()
            && primary_down
            && let Some(position) = pointer
        {
            self.guide_current = Some(self.snap_point(view.field(position)));
        }
        if self.dragging_dots && primary_down {
            let delta = ui.input(|input| input.pointer.delta()) / view.scale;
            if delta != Vec2::ZERO {
                let offset = Point::new(delta.x, delta.y);
                self.move_selected(|point| (point + offset).clamped_to_field());
            }
        }
        if let Some(start) = self.box_start
            && let Some(position) = pointer
        {
            self.box_current = Some(position);
            let selection = Rect::from_two_pos(start, position);
            painter.rect_filled(selection, theme::ZERO_RADIUS, theme::BOX_SELECT_FILL);
            painter.rect_stroke(
                selection,
                theme::ZERO_RADIUS,
                Stroke::new(theme::NORMAL_LINE_WIDTH, theme::SELECT),
                egui::StrokeKind::Inside,
            );
        }
    }

    fn finish_drag(&mut self, view: FieldView) {
        let was_dragging_dots = std::mem::take(&mut self.dragging_dots);
        if was_dragging_dots && self.snap_to_grid {
            for (id, point) in self.selected_positions() {
                self.set_editable_position(id, self.round_to_grid(point));
            }
        }
        if let (Some(start), Some(end)) = (self.guide_start.take(), self.guide_current.take())
            && start.distance(end) >= SMALLEST_GUIDE_STEPS
        {
            self.finish_guide(start, end);
        }
        if let (Some(start), Some(end)) = (self.box_start.take(), self.box_current.take()) {
            let selection = Rect::from_two_pos(start, end);
            for performer in &self.show.performers {
                if let Some(point) = self.show.position_at(performer.id, self.playhead)
                    && selection.contains(view.screen(point))
                {
                    self.selected.insert(performer.id);
                }
            }
        }
    }

    fn finish_guide(&mut self, start: Point, end: Point) {
        let kind = match self.tool {
            Tool::LineGuide => GuideKind::Line { start, end },
            Tool::CircleGuide => GuideKind::Circle {
                center: start,
                radius: start.distance(end),
            },
            Tool::SplineGuide => {
                // Bow the new curve to one side so its control points are easy to see.
                let delta = end - start;
                let length = (delta.x * delta.x + delta.y * delta.y).sqrt().max(0.001);
                let bow = length * 0.2;
                let normal = Point::new(-delta.y / length * bow, delta.x / length * bow);
                GuideKind::Spline {
                    start,
                    control_1: self.snap_point(Point::new(
                        start.x + delta.x / 3.0 + normal.x,
                        start.y + delta.y / 3.0 + normal.y,
                    )),
                    control_2: self.snap_point(Point::new(
                        start.x + delta.x * 2.0 / 3.0 + normal.x,
                        start.y + delta.y * 2.0 / 3.0 + normal.y,
                    )),
                    end,
                }
            }
            _ => return,
        };
        let spot_count = if self.selected.is_empty() {
            8
        } else {
            self.selected.len().max(2)
        };
        self.add_guide(spot_count, kind);
        self.status = "Created formation guide".into();
    }

    fn select_at(&mut self, ui: &egui::Ui, view: FieldView, position: Pos2) {
        let shift = ui.input(|input| input.modifiers.shift);
        let point = view.field(position);
        let dot = self.hit_dot(view, position);
        let guide = self.hit_guide(point, view.guide_tolerance());
        match (dot, guide) {
            (Some(performer_id), Some(guide_id)) => {
                if !shift {
                    self.selected.clear();
                }
                self.selected.insert(performer_id);
                self.selected_guide = Some(guide_id);
                self.selected_symmetry_axis = None;
                self.pick_chooser = Some(PickChooser {
                    position,
                    performer_id,
                    guide_id,
                });
                return;
            }
            (Some(id), None) => {
                if shift {
                    self.toggle_selected(id);
                } else {
                    self.select_only(id);
                }
                self.selected_symmetry_axis = None;
            }
            (None, Some(id)) => {
                self.selected_guide = Some(id);
                self.selected_symmetry_axis = None;
            }
            (None, None) => {
                let axis = self.hit_symmetry_axis(point, view.guide_tolerance());
                if axis.is_none() {
                    // Shift protects the selection from a click that misses.
                    if shift {
                        return;
                    }
                    self.selected.clear();
                }
                self.selected_symmetry_axis = axis;
                self.selected_guide = None;
            }
        }
        self.pick_chooser = None;
    }

    fn draw_field(&self, painter: &egui::Painter, canvas: Rect, view: FieldView) {
        painter.rect_filled(canvas, theme::ZERO_RADIUS, theme::CANVAS);
        let field = Rect::from_min_max(
            view.screen(Point::default()),
            view.screen(Point::new(FIELD_W, FIELD_H)),
        );
        painter.rect_filled(field, theme::ZERO_RADIUS, theme::CANVAS);
        if self.show_grid {
            draw_step_grid(painter, field, view);
        }
        draw_yard_lines(painter, field, view);
        draw_hashes(painter, view);
        painter.rect_stroke(
            field,
            theme::ZERO_RADIUS,
            Stroke::new(theme::FIELD_BORDER_WIDTH, theme::FIELD_LINE),
            egui::StrokeKind::Inside,
        );

        for axis in &self.current_set().symmetry_axes {
            let selected = self.selected_symmetry_axis == Some(axis.id);
            draw_symmetry_axis(painter, view, axis, selected);
        }
        for guide in &self.current_set().guides {
            draw_guide(painter, view, guide, self.selected_guide == Some(guide.id));
        }
        self.draw_unfinished_guide(painter, view);
        if let Some(preview) = &self.compass_preview {
            draw_compass_preview(painter, view, preview);
        }
        self.draw_performers(painter, view);
    }

    fn draw_unfinished_guide(&self, painter: &egui::Painter, view: FieldView) {
        let (Some(start), Some(current)) = (self.guide_start, self.guide_current) else {
            return;
        };
        let stroke = Stroke::new(theme::GUIDE_SELECTED_WIDTH, theme::ACCENT);
        match self.tool {
            Tool::LineGuide | Tool::SplineGuide => view.line(painter, start, current, stroke),
            Tool::CircleGuide => {
                let radius = start.distance(current) * view.scale;
                painter.circle_stroke(view.screen(start), radius, stroke);
            }
            _ => {}
        }
    }

    fn draw_performers(&self, painter: &egui::Painter, view: FieldView) {
        for performer in &self.show.performers {
            let Some(point) = self.show.position_at(performer.id, self.playhead) else {
                continue;
            };
            let position = view.screen(point);
            if self.selected.contains(&performer.id) {
                self.draw_next_move(painter, view, performer.id, point);
                painter.circle_stroke(
                    position,
                    theme::SELECT_RADIUS,
                    Stroke::new(theme::SELECT_STROKE_WIDTH, theme::SELECT),
                );
            }
            painter.circle_filled(
                position,
                theme::DOT_RADIUS,
                section_color(&performer.section),
            );
            if self.show_labels && view.scale >= theme::LABEL_ZOOM_THRESHOLD {
                painter.text(
                    position + Vec2::new(theme::LABEL_OFFSET, -theme::LABEL_OFFSET),
                    Align2::LEFT_CENTER,
                    &performer.label,
                    FontId::proportional(theme::FONT_DOT),
                    theme::TEXT,
                );
            }
        }
    }

    fn draw_next_move(&self, painter: &egui::Painter, view: FieldView, id: u32, point: Point) {
        let Some(next_set) = self.show.sets.get(self.current + 1) else {
            return;
        };
        let Some(destination) = next_set.positions.get(&id) else {
            return;
        };
        let stroke = Stroke::new(theme::NORMAL_LINE_WIDTH, theme::SELECT);
        view.line(painter, point, *destination, stroke);

        let step_size = point.distance(*destination) / self.current_set().counts_to_next as f32;
        if step_size > LARGEST_COMFORTABLE_STEP {
            painter.circle_stroke(
                view.screen(point),
                theme::SELECT_RADIUS + theme::SELECT_OUTER_RADIUS_OFFSET,
                Stroke::new(theme::NORMAL_LINE_WIDTH, theme::ACCENT),
            );
        }
    }
}

fn draw_step_grid(painter: &egui::Painter, field: Rect, view: FieldView) {
    // Skip lines when zoomed out so the grid stays readable.
    let interval = if view.scale >= 5.0 {
        1
    } else if view.scale >= 2.5 {
        2
    } else {
        4
    };
    let stroke = |step: usize| {
        if step.is_multiple_of(5) {
            Stroke::new(theme::GRID_MAJOR_WIDTH, theme::GRID_MAJOR)
        } else {
            Stroke::new(theme::GRID_MINOR_WIDTH, theme::GRID_MINOR)
        }
    };
    for step in (0..=FIELD_W as usize).step_by(interval) {
        let x = view.screen(Point::new(step as f32, 0.0)).x;
        painter.line_segment(
            [Pos2::new(x, field.top()), Pos2::new(x, field.bottom())],
            stroke(step),
        );
    }
    for step in (0..=FIELD_H as usize).step_by(interval) {
        let y = view.screen(Point::new(0.0, step as f32)).y;
        painter.line_segment(
            [Pos2::new(field.left(), y), Pos2::new(field.right(), y)],
            stroke(step),
        );
    }
}

fn draw_yard_lines(painter: &egui::Painter, field: Rect, view: FieldView) {
    for line in 0..=field::YARD_LINE_COUNT {
        let x = view
            .screen(Point::new(line as f32 * YARD_LINE_STEPS, 0.0))
            .x;
        let width = if line % 2 == 0 {
            theme::YARD_MAJOR_WIDTH
        } else {
            theme::YARD_MINOR_WIDTH
        };
        painter.line_segment(
            [Pos2::new(x, field.top()), Pos2::new(x, field.bottom())],
            Stroke::new(width, theme::FIELD_LINE),
        );
        let Some(number) = field::yard_line_number(line) else {
            continue;
        };
        let inset = field.height() * theme::FIELD_NUMBER_VERTICAL_OFFSET;
        for y in [field.top() + inset, field.bottom() - inset] {
            painter.text(
                Pos2::new(x, y),
                Align2::CENTER_CENTER,
                number.to_string(),
                FontId::proportional(theme::FONT_FIELD),
                theme::YARD_NUMBER,
            );
        }
    }
}

fn draw_hashes(painter: &egui::Painter, view: FieldView) {
    let hash_count = (FIELD_W / HASH_INTERVAL_STEPS) as usize;
    for hash_yards in [field::FRONT_HASH_YARDS, field::BACK_HASH_YARDS] {
        let hash_steps = field::yards_to_steps(hash_yards);
        for index in 0..=hash_count {
            let center = view.screen(Point::new(index as f32 * HASH_INTERVAL_STEPS, hash_steps));
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - theme::HASH_HALF_LENGTH),
                    Pos2::new(center.x, center.y + theme::HASH_HALF_LENGTH),
                ],
                Stroke::new(theme::HASH_LINE_WIDTH, theme::FIELD_LINE),
            );
        }
    }
}

fn draw_symmetry_axis(
    painter: &egui::Painter,
    view: FieldView,
    axis: &SymmetryAxis,
    selected: bool,
) {
    let stroke = if selected {
        Stroke::new(theme::GUIDE_SELECTED_WIDTH, theme::ACCENT)
    } else {
        Stroke::new(theme::GUIDE_WIDTH, theme::MUTED)
    };
    draw_dashed_line(
        painter,
        view.screen(axis.start),
        view.screen(axis.end),
        stroke,
    );
    if selected {
        view.handle(painter, axis.start);
        view.handle(painter, axis.end);
    }
}

fn draw_guide(painter: &egui::Painter, view: FieldView, guide: &FormationGuide, selected: bool) {
    let (stroke, spot_color) = if selected {
        let stroke = Stroke::new(theme::GUIDE_SELECTED_WIDTH, theme::ACCENT);
        (stroke, theme::SELECT)
    } else {
        (Stroke::new(theme::GUIDE_WIDTH, theme::GUIDE), theme::GUIDE)
    };
    for path in guide.paths() {
        for segment in path.windows(2) {
            view.line(painter, segment[0], segment[1], stroke);
        }
    }
    if selected {
        draw_guide_handles(painter, view, &guide.kind);
    }
    for spot in guide.spots() {
        painter.circle_filled(view.screen(spot), theme::GUIDE_SPOT_RADIUS, spot_color);
    }
}

fn draw_guide_handles(painter: &egui::Painter, view: FieldView, kind: &GuideKind) {
    let handles = match kind {
        GuideKind::Line { start, end } => vec![*start, *end],
        GuideKind::Circle { center, radius } => {
            vec![*center, Point::new(center.x + radius, center.y)]
        }
        GuideKind::Spline {
            start,
            control_1,
            control_2,
            end,
        } => {
            let stroke = Stroke::new(theme::HAIRLINE_WIDTH, theme::MUTED);
            view.line(painter, *start, *control_1, stroke);
            view.line(painter, *control_2, *end, stroke);
            vec![*start, *control_1, *control_2, *end]
        }
        GuideKind::ThreePointArc {
            start,
            through,
            end,
        } => vec![*start, *through, *end],
        _ => vec![],
    };
    for handle in handles {
        view.handle(painter, handle);
    }
}

fn draw_compass_preview(painter: &egui::Painter, view: FieldView, preview: &CompassPreview) {
    let Some(candidate) = preview.candidate() else {
        return;
    };
    let segments = match candidate.route {
        CompassRoute::Straight => 1,
        CompassRoute::Curve(_) => CURVE_PREVIEW_SEGMENTS,
    };
    for (performer, spot) in preview.performers.iter().zip(&candidate.assignment) {
        let target = preview.spots[*spot];
        let mut previous = performer.source;
        for segment in 1..=segments {
            let t = segment as f32 / segments as f32;
            let point = candidate.route.point_at(performer.source, target, t);
            let stroke = Stroke::new(theme::HAIRLINE_WIDTH, theme::COMPASS_PREVIEW);
            view.line(painter, previous, point, stroke);
            previous = point;
        }
        painter.circle_stroke(
            view.screen(target),
            theme::COMPASS_TARGET_RADIUS,
            Stroke::new(theme::NORMAL_LINE_WIDTH, theme::COMPASS_PREVIEW),
        );
    }
}

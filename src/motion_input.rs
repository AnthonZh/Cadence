use super::*;
use inspector::yard_drag;

const DRAG_SPACING_STEPS: f32 = 0.5;
const CLICK_SPACING_STEPS: f32 = 0.01;

impl DrillApp {
    pub(super) fn selected_motion_path(&self) -> Option<Vec<Point>> {
        let paths = self.selected_guide()?.paths();
        (paths.len() == 1 && paths[0].len() >= 2).then(|| paths[0].clone())
    }

    pub(super) fn optional_motion_path(&self) -> Option<Vec<Point>> {
        if self.motion_route.len() >= 2 {
            Some(self.motion_route.clone())
        } else {
            self.selected_motion_path()
        }
    }

    /// Returns the route the leader takes. `points` lists the line from front to back.
    pub(super) fn follow_input_path(&mut self, points: &[Point]) -> Option<Vec<Point>> {
        match self.follow_route {
            FollowRoute::Forward => {
                // Continue in the direction from the first follower to the leader.
                let direction = points[0] - points[1];
                let length = points[0].distance(points[1]);
                if length < 0.001 {
                    self.status = "Separate the leader and first follower".into();
                    return None;
                }
                let travel = if self.follow_reverse {
                    -self.follow_travel_steps
                } else {
                    self.follow_travel_steps
                };
                let unit = Point::new(direction.x / length, direction.y / length);
                Some(vec![points[0], points[0] + unit * travel])
            }
            FollowRoute::Drawn => {
                if self.motion_route.len() < 2 {
                    self.status = "Draw a route with at least two points".into();
                    return None;
                }
                Some(self.motion_route.clone())
            }
            FollowRoute::Guide => {
                let path = self.selected_motion_path();
                if path.is_none() {
                    self.status = "Select a continuous guide or choose Continue forward".into();
                }
                path
            }
        }
    }

    pub(super) fn route_input_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let can_draw = !self.selected.is_empty();
            let can_finish = self.motion_route.len() >= 2;
            if ui
                .add_enabled(can_draw, egui::Button::new("Draw route"))
                .clicked()
            {
                self.start_route();
            }
            if ui
                .add_enabled(can_finish, egui::Button::new("Finish"))
                .clicked()
            {
                self.tool = Tool::Select;
            }
            if ui.small_button("Clear").clicked() {
                self.motion_route.clear();
                self.tool = Tool::Select;
            }
        });
        ui.label(format!("{} route points", self.motion_route.len()));
        if self.tool == Tool::MotionRoute {
            ui.label("Click waypoints · Enter finishes · Esc cancels");
        }
        if self.tool_page == ToolPage::Rotate && self.motion_route.len() < 2 {
            ui.label(if self.selected_motion_path().is_some() {
                "Path: selected guide"
            } else {
                "Draw a route or select a guide"
            });
        }
        egui::CollapsingHeader::new("Waypoints").show(ui, |ui| self.waypoint_rows(ui));
    }

    /// Begins a route at the leader, or at the first selected performer.
    fn start_route(&mut self) {
        let first = self.follow_order.first().or(self.selected.first());
        let start = first.and_then(|id| self.editable_position(*id));
        self.motion_route = start.into_iter().collect();
        self.tool = Tool::MotionRoute;
        self.playing = false;
        self.status = "Route: click waypoints or drag; Enter finishes, Escape cancels".into();
    }

    fn waypoint_rows(&mut self, ui: &mut egui::Ui) {
        let mut removed = None;
        for (index, point) in self.motion_route.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label((index + 1).to_string());
                yard_drag(ui, &mut point.x, field::LENGTH_YARDS);
                yard_drag(ui, &mut point.y, field::WIDTH_YARDS);
                if ui.small_button("×").clicked() {
                    removed = Some(index);
                }
            });
        }
        if let Some(index) = removed {
            self.motion_route.remove(index);
        }
    }

    /// Draws the route and returns whether the route tool used this frame's input.
    pub(super) fn motion_route_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        view: FieldView,
    ) -> bool {
        let stroke = Stroke::new(theme::GUIDE_SELECTED_WIDTH, theme::ACCENT);
        for segment in self.motion_route.windows(2) {
            view.line(painter, segment[0], segment[1], stroke);
        }
        for point in &self.motion_route {
            view.handle(painter, *point);
        }
        if self.tool != Tool::MotionRoute {
            return false;
        }

        let is_dragging = response.dragged_by(PointerButton::Primary);
        if (is_dragging || response.clicked_by(PointerButton::Primary))
            && let Some(position) = response.interact_pointer_pos()
        {
            let spacing = if is_dragging {
                DRAG_SPACING_STEPS
            } else {
                CLICK_SPACING_STEPS
            };
            self.add_waypoint(self.snap_point(view.field(position)), spacing);
        }
        if let (Some(last), Some(pointer)) = (self.motion_route.last(), response.hover_pos()) {
            let stroke = Stroke::new(theme::GUIDE_WIDTH, theme::ACCENT);
            draw_dashed_line(painter, view.screen(*last), pointer, stroke);
        }
        if response.double_clicked_by(PointerButton::Primary) {
            self.tool = Tool::Select;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        true
    }

    /// Adds a waypoint unless it is too close to the previous one.
    fn add_waypoint(&mut self, point: Point, spacing: f32) {
        let last = self.motion_route.last();
        if last.is_none_or(|last| last.distance(point) > spacing) {
            self.motion_route.push(point);
        }
    }
}

//! Generates the keyframes that carry performers through a transition.

use super::*;
use model::MoveTiming;

/// Follow paths are sampled about this often, in steps.
const FOLLOW_SAMPLE_STEPS: f32 = 0.25;

#[derive(Clone, Copy, PartialEq)]
pub enum FollowRoute {
    Forward,
    Drawn,
    Guide,
}

impl FollowRoute {
    pub const ALL: [Self; 3] = [Self::Forward, Self::Drawn, Self::Guide];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Forward => "Continue forward",
            Self::Drawn => "Drawn route",
            Self::Guide => "Selected guide",
        }
    }
}

impl DrillApp {
    /// Returns the counts from the keyframe being edited to the next one.
    fn motion_interval(&self) -> (f32, f32) {
        let start = self
            .active_subset()
            .map_or(0.0, |subset| subset.offset_count);
        let set = self.current_set();
        let end = set
            .subsets
            .iter()
            .map(|subset| subset.offset_count)
            .filter(|offset| *offset > start + COUNT_TOLERANCE)
            .min_by(f32::total_cmp)
            .unwrap_or(set.counts_to_next as f32);
        (start, end)
    }

    /// Writes a sampled motion between the current keyframe and the next one.
    ///
    /// `positions_at` receives the progress through the motion, from zero to one.
    /// A following set is created when the motion needs somewhere to end.
    fn write_motion(
        &mut self,
        name: &str,
        samples: usize,
        positions_at: impl Fn(f32) -> BTreeMap<u32, Point>,
    ) {
        let (start, end) = self.motion_interval();
        let end_subset = self.current_set().subset_at(end).map(|subset| subset.id);
        self.snapshot();
        if !self.has_next_set() {
            self.show.add_set(self.current);
        }

        for index in 1..samples {
            let t = index as f32 / samples as f32;
            let id = self.show.take_subset_id();
            self.current_set_mut().subsets.push(Subset {
                id,
                name: name.into(),
                offset_count: start + (end - start) * t,
                positions: positions_at(t),
            });
        }
        let final_positions = positions_at(1.0);
        match end_subset.and_then(|id| self.current_set_mut().subset_mut(id)) {
            Some(subset) => subset.positions.extend(final_positions),
            None => self.show.sets[self.current + 1]
                .positions
                .extend(final_positions),
        }
        self.current_set_mut().sort_subsets();
        self.tool = Tool::Select;
    }

    pub(super) fn gate_maneuver(&mut self) {
        self.rigid_maneuver("Gate", self.component_angle, self.component_offset());
    }

    pub(super) fn float_maneuver(&mut self) {
        self.rigid_maneuver("Float", 0.0, self.component_offset());
    }

    /// Rotates and moves the selection as one shape, so every interval stays the same.
    fn rigid_maneuver(&mut self, name: &str, degrees: f32, translation: Point) {
        let Some(pivot) = self.component_pivot() else {
            return;
        };
        let sources = self.selected_positions();
        if sources.is_empty() {
            self.status = "Select performers".into();
            return;
        }
        if !degrees.is_finite() || !translation.is_finite() {
            return;
        }
        let samples = ((degrees.abs() / 3.0).ceil() as usize).clamp(8, 720);
        self.write_motion(name, samples, |t| {
            sources
                .iter()
                .map(|(id, source)| {
                    let rotated = rotated_point(pivot, *source, degrees * t);
                    (*id, rotated + translation * t)
                })
                .collect()
        });
        self.status = "Transition created. Press Space to preview.".into();
    }

    pub(super) fn rotation_drill(&mut self) {
        if self.rotation_use_path {
            self.rotate_along_path();
        } else {
            self.rigid_maneuver("Gate", self.rotation_degrees, Point::default());
        }
    }

    /// Moves every selected performer along the route by the same distance.
    fn rotate_along_path(&mut self) {
        let Some(path) = self.optional_motion_path() else {
            self.status = "Draw a route or select a continuous guide".into();
            return;
        };
        if self.selected.is_empty() {
            self.status = "Select performers".into();
            return;
        }
        let length = path_length(&path);
        if length < 0.001 || !self.rotation_fraction.is_finite() {
            return;
        }

        let closed = is_closed(&path);
        let travel = length * self.rotation_fraction;
        let sources: Vec<(u32, Point, f32)> = self
            .selected_positions()
            .into_iter()
            .map(|(id, source)| (id, source, nearest_on_path(&path, source).along))
            .collect();
        let leaves_path = |start: f32| start + travel < -0.001 || start + travel > length + 0.001;
        if !closed && sources.iter().any(|(_, _, start)| leaves_path(*start)) {
            self.status =
                "Travel exceeds an open path endpoint; extend the guide or reduce travel".into();
            return;
        }

        let samples = ((self.rotation_fraction.abs() * 96.0).ceil() as usize).clamp(8, 384);
        self.write_motion("Rotation", samples, |t| {
            sources
                .iter()
                .map(|(id, source, start)| {
                    let distance = wrap_distance(start + travel * t, length, closed);
                    let target = point_on_path(&path, distance);
                    let origin = point_on_path(&path, *start);
                    // Preserve each dot's offset from the guide, avoiding a jump onto it.
                    (*id, target + *source - origin)
                })
                .collect()
        });
        self.status = "Rotation created. Press Space to preview.".into();
    }

    /// Keeps the chosen order and adds newly selected performers, nearest first.
    pub(super) fn synchronize_follow_order(&mut self) {
        self.follow_order.retain(|id| self.selected.contains(id));
        let mut missing: Vec<u32> = self
            .selected
            .iter()
            .copied()
            .filter(|id| !self.follow_order.contains(id))
            .collect();
        while !missing.is_empty() {
            let last = self
                .follow_order
                .last()
                .and_then(|id| self.editable_position(*id));
            let distance_from_last = |id: u32| match (last, self.editable_position(id)) {
                (Some(last), Some(point)) => point.distance(last),
                _ => f32::INFINITY,
            };
            let nearest = (0..missing.len())
                .min_by(|a, b| {
                    distance_from_last(missing[*a]).total_cmp(&distance_from_last(missing[*b]))
                })
                .unwrap_or(0);
            self.follow_order.push(missing.remove(nearest));
        }
    }

    pub(super) fn follow_the_leader(&mut self) {
        self.synchronize_follow_order();
        if self.follow_order.len() < 2 {
            self.status = "Select at least two performers".into();
            return;
        }
        let travel = self.follow_travel_steps;
        if !travel.is_finite() || travel <= 0.0 {
            return;
        }
        let Some(points) = self
            .follow_order
            .iter()
            .map(|id| self.editable_position(*id))
            .collect::<Option<Vec<Point>>>()
        else {
            return;
        };
        if points
            .windows(2)
            .any(|pair| pair[0].distance(pair[1]) < 0.01)
        {
            self.status = "Separate coincident followers before generating the move".into();
            return;
        }
        let Some(mut route) = self.follow_input_path(&points) else {
            return;
        };
        if self.follow_reverse && self.follow_route != FollowRoute::Forward {
            route.reverse();
        }
        let trail = match follow_trail(&points, &route, travel) {
            Ok(trail) => trail,
            Err(error) => {
                self.status = error.into();
                return;
            }
        };

        // Measure each performer's start from the back of the line.
        let mut starts = vec![0.0; points.len()];
        for index in (0..points.len() - 1).rev() {
            starts[index] = starts[index + 1] + points[index].distance(points[index + 1]);
        }
        let order = self.follow_order.clone();
        let samples = ((travel / FOLLOW_SAMPLE_STEPS).ceil() as usize).clamp(8, 1024);
        self.write_motion("Follow leader", samples, |t| {
            order
                .iter()
                .zip(&starts)
                .map(|(id, start)| (*id, point_on_path(&trail, start + travel * t)))
                .collect()
        });
        self.status = "Follow motion created. Press Space to preview.".into();
    }

    pub(super) fn apply_move_timing(&mut self) {
        if self.selected.is_empty() {
            self.status = "Select performers".into();
            return;
        }
        let last_delay = self.move_delay + self.move_stagger * (self.selected.len() - 1) as f32;
        let last_count = last_delay + self.move_duration / self.move_pace;
        let transition_counts = self.current_set().counts_to_next as f32;
        if self.move_duration <= 0.0 || last_count > transition_counts + COUNT_TOLERANCE {
            self.status = "Delay, stagger and movement must fit within Counts to next".into();
            return;
        }
        self.snapshot();
        for (rank, id) in self.selected.iter().enumerate() {
            let timing = MoveTiming {
                delay: self.move_delay + rank as f32 * self.move_stagger,
                move_counts: self.move_duration,
                pace: self.move_pace,
            };
            self.show.sets[self.current].timing.insert(*id, timing);
        }
        self.status = "Applied transition timing (stagger in performer ID order)".into();
    }

    pub(super) fn reset_move_timing(&mut self) {
        if self.selected.is_empty() {
            self.status = "Select performers".into();
            return;
        }
        self.snapshot();
        for id in &self.selected {
            self.show.sets[self.current].timing.remove(id);
        }
        self.status = "Reset transition timing".into();
    }

    pub(super) fn hold_transition(&mut self) {
        if self.selected.is_empty() || !self.has_next_set() {
            return;
        }
        self.snapshot();
        for id in &self.selected {
            let set = &mut self.show.sets[self.current];
            let Some(point) = set.positions.get(id).copied() else {
                continue;
            };
            set.timing.remove(id);
            for subset in &mut set.subsets {
                subset.positions.remove(id);
            }
            self.show.sets[self.current + 1]
                .positions
                .insert(*id, point);
        }
        self.status = "Selected performers hold throughout the transition".into();
    }
}

fn wrap_distance(distance: f32, length: f32, closed: bool) -> f32 {
    if closed {
        distance.rem_euclid(length)
    } else {
        distance.clamp(0.0, length)
    }
}

/// Builds the path the whole line walks: the existing line, then the leader's route.
///
/// Everyone advances by the same distance along it, which preserves their intervals.
fn follow_trail(
    points: &[Point],
    route: &[Point],
    travel: f32,
) -> Result<Vec<Point>, &'static str> {
    let length = path_length(route);
    if length < 0.001 {
        return Err("Path has no length");
    }
    let closed = is_closed(route);
    let entry = nearest_on_path(route, points[0]);
    let connector = entry.distance_from_path;
    if !closed && travel > connector + length - entry.along + 0.001 {
        return Err("Leader travel exceeds the path endpoint");
    }

    let mut trail: Vec<Point> = points.iter().rev().copied().collect();
    if connector > 0.001 {
        trail.push(entry.point);
    }
    let route_travel = (travel - connector).max(0.0);
    let segments = ((route_travel / FOLLOW_SAMPLE_STEPS).ceil() as usize).clamp(1, 8192);
    for index in 1..=segments {
        let along = entry.along + route_travel * index as f32 / segments as f32;
        trail.push(point_on_path(route, wrap_distance(along, length, closed)));
    }
    Ok(trail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_follow_requires_no_guide_and_preserves_spacing() {
        let mut app = DrillApp::default();
        let leader = app.show.add_performer(Point::new(20.0, 20.0));
        let follower = app.show.add_performer(Point::new(16.0, 20.0));
        app.selected.extend([leader, follower]);
        app.follow_order = vec![leader, follower];
        app.follow_travel_steps = 8.0;
        app.follow_the_leader();
        assert!(app.show.sets[0].guides.is_empty());
        assert_eq!(app.show.sets[1].positions[&leader], Point::new(28.0, 20.0));
        assert_eq!(
            app.show.sets[1].positions[&follower],
            Point::new(24.0, 20.0)
        );
        assert_eq!(
            app.show.position_at(follower, 4.0),
            Some(Point::new(20.0, 20.0))
        );
    }

    #[test]
    fn drawn_follow_route_works_without_a_formation_guide() {
        let mut app = DrillApp::default();
        let leader = app.show.add_performer(Point::new(20.0, 20.0));
        let follower = app.show.add_performer(Point::new(16.0, 20.0));
        app.selected.extend([leader, follower]);
        app.follow_order = vec![leader, follower];
        app.follow_route = FollowRoute::Drawn;
        app.follow_travel_steps = 8.0;
        app.motion_route = vec![
            Point::new(20.0, 20.0),
            Point::new(24.0, 20.0),
            Point::new(24.0, 24.0),
        ];
        app.follow_the_leader();
        assert!(app.show.sets[0].guides.is_empty());
        assert!(app.show.sets[1].positions[&leader].distance(Point::new(24.0, 24.0)) < 0.01);
        assert!(app.show.sets[1].positions[&follower].distance(Point::new(24.0, 20.0)) < 0.01);
    }

    #[test]
    fn rotation_works_on_arbitrary_dots_without_a_guide() {
        let mut app = DrillApp::default();
        let a = app.show.add_performer(Point::new(20.0, 20.0));
        let b = app.show.add_performer(Point::new(24.0, 20.0));
        app.selected.extend([a, b]);
        app.rotation_drill();
        assert!(app.show.sets[0].guides.is_empty());
        assert!(app.show.sets[1].positions[&a].distance(Point::new(22.0, 18.0)) < 0.01);
        assert!(app.show.sets[1].positions[&b].distance(Point::new(22.0, 22.0)) < 0.01);
    }

    #[test]
    fn path_rotation_accepts_an_independent_drawn_route() {
        let mut app = DrillApp::default();
        let id = app.show.add_performer(Point::new(20.0, 20.0));
        app.selected.insert(id);
        app.rotation_use_path = true;
        app.rotation_fraction = 0.5;
        app.motion_route = vec![Point::new(20.0, 20.0), Point::new(28.0, 20.0)];
        app.rotation_drill();
        assert!(app.show.sets[0].guides.is_empty());
        assert_eq!(app.show.sets[1].positions[&id], Point::new(24.0, 20.0));
    }

    fn follow_fixture() -> (DrillApp, u32, u32) {
        let mut app = DrillApp::default();
        let leader = app.show.add_performer(Point::new(20.0, 20.0));
        let follower = app.show.add_performer(Point::new(16.0, 20.0));
        app.selected.extend([leader, follower]);
        app.follow_order = vec![leader, follower];
        app.follow_route = FollowRoute::Guide;
        app.follow_travel_steps = 8.0;
        app.show.sets[0].guides.push(FormationGuide::new(
            1,
            8,
            GuideKind::Polyline {
                points: vec![
                    Point::new(20.0, 20.0),
                    Point::new(24.0, 20.0),
                    Point::new(24.0, 30.0),
                ],
                closed: false,
            },
        ));
        app.selected_guide = Some(1);
        (app, leader, follower)
    }

    #[test]
    fn followers_take_leaders_trail_around_corners_and_undo() {
        let (mut app, leader, follower) = follow_fixture();
        app.follow_the_leader();
        assert!(
            app.show
                .position_at(leader, 4.0)
                .unwrap()
                .distance(Point::new(24.0, 20.0))
                < 0.02
        );
        assert!(
            app.show
                .position_at(follower, 4.0)
                .unwrap()
                .distance(Point::new(20.0, 20.0))
                < 0.02
        );
        assert!(app.show.sets[1].positions[&leader].distance(Point::new(24.0, 24.0)) < 0.02);
        assert!(app.show.sets[1].positions[&follower].distance(Point::new(24.0, 20.0)) < 0.02);
        app.undo();
        assert_eq!(app.show.sets.len(), 1);
        assert!(app.show.sets[0].subsets.is_empty());
    }

    #[test]
    fn follow_stops_at_next_subset_and_preserves_other_dots() {
        let (mut app, leader, _) = follow_fixture();
        let other = app.show.add_performer(Point::new(60.0, 60.0));
        app.show.add_set(0);
        app.show.sets[0].subsets.push(Subset {
            id: 1,
            name: "Target".into(),
            offset_count: 4.0,
            positions: BTreeMap::from([(other, Point::new(62.0, 60.0))]),
        });
        let end = app.show.sets[1].positions.clone();
        app.follow_the_leader();
        let target = app.show.sets[0].subsets.iter().find(|s| s.id == 1).unwrap();
        assert!(target.positions[&leader].distance(Point::new(24.0, 24.0)) < 0.02);
        assert_eq!(target.positions[&other], Point::new(62.0, 60.0));
        assert_eq!(app.show.sets[1].positions, end);
    }

    #[test]
    fn follow_rejects_endpoint_overrun_without_mutation() {
        let (mut app, _, _) = follow_fixture();
        app.follow_travel_steps = 100.0;
        app.follow_the_leader();
        assert!(app.undo.is_empty());
        assert_eq!(app.show.sets.len(), 1);
    }

    #[test]
    fn full_circle_rotation_animates_and_returns_to_source() {
        let mut app = DrillApp::default();
        let id = app.show.add_performer(Point::new(50.0, 30.0));
        app.selected.insert(id);
        app.show.sets[0].guides.push(FormationGuide::new(
            1,
            8,
            GuideKind::Circle {
                center: Point::new(50.0, 40.0),
                radius: 10.0,
            },
        ));
        app.selected_guide = Some(1);
        app.rotation_fraction = 1.0;
        app.rotation_use_path = true;
        app.rotation_drill();
        assert_eq!(app.show.sets.len(), 2);
        assert!(
            app.show
                .position_at(id, 4.0)
                .unwrap()
                .distance(Point::new(50.0, 50.0))
                < 0.05
        );
        assert!(app.show.sets[1].positions[&id].distance(Point::new(50.0, 30.0)) < 0.05);
    }

    #[test]
    fn timing_survives_document_roundtrip_and_rejects_overrun() {
        let mut app = DrillApp::default();
        let id = app.show.add_performer(Point::default());
        app.show.add_set(0);
        app.show.sets[1].positions.insert(id, Point::new(8.0, 0.0));
        app.selected.insert(id);
        app.move_delay = 4.0;
        app.move_duration = 4.0;
        app.apply_move_timing();
        let loaded: Show = serde_json::from_slice(&serde_json::to_vec(&app.show).unwrap()).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded.position_at(id, 6.0), Some(Point::new(4.0, 0.0)));
        app.move_delay = 7.0;
        app.apply_move_timing();
        assert_eq!(app.show.sets[0].timing[&id].delay, 4.0);
    }

    #[test]
    fn hold_stagger_and_pace_retime_existing_motion() {
        let mut app = DrillApp::default();
        let first = app.show.add_performer(Point::default());
        let second = app.show.add_performer(Point::default());
        app.show.add_set(0);
        for id in [first, second] {
            app.show.sets[1].positions.insert(id, Point::new(8.0, 0.0));
        }
        app.selected.extend([first, second]);
        app.move_delay = 2.0;
        app.move_stagger = 2.0;
        app.move_duration = 4.0;
        app.move_pace = 1.0;
        app.apply_move_timing();
        assert_eq!(app.show.position_at(first, 2.0).unwrap().x, 0.0);
        assert_eq!(app.show.position_at(first, 4.0).unwrap().x, 4.0);
        assert_eq!(app.show.position_at(second, 4.0).unwrap().x, 0.0);
        assert_eq!(app.show.position_at(second, 8.0).unwrap().x, 8.0);
        app.move_pace = 2.0;
        app.apply_move_timing();
        assert_eq!(app.show.position_at(first, 4.0).unwrap().x, 8.0);
        app.hold_transition();
        assert_eq!(app.show.position_at(first, 7.0).unwrap(), Point::default());
    }

    #[test]
    fn gate_keeps_pivot_and_interval_through_intermediate_counts() {
        let mut app = DrillApp::default();
        let pivot = Point::new(40.0, 40.0);
        let first = app.show.add_performer(pivot);
        let second = app.show.add_performer(Point::new(50.0, 40.0));
        app.selected.extend([first, second]);
        app.component_pivot_override = Some(pivot);
        app.component_angle = 180.0;
        app.gate_maneuver();
        assert!(
            app.show
                .position_at(second, 4.0)
                .unwrap()
                .distance(Point::new(40.0, 50.0))
                < 0.001
        );
        assert_eq!(app.show.position_at(first, 4.0), Some(pivot));
        for count in 0..=8 {
            assert!(
                (app.show
                    .position_at(first, count as f32)
                    .unwrap()
                    .distance(app.show.position_at(second, count as f32).unwrap())
                    - 10.0)
                    .abs()
                    < 0.01
            );
        }
        app.undo();
        assert_eq!(app.show.sets.len(), 1);
    }

    #[test]
    fn float_translates_every_dot_identically() {
        let mut app = DrillApp::default();
        let a = app.show.add_performer(Point::new(10.0, 10.0));
        let b = app.show.add_performer(Point::new(14.0, 10.0));
        app.selected.extend([a, b]);
        app.component_translation = Point::new(5.0, 0.0);
        app.float_maneuver();
        assert_eq!(app.show.position_at(a, 4.0), Some(Point::new(14.0, 10.0)));
        assert_eq!(app.show.position_at(b, 4.0), Some(Point::new(18.0, 10.0)));
    }
}

use super::*;
use model::{SketchConstraint, SketchRule};

const POSITION_TOLERANCE: f32 = 0.0001;

impl SketchRule {
    /// Returns the performers whose positions this rule controls.
    fn driven_performers(&self) -> Vec<u32> {
        match self {
            Self::OnGuide { performers, .. } => performers.clone(),
            Self::Fixed { performer, .. } => vec![*performer],
            Self::Symmetry { pairs, .. } => pairs.iter().map(|(_, target)| *target).collect(),
            Self::Concentric { .. } | Self::FixedGuidePivot { .. } => vec![],
        }
    }

    /// Returns the guide whose position this rule controls.
    fn driven_guide(&self) -> Option<u32> {
        match self {
            Self::Concentric { guide, .. } | Self::FixedGuidePivot { guide, .. } => Some(*guide),
            _ => None,
        }
    }

    fn conflicts_with(&self, other: &Self) -> bool {
        let driven = self.driven_performers();
        let shares_performer = other
            .driven_performers()
            .iter()
            .any(|performer| driven.contains(performer));
        let shares_guide =
            self.driven_guide().is_some() && self.driven_guide() == other.driven_guide();
        shares_performer || shares_guide || self.forms_chain_with(other)
    }

    /// Reports whether one rule would drive something that the other rule reads.
    fn forms_chain_with(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Concentric { guide, reference },
                Self::Concentric {
                    guide: other_guide,
                    reference: other_reference,
                },
            ) => guide == other_reference || reference == other_guide,
            (Self::Symmetry { pairs, .. }, Self::Symmetry { pairs: others, .. }) => {
                pairs.iter().any(|(source, target)| {
                    others.iter().any(|(other_source, other_target)| {
                        source == other_target || target == other_source
                    })
                })
            }
            _ => false,
        }
    }

    /// Guides settle first, then the performers on them, then mirrored performers.
    fn solve_order(&self) -> u8 {
        match self {
            Self::FixedGuidePivot { .. } => 0,
            Self::Concentric { .. } => 1,
            Self::OnGuide { .. } | Self::Fixed { .. } => 2,
            Self::Symmetry { .. } => 3,
        }
    }

    fn description(&self) -> String {
        match self {
            Self::FixedGuidePivot { guide, .. } => format!("Fixed pivot: guide {guide}"),
            Self::OnGuide { guide, .. } => format!("Guide {guide}: interval / alignment"),
            Self::Fixed { performer, .. } => format!("Fixed performer {performer}"),
            Self::Symmetry { axis, .. } => format!("Symmetry axis {axis}"),
            Self::Concentric { guide, reference } => format!("Concentric {guide} → {reference}"),
        }
    }
}

impl DrillApp {
    /// Adds a rule and returns whether it was free of conflicts.
    fn add_sketch_rule(&mut self, rule: SketchRule) -> bool {
        let has_conflict = self
            .current_set()
            .constraints
            .iter()
            .filter(|constraint| constraint.subset == self.active_subset)
            .any(|constraint| rule.conflicts_with(&constraint.rule));
        if has_conflict {
            self.status =
                "Constraint conflict: remove the existing rule before assigning another driver"
                    .into();
            return false;
        }
        self.snapshot();
        self.push_sketch_rule(rule);
        self.enforce_sketch_constraints();
        true
    }

    fn push_sketch_rule(&mut self, rule: SketchRule) {
        let subset = self.active_subset;
        self.current_set_mut()
            .constraints
            .push(SketchConstraint { subset, rule });
    }

    pub(super) fn enforce_sketch_constraints(&mut self) {
        if self.playing {
            return;
        }
        let mut rules: Vec<SketchRule> = self
            .current_set()
            .constraints
            .iter()
            .filter(|constraint| constraint.subset == self.active_subset)
            .map(|constraint| constraint.rule.clone())
            .collect();
        rules.sort_by_key(SketchRule::solve_order);
        for rule in rules {
            self.enforce_rule(rule);
        }
    }

    fn enforce_rule(&mut self, rule: SketchRule) {
        match rule {
            SketchRule::FixedGuidePivot { guide, point } => {
                let Some(guide) = self.current_set_mut().guide_mut(guide) else {
                    return;
                };
                let anchor = guide.anchor();
                if anchor.distance(point) > POSITION_TOLERANCE {
                    guide.translate(point - anchor);
                    self.dirty = true;
                }
            }
            SketchRule::Concentric { guide, reference } => {
                let set = self.current_set_mut();
                let Some(GuideKind::Circle { center, .. }) =
                    set.guide(reference).map(|reference| reference.kind.clone())
                else {
                    return;
                };
                if let Some(guide) = set.guide_mut(guide)
                    && let GuideKind::Circle { center: driven, .. } = &mut guide.kind
                    && driven.distance(center) > POSITION_TOLERANCE
                {
                    *driven = center;
                    self.dirty = true;
                }
            }
            SketchRule::OnGuide { guide, performers } => {
                let Some(spots) = self.current_set().guide(guide).map(FormationGuide::spots) else {
                    return;
                };
                if spots.len() != performers.len() {
                    self.status =
                        "Constraint conflict: guide spot count differs from bound performers"
                            .into();
                    return;
                }
                for (performer, spot) in performers.into_iter().zip(spots) {
                    self.drive_performer(performer, spot);
                }
            }
            SketchRule::Fixed { performer, point } => self.drive_performer(performer, point),
            SketchRule::Symmetry { axis, pairs } => {
                let Some(axis) = self.current_set().symmetry_axis(axis).cloned() else {
                    return;
                };
                // Read every source first so one pair cannot disturb another.
                let reflections: Vec<(u32, Point)> = pairs
                    .into_iter()
                    .filter_map(|(source, target)| {
                        Some((target, axis.reflect(self.editable_position(source)?)?))
                    })
                    .collect();
                for (performer, point) in reflections {
                    self.drive_performer(performer, point);
                }
            }
        }
    }

    fn drive_performer(&mut self, id: u32, point: Point) {
        if self
            .editable_position(id)
            .is_some_and(|current| current.distance(point) > POSITION_TOLERANCE)
        {
            self.set_editable_position(id, point);
            self.dirty = true;
        }
    }

    fn fix_selected_guide_pivot(&mut self) {
        if let Some(guide) = self.selected_guide() {
            self.add_sketch_rule(SketchRule::FixedGuidePivot {
                guide: guide.id,
                point: guide.anchor(),
            });
        }
    }

    fn bind_selected_to_guide(&mut self) {
        let Some(guide) = self.selected_guide() else {
            return;
        };
        let (ids, points): (Vec<u32>, Vec<Point>) = self.selected_positions().into_iter().unzip();
        let spots = guide.spots();
        if ids.is_empty() || points.len() != spots.len() {
            self.status = "Select the same number of dots as guide spots".into();
            return;
        }
        let assignment = Moves {
            sources: &points,
            targets: &spots,
        }
        .shortest_assignment();
        // The rule stores performers in spot order.
        let mut performers = vec![0; ids.len()];
        for (id, spot) in ids.into_iter().zip(assignment) {
            performers[spot] = id;
        }
        self.add_sketch_rule(SketchRule::OnGuide {
            guide: guide.id,
            performers,
        });
    }

    fn fix_selected_performers(&mut self) {
        let positions = self.selected_positions();
        if positions.is_empty() {
            return;
        }
        self.snapshot();
        for (performer, point) in positions {
            // An existing driver stays until the user removes it.
            let is_driven = self.current_set().constraints.iter().any(|constraint| {
                constraint.subset == self.active_subset
                    && constraint.rule.driven_performers().contains(&performer)
            });
            if is_driven {
                self.status = "Constraint conflict: dot already has a driver".into();
                continue;
            }
            self.push_sketch_rule(SketchRule::Fixed { performer, point });
        }
    }

    fn mirror_selected_pairs(&mut self) {
        let Some(axis) = self.selected_symmetry_axis else {
            self.status = "Select an axis and an even number of performers".into();
            return;
        };
        if self.selected.is_empty() || !self.selected.len().is_multiple_of(2) {
            self.status = "Select an axis and an even number of performers".into();
            return;
        }
        let ids: Vec<u32> = self.selected.iter().copied().collect();
        let added = self.add_sketch_rule(SketchRule::Symmetry {
            axis,
            pairs: ids.chunks_exact(2).map(|pair| (pair[0], pair[1])).collect(),
        });
        if added {
            self.status = "Mirrored pairs in performer ID order (first drives second)".into();
        }
    }

    pub(super) fn constraint_controls(&mut self, ui: &mut egui::Ui) {
        if ui.button("Fix guide pivot").clicked() {
            self.fix_selected_guide_pivot();
        }
        if ui.button("Bind dots to guide / equal intervals").clicked() {
            self.bind_selected_to_guide();
        }
        if ui.button("Fix selected dots / guide performers").clicked() {
            self.fix_selected_performers();
        }
        if ui.button("Mirror pairs about selected axis").clicked() {
            self.mirror_selected_pairs();
        }
        self.concentric_controls(ui);

        let mut removed = None;
        for (index, constraint) in self.current_set().constraints.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(constraint.rule.description());
                if ui.small_button("Remove").clicked() {
                    removed = Some(index);
                }
            });
        }
        if let Some(index) = removed {
            self.snapshot();
            self.current_set_mut().constraints.remove(index);
        }
    }

    /// Offers every other circle as a center for the selected circle.
    fn concentric_controls(&mut self, ui: &mut egui::Ui) {
        let is_circle = |guide: &FormationGuide| matches!(guide.kind, GuideKind::Circle { .. });
        let Some(selected) = self.selected_guide().filter(is_circle) else {
            return;
        };
        let references: Vec<u32> = self
            .current_set()
            .guides
            .iter()
            .filter(|guide| guide.id != selected.id && is_circle(guide))
            .map(|guide| guide.id)
            .collect();
        for reference in references {
            let label = format!("Concentric with circle {reference}");
            if ui.button(label).clicked() {
                self.add_sketch_rule(SketchRule::Concentric {
                    guide: selected.id,
                    reference,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetry_and_concentric_constraints_follow_their_drivers() {
        let mut app = DrillApp::default();
        let a = app.show.add_performer(Point::new(30.0, 20.0));
        let b = app.show.add_performer(Point::default());
        app.show.sets[0].symmetry_axes.push(SymmetryAxis {
            id: 1,
            name: "Center".into(),
            start: Point::new(40.0, 0.0),
            end: Point::new(40.0, 80.0),
            threshold_steps: 0.0,
            mode: SymmetryMode::Perfect,
        });
        app.add_sketch_rule(SketchRule::Symmetry {
            axis: 1,
            pairs: vec![(a, b)],
        });
        assert_eq!(app.editable_position(b), Some(Point::new(50.0, 20.0)));
        app.set_editable_position(a, Point::new(32.0, 22.0));
        app.enforce_sketch_constraints();
        assert_eq!(app.editable_position(b), Some(Point::new(48.0, 22.0)));
        for (id, center) in [(1, Point::new(40.0, 40.0)), (2, Point::new(20.0, 20.0))] {
            app.show.sets[0].guides.push(FormationGuide::new(
                id,
                8,
                GuideKind::Circle {
                    center,
                    radius: 5.0,
                },
            ));
        }
        app.add_sketch_rule(SketchRule::Concentric {
            guide: 2,
            reference: 1,
        });
        assert!(matches!(
            app.show.sets[0].guides[1].kind,
            GuideKind::Circle {
                center: Point { x: 40.0, y: 40.0 },
                ..
            }
        ));
        let count = app.show.sets[0].constraints.len();
        app.add_sketch_rule(SketchRule::Concentric {
            guide: 1,
            reference: 2,
        });
        assert_eq!(app.show.sets[0].constraints.len(), count);
    }

    #[test]
    fn binding_survives_guide_edit_and_json_roundtrip_and_conflicts_reject() {
        let mut app = DrillApp::default();
        let first = app.show.add_performer(Point::default());
        let second = app.show.add_performer(Point::default());
        app.show.sets[0].guides.push(FormationGuide::new(
            1,
            2,
            GuideKind::Line {
                start: Point::new(10.0, 10.0),
                end: Point::new(20.0, 10.0),
            },
        ));
        app.add_sketch_rule(SketchRule::OnGuide {
            guide: 1,
            performers: vec![first, second],
        });
        app.show.sets[0].guides[0].kind = GuideKind::Line {
            start: Point::new(30.0, 20.0),
            end: Point::new(40.0, 20.0),
        };
        app.enforce_sketch_constraints();
        assert_eq!(app.editable_position(first), Some(Point::new(30.0, 20.0)));
        app.add_sketch_rule(SketchRule::Fixed {
            performer: first,
            point: Point::default(),
        });
        assert_eq!(app.show.sets[0].constraints.len(), 1);
        let bytes = serde_json::to_vec(&app.show).unwrap();
        let loaded: Show = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(loaded.sets[0].constraints, app.show.sets[0].constraints);
        loaded.validate().unwrap();
    }

    #[test]
    fn mirroring_reports_a_constraint_conflict() {
        let mut app = DrillApp::default();
        for x in [10.0, 20.0] {
            let id = app.show.add_performer(Point::new(x, 10.0));
            app.selected.insert(id);
        }
        app.add_symmetry_axis();
        app.mirror_selected_pairs();
        assert!(app.status.starts_with("Mirrored pairs"));
        app.mirror_selected_pairs();
        assert!(app.status.starts_with("Constraint conflict"));
        assert_eq!(app.current_set().constraints.len(), 1);
    }
}

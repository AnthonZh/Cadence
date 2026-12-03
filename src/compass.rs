use super::*;

/// A performer being matched, with the positions that surround the move.
#[derive(Clone, Copy)]
pub struct CompassPerformer {
    pub id: u32,
    pub source: Point,
    /// Where the performer stood at the destination before the match.
    pub original_destination: Point,
}

#[derive(Clone, Copy, PartialEq)]
pub enum CompassScope {
    IncomingOnly,
    BothSides,
}

impl CompassScope {
    const ALL: [Self; 2] = [Self::IncomingOnly, Self::BothSides];

    const fn label(self) -> &'static str {
        match self {
            Self::IncomingOnly => "Incoming only",
            Self::BothSides => "Both sides",
        }
    }
}

#[derive(Clone)]
pub struct CompassCandidate {
    pub name: String,
    /// Spot index for each performer, in preview order.
    pub assignment: Vec<usize>,
    pub route: CompassRoute,
    symmetry_axis: Option<SymmetryAxis>,
    symmetry_score: Option<SymmetryScore>,
    total_distance: f32,
    maximum_distance: f32,
    collision_conflicts: usize,
}

impl CompassCandidate {
    pub fn new(name: impl Into<String>, assignment: Vec<usize>, route: CompassRoute) -> Self {
        Self {
            name: name.into(),
            assignment,
            route,
            symmetry_axis: None,
            symmetry_score: None,
            total_distance: 0.0,
            maximum_distance: 0.0,
            collision_conflicts: 0,
        }
    }

    fn measure(&mut self, moves: Moves) {
        let distances: Vec<f32> = moves
            .sources
            .iter()
            .zip(&self.assignment)
            .map(|(source, target)| self.route.length(*source, moves.targets[*target]))
            .collect();
        self.total_distance = distances.iter().sum();
        self.maximum_distance = distances.into_iter().fold(0.0, f32::max);
        self.collision_conflicts = moves.collision_risk(&self.assignment, self.route).conflicts;
        self.symmetry_score = self
            .symmetry_axis
            .as_ref()
            .and_then(|axis| measure_symmetry(axis, moves, &self.assignment));
    }
}

/// The counts a compass move covers, measured from the start of its set.
#[derive(Clone, Copy)]
pub struct CompassInterval {
    pub set_index: usize,
    pub source_offset: f32,
    pub destination_offset: f32,
}

#[derive(Clone)]
pub struct CompassPreview {
    pub performers: Vec<CompassPerformer>,
    pub spots: Vec<Point>,
    pub candidates: Vec<CompassCandidate>,
    pub selected_candidate: usize,
    pub destination_set: usize,
    pub destination_subset: Option<u32>,
    pub interval: Option<CompassInterval>,
    pub scope: CompassScope,
}

impl CompassPreview {
    pub fn candidate(&self) -> Option<&CompassCandidate> {
        self.candidates.get(self.selected_candidate)
    }

    /// Gives a performer a new spot and hands their old one to its current owner.
    fn reassign(&mut self, performer_index: usize, spot: usize) {
        let Some(candidate) = self.candidates.get_mut(self.selected_candidate) else {
            return;
        };
        let assignment = &mut candidate.assignment;
        if let Some(owner) = assignment.iter().position(|assigned| *assigned == spot) {
            assignment.swap(owner, performer_index);
        }
    }

    fn measure_candidate(&mut self) {
        let sources: Vec<Point> = self
            .performers
            .iter()
            .map(|performer| performer.source)
            .collect();
        let moves = Moves {
            sources: &sources,
            targets: &self.spots,
        };
        if let Some(candidate) = self.candidates.get_mut(self.selected_candidate) {
            candidate.measure(moves);
        }
    }
}

/// Builds every plan the designer can choose from, starting with the shortest.
fn compass_candidates(
    moves: Moves,
    symmetry_axes: &[SymmetryAxis],
    allow_curves: bool,
) -> Vec<CompassCandidate> {
    let shortest = moves.shortest_assignment();
    let even = moves.even_assignment();
    let ordered = moves.ordered_assignment();
    let mut seeds = vec![shortest.clone(), even.clone(), ordered.clone()];
    let collision_avoiding = moves.collision_avoiding_assignment(&seeds);
    seeds.push(collision_avoiding.clone());

    let straight = |name: &str, assignment: Vec<usize>| {
        CompassCandidate::new(name, assignment, CompassRoute::Straight)
    };
    let mut candidates = vec![
        straight("Shortest total", shortest.clone()),
        straight("Even effort", even),
        straight("Keep order", ordered),
        straight("Avoid collisions", collision_avoiding.clone()),
    ];
    for axis in symmetry_axes {
        if let Some(assignment) = symmetric_assignment(axis, moves, &seeds) {
            let mut candidate = straight(&format!("Symmetry: {}", axis.name), assignment);
            candidate.symmetry_axis = Some(axis.clone());
            candidates.push(candidate);
        }
    }
    if allow_curves {
        for (name, bend, assignment) in [
            ("Curve left", CURVE_BEND, &shortest),
            ("Curve right", -CURVE_BEND, &shortest),
            ("Avoid + curve left", CURVE_BEND, &collision_avoiding),
            ("Avoid + curve right", -CURVE_BEND, &collision_avoiding),
        ] {
            let route = CompassRoute::Curve(bend);
            candidates.push(CompassCandidate::new(name, assignment.clone(), route));
        }
    }
    for candidate in &mut candidates {
        candidate.measure(moves);
    }
    candidates
}

const CURVE_BEND: f32 = 0.22;

impl DrillApp {
    pub(super) fn distribute_selected_on_guide(&mut self) {
        let Some((ids, spots)) = self.guide_match("Compass", "distribute") else {
            return;
        };
        let performers: Vec<CompassPerformer> = ids
            .iter()
            .filter_map(|id| {
                Some(CompassPerformer {
                    id: *id,
                    source: self.compass_source_position(*id)?,
                    original_destination: self.editable_position(*id)?,
                })
            })
            .collect();
        if performers.len() != ids.len() {
            self.status = "A selected performer has no preceding position".into();
            return;
        }

        let sources: Vec<Point> = performers
            .iter()
            .map(|performer| performer.source)
            .collect();
        let moves = Moves {
            sources: &sources,
            targets: &spots,
        };
        let interval = self.compass_interval();
        let axes = &self.current_set().symmetry_axes;
        let candidates = compass_candidates(moves, axes, interval.is_some());
        self.status = format!(
            "Proposed compass match for {} performer(s); approve or adjust it",
            performers.len()
        );
        self.compass_preview = Some(CompassPreview {
            performers,
            spots,
            candidates,
            selected_candidate: 0,
            destination_set: self.current,
            destination_subset: self.active_subset,
            interval,
            scope: CompassScope::IncomingOnly,
        });
    }

    /// Returns the counts between the previous keyframe and the one being edited.
    fn compass_interval(&self) -> Option<CompassInterval> {
        let (set_index, destination_offset) = match self.active_subset() {
            Some(active) => (self.current, active.offset_count),
            None => {
                let previous = self.current.checked_sub(1)?;
                (previous, self.show.sets[previous].counts_to_next as f32)
            }
        };
        let source_offset = self.show.sets[set_index]
            .subsets
            .iter()
            .map(|subset| subset.offset_count)
            .filter(|offset| *offset < destination_offset)
            .max_by(f32::total_cmp)
            .unwrap_or(0.0);
        Some(CompassInterval {
            set_index,
            source_offset,
            destination_offset,
        })
    }

    /// Returns the last position a performer holds before the keyframe being edited.
    fn compass_source_position(&self, performer_id: u32) -> Option<Point> {
        let Some(interval) = self.compass_interval() else {
            return self.current_set().positions.get(&performer_id).copied();
        };
        let set = &self.show.sets[interval.set_index];
        set.subsets
            .iter()
            .filter(|subset| subset.offset_count < interval.destination_offset)
            .filter_map(|subset| Some((subset.offset_count, subset.positions.get(&performer_id)?)))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, point)| point)
            .or_else(|| set.positions.get(&performer_id))
            .copied()
    }

    pub(super) fn approve_compass_preview(&mut self) -> bool {
        let Some(preview) = self.compass_preview.take() else {
            return false;
        };
        let Some(candidate) = preview.candidate() else {
            return false;
        };
        let original_show = self.show.clone();
        self.snapshot();

        if let CompassRoute::Curve(_) = candidate.route
            && let Some(interval) = preview.interval
        {
            self.insert_compass_curve_subsets(&preview, candidate, interval);
        }
        for (performer, spot) in preview.performers.iter().zip(&candidate.assignment) {
            self.show.sets[preview.destination_set].set_position(
                preview.destination_subset,
                performer.id,
                preview.spots[*spot],
            );
        }
        if preview.scope == CompassScope::IncomingOnly {
            self.propagate_compass_assignment(&preview, candidate, &original_show);
        }
        self.status = format!(
            "Approved {} for {} performer(s)",
            candidate.name,
            preview.performers.len()
        );
        true
    }

    /// Adds keyframes that bend each path between its source and its spot.
    fn insert_compass_curve_subsets(
        &mut self,
        preview: &CompassPreview,
        candidate: &CompassCandidate,
        interval: CompassInterval,
    ) {
        let span = interval.destination_offset - interval.source_offset;
        if span <= 0.01 {
            return;
        }
        for (fraction, name) in [(1.0 / 3.0, "Curve 1"), (2.0 / 3.0, "Curve 2")] {
            let positions = preview
                .performers
                .iter()
                .zip(&candidate.assignment)
                .map(|(performer, spot)| {
                    let target = preview.spots[*spot];
                    let point = candidate.route.point_at(performer.source, target, fraction);
                    (performer.id, point)
                })
                .collect();
            let id = self.show.take_subset_id();
            self.show.sets[interval.set_index].subsets.push(Subset {
                id,
                name: name.into(),
                offset_count: interval.source_offset + span * fraction,
                positions,
            });
        }
        self.show.sets[interval.set_index].sort_subsets();
    }

    /// Keeps later formations intact by letting each performer inherit the future
    /// positions of whoever used to stand nearest to their new spot.
    fn propagate_compass_assignment(
        &mut self,
        preview: &CompassPreview,
        candidate: &CompassCandidate,
        original_show: &Show,
    ) {
        let new_positions: Vec<Point> = candidate
            .assignment
            .iter()
            .map(|spot| preview.spots[*spot])
            .collect();
        let old_positions: Vec<Point> = preview
            .performers
            .iter()
            .map(|performer| performer.original_destination)
            .collect();
        let inherited = Moves {
            sources: &new_positions,
            targets: &old_positions,
        }
        .shortest_assignment();
        // Each entry names a performer and the performer whose path they take over.
        let inheritance: Vec<(u32, u32)> = preview
            .performers
            .iter()
            .zip(inherited)
            .map(|(performer, index)| (performer.id, preview.performers[index].id))
            .collect();

        let destination_set = preview.destination_set;
        let destination_offset = preview
            .destination_subset
            .and_then(|id| original_show.sets[destination_set].subset(id))
            .map(|subset| subset.offset_count);
        self.remap_subsets(
            destination_set,
            destination_offset,
            &inheritance,
            original_show,
        );
        for set_index in destination_set + 1..self.show.sets.len() {
            let original_positions = &original_show.sets[set_index].positions;
            for (performer, inherited) in &inheritance {
                if let Some(point) = original_positions.get(inherited) {
                    self.show.sets[set_index]
                        .positions
                        .insert(*performer, *point);
                }
            }
            self.remap_subsets(set_index, None, &inheritance, original_show);
        }
    }

    fn remap_subsets(
        &mut self,
        set_index: usize,
        after_offset: Option<f32>,
        inheritance: &[(u32, u32)],
        original_show: &Show,
    ) {
        let set_start = original_show.set_start(set_index);
        for original in &original_show.sets[set_index].subsets {
            if after_offset.is_some_and(|offset| original.offset_count <= offset) {
                continue;
            }
            let Some(subset) = self.show.sets[set_index].subset_mut(original.id) else {
                continue;
            };
            let count = set_start + original.offset_count;
            for (performer, inherited) in inheritance {
                if let Some(point) = original_show.position_at(*inherited, count) {
                    subset.positions.insert(*performer, point);
                }
            }
        }
    }

    pub(super) fn compass_preview_window(&mut self, ctx: &egui::Context) {
        let Some(mut preview) = self.compass_preview.take() else {
            return;
        };
        let mut approve = false;
        let mut cancel = false;
        egui::Window::new("Compass Match Proposal")
            .default_size([theme::COMPASS_WINDOW_WIDTH, theme::COMPASS_WINDOW_HEIGHT])
            .collapsible(false)
            .resizable(true)
            .show(ctx, |ui| {
                compass_plan_controls(ui, &mut preview);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("compass_proposal_grid")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| self.compass_spot_controls(ui, &mut preview));
                });
                preview.measure_candidate();
                ui.separator();
                ui.horizontal(|ui| {
                    approve = ui.button("Approve Match").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel {
            self.status = "Cancelled compass proposal".into();
            return;
        }
        self.compass_preview = Some(preview);
        if approve {
            self.approve_compass_preview();
        }
    }

    fn compass_spot_controls(&self, ui: &mut egui::Ui, preview: &mut CompassPreview) {
        for index in 0..preview.performers.len() {
            let Some(candidate) = preview.candidate() else {
                return;
            };
            let performer_id = preview.performers[index].id;
            let label = match self.show.performer(performer_id) {
                Some(performer) => performer.label.clone(),
                None => format!("Performer {performer_id}"),
            };
            ui.label(label);

            let assigned_spot = candidate.assignment[index];
            let mut chosen_spot = assigned_spot;
            egui::ComboBox::from_id_salt(("compass_target", performer_id))
                .selected_text(format!("Spot {}", assigned_spot + 1))
                .show_ui(ui, |ui| {
                    for spot in 0..preview.spots.len() {
                        let spot_label = format!("Spot {}", spot + 1);
                        ui.selectable_value(&mut chosen_spot, spot, spot_label);
                    }
                });
            if chosen_spot != assigned_spot {
                preview.reassign(index, chosen_spot);
            }
            ui.end_row();
        }
    }
}

fn compass_plan_controls(ui: &mut egui::Ui, preview: &mut CompassPreview) {
    ui.horizontal(|ui| {
        ui.label("Plan");
        let selected_name = preview
            .candidate()
            .map_or("None", |candidate| candidate.name.as_str());
        egui::ComboBox::from_id_salt("compass_candidate")
            .selected_text(selected_name)
            .show_ui(ui, |ui| {
                for (index, candidate) in preview.candidates.iter().enumerate() {
                    let name = candidate.name.as_str();
                    ui.selectable_value(&mut preview.selected_candidate, index, name);
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Scope");
        egui::ComboBox::from_id_salt("compass_scope")
            .selected_text(preview.scope.label())
            .show_ui(ui, |ui| {
                for scope in CompassScope::ALL {
                    ui.selectable_value(&mut preview.scope, scope, scope.label());
                }
            });
    });
    if let Some(candidate) = preview.candidate() {
        ui.label(format!(
            "Total {:.1} st   Max {:.1} st   Conflicts {}",
            candidate.total_distance, candidate.maximum_distance, candidate.collision_conflicts
        ));
        if let Some(score) = candidate.symmetry_score {
            ui.label(format!(
                "Symmetry error {:.2} st   Conflicts {}",
                score.error, score.conflicts
            ));
        }
    }
}

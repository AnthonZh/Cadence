use super::*;

const UNDO_LIMIT: usize = 100;
const SMALLEST_GRID_INTERVAL: f32 = 0.125;

impl DrillApp {
    /// Saves the current show for undo. Call this before every edit.
    pub(super) fn snapshot(&mut self) {
        self.undo.push(self.show.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub(super) fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            let replaced = self.restore(previous);
            self.redo.push(replaced);
        }
    }

    pub(super) fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            let replaced = self.restore(next);
            self.undo.push(replaced);
        }
    }

    /// Swaps in a saved show and returns the one it replaced.
    fn restore(&mut self, show: Show) -> Show {
        let replaced = std::mem::replace(&mut self.show, show);
        self.current = self.current.min(self.show.sets.len() - 1);
        self.active_subset = None;
        self.dirty = true;
        replaced
    }

    pub(super) fn current_set(&self) -> &Set {
        &self.show.sets[self.current]
    }

    pub(super) fn current_set_mut(&mut self) -> &mut Set {
        &mut self.show.sets[self.current]
    }

    pub(super) fn has_next_set(&self) -> bool {
        self.current + 1 < self.show.sets.len()
    }

    pub(super) fn set_current(&mut self, index: usize) {
        self.current = index.min(self.show.sets.len() - 1);
        self.playhead = self.show.set_start(self.current);
        self.playing = false;
        self.selected_guide = None;
        self.selected_symmetry_axis = None;
        self.compass_preview = None;
        self.pick_chooser = None;
        self.active_subset = None;
    }

    /// Selects the set and subset under the playhead.
    pub(super) fn follow_playhead(&mut self) {
        self.current = (0..self.show.sets.len())
            .rev()
            .find(|index| self.playhead >= self.show.set_start(*index))
            .unwrap_or(0);
        self.active_subset = if self.has_next_set() {
            let local_count = self.local_count();
            self.current_set()
                .subset_at(local_count)
                .map(|subset| subset.id)
        } else {
            None
        };
    }

    /// Returns the playhead's count measured from the start of the current set.
    pub(super) fn local_count(&self) -> f32 {
        self.playhead - self.show.set_start(self.current)
    }

    pub(super) fn active_subset(&self) -> Option<&Subset> {
        self.current_set().subset(self.active_subset?)
    }

    /// Returns a performer's position in the keyframe being edited.
    pub(super) fn editable_position(&self, id: u32) -> Option<Point> {
        let Some(subset) = self.active_subset() else {
            return self.current_set().positions.get(&id).copied();
        };
        subset
            .positions
            .get(&id)
            .copied()
            .or_else(|| self.show.position_at(id, self.playhead))
    }

    pub(super) fn set_editable_position(&mut self, id: u32, point: Point) {
        let subset_id = self.active_subset;
        self.current_set_mut().set_position(subset_id, id, point);
    }

    pub(super) fn selected_positions(&self) -> Vec<(u32, Point)> {
        self.selected
            .iter()
            .filter_map(|id| Some((*id, self.editable_position(*id)?)))
            .collect()
    }

    pub(super) fn move_selected(&mut self, destination: impl Fn(Point) -> Point) {
        for (id, point) in self.selected_positions() {
            self.set_editable_position(id, destination(point));
        }
    }

    pub(super) fn select_only(&mut self, id: u32) {
        self.selected.clear();
        self.selected.insert(id);
    }

    pub(super) fn toggle_selected(&mut self, id: u32) {
        if !self.selected.insert(id) {
            self.selected.remove(&id);
        }
    }

    pub(super) fn add_set(&mut self) {
        self.snapshot();
        let index = self.show.add_set(self.current);
        self.set_current(index);
        self.status = format!("Created Set {}", index + 1);
    }

    pub(super) fn add_subset_at_playhead(&mut self) {
        if !self.has_next_set() {
            self.status = "A subset must be between this set and a following set".into();
            return;
        }
        let offset_count = self.local_count();
        let transition_counts = self.current_set().counts_to_next as f32;
        if offset_count <= COUNT_TOLERANCE || offset_count >= transition_counts - COUNT_TOLERANCE {
            self.status = "Choose a beat strictly between the two sets".into();
            return;
        }
        if let Some(existing) = self.current_set().subset_at(offset_count) {
            let status = format!("Selected {}", existing.name);
            self.active_subset = Some(existing.id);
            self.status = status;
            return;
        }

        // An empty selection captures everyone.
        let positions = self
            .show
            .performers
            .iter()
            .map(|performer| performer.id)
            .filter(|id| self.selected.is_empty() || self.selected.contains(id))
            .filter_map(|id| Some((id, self.show.position_at(id, self.playhead)?)))
            .collect();
        self.snapshot();
        let id = self.show.take_subset_id();
        let set = self.current_set_mut();
        set.subsets.push(Subset {
            id,
            name: format!("Subset {id}"),
            offset_count,
            positions,
        });
        set.sort_subsets();
        self.active_subset = Some(id);
        self.status = format!("Created Subset {id} at count {offset_count:.2}");
    }

    pub(super) fn delete_active_subset(&mut self) {
        let Some(id) = self.active_subset else {
            return;
        };
        self.snapshot();
        self.current_set_mut()
            .subsets
            .retain(|subset| subset.id != id);
        self.active_subset = None;
        self.status = "Deleted subset".into();
    }

    pub(super) fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.snapshot();
        let deleted = std::mem::take(&mut self.selected);
        self.show
            .performers
            .retain(|performer| !deleted.contains(&performer.id));
        for set in &mut self.show.sets {
            set.positions.retain(|id, _| !deleted.contains(id));
            for subset in &mut set.subsets {
                subset.positions.retain(|id, _| !deleted.contains(id));
            }
        }
    }

    pub(super) fn nudge(&mut self, offset: Point) {
        if self.selected.is_empty() {
            return;
        }
        self.snapshot();
        self.move_selected(|point| (point + offset).clamped_to_field());
    }

    /// Rounds to the grid without limiting the point to the field.
    pub(super) fn round_to_grid(&self, point: Point) -> Point {
        let interval = self.grid_snap_steps.max(SMALLEST_GRID_INTERVAL);
        Point::new(
            (point.x / interval).round() * interval,
            (point.y / interval).round() * interval,
        )
    }

    pub(super) fn snap_point(&self, point: Point) -> Point {
        let snapped = if self.snap_to_grid {
            self.round_to_grid(point)
        } else {
            point
        };
        snapped.clamped_to_field()
    }
}

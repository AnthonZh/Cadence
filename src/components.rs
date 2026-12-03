use super::*;
use model::Performer;

const PASTE_OFFSET: Point = Point::new(2.0, 2.0);

#[derive(Clone)]
pub struct ComponentClipboard {
    performers: Vec<(Performer, Point)>,
    guide: Option<FormationGuide>,
}

impl DrillApp {
    pub(super) fn copy_components(&mut self) {
        let performers: Vec<(Performer, Point)> = self
            .show
            .performers
            .iter()
            .filter(|performer| self.selected.contains(&performer.id))
            .filter_map(|performer| {
                Some((performer.clone(), self.editable_position(performer.id)?))
            })
            .collect();
        let guide = self.selected_guide();
        if performers.is_empty() && guide.is_none() {
            self.status = "Select dots or geometry to copy".into();
            return;
        }
        self.component_clipboard = Some(ComponentClipboard { performers, guide });
        self.status = "Copied selection".into();
    }

    pub(super) fn paste_components(&mut self) {
        let Some(clipboard) = self.component_clipboard.clone() else {
            return;
        };
        self.snapshot();
        self.selected.clear();
        self.selected_guide = None;
        for (source, point) in clipboard.performers {
            let point = point + PASTE_OFFSET;
            let label = self.unused_copy_label(&source.label);
            let id = self.show.add_performer(point);
            if let Some(performer) = self.show.performer_mut(id) {
                performer.label = label;
                performer.section = source.section;
            }
            self.set_editable_position(id, point);
            self.selected.insert(id);
        }
        if let Some(mut guide) = clipboard.guide {
            guide.translate(PASTE_OFFSET);
            self.add_guide_copy(guide);
        }
        self.status = "Pasted selection, offset 2 steps".into();
    }

    fn unused_copy_label(&self, source_label: &str) -> String {
        let is_used = |label: &str| {
            self.show
                .performers
                .iter()
                .any(|performer| performer.label == label)
        };
        let mut label = format!("{source_label} copy");
        let mut suffix = 2;
        while is_used(&label) {
            label = format!("{source_label} copy {suffix}");
            suffix += 1;
        }
        label
    }

    /// Returns the custom pivot, the guide's anchor, or the center of the selection.
    pub(super) fn component_pivot(&self) -> Option<Point> {
        if let Some(pivot) = self.component_pivot_override {
            return Some(pivot);
        }
        if let Some(guide) = self.selected_guide() {
            return Some(guide.anchor());
        }
        let positions = self.selected_positions();
        let (_, first) = *positions.first()?;
        let (minimum, maximum) =
            positions
                .iter()
                .fold((first, first), |(minimum, maximum), (_, point)| {
                    (
                        Point::new(minimum.x.min(point.x), minimum.y.min(point.y)),
                        Point::new(maximum.x.max(point.x), maximum.y.max(point.y)),
                    )
                });
        Some((minimum + maximum) * 0.5)
    }

    /// Returns the requested movement in steps. The panel edits it in yards.
    pub(super) fn component_offset(&self) -> Point {
        Point::new(
            field::yards_to_steps(self.component_translation.x),
            field::yards_to_steps(self.component_translation.y),
        )
    }

    pub(super) fn transform_components(&mut self) {
        let Some(pivot) = self.component_pivot() else {
            return;
        };
        let scale = self.component_scale;
        let angle = self.component_angle;
        if !scale.is_finite() || scale <= 0.0 || !angle.is_finite() {
            return;
        }
        let offset = self.component_offset();
        let scale_and_rotate =
            |point: Point| rotated_point(pivot, pivot + (point - pivot) * scale, angle);

        self.snapshot();
        self.move_selected(|point| scale_and_rotate(point) + offset);
        if let Some(mut guide) = self.selected_guide() {
            let anchor = guide.anchor();
            guide.transform(GuideTransform {
                translation: scale_and_rotate(anchor) - anchor + offset,
                scale,
                rotation_degrees: angle,
                mirror_x: false,
                mirror_y: false,
            });
            self.save_guide(guide);
        }
        self.status = "Transformed selection".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_transforms_about_custom_pivot_and_undo_restores() {
        let mut app = DrillApp::default();
        let id = app.show.add_performer(Point::new(12.0, 10.0));
        app.selected.insert(id);
        app.component_pivot_override = Some(Point::new(10.0, 10.0));
        app.component_angle = 90.0;
        app.component_scale = 2.0;
        app.transform_components();
        let point = app.editable_position(id).unwrap();
        assert!((point.x - 10.0).abs() < 0.001);
        assert!((point.y - 14.0).abs() < 0.001);
        app.undo();
        assert_eq!(app.editable_position(id), Some(Point::new(12.0, 10.0)));
    }

    #[test]
    fn copied_dots_keep_instruments_and_receive_unique_identity() {
        let mut app = DrillApp::default();
        let id = app.show.add_performer(Point::new(12.0, 10.0));
        app.show.performers[0].section = "Trumpet".into();
        app.selected.insert(id);
        app.copy_components();
        app.paste_components();
        assert_eq!(app.show.performers.len(), 2);
        assert_ne!(app.show.performers[0].id, app.show.performers[1].id);
        assert_ne!(app.show.performers[0].label, app.show.performers[1].label);
        assert_eq!(app.show.performers[1].section, "Trumpet");
    }
}

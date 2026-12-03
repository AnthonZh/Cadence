use super::*;

const PREFAB_FILE: &str = "formation-prefab.json";
const OUTLINE_FILE: &str = "formation-outline.txt";
const DEFAULT_SPOT_COUNT: usize = 8;

#[derive(Clone, Copy)]
pub enum ShapePreset {
    Arc,
    ThreePointArc,
    Block,
    Polygon,
    Spiral,
    Polyline,
    Fan,
    Concentric,
    Chevron,
    Text,
    Outline,
}

impl ShapePreset {
    pub const ALL: [Self; 11] = [
        Self::Arc,
        Self::ThreePointArc,
        Self::Block,
        Self::Polygon,
        Self::Spiral,
        Self::Polyline,
        Self::Fan,
        Self::Concentric,
        Self::Chevron,
        Self::Text,
        Self::Outline,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Arc => "Arc",
            Self::ThreePointArc => "3-Pt Arc",
            Self::Block => "Block",
            Self::Polygon => "Polygon",
            Self::Spiral => "Spiral",
            Self::Polyline => "Polyline",
            Self::Fan => "Fan",
            Self::Concentric => "Rings",
            Self::Chevron => "Chevron",
            Self::Text => "Text",
            Self::Outline => "Outline",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Arc => "Circular arc",
            Self::ThreePointArc => "Circular arc through three editable points",
            Self::Block => "Rows and columns",
            Self::Polygon => "Open or filled polygon",
            Self::Spiral => "Spiral path",
            Self::Polyline => "Editable joined segments",
            Self::Fan => "Rays from one pivot",
            Self::Concentric => "Concentric circles",
            Self::Chevron => "V formation",
            Self::Text => "Bitmap text formation",
            Self::Outline => "Editable closed outline",
        }
    }

    fn kind_at(self, center: Point) -> GuideKind {
        let from_center = |x: f32, y: f32| center + Point::new(x, y);
        match self {
            Self::Arc => GuideKind::Arc {
                center,
                radius: 12.0,
                start_degrees: 180.0,
                sweep_degrees: 180.0,
            },
            Self::ThreePointArc => GuideKind::ThreePointArc {
                start: from_center(-12.0, 4.0),
                through: from_center(0.0, -8.0),
                end: from_center(12.0, 4.0),
            },
            Self::Block => GuideKind::Block {
                center,
                width: 20.0,
                height: 12.0,
                rows: 4,
                columns: 6,
                stagger: false,
                rotation_degrees: 0.0,
            },
            Self::Polygon => GuideKind::Polygon {
                center,
                radius: 12.0,
                sides: 5,
                rotation_degrees: -90.0,
                filled: false,
            },
            Self::Spiral => GuideKind::Spiral {
                center,
                start_radius: 2.0,
                end_radius: 16.0,
                turns: 2.0,
                rotation_degrees: -90.0,
            },
            Self::Polyline => GuideKind::Polyline {
                points: vec![
                    from_center(-15.0, 6.0),
                    from_center(-5.0, -6.0),
                    from_center(5.0, 6.0),
                    from_center(15.0, -6.0),
                ],
                closed: false,
            },
            Self::Fan => GuideKind::Fan {
                pivot: center,
                radius: 16.0,
                start_degrees: -150.0,
                sweep_degrees: 120.0,
                rays: 5,
                spots_per_ray: 4,
            },
            Self::Concentric => GuideKind::Concentric {
                center,
                start_radius: 5.0,
                ring_spacing: 5.0,
                rings: 3,
                spots_per_ring: 12,
            },
            Self::Chevron => GuideKind::Chevron {
                left: from_center(-15.0, 8.0),
                pivot: center,
                right: from_center(15.0, 8.0),
            },
            Self::Text => GuideKind::Text {
                origin: from_center(-12.0, -5.0),
                text: "BAND".into(),
                cell_size: 1.5,
            },
            Self::Outline => GuideKind::ImportedPath {
                points: vec![
                    from_center(0.0, -10.0),
                    from_center(10.0, 0.0),
                    from_center(0.0, 10.0),
                    from_center(-10.0, 0.0),
                ],
                closed: true,
            },
        }
    }
}

impl DrillApp {
    pub(super) fn selected_guide(&self) -> Option<FormationGuide> {
        self.current_set().guide(self.selected_guide?).cloned()
    }

    pub(super) fn selected_symmetry_axis(&self) -> Option<SymmetryAxis> {
        self.current_set()
            .symmetry_axis(self.selected_symmetry_axis?)
            .cloned()
    }

    pub(super) fn add_guide(&mut self, spot_count: usize, kind: GuideKind) {
        self.snapshot();
        let id = self.show.next_guide_id();
        let guide = FormationGuide::new(id, spot_count, kind);
        self.current_set_mut().guides.push(guide);
        self.selected_guide = Some(id);
    }

    /// Adds a copy of an existing guide under a new ID and selects it.
    pub(super) fn add_guide_copy(&mut self, mut guide: FormationGuide) {
        guide.id = self.show.next_guide_id();
        self.selected_guide = Some(guide.id);
        self.current_set_mut().guides.push(guide);
    }

    pub(super) fn save_guide(&mut self, guide: FormationGuide) {
        if let Some(saved) = self.current_set_mut().guide_mut(guide.id) {
            *saved = guide;
        }
    }

    pub(super) fn add_shape(&mut self, preset: ShapePreset) {
        let kind = preset.kind_at(self.insertion_point());
        self.add_guide(self.selected.len().max(DEFAULT_SPOT_COUNT), kind);
        self.show_inspector = true;
        self.status = "Added formation shape".into();
    }

    fn insertion_point(&self) -> Point {
        self.cursor_field
            .unwrap_or(Point::new(FIELD_W * 0.5, FIELD_H * 0.5))
    }

    pub(super) fn add_symmetry_axis(&mut self) {
        let x = self.insertion_point().x;
        let id = self.show.next_symmetry_axis_id();
        self.snapshot();
        self.current_set_mut().symmetry_axes.push(SymmetryAxis {
            id,
            name: format!("Axis {id}"),
            start: Point::new(x, 0.0),
            end: Point::new(x, FIELD_H),
            threshold_steps: 2.0,
            mode: SymmetryMode::Try,
        });
        self.selected_symmetry_axis = Some(id);
        self.selected_guide = None;
        self.show_inspector = true;
        self.status = format!("Added symmetry Axis {id}");
    }

    /// Returns the selected performers and the guide spots when their counts match.
    pub(super) fn guide_match(&mut self, tool: &str, verb: &str) -> Option<(Vec<u32>, Vec<Point>)> {
        let Some(guide) = self.selected_guide() else {
            self.status = "Select a formation guide first".into();
            return None;
        };
        if self.selected.is_empty() {
            self.status = format!("Select performers to {verb}");
            return None;
        }
        let spots = guide.spots();
        if self.selected.len() != spots.len() {
            self.status = format!(
                "{tool} needs {} selected performer(s); {} selected",
                spots.len(),
                self.selected.len()
            );
            return None;
        }
        Some((self.selected.iter().copied().collect(), spots))
    }

    pub(super) fn project_selected_to_guide(&mut self) {
        let Some((ids, spots)) = self.guide_match("Project", "snap") else {
            return;
        };
        let sources: Vec<Point> = ids
            .iter()
            .filter_map(|id| self.editable_position(*id))
            .collect();
        let assignment = Moves {
            sources: &sources,
            targets: &spots,
        }
        .shortest_assignment();
        self.snapshot();
        for (id, spot) in ids.iter().zip(assignment) {
            self.set_editable_position(*id, spots[spot]);
        }
        self.status = format!(
            "Projected {} performer(s) uniformly to guide spots",
            ids.len()
        );
    }

    fn guide_offset(&self) -> Point {
        Point::new(
            field::yards_to_steps(self.guide_offset_x_yards),
            field::yards_to_steps(self.guide_offset_y_yards),
        )
    }

    pub(super) fn duplicate_selected_guide(&mut self) {
        let Some(mut guide) = self.selected_guide() else {
            return;
        };
        self.snapshot();
        guide.translate(self.guide_offset());
        self.add_guide_copy(guide);
        self.status = "Created offset guide copy".into();
    }

    pub(super) fn apply_selected_guide_transform(&mut self, mirror_x: bool, mirror_y: bool) {
        let Some(mut guide) = self.selected_guide() else {
            return;
        };
        self.snapshot();
        guide.transform(GuideTransform {
            translation: self.guide_offset(),
            scale: self.guide_scale,
            rotation_degrees: self.guide_rotation_degrees,
            mirror_x,
            mirror_y,
        });
        self.save_guide(guide);
        self.guide_offset_x_yards = 0.0;
        self.guide_offset_y_yards = 0.0;
        self.guide_rotation_degrees = 0.0;
        self.guide_scale = 1.0;
        self.status = "Transformed formation guide".into();
    }

    pub(super) fn convert_selected_guide_to_spline(&mut self) {
        let Some(mut guide) = self.selected_guide() else {
            return;
        };
        self.snapshot();
        guide.convert_to_spline();
        self.save_guide(guide);
    }

    pub(super) fn split_selected_guide(&mut self) {
        let Some(mut guide) = self.selected_guide() else {
            return;
        };
        let path = guide.first_path().unwrap_or_default();
        if path.len() < 4 {
            self.status = "This guide needs at least four sampled points to split".into();
            return;
        }

        // Both halves keep the middle point so the paths still touch.
        let middle = path.len() / 2;
        let open_path = |points: &[Point]| GuideKind::Polyline {
            points: points.to_vec(),
            closed: false,
        };
        self.snapshot();
        guide.kind = open_path(&path[..=middle]);
        self.save_guide(guide.clone());
        guide.kind = open_path(&path[middle..]);
        self.add_guide_copy(guide);
        self.status = "Split guide into two editable paths".into();
    }

    pub(super) fn join_selected_to_nearest(&mut self) {
        let Some(selected) = self.selected_guide() else {
            return;
        };
        let Some(selected_path) = selected.first_path() else {
            return;
        };
        let nearest = self
            .current_set()
            .guides
            .iter()
            .filter(|guide| guide.id != selected.id)
            .filter_map(|guide| {
                let (gap, joined) = join_at_nearest_ends(&selected_path, &guide.first_path()?)?;
                Some((guide.id, gap, joined))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((other_id, _, points)) = nearest else {
            self.status = "No other path is available to join".into();
            return;
        };

        self.snapshot();
        let set = self.current_set_mut();
        if let Some(saved) = set.guide_mut(selected.id) {
            saved.kind = GuideKind::Polyline {
                points,
                closed: false,
            };
        }
        set.guides.retain(|guide| guide.id != other_id);
        self.status = "Joined selected guide to the nearest path".into();
    }

    pub(super) fn save_selected_prefab(&mut self) {
        let Some(guide) = self.selected_guide() else {
            return;
        };
        let result = serde_json::to_vec_pretty(&guide)
            .map_err(|error| error.to_string())
            .and_then(|bytes| fs::write(PREFAB_FILE, bytes).map_err(|error| error.to_string()));
        self.status = match result {
            Ok(()) => format!("Saved {PREFAB_FILE}"),
            Err(error) => format!("Could not save prefab: {error}"),
        };
    }

    pub(super) fn insert_saved_prefab(&mut self) {
        let result = fs::read(PREFAB_FILE)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                serde_json::from_slice::<FormationGuide>(&bytes).map_err(|error| error.to_string())
            });
        let mut guide = match result {
            Ok(guide) => guide,
            Err(error) => {
                self.status = format!("Could not load prefab: {error}");
                return;
            }
        };
        self.snapshot();
        guide.translate(self.insertion_point() - guide.anchor());
        self.add_guide_copy(guide);
        self.status = "Inserted saved formation prefab".into();
    }

    pub(super) fn import_outline_file(&mut self) {
        let text = match fs::read_to_string(OUTLINE_FILE) {
            Ok(text) => text,
            Err(error) => {
                self.status = format!("Could not import outline: {error}");
                return;
            }
        };
        let points = parse_outline(&text);
        if points.len() < 2 {
            self.status = format!("{OUTLINE_FILE} needs at least two X,Y yard pairs");
            return;
        }
        let kind = GuideKind::ImportedPath {
            points,
            closed: true,
        };
        self.add_guide(self.selected.len().max(DEFAULT_SPOT_COUNT), kind);
        self.status = format!("Imported {OUTLINE_FILE}");
    }
}

/// Joins two paths where their ends are closest. Returns the gap and the joined path.
fn join_at_nearest_ends(first: &[Point], second: &[Point]) -> Option<(f32, Vec<Point>)> {
    let (first_start, first_end) = (*first.first()?, *first.last()?);
    let (second_start, second_end) = (*second.first()?, *second.last()?);
    let (gap, reverse_first, reverse_second) = [
        (first_end.distance(second_start), false, false),
        (first_end.distance(second_end), false, true),
        (first_start.distance(second_start), true, false),
        (first_start.distance(second_end), true, true),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))?;

    let mut joined = first.to_vec();
    if reverse_first {
        joined.reverse();
    }
    let mut remaining = second.to_vec();
    if reverse_second {
        remaining.reverse();
    }
    joined.extend(remaining.into_iter().skip(1));
    Some((gap, joined))
}

/// Reads X,Y yard pairs. Any character that cannot belong to a number separates values.
fn parse_outline(text: &str) -> Vec<Point> {
    let is_numeric = |character: char| {
        character.is_ascii_digit() || matches!(character, '.' | '-' | '+' | 'e' | 'E')
    };
    let yards: Vec<f32> = text
        .split(|character| !is_numeric(character))
        .filter_map(|value| value.parse().ok())
        .collect();
    yards
        .chunks_exact(2)
        .map(|pair| {
            let point = Point::new(
                field::yards_to_steps(pair[0]),
                field::yards_to_steps(pair[1]),
            );
            point.clamped_to_field()
        })
        .collect()
}

use crate::field;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    ops::{Add, Mul, Sub},
    path::Path,
};

pub const FILE_EXTENSION: &str = "mdrill";
/// Counts closer together than this refer to the same moment.
pub const COUNT_TOLERANCE: f32 = 0.001;
const FILE_HEADER: &[u8] = b"MARCHING_DRILL_DOCUMENT\n1\n";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Returns the point at `radius` from `center`, with the angle in radians.
    pub fn on_circle(center: Self, radius: f32, angle: f32) -> Self {
        Self::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        )
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }

    pub fn distance(self, other: Self) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }

    pub fn clamped_to_field(self) -> Self {
        Self::new(
            self.x.clamp(0.0, field::LENGTH_STEPS),
            self.y.clamp(0.0, field::WIDTH_STEPS),
        )
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f32> for Point {
    type Output = Self;

    fn mul(self, scale: f32) -> Self {
        Self::new(self.x * scale, self.y * scale)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Performer {
    pub id: u32,
    pub label: String,
    pub section: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Set {
    pub name: String,
    pub counts_to_next: u32,
    pub positions: BTreeMap<u32, Point>,
    #[serde(default)]
    pub guides: Vec<FormationGuide>,
    #[serde(default)]
    pub subsets: Vec<Subset>,
    #[serde(default)]
    pub symmetry_axes: Vec<SymmetryAxis>,
    #[serde(default)]
    pub timing: BTreeMap<u32, MoveTiming>,
    #[serde(default)]
    pub constraints: Vec<SketchConstraint>,
}

impl Set {
    fn new(
        name: String,
        positions: BTreeMap<u32, Point>,
        symmetry_axes: Vec<SymmetryAxis>,
    ) -> Self {
        Self {
            name,
            counts_to_next: 8,
            positions,
            guides: vec![],
            subsets: vec![],
            symmetry_axes,
            timing: BTreeMap::new(),
            constraints: vec![],
        }
    }

    pub fn guide(&self, id: u32) -> Option<&FormationGuide> {
        self.guides.iter().find(|guide| guide.id == id)
    }

    pub fn guide_mut(&mut self, id: u32) -> Option<&mut FormationGuide> {
        self.guides.iter_mut().find(|guide| guide.id == id)
    }

    pub fn subset(&self, id: u32) -> Option<&Subset> {
        self.subsets.iter().find(|subset| subset.id == id)
    }

    pub fn subset_mut(&mut self, id: u32) -> Option<&mut Subset> {
        self.subsets.iter_mut().find(|subset| subset.id == id)
    }

    /// Finds the subset that sits on a count, measured from the start of this set.
    pub fn subset_at(&self, offset_count: f32) -> Option<&Subset> {
        self.subsets
            .iter()
            .find(|subset| (subset.offset_count - offset_count).abs() < COUNT_TOLERANCE)
    }

    pub fn symmetry_axis(&self, id: u32) -> Option<&SymmetryAxis> {
        self.symmetry_axes.iter().find(|axis| axis.id == id)
    }

    pub fn symmetry_axis_mut(&mut self, id: u32) -> Option<&mut SymmetryAxis> {
        self.symmetry_axes.iter_mut().find(|axis| axis.id == id)
    }

    pub fn sort_subsets(&mut self) {
        self.subsets
            .sort_by(|a, b| a.offset_count.total_cmp(&b.offset_count));
    }

    /// Moves a performer in a subset, or in the set itself when no subset is given.
    pub fn set_position(&mut self, subset_id: Option<u32>, performer_id: u32, point: Point) {
        if let Some(subset) = subset_id.and_then(|id| self.subset_mut(id)) {
            subset.positions.insert(performer_id, point);
        } else if let Some(saved) = self.positions.get_mut(&performer_id) {
            *saved = point;
        }
    }

    /// Interpolates a performer from this set, through its subsets, into the next set.
    fn position_toward(&self, next: &Self, id: u32, local_count: f32) -> Option<Point> {
        let transition_counts = self.counts_to_next as f32;
        let local_count = match self.timing.get(&id) {
            Some(timing) => timing.progress(local_count) * transition_counts,
            None => local_count,
        };

        let mut keyframes: Vec<(f32, Point)> = self
            .subsets
            .iter()
            .filter_map(|subset| Some((subset.offset_count, *subset.positions.get(&id)?)))
            .collect();
        keyframes.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Walk forward until the keyframe that ends the current move.
        let mut previous_count = 0.0;
        let mut previous = *self.positions.get(&id)?;
        for (count, point) in keyframes {
            if local_count <= count {
                let t = move_progress(previous_count, count, local_count);
                return Some(previous.lerp(point, t));
            }
            previous_count = count;
            previous = point;
        }
        let t = move_progress(previous_count, transition_counts, local_count);
        Some(previous.lerp(*next.positions.get(&id)?, t))
    }

    fn is_valid(&self, performers: &[Performer]) -> bool {
        let transition_counts = self.counts_to_next as f32;
        self.counts_to_next > 0
            && self
                .timing
                .values()
                .all(|timing| timing.fits_in(transition_counts))
            && self
                .subsets
                .iter()
                .all(|subset| subset.offset_count > 0.0 && subset.offset_count < transition_counts)
            && self.symmetry_axes.iter().all(SymmetryAxis::is_valid)
            && performers
                .iter()
                .all(|performer| self.positions.contains_key(&performer.id))
    }
}

fn move_progress(start: f32, end: f32, count: f32) -> f32 {
    let span = end - start;
    if span <= f32::EPSILON {
        return 1.0;
    }
    ((count - start) / span).clamp(0.0, 1.0)
}

/// Delays and paces one performer inside a transition. All lengths are in counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveTiming {
    pub delay: f32,
    pub move_counts: f32,
    pub pace: f32,
}

impl MoveTiming {
    fn progress(&self, local_count: f32) -> f32 {
        ((local_count - self.delay) * self.pace / self.move_counts).clamp(0.0, 1.0)
    }

    fn fits_in(&self, transition_counts: f32) -> bool {
        self.delay.is_finite()
            && self.delay >= 0.0
            && self.move_counts.is_finite()
            && self.move_counts > 0.0
            && self.pace.is_finite()
            && self.pace > 0.0
            && self.delay + self.move_counts / self.pace <= transition_counts + COUNT_TOLERANCE
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchConstraint {
    pub subset: Option<u32>,
    pub rule: SketchRule,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SketchRule {
    FixedGuidePivot { guide: u32, point: Point },
    OnGuide { guide: u32, performers: Vec<u32> },
    Fixed { performer: u32, point: Point },
    Symmetry { axis: u32, pairs: Vec<(u32, u32)> },
    Concentric { guide: u32, reference: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subset {
    pub id: u32,
    pub name: String,
    pub offset_count: f32,
    pub positions: BTreeMap<u32, Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SymmetryMode {
    Perfect,
    Try,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymmetryAxis {
    pub id: u32,
    pub name: String,
    pub start: Point,
    pub end: Point,
    pub threshold_steps: f32,
    pub mode: SymmetryMode,
}

impl SymmetryAxis {
    fn is_valid(&self) -> bool {
        self.start.is_finite()
            && self.end.is_finite()
            && self.threshold_steps.is_finite()
            && self.threshold_steps >= 0.0
            && self.start.distance(self.end) > f32::EPSILON
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormationGuide {
    pub id: u32,
    pub spacing_steps: f32,
    #[serde(default = "default_spot_count")]
    pub spot_count: usize,
    #[serde(default = "default_fill_guide")]
    pub fill_guide: bool,
    #[serde(default)]
    pub reverse_spots: bool,
    pub kind: GuideKind,
}

fn default_spot_count() -> usize {
    8
}

fn default_fill_guide() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GuideKind {
    Line {
        start: Point,
        end: Point,
    },
    Circle {
        center: Point,
        radius: f32,
    },
    Spline {
        start: Point,
        control_1: Point,
        control_2: Point,
        end: Point,
    },
    Arc {
        center: Point,
        radius: f32,
        start_degrees: f32,
        sweep_degrees: f32,
    },
    ThreePointArc {
        start: Point,
        through: Point,
        end: Point,
    },
    Block {
        center: Point,
        width: f32,
        height: f32,
        rows: usize,
        columns: usize,
        stagger: bool,
        rotation_degrees: f32,
    },
    Polygon {
        center: Point,
        radius: f32,
        sides: usize,
        rotation_degrees: f32,
        filled: bool,
    },
    Spiral {
        center: Point,
        start_radius: f32,
        end_radius: f32,
        turns: f32,
        rotation_degrees: f32,
    },
    Polyline {
        points: Vec<Point>,
        closed: bool,
    },
    Fan {
        pivot: Point,
        radius: f32,
        start_degrees: f32,
        sweep_degrees: f32,
        rays: usize,
        spots_per_ray: usize,
    },
    Concentric {
        center: Point,
        start_radius: f32,
        ring_spacing: f32,
        rings: usize,
        spots_per_ring: usize,
    },
    Chevron {
        left: Point,
        pivot: Point,
        right: Point,
    },
    Text {
        origin: Point,
        text: String,
        cell_size: f32,
    },
    ImportedPath {
        points: Vec<Point>,
        closed: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Show {
    pub version: u32,
    pub name: String,
    pub performers: Vec<Performer>,
    pub sets: Vec<Set>,
    pub next_id: u32,
    #[serde(default = "default_next_subset_id")]
    pub next_subset_id: u32,
    #[serde(default)]
    pub music: MusicSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicSettings {
    pub path: Option<String>,
    pub bpm: f32,
    pub offset_seconds: f32,
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            path: None,
            bpm: 120.0,
            offset_seconds: 0.0,
        }
    }
}

fn default_next_subset_id() -> u32 {
    1
}

impl Default for Show {
    fn default() -> Self {
        Self {
            version: 1,
            name: "Untitled drill".into(),
            performers: vec![],
            sets: vec![Set::new("Set 1".into(), BTreeMap::new(), vec![])],
            next_id: 1,
            next_subset_id: 1,
            music: MusicSettings::default(),
        }
    }
}

impl Show {
    pub fn add_performer(&mut self, at: Point) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.performers.push(Performer {
            id,
            label: format!("P{id}"),
            section: "Band".into(),
        });
        for set in &mut self.sets {
            set.positions.insert(id, at);
        }
        id
    }

    pub fn add_set(&mut self, from: usize) -> usize {
        let positions = self.sets[from].positions.clone();
        let symmetry_axes = self.sets[from].symmetry_axes.clone();
        let new_set = Set::new(format!("Set {}", from + 2), positions, symmetry_axes);
        self.sets.insert(from + 1, new_set);
        for (index, set) in self.sets.iter_mut().enumerate() {
            set.name = format!("Set {}", index + 1);
        }
        from + 1
    }

    pub fn assign_instrument(&mut self, selected: &BTreeSet<u32>, instrument: &str) {
        let prefix = instrument_prefix(instrument);
        let mut used: HashSet<String> = self
            .performers
            .iter()
            .filter(|performer| !selected.contains(&performer.id))
            .map(|performer| performer.label.to_ascii_uppercase())
            .collect();
        let mut next = 1;
        for performer in self
            .performers
            .iter_mut()
            .filter(|performer| selected.contains(&performer.id))
        {
            loop {
                let label = format!("{prefix}{next}");
                next += 1;
                if used.insert(label.clone()) {
                    performer.section = instrument.into();
                    performer.label = label;
                    break;
                }
            }
        }
    }

    pub fn performer(&self, id: u32) -> Option<&Performer> {
        self.performers.iter().find(|performer| performer.id == id)
    }

    pub fn performer_mut(&mut self, id: u32) -> Option<&mut Performer> {
        self.performers
            .iter_mut()
            .find(|performer| performer.id == id)
    }

    /// Reserves an ID that no subset in the show has used.
    pub fn take_subset_id(&mut self) -> u32 {
        let highest_id = self
            .sets
            .iter()
            .flat_map(|set| &set.subsets)
            .map(|subset| subset.id)
            .max()
            .unwrap_or(0);
        let id = self.next_subset_id.max(highest_id + 1);
        self.next_subset_id = id + 1;
        id
    }

    pub fn next_symmetry_axis_id(&self) -> u32 {
        self.sets
            .iter()
            .flat_map(|set| &set.symmetry_axes)
            .map(|axis| axis.id)
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn next_guide_id(&self) -> u32 {
        self.sets
            .iter()
            .flat_map(|set| &set.guides)
            .map(|guide| guide.id)
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn total_counts(&self) -> u32 {
        self.sets
            .iter()
            .take(self.sets.len().saturating_sub(1))
            .map(|set| set.counts_to_next)
            .sum()
    }
    /// Returns where a performer stands at a count measured from the start of the show.
    pub fn position_at(&self, id: u32, count: f32) -> Option<Point> {
        let mut start = 0.0;
        for pair in self.sets.windows(2) {
            let transition_counts = pair[0].counts_to_next as f32;
            let end = start + transition_counts;
            if count <= end {
                let local_count = (count - start).clamp(0.0, transition_counts);
                return pair[0].position_toward(&pair[1], id, local_count);
            }
            start = end;
        }
        self.sets.last()?.positions.get(&id).copied()
    }

    pub fn set_start(&self, index: usize) -> f32 {
        self.sets
            .iter()
            .take(index)
            .map(|set| set.counts_to_next)
            .sum::<u32>() as f32
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.sets.is_empty() {
            return Err("Unsupported or empty show".into());
        }
        if !self.music.bpm.is_finite()
            || self.music.bpm <= 0.0
            || !self.music.offset_seconds.is_finite()
            || self.music.offset_seconds < 0.0
        {
            return Err("Show has invalid music timing".into());
        }
        if !self.sets.iter().all(|set| set.is_valid(&self.performers)) {
            return Err("Show has missing positions or zero-count transitions".into());
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let payload = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        let mut bytes = Vec::with_capacity(FILE_HEADER.len() + payload.len());
        bytes.extend_from_slice(FILE_HEADER);
        bytes.extend_from_slice(&payload);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, bytes).map_err(|error| error.to_string())?;
        fs::rename(tmp, path).map_err(|error| error.to_string())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| error.to_string())?;
        let payload = bytes.strip_prefix(FILE_HEADER).unwrap_or(&bytes);
        let show: Self = serde_json::from_slice(payload).map_err(|error| error.to_string())?;
        show.validate()?;
        Ok(show)
    }
}

fn instrument_prefix(instrument: &str) -> String {
    match instrument.trim().to_ascii_lowercase().as_str() {
        "flute" | "piccolo" => "FL".into(),
        "clarinet" | "bass clarinet" => "CL".into(),
        "alto saxophone" => "AS".into(),
        "tenor saxophone" => "TS".into(),
        "baritone saxophone" => "BS".into(),
        "trumpet" => "T".into(),
        "mellophone" | "french horn" => "M".into(),
        "trombone" => "TB".into(),
        "baritone" | "euphonium" => "B".into(),
        "tuba" | "sousaphone" => "S".into(),
        "snare drum" => "SD".into(),
        "tenor drums" => "Q".into(),
        "bass drum" => "BD".into(),
        "cymbals" => "CY".into(),
        "front ensemble" => "FE".into(),
        "color guard" => "CG".into(),
        "drum major" => "DM".into(),
        _ => {
            let prefix: String = instrument
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(3)
                .flat_map(char::to_uppercase)
                .collect();
            if prefix.is_empty() {
                "P".into()
            } else {
                prefix
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interpolates_and_keeps_ids_across_sets() {
        let mut show = Show::default();
        let id = show.add_performer(Point::new(0.0, 0.0));
        show.add_set(0);
        show.sets[1].positions.insert(id, Point::new(8.0, 0.0));
        assert_eq!(show.position_at(id, 4.0), Some(Point::new(4.0, 0.0)));
        assert_eq!(show.position_at(id, 8.0), Some(Point::new(8.0, 0.0)));
    }

    #[test]
    fn interpolates_through_partial_subset_keyframes() {
        let mut show = Show::default();
        let first = show.add_performer(Point::new(0.0, 0.0));
        let second = show.add_performer(Point::new(0.0, 10.0));
        show.add_set(0);
        show.sets[1].positions.insert(first, Point::new(8.0, 0.0));
        show.sets[1].positions.insert(second, Point::new(8.0, 10.0));
        show.sets[0].subsets.push(Subset {
            id: 1,
            name: "Subset 1".into(),
            offset_count: 4.0,
            positions: BTreeMap::from([(first, Point::new(2.0, 4.0))]),
        });

        assert_eq!(show.position_at(first, 4.0), Some(Point::new(2.0, 4.0)));
        assert_eq!(show.position_at(first, 6.0), Some(Point::new(5.0, 2.0)));
        assert_eq!(show.position_at(second, 4.0), Some(Point::new(4.0, 10.0)));
    }

    #[test]
    fn interpolates_through_multiple_fractional_subsets() {
        let mut show = Show::default();
        let id = show.add_performer(Point::new(0.0, 0.0));
        show.add_set(0);
        show.sets[1].positions.insert(id, Point::new(8.0, 0.0));
        show.sets[0].subsets = vec![
            Subset {
                id: 1,
                name: "A".into(),
                offset_count: 2.5,
                positions: BTreeMap::from([(id, Point::new(1.0, 3.0))]),
            },
            Subset {
                id: 2,
                name: "B".into(),
                offset_count: 6.25,
                positions: BTreeMap::from([(id, Point::new(7.0, 3.0))]),
            },
        ];

        assert_eq!(show.position_at(id, 2.5), Some(Point::new(1.0, 3.0)));
        assert_eq!(show.position_at(id, 6.25), Some(Point::new(7.0, 3.0)));
        assert_eq!(show.position_at(id, 7.125), Some(Point::new(7.5, 1.5)));
    }

    #[test]
    fn save_and_reopen_preserves_fractional_subsets() {
        let mut show = Show::default();
        let id = show.add_performer(Point::new(0.0, 0.0));
        show.add_set(0);
        show.sets[0].subsets.push(Subset {
            id: 7,
            name: "2-and".into(),
            offset_count: 2.5,
            positions: BTreeMap::from([(id, Point::new(3.0, 4.0))]),
        });
        show.next_subset_id = 8;
        let path =
            std::env::temp_dir().join(format!("cadence-subset-test-{}.json", std::process::id()));
        show.save(&path).unwrap();
        let loaded = Show::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        assert_eq!(loaded.next_subset_id, 8);
        assert_eq!(loaded.sets[0].subsets[0].name, "2-and");
        assert_eq!(loaded.position_at(id, 2.5), Some(Point::new(3.0, 4.0)));
    }

    #[test]
    fn save_and_reopen_preserves_positions() {
        let mut show = Show::default();
        let id = show.add_performer(Point::new(18.0, 30.0));
        show.add_set(0);
        show.sets[1].positions.insert(id, Point::new(26.0, 30.0));
        let path = std::env::temp_dir().join(format!("cadence-test-{}.json", std::process::id()));
        show.save(&path).unwrap();
        let loaded = Show::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.position_at(id, 8.0), Some(Point::new(26.0, 30.0)));
    }

    #[test]
    fn project_files_have_a_versioned_document_header() {
        let show = Show::default();
        let path =
            std::env::temp_dir().join(format!("cadence-format-test-{}.mdrill", std::process::id()));
        show.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        assert!(bytes.starts_with(FILE_HEADER));
    }

    #[test]
    fn assigning_an_instrument_labels_the_whole_selection_uniquely() {
        let mut show = Show::default();
        let first = show.add_performer(Point::new(0.0, 0.0));
        let second = show.add_performer(Point::new(1.0, 0.0));
        let existing = show.add_performer(Point::new(2.0, 0.0));
        show.performers[2].label = "T1".into();
        show.performers[2].section = "Trumpet".into();
        show.assign_instrument(&BTreeSet::from([first, second]), "Trumpet");

        assert_eq!(show.performers[0].section, "Trumpet");
        assert_eq!(show.performers[0].label, "T2");
        assert_eq!(show.performers[1].label, "T3");
        assert_eq!(show.performers[2].id, existing);
        assert_eq!(show.performers[2].label, "T1");
    }

    #[test]
    fn old_projects_without_guides_still_open() {
        let json = r#"{
            "version": 1,
            "name": "Legacy",
            "performers": [],
            "sets": [{"name":"Set 1","counts_to_next":8,"positions":{}}],
            "next_id": 1
        }"#;
        let show: Show = serde_json::from_str(json).unwrap();
        assert!(show.sets[0].guides.is_empty());
        assert!(show.sets[0].subsets.is_empty());
        assert!(show.sets[0].symmetry_axes.is_empty());
        assert_eq!(show.next_subset_id, 1);
        assert_eq!(show.music, MusicSettings::default());
    }

    #[test]
    fn save_and_reopen_preserves_music_timing() {
        let show = Show {
            music: MusicSettings {
                path: Some("music/show.wav".into()),
                bpm: 168.0,
                offset_seconds: 2.75,
            },
            ..Show::default()
        };
        let path =
            std::env::temp_dir().join(format!("cadence-music-test-{}.mdrill", std::process::id()));
        show.save(&path).unwrap();
        let loaded = Show::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        assert_eq!(loaded.music, show.music);
    }

    #[test]
    fn old_guides_receive_a_default_spot_count() {
        let json = r#"{
            "id": 3,
            "spacing_steps": 2.0,
            "kind": {"Line":{"start":{"x":0.0,"y":0.0},"end":{"x":8.0,"y":0.0}}}
        }"#;
        let guide: FormationGuide = serde_json::from_str(json).unwrap();
        assert_eq!(guide.spot_count, 8);
        assert!(guide.fill_guide);
        assert!(!guide.reverse_spots);
    }

    #[test]
    fn first_set_starts_at_positive_zero() {
        let start = Show::default().set_start(0);
        assert_eq!(format!("{start:.2}"), "0.00");
    }
}

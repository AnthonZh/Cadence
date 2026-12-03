use crate::{
    geometry::{
        CircularArc, circle_path, cubic_point, evenly_spaced_on_paths, path_length, point_on_path,
        polygon_path, project_to_segment, rotated_point,
    },
    model::{FormationGuide, GuideKind, Point},
};
use std::f32::consts::{FRAC_PI_2, TAU};

const SPLINE_SEGMENTS: usize = 64;
const SPIRAL_SEGMENTS: usize = 128;
const GLYPH_COLUMNS: usize = 5;

/// Scales and rotates a guide about its anchor, then moves it.
#[derive(Clone, Copy)]
pub struct GuideTransform {
    pub translation: Point,
    pub scale: f32,
    pub rotation_degrees: f32,
    pub mirror_x: bool,
    pub mirror_y: bool,
}

impl GuideTransform {
    pub fn translation(translation: Point) -> Self {
        Self {
            translation,
            scale: 1.0,
            rotation_degrees: 0.0,
            mirror_x: false,
            mirror_y: false,
        }
    }
}

impl GuideKind {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Line { .. } => "Line guide",
            Self::Circle { .. } => "Circle guide",
            Self::Spline { .. } => "Spline guide",
            Self::Arc { .. } => "Arc guide",
            Self::ThreePointArc { .. } => "Three-point arc",
            Self::Block { .. } => "Block / grid",
            Self::Polygon { .. } => "Polygon",
            Self::Spiral { .. } => "Spiral",
            Self::Polyline { .. } => "Freeform polyline",
            Self::Fan { .. } => "Fan / wedge",
            Self::Concentric { .. } => "Concentric rings",
            Self::Chevron { .. } => "Chevron",
            Self::Text { .. } => "Text formation",
            Self::ImportedPath { .. } => "Imported outline",
        }
    }
}

impl FormationGuide {
    pub fn new(id: u32, spot_count: usize, kind: GuideKind) -> Self {
        Self {
            id,
            spacing_steps: 2.0,
            spot_count,
            fill_guide: true,
            reverse_spots: false,
            kind,
        }
    }

    /// Returns the lines that draw this guide. Text guides consist of spots only.
    pub fn paths(&self) -> Vec<Vec<Point>> {
        match &self.kind {
            GuideKind::Line { start, end } => vec![vec![*start, *end]],
            GuideKind::Circle { center, radius } => vec![circle_path(*center, *radius)],
            GuideKind::Spline {
                start,
                control_1,
                control_2,
                end,
            } => {
                let curve = (0..=SPLINE_SEGMENTS)
                    .map(|index| {
                        let t = index as f32 / SPLINE_SEGMENTS as f32;
                        cubic_point(*start, *control_1, *control_2, *end, t)
                    })
                    .collect();
                vec![curve]
            }
            GuideKind::Arc {
                center,
                radius,
                start_degrees,
                sweep_degrees,
            } => {
                let arc = CircularArc {
                    center: *center,
                    radius: *radius,
                    start_degrees: *start_degrees,
                    sweep_degrees: *sweep_degrees,
                };
                vec![arc.path()]
            }
            GuideKind::ThreePointArc {
                start,
                through,
                end,
            } => match CircularArc::through_points(*start, *through, *end) {
                Some(arc) => vec![arc.path()],
                None => vec![vec![*start, *through, *end]],
            },
            GuideKind::Block {
                center,
                width,
                height,
                rotation_degrees,
                ..
            } => {
                let half_width = width * 0.5;
                let half_height = height * 0.5;
                let outline = [
                    (-1.0, -1.0),
                    (1.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (-1.0, -1.0),
                ]
                .into_iter()
                .map(|(x, y)| {
                    let corner = *center + Point::new(x * half_width, y * half_height);
                    rotated_point(*center, corner, *rotation_degrees)
                })
                .collect();
                vec![outline]
            }
            GuideKind::Polygon {
                center,
                radius,
                sides,
                rotation_degrees,
                ..
            } => vec![polygon_path(
                *center,
                *radius,
                (*sides).clamp(3, 32),
                *rotation_degrees,
            )],
            GuideKind::Spiral {
                center,
                start_radius,
                end_radius,
                turns,
                rotation_degrees,
            } => {
                let spiral = (0..=SPIRAL_SEGMENTS)
                    .map(|index| {
                        let t = index as f32 / SPIRAL_SEGMENTS as f32;
                        let radius = start_radius + (end_radius - start_radius) * t;
                        let degrees = rotation_degrees + turns * 360.0 * t;
                        Point::on_circle(*center, radius, degrees.to_radians())
                    })
                    .collect();
                vec![spiral]
            }
            GuideKind::Polyline { points, closed } | GuideKind::ImportedPath { points, closed } => {
                let mut path = points.clone();
                if *closed && path.len() > 2 && path.first() != path.last() {
                    path.push(path[0]);
                }
                vec![path]
            }
            GuideKind::Fan {
                pivot,
                radius,
                start_degrees,
                sweep_degrees,
                rays,
                ..
            } => {
                let rays = (*rays).max(1);
                (0..rays)
                    .map(|ray| {
                        let angle = fan_ray_angle(*start_degrees, *sweep_degrees, ray, rays);
                        vec![*pivot, Point::on_circle(*pivot, *radius, angle)]
                    })
                    .collect()
            }
            GuideKind::Concentric {
                center,
                start_radius,
                ring_spacing,
                rings,
                ..
            } => (0..(*rings).max(1))
                .map(|ring| circle_path(*center, start_radius + ring_spacing * ring as f32))
                .collect(),
            GuideKind::Chevron { left, pivot, right } => vec![vec![*left, *pivot, *right]],
            GuideKind::Text { .. } => vec![],
        }
    }

    /// Returns the first path when it has enough points to follow.
    pub fn first_path(&self) -> Option<Vec<Point>> {
        self.paths()
            .into_iter()
            .next()
            .filter(|path| path.len() >= 2)
    }

    /// Returns the performer positions in the order they should be filled.
    pub fn spots(&self) -> Vec<Point> {
        let count = self.spot_count.clamp(1, 256);
        let mut spots = match &self.kind {
            GuideKind::Block { .. } => self.block_spots(),
            GuideKind::Polygon {
                center,
                radius,
                sides,
                rotation_degrees,
                filled: true,
            } => filled_polygon_spots(*center, *radius, *sides, *rotation_degrees, count),
            GuideKind::Fan {
                pivot,
                radius,
                start_degrees,
                sweep_degrees,
                rays,
                spots_per_ray,
            } => {
                let rays = (*rays).clamp(1, 64);
                let spots_per_ray = (*spots_per_ray).clamp(1, 64);
                let mut spots = Vec::with_capacity(rays * spots_per_ray);
                for ray in 0..rays {
                    let angle = fan_ray_angle(*start_degrees, *sweep_degrees, ray, rays);
                    for spot in 1..=spots_per_ray {
                        let distance = radius * spot as f32 / spots_per_ray as f32;
                        spots.push(Point::on_circle(*pivot, distance, angle));
                    }
                }
                spots
            }
            GuideKind::Concentric {
                center,
                start_radius,
                ring_spacing,
                rings,
                spots_per_ring,
            } => {
                let spots_per_ring = (*spots_per_ring).clamp(1, 128);
                let mut spots = Vec::new();
                for ring in 0..(*rings).clamp(1, 32) {
                    let radius = start_radius + ring_spacing * ring as f32;
                    for spot in 0..spots_per_ring {
                        let angle = -FRAC_PI_2 + TAU * spot as f32 / spots_per_ring as f32;
                        spots.push(Point::on_circle(*center, radius, angle));
                    }
                }
                spots
            }
            GuideKind::Text {
                origin,
                text,
                cell_size,
            } => text_spots(*origin, text, *cell_size),
            _ => {
                let requested_spacing = (!self.fill_guide).then_some(self.spacing_steps);
                evenly_spaced_on_paths(&self.paths(), count, self.is_closed(), requested_spacing)
            }
        };
        if self.reverse_spots {
            spots.reverse();
        }
        spots
    }

    fn is_closed(&self) -> bool {
        matches!(
            self.kind,
            GuideKind::Circle { .. }
                | GuideKind::Polygon { .. }
                | GuideKind::Polyline { closed: true, .. }
                | GuideKind::ImportedPath { closed: true, .. }
        )
    }

    /// Reports whether `spot_count` controls the spots. Other kinds derive their own count.
    pub fn uses_spot_count(&self) -> bool {
        !matches!(
            self.kind,
            GuideKind::Block { .. }
                | GuideKind::Fan { .. }
                | GuideKind::Concentric { .. }
                | GuideKind::Text { .. }
        )
    }

    fn block_spots(&self) -> Vec<Point> {
        let GuideKind::Block {
            center,
            width,
            height,
            rows,
            columns,
            stagger,
            rotation_degrees,
        } = &self.kind
        else {
            return vec![];
        };
        let rows = (*rows).clamp(1, 64);
        let columns = (*columns).clamp(1, 64);
        let interval = |length: f32, count: usize| {
            if count > 1 {
                length / (count - 1) as f32
            } else {
                0.0
            }
        };
        let column_interval = interval(*width, columns);
        let row_interval = interval(*height, rows);

        let mut spots = Vec::with_capacity(rows * columns);
        for row in 0..rows {
            let stagger_offset = if *stagger && row % 2 == 1 {
                column_interval * 0.5
            } else {
                0.0
            };
            for column in 0..columns {
                let spot = Point::new(
                    center.x - width * 0.5 + column as f32 * column_interval + stagger_offset,
                    center.y - height * 0.5 + row as f32 * row_interval,
                );
                spots.push(rotated_point(*center, spot, *rotation_degrees));
            }
        }
        spots
    }

    pub fn average_interval(&self) -> f32 {
        let spots = self.spots();
        if spots.len() <= 1 {
            return 0.0;
        }
        path_length(&spots) / (spots.len() - 1) as f32
    }

    /// Returns the center of the spots, which transforms use as their pivot.
    pub fn anchor(&self) -> Point {
        let spots = self.spots();
        if spots.is_empty() {
            return Point::default();
        }
        let total = spots
            .iter()
            .fold(Point::default(), |total, spot| total + *spot);
        Point::new(total.x / spots.len() as f32, total.y / spots.len() as f32)
    }

    /// Returns the closest point on the guide.
    pub fn project(&self, point: Point) -> Point {
        match self.kind {
            GuideKind::Line { start, end } => project_to_segment(start, end, point),
            GuideKind::Circle { center, radius } => {
                let offset = point - center;
                let distance = (offset.x * offset.x + offset.y * offset.y).sqrt();
                if distance <= f32::EPSILON {
                    return Point::new(center.x, center.y - radius);
                }
                Point::new(
                    center.x + offset.x / distance * radius,
                    center.y + offset.y / distance * radius,
                )
            }
            _ => self
                .paths()
                .iter()
                .flat_map(|path| path.windows(2))
                .map(|segment| project_to_segment(segment[0], segment[1], point))
                .chain(self.spots())
                .min_by(|a, b| a.distance(point).total_cmp(&b.distance(point)))
                .unwrap_or(point),
        }
    }

    pub fn translate(&mut self, translation: Point) {
        self.transform(GuideTransform::translation(translation));
    }

    pub fn transform(&mut self, transform: GuideTransform) {
        let GuideTransform {
            translation,
            rotation_degrees,
            mirror_x,
            mirror_y,
            ..
        } = transform;
        let scale = transform.scale.max(0.01);
        let scale_x = if mirror_x { -scale } else { scale };
        let scale_y = if mirror_y { -scale } else { scale };
        // Mirroring across both axes is a rotation, so it keeps the winding direction.
        let reverses_winding = mirror_x ^ mirror_y;

        let anchor = self.anchor();
        let move_point = |point: &mut Point| {
            let scaled = Point::new(
                anchor.x + (point.x - anchor.x) * scale_x,
                anchor.y + (point.y - anchor.y) * scale_y,
            );
            let rotated = rotated_point(anchor, scaled, rotation_degrees);
            *point = (rotated + translation).clamped_to_field();
        };
        let rotate_shape = |rotation: &mut f32| {
            *rotation += rotation_degrees;
            if reverses_winding {
                *rotation = -*rotation;
            }
        };

        match &mut self.kind {
            GuideKind::Line { start, end } => [start, end].into_iter().for_each(move_point),
            GuideKind::Circle { center, radius } => {
                move_point(center);
                *radius *= scale;
            }
            GuideKind::Spline {
                start,
                control_1,
                control_2,
                end,
            } => [start, control_1, control_2, end]
                .into_iter()
                .for_each(move_point),
            GuideKind::Arc {
                center,
                radius,
                start_degrees,
                sweep_degrees,
            } => {
                move_point(center);
                *radius *= scale;
                *start_degrees += rotation_degrees;
                if mirror_x {
                    *start_degrees = 180.0 - *start_degrees;
                    *sweep_degrees = -*sweep_degrees;
                }
                if mirror_y {
                    *start_degrees = -*start_degrees;
                    *sweep_degrees = -*sweep_degrees;
                }
            }
            GuideKind::ThreePointArc {
                start,
                through,
                end,
            } => [start, through, end].into_iter().for_each(move_point),
            GuideKind::Block {
                center,
                width,
                height,
                rotation_degrees,
                ..
            } => {
                move_point(center);
                *width *= scale;
                *height *= scale;
                rotate_shape(rotation_degrees);
            }
            GuideKind::Polygon {
                center,
                radius,
                rotation_degrees,
                ..
            } => {
                move_point(center);
                *radius *= scale;
                rotate_shape(rotation_degrees);
            }
            GuideKind::Spiral {
                center,
                start_radius,
                end_radius,
                turns,
                rotation_degrees: spiral_rotation,
            } => {
                move_point(center);
                *start_radius *= scale;
                *end_radius *= scale;
                *spiral_rotation += rotation_degrees;
                if reverses_winding {
                    *turns = -*turns;
                }
            }
            GuideKind::Polyline { points, .. } | GuideKind::ImportedPath { points, .. } => {
                points.iter_mut().for_each(move_point);
            }
            GuideKind::Fan {
                pivot,
                radius,
                start_degrees,
                sweep_degrees,
                ..
            } => {
                move_point(pivot);
                *radius *= scale;
                *start_degrees += rotation_degrees;
                if reverses_winding {
                    *sweep_degrees = -*sweep_degrees;
                }
            }
            GuideKind::Concentric {
                center,
                start_radius,
                ring_spacing,
                ..
            } => {
                move_point(center);
                *start_radius *= scale;
                *ring_spacing *= scale;
            }
            GuideKind::Chevron { left, pivot, right } => {
                [left, pivot, right].into_iter().for_each(move_point);
            }
            GuideKind::Text {
                origin, cell_size, ..
            } => {
                move_point(origin);
                *cell_size *= scale;
            }
        }
        self.spacing_steps *= scale;
        if reverses_winding {
            self.reverse_spots = !self.reverse_spots;
        }
    }

    pub fn convert_to_spline(&mut self) {
        let Some(path) = self.first_path() else {
            return;
        };
        let length = path_length(&path);
        self.kind = GuideKind::Spline {
            start: path[0],
            control_1: point_on_path(&path, length / 3.0),
            control_2: point_on_path(&path, length * 2.0 / 3.0),
            end: path[path.len() - 1],
        };
    }
}

fn fan_ray_angle(start_degrees: f32, sweep_degrees: f32, ray: usize, rays: usize) -> f32 {
    let t = if rays == 1 {
        0.5
    } else {
        ray as f32 / (rays - 1) as f32
    };
    (start_degrees + sweep_degrees * t).to_radians()
}

/// Fills a polygon from its center outward, one ring of spots at a time.
fn filled_polygon_spots(
    center: Point,
    radius: f32,
    sides: usize,
    rotation_degrees: f32,
    count: usize,
) -> Vec<Point> {
    let sides = sides.clamp(3, 32);
    let mut spots = vec![center];
    let mut layer = 1;
    while spots.len() < count {
        let layer_radius = radius * (layer as f32 / (layer + 1) as f32);
        let outline = polygon_path(center, layer_radius, sides, rotation_degrees);
        spots.extend(evenly_spaced_on_paths(
            &[outline],
            sides * layer,
            true,
            None,
        ));
        layer += 1;
    }
    spots.truncate(count);
    spots
}

fn text_spots(origin: Point, text: &str, cell_size: f32) -> Vec<Point> {
    let cell_size = cell_size.max(0.25);
    let mut spots = Vec::new();
    for (character_index, character) in text.chars().take(24).enumerate() {
        // One empty column separates neighboring characters.
        let first_column = character_index as f32 * (GLYPH_COLUMNS + 1) as f32;
        for (row, bits) in glyph_rows(character).into_iter().enumerate() {
            for column in 0..GLYPH_COLUMNS {
                if bits & (1 << (GLYPH_COLUMNS - 1 - column)) != 0 {
                    spots.push(Point::new(
                        origin.x + (first_column + column as f32) * cell_size,
                        origin.y + row as f32 * cell_size,
                    ));
                }
            }
        }
    }
    spots
}

/// Returns a 5x7 bitmap, one row per byte, with the leftmost column in the highest bit.
fn glyph_rows(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ' ' => [0; 7],
        _ => [31, 17, 1, 2, 4, 0, 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(kind: GuideKind, spot_count: usize) -> FormationGuide {
        FormationGuide::new(1, spot_count, kind)
    }

    #[test]
    fn projects_a_point_to_line_and_circle_guides() {
        let line = FormationGuide::new(
            1,
            3,
            GuideKind::Line {
                start: Point::new(0.0, 0.0),
                end: Point::new(10.0, 0.0),
            },
        );
        assert_eq!(line.project(Point::new(4.0, 3.0)), Point::new(4.0, 0.0));

        let circle = FormationGuide::new(
            2,
            8,
            GuideKind::Circle {
                center: Point::new(10.0, 10.0),
                radius: 5.0,
            },
        );
        assert_eq!(
            circle.project(Point::new(20.0, 10.0)),
            Point::new(15.0, 10.0)
        );
    }

    #[test]
    fn three_point_arc_passes_through_all_construction_points() {
        let start = Point::new(0.0, 10.0);
        let through = Point::new(10.0, 0.0);
        let end = Point::new(20.0, 10.0);
        let guide = FormationGuide::new(
            1,
            9,
            GuideKind::ThreePointArc {
                start,
                through,
                end,
            },
        );
        let path = guide.paths().remove(0);

        assert!(path.first().unwrap().distance(start) < 0.001);
        assert!(path.last().unwrap().distance(end) < 0.001);
        assert!(path.iter().any(|point| point.distance(through) < 0.05));
        assert_eq!(guide.spots().len(), 9);
    }

    #[test]
    fn collinear_three_point_arc_has_a_safe_polyline_fallback() {
        let guide = FormationGuide::new(
            1,
            3,
            GuideKind::ThreePointArc {
                start: Point::new(0.0, 0.0),
                through: Point::new(5.0, 0.0),
                end: Point::new(10.0, 0.0),
            },
        );

        assert_eq!(guide.paths()[0].len(), 3);
        assert_eq!(guide.spots().len(), 3);
    }

    #[test]
    fn spline_spots_follow_the_curve_and_include_endpoints_when_spacing_fills_it() {
        let guide = FormationGuide::new(
            1,
            3,
            GuideKind::Spline {
                start: Point::new(0.0, 0.0),
                control_1: Point::new(0.0, 10.0),
                control_2: Point::new(10.0, 10.0),
                end: Point::new(10.0, 0.0),
            },
        );
        let spots = guide.spots();
        assert_eq!(spots[0], Point::new(0.0, 0.0));
        assert_eq!(spots[2], Point::new(10.0, 0.0));
        assert!(spots[1].y > 7.0);
    }

    #[test]
    fn compound_shapes_generate_their_requested_spots() {
        let center = Point::new(50.0, 40.0);
        let block = guide(
            GuideKind::Block {
                center,
                width: 20.0,
                height: 10.0,
                rows: 3,
                columns: 4,
                stagger: false,
                rotation_degrees: 0.0,
            },
            8,
        );
        assert_eq!(block.spots().len(), 12);

        let fan = guide(
            GuideKind::Fan {
                pivot: center,
                radius: 12.0,
                start_degrees: -90.0,
                sweep_degrees: 180.0,
                rays: 3,
                spots_per_ray: 4,
            },
            8,
        );
        assert_eq!(fan.spots().len(), 12);

        let rings = guide(
            GuideKind::Concentric {
                center,
                start_radius: 4.0,
                ring_spacing: 4.0,
                rings: 2,
                spots_per_ring: 8,
            },
            8,
        );
        assert_eq!(rings.spots().len(), 16);

        let text = guide(
            GuideKind::Text {
                origin: center,
                text: "A1".into(),
                cell_size: 1.0,
            },
            8,
        );
        assert!(text.spots().len() > 20);
    }

    #[test]
    fn arc_spiral_polygon_and_chevron_use_shared_path_spotting() {
        let center = Point::new(50.0, 40.0);
        let kinds = [
            GuideKind::Arc {
                center,
                radius: 10.0,
                start_degrees: 0.0,
                sweep_degrees: 180.0,
            },
            GuideKind::Polygon {
                center,
                radius: 10.0,
                sides: 5,
                rotation_degrees: 0.0,
                filled: false,
            },
            GuideKind::Spiral {
                center,
                start_radius: 1.0,
                end_radius: 10.0,
                turns: 2.0,
                rotation_degrees: 0.0,
            },
            GuideKind::Chevron {
                left: Point::new(40.0, 50.0),
                pivot: center,
                right: Point::new(60.0, 50.0),
            },
        ];
        for kind in kinds {
            assert_eq!(guide(kind, 9).spots().len(), 9);
        }
    }

    #[test]
    fn common_transform_and_reversal_apply_to_guide_spots() {
        let mut guide = guide(
            GuideKind::Line {
                start: Point::new(10.0, 10.0),
                end: Point::new(20.0, 10.0),
            },
            3,
        );
        guide.transform(GuideTransform {
            translation: Point::new(5.0, 0.0),
            scale: 2.0,
            rotation_degrees: 90.0,
            mirror_x: false,
            mirror_y: false,
        });
        let forward = guide.spots();
        assert!((forward[0].distance(forward[2]) - 20.0).abs() < 0.001);
        guide.reverse_spots = true;
        let reversed = guide.spots();
        assert_eq!(forward[0], reversed[2]);
        assert_eq!(forward[2], reversed[0]);
    }
}

//! Path and point math in field steps. Screen coordinates never enter this module.

use crate::model::Point;

pub struct CircularArc {
    pub center: Point,
    pub radius: f32,
    pub start_degrees: f32,
    pub sweep_degrees: f32,
}

impl CircularArc {
    /// Finds the arc from `start` to `end` that passes through `through`.
    ///
    /// Returns `None` when the points are collinear, since no circle contains them.
    pub fn through_points(start: Point, through: Point, end: Point) -> Option<Self> {
        let denominator = 2.0
            * (start.x * (through.y - end.y)
                + through.x * (end.y - start.y)
                + end.x * (start.y - through.y));
        if denominator.abs() <= 0.0001 {
            return None;
        }

        let start_squared = start.x * start.x + start.y * start.y;
        let through_squared = through.x * through.x + through.y * through.y;
        let end_squared = end.x * end.x + end.y * end.y;
        let center = Point::new(
            (start_squared * (through.y - end.y)
                + through_squared * (end.y - start.y)
                + end_squared * (start.y - through.y))
                / denominator,
            (start_squared * (end.x - through.x)
                + through_squared * (start.x - end.x)
                + end_squared * (through.x - start.x))
                / denominator,
        );

        // Sweep in whichever direction reaches the middle point before the end.
        let angle = |point: Point| (point.y - center.y).atan2(point.x - center.x).to_degrees();
        let start_degrees = angle(start);
        let sweep_to_end = (angle(end) - start_degrees).rem_euclid(360.0);
        let sweep_to_through = (angle(through) - start_degrees).rem_euclid(360.0);
        let sweep_degrees = if sweep_to_through <= sweep_to_end + 0.001 {
            sweep_to_end
        } else {
            sweep_to_end - 360.0
        };

        Some(Self {
            center,
            radius: center.distance(start),
            start_degrees,
            sweep_degrees,
        })
    }

    pub fn path(&self) -> Vec<Point> {
        let segments = ((self.sweep_degrees.abs() / 360.0 * 96.0).ceil() as usize).clamp(8, 128);
        (0..=segments)
            .map(|index| {
                let degrees =
                    self.start_degrees + self.sweep_degrees * index as f32 / segments as f32;
                Point::on_circle(self.center, self.radius, degrees.to_radians())
            })
            .collect()
    }
}

pub fn circle_path(center: Point, radius: f32) -> Vec<Point> {
    CircularArc {
        center,
        radius,
        start_degrees: -90.0,
        sweep_degrees: 360.0,
    }
    .path()
}

/// Returns the polygon's vertices with the first one repeated to close the path.
pub fn polygon_path(center: Point, radius: f32, sides: usize, rotation_degrees: f32) -> Vec<Point> {
    let mut vertices: Vec<Point> = (0..sides)
        .map(|index| {
            let degrees = rotation_degrees + index as f32 * 360.0 / sides as f32;
            Point::on_circle(center, radius, degrees.to_radians())
        })
        .collect();
    vertices.push(vertices[0]);
    vertices
}

pub fn cubic_point(start: Point, control_1: Point, control_2: Point, end: Point, t: f32) -> Point {
    let u = 1.0 - t;
    start * u.powi(3)
        + control_1 * (3.0 * u.powi(2) * t)
        + control_2 * (3.0 * u * t.powi(2))
        + end * t.powi(3)
}

pub fn rotated_point(center: Point, point: Point, degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let offset = point - center;
    Point::new(
        center.x + offset.x * cos - offset.y * sin,
        center.y + offset.x * sin + offset.y * cos,
    )
}

pub fn project_to_segment(start: Point, end: Point, point: Point) -> Point {
    let delta = end - start;
    let length_squared = delta.x * delta.x + delta.y * delta.y;
    if length_squared <= f32::EPSILON {
        return start;
    }
    let offset = point - start;
    let t = ((offset.x * delta.x + offset.y * delta.y) / length_squared).clamp(0.0, 1.0);
    start + delta * t
}

pub fn path_length(path: &[Point]) -> f32 {
    path.windows(2)
        .map(|segment| segment[0].distance(segment[1]))
        .sum()
}

/// A position on a path, described by how far along the path it lies.
#[derive(Clone, Copy)]
pub struct PathPosition {
    pub point: Point,
    pub along: f32,
    pub distance_from_path: f32,
}

pub fn nearest_on_path(path: &[Point], point: Point) -> PathPosition {
    let mut nearest = PathPosition {
        point,
        along: 0.0,
        distance_from_path: f32::INFINITY,
    };
    let mut along = 0.0;
    for segment in path.windows(2) {
        let projected = project_to_segment(segment[0], segment[1], point);
        let distance = point.distance(projected);
        if distance < nearest.distance_from_path {
            nearest = PathPosition {
                point: projected,
                along: along + segment[0].distance(projected),
                distance_from_path: distance,
            };
        }
        along += segment[0].distance(segment[1]);
    }
    nearest
}

pub fn is_closed(path: &[Point]) -> bool {
    match (path.first(), path.last()) {
        (Some(first), Some(last)) => first.distance(*last) < 0.01,
        _ => false,
    }
}

pub fn point_on_path(path: &[Point], distance: f32) -> Point {
    let mut remaining = distance.max(0.0);
    for segment in path.windows(2) {
        let length = segment[0].distance(segment[1]);
        if length <= f32::EPSILON {
            continue;
        }
        if remaining <= length {
            return segment[0].lerp(segment[1], (remaining / length).clamp(0.0, 1.0));
        }
        remaining -= length;
    }
    path.last().copied().unwrap_or_default()
}

/// Treats several paths as one continuous length and finds a point along it.
fn point_on_paths(paths: &[Vec<Point>], distance: f32) -> Point {
    let mut remaining = distance.max(0.0);
    for path in paths {
        let length = path_length(path);
        if remaining <= length {
            return point_on_path(path, remaining);
        }
        remaining -= length;
    }
    paths
        .last()
        .and_then(|path| path.last())
        .copied()
        .unwrap_or_default()
}

/// Places `count` points at equal intervals along the paths.
///
/// Without a requested spacing the points fill the whole length. A requested spacing
/// is centered on an open path and shrinks when the points would not fit.
pub fn evenly_spaced_on_paths(
    paths: &[Vec<Point>],
    count: usize,
    closed: bool,
    requested_spacing: Option<f32>,
) -> Vec<Point> {
    let total_length: f32 = paths
        .iter()
        .flat_map(|path| path.windows(2))
        .map(|segment| segment[0].distance(segment[1]))
        .sum();
    if count <= 1 || total_length <= f32::EPSILON {
        return vec![point_on_paths(paths, total_length * 0.5)];
    }

    let interval_count = if closed { count } else { count - 1 };
    let filled_spacing = total_length / interval_count as f32;
    let spacing = requested_spacing.map_or(filled_spacing, |spacing| {
        spacing.max(0.25).min(filled_spacing)
    });
    let first = if requested_spacing.is_none() || closed {
        0.0
    } else {
        (total_length - spacing * (count - 1) as f32) * 0.5
    };
    (0..count)
        .map(|index| point_on_paths(paths, first + spacing * index as f32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_continues_past_a_duplicate_point() {
        let corner = Point::new(4.0, 0.0);
        let path = [Point::default(), corner, corner, Point::new(4.0, 4.0)];
        assert_eq!(point_on_path(&path, 6.0), Point::new(4.0, 2.0));
    }
}

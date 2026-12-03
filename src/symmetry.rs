use crate::model::{Point, SymmetryAxis};

impl SymmetryAxis {
    /// Returns unit vectors along the axis and normal to it.
    fn basis(&self) -> Option<(Point, Point)> {
        let delta = self.end - self.start;
        let length = (delta.x * delta.x + delta.y * delta.y).sqrt();
        if length <= 0.001 {
            return None;
        }
        let along = Point::new(delta.x / length, delta.y / length);
        let normal = Point::new(-delta.y / length, delta.x / length);
        Some((along, normal))
    }

    /// Measures a point along the axis (`x`) and away from it (`y`).
    fn coordinates(&self, point: Point) -> Option<Point> {
        let (along, normal) = self.basis()?;
        let relative = point - self.start;
        Some(Point::new(
            relative.x * along.x + relative.y * along.y,
            relative.x * normal.x + relative.y * normal.y,
        ))
    }

    /// Returns the signed distance from the axis. The sign tells the two sides apart.
    pub fn offset_from(&self, point: Point) -> Option<f32> {
        self.coordinates(point).map(|coordinates| coordinates.y)
    }

    pub fn reflect(&self, point: Point) -> Option<Point> {
        let (along, normal) = self.basis()?;
        let coordinates = self.coordinates(point)?;
        let reflected = self.start + along * coordinates.x + normal * -coordinates.y;
        Some(reflected.clamped_to_field())
    }
}

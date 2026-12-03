pub const STEPS_PER_YARD: f32 = 1.6;
pub const LENGTH_YARDS: f32 = 100.0;
pub const WIDTH_YARDS: f32 = 160.0 / 3.0;
pub const LENGTH_STEPS: f32 = LENGTH_YARDS * STEPS_PER_YARD;
pub const WIDTH_STEPS: f32 = WIDTH_YARDS * STEPS_PER_YARD;
pub const FRONT_HASH_YARDS: f32 = 20.0;
pub const BACK_HASH_YARDS: f32 = WIDTH_YARDS - FRONT_HASH_YARDS;
pub const YARD_LINE_SPACING: f32 = 5.0;
/// Index of the last yard line, counting from zero at the left goal line.
pub const YARD_LINE_COUNT: usize = 20;

/// Offsets smaller than this read as standing on the line.
const ON_LINE_STEPS: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalReference {
    FrontSideline,
    FrontHash,
    BackHash,
    BackSideline,
}

impl VerticalReference {
    pub const ALL: [Self; 4] = [
        Self::FrontSideline,
        Self::FrontHash,
        Self::BackHash,
        Self::BackSideline,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::FrontSideline => "Front sideline",
            Self::FrontHash => "Front hash",
            Self::BackHash => "Back hash",
            Self::BackSideline => "Back sideline",
        }
    }

    pub const fn yards(self) -> f32 {
        match self {
            Self::FrontSideline => 0.0,
            Self::FrontHash => FRONT_HASH_YARDS,
            Self::BackHash => BACK_HASH_YARDS,
            Self::BackSideline => WIDTH_YARDS,
        }
    }
}

pub fn steps_to_yards(steps: f32) -> f32 {
    steps / STEPS_PER_YARD
}

pub fn yards_to_steps(yards: f32) -> f32 {
    yards * STEPS_PER_YARD
}

pub fn nearest_vertical_reference(y_steps: f32) -> VerticalReference {
    let y_yards = steps_to_yards(y_steps);
    VerticalReference::ALL
        .into_iter()
        .min_by(|a, b| {
            (a.yards() - y_yards)
                .abs()
                .total_cmp(&(b.yards() - y_yards).abs())
        })
        .unwrap()
}

/// Returns the distance in yards from the left goal line to the nearest yard line.
pub fn nearest_yard_line(x_steps: f32) -> f32 {
    let line = (steps_to_yards(x_steps) / YARD_LINE_SPACING).round();
    line.clamp(0.0, YARD_LINE_COUNT as f32) * YARD_LINE_SPACING
}

/// Returns the number painted on a yard line. Goal lines have no number.
pub fn yard_line_number(line: usize) -> Option<usize> {
    if line == 0 || line >= YARD_LINE_COUNT {
        return None;
    }
    Some(line.min(YARD_LINE_COUNT - line) * 5)
}

/// A position described the way performers read it from a drill sheet.
pub struct DrillCoordinate {
    pub side: u8,
    pub yard_line: f32,
    /// Steps from the yard line. Positive values are inside, toward the 50.
    inside_steps: f32,
    reference: VerticalReference,
    /// Steps from the reference. Positive values are behind it.
    behind_steps: f32,
}

impl DrillCoordinate {
    pub fn new(x_steps: f32, y_steps: f32) -> Self {
        let line_yards = nearest_yard_line(x_steps);
        let line_offset = x_steps - yards_to_steps(line_yards);
        let reference = nearest_vertical_reference(y_steps);
        let behind_steps = y_steps - yards_to_steps(reference.yards());
        if line_yards <= 50.0 {
            Self {
                side: 1,
                yard_line: line_yards,
                inside_steps: line_offset,
                reference,
                behind_steps,
            }
        } else {
            Self {
                side: 2,
                yard_line: LENGTH_YARDS - line_yards,
                inside_steps: -line_offset,
                reference,
                behind_steps,
            }
        }
    }

    /// Returns the distance and direction from the yard line, unless it is on the line.
    pub fn yard_line_offset(&self) -> Option<(f32, &'static str)> {
        let direction = if self.inside_steps > 0.0 {
            "inside"
        } else {
            "outside"
        };
        let distance = self.inside_steps.abs();
        (distance >= ON_LINE_STEPS).then_some((distance, direction))
    }

    pub fn vertical_description(&self, decimals: usize) -> String {
        let reference = self.reference.label().to_ascii_lowercase();
        let distance = self.behind_steps.abs();
        if distance < ON_LINE_STEPS {
            return format!("on {reference}");
        }
        let direction = if self.behind_steps > 0.0 {
            "behind"
        } else {
            "in front of"
        };
        format!("{distance:.decimals$} steps {direction} {reference}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_field_conversions_are_exact() {
        assert_eq!(steps_to_yards(LENGTH_STEPS), 100.0);
        assert!((steps_to_yards(WIDTH_STEPS) - 53.333_332).abs() < 0.001);
        assert_eq!(yards_to_steps(5.0), 8.0);
        assert_eq!(nearest_yard_line(yards_to_steps(37.0)), 35.0);
        assert_eq!(
            nearest_vertical_reference(yards_to_steps(21.0)),
            VerticalReference::FrontHash
        );
        assert!((BACK_HASH_YARDS - 33.333_332).abs() < 0.001);
    }

    #[test]
    fn drill_coordinates_read_from_the_nearest_yard_line() {
        let side_one = DrillCoordinate::new(yards_to_steps(45.0) + 2.0, 0.0);
        assert_eq!((side_one.side, side_one.yard_line), (1, 45.0));
        assert_eq!(side_one.yard_line_offset().unwrap().1, "inside");
        assert_eq!(side_one.vertical_description(1), "on front sideline");

        let side_two = DrillCoordinate::new(yards_to_steps(55.0) + 2.0, 4.0);
        assert_eq!((side_two.side, side_two.yard_line), (2, 45.0));
        assert_eq!(side_two.yard_line_offset().unwrap().1, "outside");
        assert_eq!(
            side_two.vertical_description(1),
            "4.0 steps behind front sideline"
        );
    }

    #[test]
    fn yard_numbers_count_up_to_the_fifty_and_back() {
        assert_eq!(yard_line_number(0), None);
        assert_eq!(yard_line_number(9), Some(45));
        assert_eq!(yard_line_number(10), Some(50));
        assert_eq!(yard_line_number(11), Some(45));
        assert_eq!(yard_line_number(20), None);
    }
}

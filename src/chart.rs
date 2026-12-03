use crate::{
    field,
    model::{Point, Show},
};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use std::{fs, path::Path};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

const IMAGE_WIDTH: u32 = 1600;
const IMAGE_HEIGHT: u32 = 1050;
const SIDE_MARGINS: f32 = 128.0;
const TOP_AND_BOTTOM_MARGINS: f32 = 220.0;
const FIELD_TOP: f32 = 130.0;
const YARD_LINE_STEPS: f32 = 8.0;
const HASH_INTERVAL_STEPS: f32 = 4.0;
const CONSTRUCTION_DASH: f32 = 10.0;
const CONSTRUCTION_GAP: f32 = 6.0;

const PAPER: Rgb = [245, 247, 242];
const FIELD: Rgb = [236, 244, 235];
const FIELD_BORDER: Rgb = [29, 66, 44];
const YARD_LINE: Rgb = [92, 135, 105];
const YARD_NUMBER: Rgb = [31, 63, 47];
const HASH: Rgb = [100, 144, 114];
const SYMMETRY_AXIS: Rgb = [102, 102, 102];
const DOT: Rgb = [15, 45, 33];
const DOT_LABEL: Rgb = [17, 43, 35];
const TITLE: Rgb = [21, 41, 34];
const FOOTER: Rgb = [54, 75, 65];

/// The first font found is used. A chart without any of them has no text.
const FONT_PATHS: [&str; 6] = [
    "C:/Windows/Fonts/arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
    "/usr/share/fonts/TTF/OpenSans-Regular.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

type Rgb = [u8; 3];
type Pixel = (f32, f32);

fn paint(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(opaque(color));
    paint
}

fn opaque([red, green, blue]: Rgb) -> Color {
    Color::from_rgba8(red, green, blue, 255)
}

fn load_font() -> Option<FontArc> {
    FONT_PATHS
        .iter()
        .filter_map(|path| fs::read(path).ok())
        .find_map(|bytes| FontArc::try_from_vec(bytes).ok())
}

struct Chart {
    image: Pixmap,
    font: Option<FontArc>,
    left: f32,
    /// Pixels per step.
    scale: f32,
}

impl Chart {
    fn new() -> Option<Self> {
        let mut image = Pixmap::new(IMAGE_WIDTH, IMAGE_HEIGHT)?;
        image.fill(opaque(PAPER));
        let width = IMAGE_WIDTH as f32;
        let height = IMAGE_HEIGHT as f32;
        let scale = ((width - SIDE_MARGINS) / field::LENGTH_STEPS)
            .min((height - TOP_AND_BOTTOM_MARGINS) / field::WIDTH_STEPS);
        Some(Self {
            image,
            font: load_font(),
            left: (width - field::LENGTH_STEPS * scale) / 2.0,
            scale,
        })
    }

    fn pixel(&self, point: Point) -> Pixel {
        (
            self.left + point.x * self.scale,
            FIELD_TOP + point.y * self.scale,
        )
    }

    fn line(&mut self, start: Pixel, end: Pixel, width: f32, color: Rgb) {
        let mut path = PathBuilder::new();
        path.move_to(start.0, start.1);
        path.line_to(end.0, end.1);
        let Some(path) = path.finish() else {
            return;
        };
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        self.image
            .stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }

    fn dashed_line(&mut self, start: Pixel, end: Pixel, width: f32, color: Rgb) {
        let dx = end.0 - start.0;
        let dy = end.1 - start.1;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= f32::EPSILON {
            return;
        }
        let direction = (dx / length, dy / length);
        let along = |distance: f32| {
            (
                start.0 + direction.0 * distance,
                start.1 + direction.1 * distance,
            )
        };
        let mut distance = 0.0;
        while distance < length {
            let dash_end = (distance + CONSTRUCTION_DASH).min(length);
            self.line(along(distance), along(dash_end), width, color);
            distance += CONSTRUCTION_DASH + CONSTRUCTION_GAP;
        }
    }

    fn circle(&mut self, center: Pixel, radius: f32, color: Rgb) {
        let mut path = PathBuilder::new();
        path.push_circle(center.0, center.1, radius);
        if let Some(path) = path.finish() {
            self.image.fill_path(
                &path,
                &paint(color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Draws text with its baseline starting at the given pixel.
    fn text(&mut self, text: &str, start: Pixel, size: f32, color: Rgb) {
        let Some(font) = &self.font else {
            return;
        };
        let image = &mut self.image;
        let scaled = font.as_scaled(PxScale::from(size));
        let mut cursor = start.0;
        for character in text.chars() {
            let id = scaled.glyph_id(character);
            let glyph = id.with_scale_and_position(size, point(cursor, start.1));
            if let Some(glyph) = font.outline_glyph(glyph) {
                let bounds = glyph.px_bounds();
                glyph.draw(|x, y, coverage| {
                    let x = bounds.min.x as i32 + x as i32;
                    let y = bounds.min.y as i32 + y as i32;
                    blend_pixel(image, x, y, color, coverage);
                });
            }
            cursor += scaled.h_advance(id);
        }
    }

    fn draw_field(&mut self) {
        let (left, top) = self.pixel(Point::default());
        let (right, bottom) = self.pixel(Point::new(field::LENGTH_STEPS, field::WIDTH_STEPS));
        if let Some(rect) = Rect::from_xywh(left, top, right - left, bottom - top) {
            self.image
                .fill_rect(rect, &paint(FIELD), Transform::identity(), None);
        }

        for line in 0..=field::YARD_LINE_COUNT {
            let x = left + line as f32 * YARD_LINE_STEPS * self.scale;
            let width = if line % 2 == 0 { 2.0 } else { 1.0 };
            self.line((x, top), (x, bottom), width, YARD_LINE);
            if let Some(number) = field::yard_line_number(line) {
                let number = number.to_string();
                self.text(&number, (x - 12.0, top + 55.0), 22.0, YARD_NUMBER);
                self.text(&number, (x - 12.0, bottom - 38.0), 22.0, YARD_NUMBER);
            }
        }

        let hash_count = (field::LENGTH_STEPS / HASH_INTERVAL_STEPS) as usize;
        for hash_yards in [field::FRONT_HASH_YARDS, field::BACK_HASH_YARDS] {
            let y = top + field::yards_to_steps(hash_yards) * self.scale;
            for index in 0..=hash_count {
                let x = left + index as f32 * HASH_INTERVAL_STEPS * self.scale;
                self.line((x, y - 5.0), (x, y + 5.0), 1.0, HASH);
            }
        }

        for (start, end) in [
            ((left, top), (right, top)),
            ((left, bottom), (right, bottom)),
            ((left, top), (left, bottom)),
            ((right, top), (right, bottom)),
        ] {
            self.line(start, end, 2.0, FIELD_BORDER);
        }
    }
}

fn blend_pixel(image: &mut Pixmap, x: i32, y: i32, color: Rgb, coverage: f32) {
    if x < 0 || y < 0 || x >= image.width() as i32 || y >= image.height() as i32 {
        return;
    }
    let offset = ((y as u32 * image.width() + x as u32) * 4) as usize;
    let pixel = &mut image.data_mut()[offset..offset + 4];
    for (channel, value) in pixel.iter_mut().zip(color) {
        *channel = (*channel as f32 * (1.0 - coverage) + value as f32 * coverage) as u8;
    }
    pixel[3] = 255;
}

/// Saves a PNG chart of one set.
pub fn export(show: &Show, set_index: usize, path: &Path) -> Result<(), String> {
    let set = show.sets.get(set_index).ok_or("Set does not exist")?;
    let mut chart = Chart::new().ok_or("Could not allocate chart")?;
    chart.draw_field();
    for axis in &set.symmetry_axes {
        let start = chart.pixel(axis.start);
        let end = chart.pixel(axis.end);
        chart.dashed_line(start, end, 1.5, SYMMETRY_AXIS);
    }
    for performer in &show.performers {
        if let Some(position) = set.positions.get(&performer.id) {
            let (x, y) = chart.pixel(*position);
            chart.circle((x, y), 7.0, DOT);
            chart.text(&performer.label, (x + 11.0, y - 10.0), 20.0, DOT_LABEL);
        }
    }

    let title = format!("{}  /  {}", show.name, set.name);
    let footer = format!(
        "Count {}  •  {} performers",
        show.set_start(set_index) as u32,
        show.performers.len()
    );
    chart.text(&title, (chart.left, 82.0), 30.0, TITLE);
    chart.text(&footer, (chart.left, 1010.0), 20.0, FOOTER);
    chart
        .image
        .save_png(path)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_png() {
        let path = std::env::temp_dir().join(format!("marching-chart-{}.png", std::process::id()));
        export(&Show::default(), 0, &path).unwrap();
        assert!(
            std::fs::read(&path)
                .unwrap()
                .starts_with(b"\x89PNG\r\n\x1a\n")
        );
        std::fs::remove_file(path).unwrap();
    }
}

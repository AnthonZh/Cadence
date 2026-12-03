use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    New,
    Open,
    Save,
    Copy,
    Paste,
    Undo,
    Redo,
    Select,
    Dot,
    Line,
    Circle,
    Shape,
    Pan,
    Axis,
    Set,
    Subset,
    Spline,
    Follow,
    Grid,
    Snap,
    Play,
    Pause,
    Previous,
    Next,
    Rotate,
    Timing,
    Constraint,
    Fit,
    Transform,
    Project,
    Compass,
}

/// Draws icon strokes in an area whose sides run from zero to one.
struct IconPen<'a> {
    painter: &'a egui::Painter,
    area: Rect,
    stroke: Stroke,
}

impl IconPen<'_> {
    fn point(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.area.left() + self.area.width() * x,
            self.area.top() + self.area.height() * y,
        )
    }

    fn line(&self, start: (f32, f32), end: (f32, f32)) {
        let points = [self.point(start.0, start.1), self.point(end.0, end.1)];
        self.painter.line_segment(points, self.stroke);
    }

    fn path(&self, points: &[(f32, f32)]) {
        let points = points.iter().map(|(x, y)| self.point(*x, *y)).collect();
        self.painter.add(egui::Shape::line(points, self.stroke));
    }

    fn spot(&self, center: (f32, f32), radius: f32) {
        let center = self.point(center.0, center.1);
        self.painter
            .circle_filled(center, radius, self.stroke.color);
    }

    /// Draws a circle whose radius is a fraction of the icon width.
    fn ring(&self, center: (f32, f32), radius: f32) {
        let center = self.point(center.0, center.1);
        self.painter
            .circle_stroke(center, self.area.width() * radius, self.stroke);
    }

    fn outline(&self, rect: Rect) {
        self.painter.rect_stroke(
            rect,
            theme::ZERO_RADIUS,
            self.stroke,
            egui::StrokeKind::Inside,
        );
    }
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tip: &str, active: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_SIZE), Sense::click());
    let painter = ui.painter();
    if active || response.hovered() {
        let fill = if active {
            theme::TOOL_ACTIVE
        } else {
            theme::TOOL_HOVER
        };
        painter.rect_filled(rect, theme::ZERO_RADIUS, fill);
        painter.rect_stroke(
            rect,
            theme::ZERO_RADIUS,
            Stroke::new(theme::BORDER_WIDTH, theme::BORDER),
            egui::StrokeKind::Inside,
        );
    }
    let color = if ui.is_enabled() {
        theme::TEXT
    } else {
        theme::MUTED
    };
    draw_icon(
        icon,
        &IconPen {
            painter,
            area: rect.shrink(theme::ICON_INSET),
            stroke: Stroke::new(theme::NORMAL_LINE_WIDTH, color),
        },
    );
    response.on_hover_text(tip).clicked()
}

fn draw_icon(icon: Icon, pen: &IconPen) {
    match icon {
        Icon::New => {
            pen.path(&[
                (0.15, 1.0),
                (0.15, 0.0),
                (0.7, 0.0),
                (0.95, 0.25),
                (0.95, 1.0),
                (0.15, 1.0),
            ]);
            pen.path(&[(0.7, 0.0), (0.7, 0.25), (0.95, 0.25)]);
        }
        Icon::Open => {
            pen.path(&[
                (0.0, 0.9),
                (0.0, 0.15),
                (0.4, 0.15),
                (0.5, 0.3),
                (1.0, 0.3),
                (0.85, 0.9),
                (0.0, 0.9),
                (0.15, 0.45),
                (0.95, 0.45),
            ]);
        }
        Icon::Save => {
            pen.outline(pen.area);
            pen.path(&[(0.2, 0.0), (0.2, 0.4), (0.75, 0.4), (0.75, 0.0)]);
            pen.path(&[(0.2, 1.0), (0.2, 0.65), (0.75, 0.65), (0.75, 1.0)]);
        }
        Icon::Copy | Icon::Paste => {
            pen.outline(Rect::from_min_max(pen.point(0.0, 0.0), pen.point(0.7, 0.7)));
            pen.painter.rect_filled(
                Rect::from_min_max(pen.point(0.3, 0.3), pen.point(1.0, 1.0)),
                theme::ZERO_RADIUS,
                theme::CHROME,
            );
            pen.outline(Rect::from_min_max(pen.point(0.3, 0.3), pen.point(1.0, 1.0)));
            if icon == Icon::Paste {
                pen.line((0.45, 0.65), (0.85, 0.65));
                pen.line((0.65, 0.45), (0.65, 0.85));
            }
        }
        Icon::Undo => {
            pen.path(&[(0.1, 0.4), (0.65, 0.4), (0.9, 0.65), (0.65, 0.9)]);
            pen.path(&[(0.4, 0.1), (0.1, 0.4), (0.4, 0.7)]);
        }
        Icon::Redo => {
            pen.path(&[(0.9, 0.4), (0.35, 0.4), (0.1, 0.65), (0.35, 0.9)]);
            pen.path(&[(0.6, 0.1), (0.9, 0.4), (0.6, 0.7)]);
        }
        Icon::Select => pen.path(&[
            (0.1, 0.0),
            (0.1, 1.0),
            (0.4, 0.7),
            (0.65, 1.0),
            (0.8, 0.85),
            (0.55, 0.55),
            (0.95, 0.5),
            (0.1, 0.0),
        ]),
        Icon::Dot => {
            pen.spot((0.5, 0.5), pen.area.width() * 0.2);
            pen.line((0.65, 0.05), (1.0, 0.05));
            pen.line((0.825, -0.1), (0.825, 0.2));
        }
        Icon::Line => {
            pen.line((0.1, 0.9), (0.9, 0.1));
            for (x, y) in [(0.1, 0.9), (0.9, 0.1)] {
                pen.spot((x, y), theme::GUIDE_SPOT_RADIUS);
            }
        }
        Icon::Circle => {
            pen.ring((0.5, 0.5), 0.45);
        }
        Icon::Shape => {
            pen.path(&[
                (0.5, 0.0),
                (1.0, 0.4),
                (0.8, 1.0),
                (0.2, 1.0),
                (0.0, 0.4),
                (0.5, 0.0),
            ]);
        }
        Icon::Pan => {
            pen.line((0.0, 0.5), (1.0, 0.5));
            pen.line((0.5, 0.0), (0.5, 1.0));
            pen.path(&[(0.2, 0.3), (0.0, 0.5), (0.2, 0.7)]);
            pen.path(&[(0.8, 0.3), (1.0, 0.5), (0.8, 0.7)]);
        }
        Icon::Axis => {
            pen.line((0.5, 0.0), (0.5, 1.0));
            pen.path(&[(0.3, 0.2), (0.0, 0.8), (0.3, 0.8), (0.3, 0.2)]);
            pen.path(&[(0.7, 0.2), (1.0, 0.8), (0.7, 0.8), (0.7, 0.2)]);
        }
        Icon::Set | Icon::Subset => {
            pen.line((0.0, 0.8), (1.0, 0.8));
            pen.line((0.2, 0.5), (0.2, 1.0));
            pen.line((0.8, 0.5), (0.8, 1.0));
            pen.line((0.5, 0.0), (0.5, 0.55));
            pen.line((0.3, 0.25), (0.7, 0.25));
            if icon == Icon::Subset {
                pen.line((0.5, 0.65), (0.5, 1.0));
            }
        }
        Icon::Spline | Icon::Follow => {
            pen.path(&[
                (0.0, 0.9),
                (0.15, 0.65),
                (0.4, 0.7),
                (0.6, 0.3),
                (0.85, 0.35),
                (1.0, 0.1),
            ]);
            if icon == Icon::Follow {
                for (x, y) in [(0.0, 0.9), (0.4, 0.7), (0.85, 0.35)] {
                    pen.spot((x, y), theme::GUIDE_SPOT_RADIUS);
                }
            }
        }
        Icon::Grid | Icon::Snap => {
            for at in [0.15, 0.5, 0.85] {
                pen.line((at, 0.0), (at, 1.0));
                pen.line((0.0, at), (1.0, at));
            }
            if icon == Icon::Snap {
                pen.spot((0.5, 0.5), theme::GUIDE_HANDLE_RADIUS);
            }
        }
        Icon::Play => {
            pen.painter.add(egui::Shape::convex_polygon(
                vec![
                    pen.point(0.2, 0.0),
                    pen.point(1.0, 0.5),
                    pen.point(0.2, 1.0),
                ],
                pen.stroke.color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            pen.line((0.3, 0.0), (0.3, 1.0));
            pen.line((0.7, 0.0), (0.7, 1.0));
        }
        Icon::Previous => {
            pen.path(&[(0.8, 0.0), (0.2, 0.5), (0.8, 1.0)]);
            pen.line((0.1, 0.0), (0.1, 1.0));
        }
        Icon::Next => {
            pen.path(&[(0.2, 0.0), (0.8, 0.5), (0.2, 1.0)]);
            pen.line((0.9, 0.0), (0.9, 1.0));
        }
        Icon::Rotate | Icon::Timing => {
            pen.ring((0.5, 0.5), 0.45);
            if icon == Icon::Timing {
                pen.path(&[(0.5, 0.1), (0.5, 0.5), (0.8, 0.5)]);
            } else {
                pen.path(&[(0.55, 0.0), (1.0, 0.0), (1.0, 0.45)]);
            }
        }
        Icon::Constraint => {
            pen.ring((0.3, 0.5), 0.28);
            pen.ring((0.7, 0.5), 0.28);
        }
        Icon::Fit | Icon::Transform => {
            for (x, y, sx, sy) in [
                (0.0, 0.0, 1.0, 1.0),
                (1.0, 0.0, -1.0, 1.0),
                (0.0, 1.0, 1.0, -1.0),
                (1.0, 1.0, -1.0, -1.0),
            ] {
                pen.path(&[(x, y + sy * 0.3), (x, y), (x + sx * 0.3, y)]);
            }
            if icon == Icon::Transform {
                pen.line((0.3, 0.7), (0.7, 0.3));
            }
        }
        Icon::Project | Icon::Compass => {
            pen.line((0.0, 0.85), (1.0, 0.85));
            for x in [0.15, 0.5, 0.85] {
                pen.spot((x, 0.1), theme::GUIDE_SPOT_RADIUS);
                pen.line((x, 0.3), (x, 0.7));
            }
            if icon == Icon::Compass {
                pen.line((0.15, 0.3), (0.85, 0.7));
            }
        }
    }
}

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Gamepad,
    Scissors,
    Frames,
    Download,
    Settings,
    Discord,
    Heart,
    Bell,
}

pub fn draw(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new((w * 0.055).max(1.4), color);
    match icon {
        Icon::Gamepad => {
            let body = Rect::from_center_size(c, Vec2::new(w * 0.62, h * 0.38));
            painter.rect_stroke(body, h * 0.14, stroke);
            let d = w * 0.09;
            painter.line_segment([Pos2::new(c.x - d, c.y), Pos2::new(c.x - d * 2.4, c.y)], stroke);
            painter.line_segment(
                [Pos2::new(c.x - d * 1.7, c.y - d * 0.7), Pos2::new(c.x - d * 1.7, c.y + d * 0.7)],
                stroke,
            );
            painter.circle_filled(Pos2::new(c.x + d * 1.8, c.y - d * 0.3), d * 0.28, color);
            painter.circle_filled(Pos2::new(c.x + d * 1.1, c.y + d * 0.55), d * 0.28, color);
        }
        Icon::Scissors => {
            let r = w * 0.10;
            let left = Pos2::new(c.x - w * 0.20, c.y + h * 0.25);
            let right = Pos2::new(c.x + w * 0.20, c.y + h * 0.25);
            painter.circle_stroke(left, r, stroke);
            painter.circle_stroke(right, r, stroke);
            painter.line_segment([left, Pos2::new(c.x + w * 0.22, c.y - h * 0.30)], stroke);
            painter.line_segment([right, Pos2::new(c.x - w * 0.22, c.y - h * 0.30)], stroke);
        }
        Icon::Frames => {
            let body = Rect::from_center_size(c, Vec2::new(w * 0.64, h * 0.46));
            painter.rect_stroke(body, 3.0, stroke);
            let hole = w * 0.06;
            for i in 0..3 {
                let x = body.left() + body.width() * (0.18 + i as f32 * 0.32);
                painter.rect_filled(Rect::from_center_size(Pos2::new(x, body.top() + h * 0.08), Vec2::new(hole, hole)), 1.0, color);
                painter.rect_filled(Rect::from_center_size(Pos2::new(x, body.bottom() - h * 0.08), Vec2::new(hole, hole)), 1.0, color);
            }
        }
        Icon::Download => {
            let top = c.y - h * 0.22;
            let bottom = c.y + h * 0.13;
            painter.line_segment([Pos2::new(c.x, top), Pos2::new(c.x, bottom)], stroke);
            painter.line_segment([Pos2::new(c.x - w * 0.13, bottom - h * 0.09), Pos2::new(c.x, bottom)], stroke);
            painter.line_segment([Pos2::new(c.x + w * 0.13, bottom - h * 0.09), Pos2::new(c.x, bottom)], stroke);
            painter.line_segment([Pos2::new(c.x - w * 0.18, c.y + h * 0.26), Pos2::new(c.x + w * 0.18, c.y + h * 0.26)], stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(c, w * 0.15, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let inner = Pos2::new(c.x + a.cos() * w * 0.20, c.y + a.sin() * w * 0.20);
                let outer = Pos2::new(c.x + a.cos() * w * 0.29, c.y + a.sin() * w * 0.29);
                painter.line_segment([inner, outer], stroke);
            }
        }
        Icon::Discord => {
            let body = Rect::from_center_size(c, Vec2::new(w * 0.62, h * 0.44));
            painter.rect_filled(body, h * 0.18, color);
            let eye = Color32::from_rgb(20, 18, 24);
            painter.circle_filled(Pos2::new(c.x - w * 0.12, c.y - h * 0.02), w * 0.045, eye);
            painter.circle_filled(Pos2::new(c.x + w * 0.12, c.y - h * 0.02), w * 0.045, eye);
        }
        Icon::Bell => {
            let top = c.y - h * 0.20;
            let lip = c.y + h * 0.16;
            let mut points = vec![
                Pos2::new(c.x - w * 0.22, lip),
                Pos2::new(c.x - w * 0.16, c.y + h * 0.02),
            ];
            for i in 0..=10 {
                let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / 10.0;
                points.push(Pos2::new(
                    c.x + a.cos() * w * 0.16,
                    c.y + h * 0.02 + a.sin() * (lip - top) * 0.55,
                ));
            }
            points.push(Pos2::new(c.x + w * 0.16, c.y + h * 0.02));
            points.push(Pos2::new(c.x + w * 0.22, lip));
            painter.add(egui::Shape::line(points, stroke));
            painter.line_segment(
                [Pos2::new(c.x - w * 0.24, lip), Pos2::new(c.x + w * 0.24, lip)],
                stroke,
            );
            painter.circle_filled(Pos2::new(c.x, c.y + h * 0.25), w * 0.045, color);
        }
        Icon::Heart => {
            let s = w * 0.27;
            painter.circle_filled(Pos2::new(c.x - s * 0.55, c.y - s * 0.25), s * 0.65, color);
            painter.circle_filled(Pos2::new(c.x + s * 0.55, c.y - s * 0.25), s * 0.65, color);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - s * 1.16, c.y - s * 0.05),
                    Pos2::new(c.x + s * 1.16, c.y - s * 0.05),
                    Pos2::new(c.x, c.y + s * 1.35),
                ],
                color,
                Stroke::NONE,
            ));
        }
    }
}

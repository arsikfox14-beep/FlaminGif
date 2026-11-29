use crate::theme::{Palette, ThemeKind};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

fn a(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn rot(p: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

/// Заливает скруглённый прямоугольник плавным градиентом. Обычный
/// прямоугольный mesh оставлял острые углы поверх скругления и выглядел
/// грязно на маленькой иконке.
fn gradient_round_shape(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    top_left: Color32,
    top_right: Color32,
    bottom_right: Color32,
    bottom_left: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let radius = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut points = Vec::with_capacity(28);
    let corners = [
        (Pos2::new(rect.left() + radius, rect.top() + radius), std::f32::consts::PI, 1.5 * std::f32::consts::PI),
        (Pos2::new(rect.right() - radius, rect.top() + radius), 1.5 * std::f32::consts::PI, 2.0 * std::f32::consts::PI),
        (Pos2::new(rect.right() - radius, rect.bottom() - radius), 0.0, 0.5 * std::f32::consts::PI),
        (Pos2::new(rect.left() + radius, rect.bottom() - radius), 0.5 * std::f32::consts::PI, std::f32::consts::PI),
    ];
    const SEGMENTS: usize = 6;
    for (center, start, end) in corners {
        for i in 0..=SEGMENTS {
            let t = i as f32 / SEGMENTS as f32;
            let angle = start + (end - start) * t;
            points.push(center + Vec2::new(angle.cos(), angle.sin()) * radius);
        }
    }

    let color_at = |pos: Pos2| {
        let tx = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let ty = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        mix(
            mix(top_left, top_right, tx),
            mix(bottom_left, bottom_right, tx),
            ty,
        )
    };

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for point in &points {
        mesh.colored_vertex(*point, color_at(*point));
    }
    for i in 0..points.len() {
        mesh.add_triangle(
            0,
            1 + i as u32,
            1 + ((i + 1) % points.len()) as u32,
        );
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub fn gradient_bar(painter: &egui::Painter, rect: Rect, colors: &[Color32]) {
    if colors.is_empty() {
        return;
    }
    painter.rect_filled(rect, 0.0, colors[0]);
    if colors.len() == 1 {
        return;
    }
    let steps = 64;
    let w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let pos = t * (colors.len() - 1) as f32;
        let idx = pos.floor() as usize;
        let frac = pos - idx as f32;
        let c1 = colors[idx];
        let c2 = colors[(idx + 1).min(colors.len() - 1)];
        let color = Color32::from_rgb(
            (c1.r() as f32 + (c2.r() as f32 - c1.r() as f32) * frac) as u8,
            (c1.g() as f32 + (c2.g() as f32 - c1.g() as f32) * frac) as u8,
            (c1.b() as f32 + (c2.b() as f32 - c1.b() as f32) * frac) as u8,
        );
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + i as f32 * w, rect.top()),
                Vec2::new(w + 0.6, rect.height()),
            ),
            0.0,
            color,
        );
    }
}

pub fn rainbow_strip(painter: &egui::Painter, rect: Rect, phase: f32) {
    let steps = 120;
    for i in 0..steps {
        let t = (i as f32 / steps as f32 + phase) % 1.0;
        let (r, g, b) = hsv(t, 0.75, 1.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + i as f32 * rect.width() / steps as f32, rect.top()),
                Vec2::new(rect.width() / steps as f32 + 0.8, rect.height()),
            ),
            0.0,
            Color32::from_rgb(r, g, b),
        );
    }
}

fn hsv(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

pub fn wallpaper(painter: &egui::Painter, rect: Rect, color: Color32, spacing: f32) {
    let mut x = rect.left();
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, a(color, 20)),
        );
        x += spacing.max(3.0);
    }
}

pub fn snowflake(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    width: f32,
) {
    let stroke = Stroke::new(width.max(1.0), color);
    for i in 0..6 {
        let angle = std::f32::consts::PI / 3.0 * i as f32;
        let tip = center + Vec2::new(angle.cos() * radius, angle.sin() * radius);
        painter.line_segment([center, tip], stroke);
        let base = center + Vec2::new(angle.cos() * radius * 0.62, angle.sin() * radius * 0.62);
        let branch = radius * 0.34;
        for delta in [std::f32::consts::FRAC_PI_4, -std::f32::consts::FRAC_PI_4] {
            let a1 = angle + delta;
            painter.line_segment(
                [
                    base,
                    base + Vec2::new(a1.cos() * branch, a1.sin() * branch),
                ],
                stroke,
            );
        }
    }
}

fn polygon(painter: &egui::Painter, points: Vec<Pos2>, color: Color32) {
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

pub fn leaf(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    color: Color32,
    angle_deg: f32,
) {
    let angle = angle_deg.to_radians();
    let mut points = Vec::new();
    for i in 0..=14 {
        let t = -1.0 + 2.0 * i as f32 / 14.0;
        let half = size * 0.34 * (1.0 - t * t).max(0.0).sqrt();
        points.push(center + rot(Vec2::new(half, t * size * 0.5), angle));
    }
    for i in (0..=14).rev() {
        let t = -1.0 + 2.0 * i as f32 / 14.0;
        let half = size * 0.34 * (1.0 - t * t).max(0.0).sqrt();
        points.push(center + rot(Vec2::new(-half, t * size * 0.5), angle));
    }
    polygon(painter, points, color);
    painter.line_segment(
        [
            center + rot(Vec2::new(0.0, -size * 0.4), angle),
            center + rot(Vec2::new(0.0, size * 0.4), angle),
        ],
        Stroke::new((size * 0.045).max(1.0), a(color, 220)),
    );
}

pub fn petal(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    color: Color32,
    angle_deg: f32,
) {
    let angle = angle_deg.to_radians();
    let mut points = Vec::new();
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let y = -size + 2.0 * size * t;
        let half = size * 0.48 * (std::f32::consts::PI * t).sin().powf(0.7);
        points.push(center + rot(Vec2::new(half, y), angle));
    }
    for i in (0..=16).rev() {
        let t = i as f32 / 16.0;
        let y = -size + 2.0 * size * t;
        let half = size * 0.48 * (std::f32::consts::PI * t).sin().powf(0.7);
        points.push(center + rot(Vec2::new(-half, y), angle));
    }
    polygon(painter, points, color);
}

pub fn blossom(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    petal_color: Color32,
    core: Color32,
) {
    for i in 0..5 {
        let angle = std::f32::consts::TAU * i as f32 / 5.0;
        let pc = center + Vec2::new(angle.cos() * size * 0.55, angle.sin() * size * 0.55);
        petal(
            painter,
            pc,
            size * 0.55,
            petal_color,
            angle.to_degrees() + 90.0,
        );
    }
    painter.circle_filled(center, (size * 0.18).max(1.4), core);
}

pub fn sun(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_filled(center, radius, color);
    let stroke = Stroke::new((radius * 0.12).max(1.2), color);
    for i in 0..8 {
        let angle = std::f32::consts::FRAC_PI_4 * i as f32;
        let inner = center + Vec2::new(angle.cos() * radius * 1.42, angle.sin() * radius * 1.42);
        let outer = center + Vec2::new(angle.cos() * radius * 1.92, angle.sin() * radius * 1.92);
        painter.line_segment([inner, outer], stroke);
    }
}

pub fn gull(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.16).max(1.0), color);
    let left = vec![
        center + Vec2::new(-size, 0.0),
        center + Vec2::new(-size * 0.55, -size * 0.48),
        center + Vec2::new(-size * 0.12, -size * 0.48),
        center,
    ];
    let right = vec![
        center,
        center + Vec2::new(size * 0.12, -size * 0.48),
        center + Vec2::new(size * 0.55, -size * 0.48),
        center + Vec2::new(size, 0.0),
    ];
    painter.add(egui::Shape::line(left, stroke));
    painter.add(egui::Shape::line(right, stroke));
}

pub fn wave(
    painter: &egui::Painter,
    origin: Pos2,
    width: f32,
    height: f32,
    color: Color32,
) {
    let mut points = Vec::new();
    for i in 0..=24 {
        let t = i as f32 / 24.0;
        points.push(Pos2::new(
            origin.x + width * t,
            origin.y - (t * std::f32::consts::TAU).sin() * height * 0.5,
        ));
    }
    painter.add(egui::Shape::line(
        points,
        Stroke::new(1.6_f32, color),
    ));
}

pub fn fluorescent(painter: &egui::Painter, bar: Rect, color: Color32) {
    let r = (bar.height() * 1.8).max(2.0);
    painter.rect_filled(bar.expand(r), 0.0, a(color, 26));
    painter.rect_filled(bar.expand(r * 0.45), 0.0, a(color, 58));
    painter.rect_filled(bar, 0.0, color);
    let cap = (bar.height() * 0.55).max(1.5);
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(bar.left() - cap, bar.top()),
            Vec2::new(cap, bar.height()),
        ),
        0.0,
        Color32::from_rgba_unmultiplied(40, 36, 20, 190),
    );
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(bar.right(), bar.top()),
            Vec2::new(cap, bar.height()),
        ),
        0.0,
        Color32::from_rgba_unmultiplied(40, 36, 20, 190),
    );
}

pub fn palm(
    painter: &egui::Painter,
    x: f32,
    base_y: f32,
    height: f32,
    color: Color32,
    lean: f32,
) {
    let top = Pos2::new(x + lean * height, base_y - height);
    let bw = (height * 0.105).max(2.4);
    let tw = (height * 0.05).max(1.6);
    polygon(
        painter,
        vec![
            Pos2::new(x - bw / 2.0, base_y),
            Pos2::new(x + bw / 2.0, base_y),
            Pos2::new(top.x + tw / 2.0, top.y),
            Pos2::new(top.x - tw / 2.0, top.y),
        ],
        color,
    );
    let reach = height * 0.42;
    let leaf_width = (height * 0.14).max(3.0);
    for (dx, dy) in [
        (-1.0f32, -0.12f32),
        (-0.55, -0.82),
        (0.55, -0.82),
        (1.0, -0.12),
        (0.55, 0.36),
        (-0.55, 0.36),
    ] {
        let tip = top + Vec2::new(dx * reach, dy * reach);
        let len = (dx * dx + dy * dy).sqrt().max(0.01);
        let perp = Vec2::new(-dy / len, dx / len) * leaf_width;
        polygon(
            painter,
            vec![top + perp, tip, top - perp],
            color,
        );
    }
    painter.circle_filled(top, (height * 0.05).max(2.0), color);
}

pub fn pumpkin(painter: &egui::Painter, rect: Rect, body: Color32, face: Color32) {
    let center = rect.center();
    let rx = rect.width() / 2.0;
    let ry = rect.height() / 2.0;
    let mut points = Vec::new();
    for i in 0..=28 {
        let angle = std::f32::consts::TAU * i as f32 / 28.0;
        points.push(center + Vec2::new(angle.cos() * rx, angle.sin() * ry));
    }
    polygon(painter, points, body);
    painter.line_segment(
        [
            Pos2::new(rect.left() + rect.width() * 0.52, rect.top() + rect.height() * 0.06),
            Pos2::new(rect.left() + rect.width() * 0.56, rect.top() - rect.height() * 0.10),
        ],
        Stroke::new((rect.width() * 0.10).max(2.0), body),
    );
    let ink = face;
    polygon(
        painter,
        vec![
            Pos2::new(rect.left() + rect.width() * 0.28, rect.top() + rect.height() * 0.38),
            Pos2::new(rect.left() + rect.width() * 0.44, rect.top() + rect.height() * 0.38),
            Pos2::new(rect.left() + rect.width() * 0.36, rect.top() + rect.height() * 0.52),
        ],
        ink,
    );
    polygon(
        painter,
        vec![
            Pos2::new(rect.left() + rect.width() * 0.56, rect.top() + rect.height() * 0.38),
            Pos2::new(rect.left() + rect.width() * 0.72, rect.top() + rect.height() * 0.38),
            Pos2::new(rect.left() + rect.width() * 0.64, rect.top() + rect.height() * 0.52),
        ],
        ink,
    );
    let my = rect.top() + rect.height() * 0.66;
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(rect.left() + rect.width() * 0.30, my),
            Pos2::new(rect.left() + rect.width() * 0.40, my + rect.height() * 0.10),
            Pos2::new(rect.left() + rect.width() * 0.50, my),
            Pos2::new(rect.left() + rect.width() * 0.60, my + rect.height() * 0.10),
            Pos2::new(rect.left() + rect.width() * 0.70, my),
        ],
        Stroke::new((rect.width() * 0.05).max(1.2), ink),
    ));
}

pub fn draw_header(painter: &egui::Painter, area: Rect, theme: ThemeKind, p: &Palette) {
    let x = |v: f32| area.left() + v;
    let y = |v: f32| area.top() + v;
    match theme {
        ThemeKind::Snow => {
            let spots = [
                (386.0, 20.0, 12.0, 150u8),
                (432.0, 50.0, 16.0, 160),
                (480.0, 16.0, 9.0, 130),
                (530.0, 54.0, 12.0, 140),
                (580.0, 20.0, 10.0, 125),
                (630.0, 50.0, 13.0, 145),
                (672.0, 14.0, 8.0, 115),
            ];
            for (sx, sy, r, alpha) in spots {
                snowflake(
                    painter,
                    Pos2::new(x(sx), y(sy)),
                    r,
                    a(p.accent, alpha),
                    1.5,
                );
            }
        }
        ThemeKind::Halloween => {
            pumpkin(
                painter,
                Rect::from_min_size(Pos2::new(x(392.0), y(6.0)), Vec2::new(34.0, 30.0)),
                a(p.accent, 170),
                p.bg,
            );
            let leaves = [
                (442.0, 46.0, 18.0, -28.0, 165u8),
                (492.0, 14.0, 13.0, 40.0, 145),
                (542.0, 48.0, 15.0, 18.0, 155),
                (592.0, 18.0, 11.0, 56.0, 135),
                (642.0, 46.0, 13.0, -64.0, 150),
                (678.0, 16.0, 9.0, 20.0, 120),
                (366.0, 52.0, 10.0, 60.0, 120),
            ];
            for (sx, sy, size, angle, alpha) in leaves {
                leaf(
                    painter,
                    Pos2::new(x(sx), y(sy)),
                    size,
                    a(p.accent, alpha),
                    angle,
                );
            }
        }
        ThemeKind::Sakura => {
            blossom(
                painter,
                Pos2::new(x(396.0), y(22.0)),
                11.0,
                a(p.accent, 200),
                Color32::from_rgba_unmultiplied(255, 224, 140, 220),
            );
            let petals = [
                (440.0, 50.0, 10.0, -28.0, 175u8),
                (486.0, 16.0, 8.0, 36.0, 155),
                (532.0, 52.0, 11.0, -52.0, 165),
                (578.0, 20.0, 9.0, 18.0, 145),
                (624.0, 50.0, 10.0, 60.0, 160),
                (666.0, 14.0, 7.0, -20.0, 135),
            ];
            for (sx, sy, size, angle, alpha) in petals {
                petal(
                    painter,
                    Pos2::new(x(sx), y(sy)),
                    size,
                    a(p.accent, alpha),
                    angle,
                );
            }
        }
        ThemeKind::Summer => {
            sun(painter, Pos2::new(x(404.0), y(24.0)), 10.0, a(p.accent, 190));
            gull(painter, Pos2::new(x(452.0), y(22.0)), 12.0, a(p.accent, 170));
            gull(painter, Pos2::new(x(508.0), y(12.0)), 9.0, a(p.accent, 145));
            gull(painter, Pos2::new(x(552.0), y(30.0)), 10.0, a(p.accent, 155));
            wave(
                painter,
                Pos2::new(x(596.0), y(46.0)),
                54.0,
                9.0,
                a(p.accent, 160),
            );
            wave(
                painter,
                Pos2::new(x(650.0), y(24.0)),
                34.0,
                7.0,
                a(p.accent, 135),
            );
        }
        ThemeKind::FlaminGif => {
            wallpaper(
                painter,
                Rect::from_min_size(Pos2::new(x(372.0), area.top()), Vec2::new(300.0, area.height().min(66.0))),
                a(p.accent, 190),
                14.0,
            );
            fluorescent(
                painter,
                Rect::from_min_size(Pos2::new(x(390.0), y(16.0)), Vec2::new(94.0, 5.0)),
                a(p.accent, 210),
            );
            fluorescent(
                painter,
                Rect::from_min_size(Pos2::new(x(506.0), y(44.0)), Vec2::new(64.0, 4.0)),
                a(p.accent, 150),
            );
            let door = Rect::from_min_size(Pos2::new(x(600.0), y(8.0)), Vec2::new(30.0, 54.0));
            painter.rect_filled(door, 2.0, Color32::from_rgba_unmultiplied(8, 7, 4, 120));
            painter.rect_stroke(door, 2.0, Stroke::new(1.2_f32, a(p.accent, 160)));
        }
        _ => {}
    }
}

pub fn draw_card(painter: &egui::Painter, card: Rect, theme: ThemeKind, p: &Palette) {
    let w = card.width();
    let h = card.height();
    let x = |v: f32| card.left() + v;
    let y = |v: f32| card.top() + v;
    match theme {
        ThemeKind::Snow => {
            let spots = [
                (w * 0.62, h * 0.28, 18.0, 120u8),
                (w * 0.72, h * 0.70, 12.0, 105),
                (w * 0.82, h * 0.36, 9.0, 95),
                (w * 0.90, h * 0.66, 8.0, 90),
            ];
            for (sx, sy, r, alpha) in spots {
                snowflake(
                    painter,
                    Pos2::new(x(sx), y(sy)),
                    r,
                    a(p.accent, alpha),
                    1.4,
                );
            }
        }
        ThemeKind::Halloween => {
            let right = w - 74.0;
            pumpkin(
                painter,
                Rect::from_min_size(Pos2::new(x(right), y((h - 44.0) / 2.0)), Vec2::new(44.0, 38.0)),
                a(p.accent, 138),
                p.card,
            );
            leaf(painter, Pos2::new(x(right - 30.0), y(h * 0.26)), 20.0, a(p.accent, 132), 28.0);
            leaf(painter, Pos2::new(x(w - 18.0), y(h * 0.66)), 15.0, a(p.accent, 118), -34.0);
            leaf(painter, Pos2::new(x(right - 70.0), y(h * 0.9)), 11.0, a(p.accent, 106), 52.0);
        }
        ThemeKind::Sakura => {
            let right = w - 18.0;
            blossom(
                painter,
                Pos2::new(x(right - 46.0), y(h * 0.40)),
                15.0,
                a(p.accent, 170),
                Color32::from_rgba_unmultiplied(255, 224, 140, 200),
            );
            petal(painter, Pos2::new(x(right - 94.0), y(h * 0.24)), 9.0, a(p.accent, 150), -28.0);
            petal(painter, Pos2::new(x(right - 16.0), y(h * 0.68)), 8.0, a(p.accent, 135), 34.0);
            petal(painter, Pos2::new(x(right - 66.0), y(h * 0.88)), 7.0, a(p.accent, 125), -52.0);
        }
        ThemeKind::Summer => {
            let right = w - 18.0;
            sun(painter, Pos2::new(x(right - 56.0), y(h * 0.34)), 12.0, a(p.accent, 170));
            gull(painter, Pos2::new(x(right - 116.0), y(h * 0.22)), 9.0, a(p.accent, 150));
            gull(painter, Pos2::new(x(right - 30.0), y(h * 0.58)), 7.0, a(p.accent, 130));
            wave(painter, Pos2::new(x(right - 150.0), y(h * 0.84)), 52.0, 7.0, a(p.accent, 135));
            wave(painter, Pos2::new(x(right - 78.0), y(h - 8.0)), 64.0, 6.0, a(p.accent, 110));
        }
        ThemeKind::FlaminGif => {
            wallpaper(painter, card, a(p.accent, 80), 16.0);
            fluorescent(
                painter,
                Rect::from_min_size(Pos2::new(x(w - 150.0), y(12.0)), Vec2::new(104.0, 5.0)),
                a(p.accent, 150),
            );
            let door = Rect::from_min_size(Pos2::new(x(w - 54.0), y(40.0)), Vec2::new(26.0, h - 50.0));
            painter.rect_filled(door, 2.0, Color32::from_rgba_unmultiplied(8, 7, 4, 72));
            painter.rect_stroke(door, 2.0, Stroke::new(1.1_f32, a(p.accent, 120)));
        }
        ThemeKind::Gta6 => {
            palm(painter, x(w * 0.52), y(h * 0.99), h * 0.94, Color32::from_rgba_unmultiplied(18, 6, 28, 140), -0.10);
            palm(painter, x(w * 0.63), y(h * 0.99), h * 0.74, Color32::from_rgba_unmultiplied(18, 6, 28, 112), 0.12);
            gull(painter, Pos2::new(x(w * 0.46), y(h * 0.22)), 13.0, Color32::from_rgba_unmultiplied(255, 255, 255, 125));
            gull(painter, Pos2::new(x(w * 0.54), y(h * 0.13)), 9.0, Color32::from_rgba_unmultiplied(255, 255, 255, 105));
            gull(painter, Pos2::new(x(w * 0.61), y(h * 0.28)), 11.0, Color32::from_rgba_unmultiplied(255, 255, 255, 115));
            painter.text(
                Pos2::new(x(w - 190.0), y(h * 0.5)),
                egui::Align2::CENTER_CENTER,
                "VI",
                egui::FontId::proportional(h * 0.62),
                Color32::from_rgba_unmultiplied(255, 255, 255, 120),
            );
        }
        _ => {}
    }
}

pub fn draw_logo(painter: &egui::Painter, rect: Rect, theme: ThemeKind, p: &Palette) {
    let r = rect.shrink(1.0);
    let radius = 10.0;
    let badge = if theme == ThemeKind::Halloween {
        p.card2
    } else {
        p.accent
    };
    if theme == ThemeKind::Gta6 {
        gradient_round_shape(
            painter,
            r,
            radius,
            Color32::from_rgb(96, 92, 240),
            Color32::from_rgb(255, 79, 163),
            Color32::from_rgb(255, 158, 66),
            Color32::from_rgb(150, 48, 245),
        );
    } else {
        painter.rect_filled(r, radius, badge);
    }
    let center = r.center();
    match theme {
        ThemeKind::Snow => snowflake(painter, center, r.width() * 0.30, p.on_accent, 1.6),
        ThemeKind::Halloween => pumpkin(
            painter,
            Rect::from_center_size(center, Vec2::new(r.width() * 0.64, r.height() * 0.52)),
            p.accent,
            p.card2,
        ),
        ThemeKind::Sakura => blossom(
            painter,
            center,
            r.width() * 0.30,
            Color32::from_rgb(255, 250, 252),
            Color32::from_rgb(255, 224, 140),
        ),
        ThemeKind::Summer => sun(painter, center, r.width() * 0.21, Color32::from_rgb(255, 248, 238)),
        ThemeKind::FlaminGif => {
            let fixture = Rect::from_center_size(center, Vec2::new(r.width() * 0.64, r.height() * 0.18));
            painter.rect_filled(fixture.expand(2.0), 2.0, Color32::from_rgba_unmultiplied(30, 26, 12, 220));
            painter.rect_filled(fixture, 1.0, Color32::from_rgb(255, 249, 210));
        }
        _ => {
            // Как в Windows-версии: крупный треугольник, смещённый вправо.
            let w = r.width();
            let h = r.height();
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left() + w * 0.40, r.top() + h * 0.29),
                    Pos2::new(r.left() + w * 0.40, r.top() + h * 0.71),
                    Pos2::new(r.left() + w * 0.72, r.top() + h * 0.50),
                ],
                p.on_accent,
                Stroke::NONE,
            ));
        }
    }
}

pub fn swatch_colors(kind: ThemeKind, p: &Palette) -> Vec<Color32> {
    match kind {
        ThemeKind::Auto => vec![
            Color32::from_rgb(245, 245, 248),
            Color32::from_rgb(120, 130, 150),
            Color32::from_rgb(20, 20, 22),
        ],
        ThemeKind::Light => vec![
            Color32::from_rgb(247, 247, 248),
            Color32::from_rgb(210, 214, 222),
            Color32::from_rgb(23, 23, 23),
        ],
        ThemeKind::Dark => vec![
            Color32::from_rgb(14, 14, 15),
            Color32::from_rgb(55, 55, 62),
            Color32::from_rgb(242, 242, 243),
        ],
        ThemeKind::Gta6 => vec![
            Color32::from_rgb(96, 92, 240),
            Color32::from_rgb(150, 48, 245),
            Color32::from_rgb(255, 79, 163),
            Color32::from_rgb(255, 122, 84),
            Color32::from_rgb(255, 158, 66),
        ],
        ThemeKind::Gamesense => vec![
            Color32::from_rgb(90, 255, 160),
            Color32::from_rgb(74, 215, 255),
            Color32::from_rgb(122, 107, 255),
            Color32::from_rgb(255, 90, 209),
            Color32::from_rgb(255, 207, 90),
        ],
        ThemeKind::FlaminGif => vec![
            Color32::from_rgb(70, 60, 22),
            Color32::from_rgb(198, 167, 54),
            Color32::from_rgb(255, 238, 160),
        ],
        ThemeKind::Snow => vec![Color32::from_rgb(40, 90, 150), Color32::from_rgb(126, 200, 255)],
        ThemeKind::Halloween => vec![Color32::from_rgb(90, 50, 150), Color32::from_rgb(255, 140, 66)],
        ThemeKind::Sakura => vec![Color32::from_rgb(120, 55, 80), Color32::from_rgb(238, 138, 163)],
        ThemeKind::Summer => vec![Color32::from_rgb(120, 55, 20), Color32::from_rgb(255, 154, 74)],
        _ => vec![p.accent, p.accent2],
    }
}

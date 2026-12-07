use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobIcon {
    Stage,
    StageSolid,
    Radar,
    RadarSolid,
    Lens,
    LensSolid,
    Crate,
    CrateSolid,
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart,
    HeartSolid,
    Lyrics,
    Queue,
    Console,
    Tune,
    Speaker,
    SpeakerMute,
    Dots,
    Back,
    Down,
    Forward,
    Close,
    Plus,
    Check,
    Import,
    Download,
    Encore,
    Spark,
    Disc,
    Mic,
    Folder,
    Clock,
    User,
    Shield,
    Info,
    Trash,
    ArrowUp,
    ArrowDown,
    ArrowRight,
    Note,
}

fn seg(p: &Painter, a: Pos2, b: Pos2, w: f32, col: Color32) {
    p.line_segment([a, b], Stroke::new(w, col));
    p.circle_filled(a, w * 0.48, col);
    p.circle_filled(b, w * 0.48, col);
}

fn heart_points(c: Pos2, s: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(36);
    for i in 0..36 {
        let t = (i as f32 / 36.0) * TAU;
        let x = 16.0 * t.sin().powi(3);
        let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
        pts.push(pos2(c.x + x * s * 0.0285, c.y + y * s * 0.0285 + s * 0.03));
    }
    pts
}

pub fn draw(p: &Painter, c: Pos2, s: f32, icon: MobIcon, col: Color32) {
    let sw = (s * 0.095).clamp(1.45_f32, 2.3_f32);
    let r = s * 0.5;
    let st = Stroke::new(sw, col);

    match icon {
        MobIcon::Stage | MobIcon::StageSolid => {
            let solid = icon == MobIcon::StageSolid;
            let bar_w = if solid { s * 0.16 } else { sw };
            let xs = [-0.30, -0.10, 0.10, 0.30];
            let hs = [0.22, 0.40, 0.30, 0.18];
            for (&dx, &dh) in xs.iter().zip(hs.iter()) {
                let x = c.x + dx * s;
                if solid {
                    let rect = Rect::from_center_size(pos2(x, c.y), vec2(bar_w, dh * 2.0 * s));
                    p.rect_filled(rect, bar_w * 0.5, col);
                } else {
                    seg(p, pos2(x, c.y - dh * s), pos2(x, c.y + dh * s), bar_w, col);
                }
            }
        }
        MobIcon::Radar | MobIcon::RadarSolid => {
            let solid = icon == MobIcon::RadarSolid;
            let star = vec![
                pos2(c.x, c.y - r * 0.86),
                pos2(c.x + r * 0.24, c.y - r * 0.24),
                pos2(c.x + r * 0.86, c.y),
                pos2(c.x + r * 0.24, c.y + r * 0.24),
                pos2(c.x, c.y + r * 0.86),
                pos2(c.x - r * 0.24, c.y + r * 0.24),
                pos2(c.x - r * 0.86, c.y),
                pos2(c.x - r * 0.24, c.y - r * 0.24),
            ];
            if solid {
                p.add(Shape::convex_polygon(
                    vec![star[0], star[1], star[3], star[4], star[5], star[7]],
                    col,
                    Stroke::NONE,
                ));
                p.add(Shape::convex_polygon(
                    vec![star[1], star[2], star[3], star[5], star[6], star[7]],
                    col,
                    Stroke::NONE,
                ));
            } else {
                p.add(Shape::closed_line(star, st));
            }
        }
        MobIcon::Lens | MobIcon::LensSolid => {
            let solid = icon == MobIcon::LensSolid;
            let lc = pos2(c.x - s * 0.08, c.y - s * 0.08);
            let lr = s * 0.29;
            p.circle_stroke(lc, lr, Stroke::new(if solid { sw * 1.3 } else { sw }, col));
            if solid {
                p.circle_filled(lc, lr * 0.36, col);
            }
            let a = pos2(lc.x + lr * 0.74, lc.y + lr * 0.74);
            let b = pos2(c.x + s * 0.38, c.y + s * 0.38);
            seg(p, a, b, if solid { sw * 1.3 } else { sw }, col);
        }
        MobIcon::Crate | MobIcon::CrateSolid => {
            let solid = icon == MobIcon::CrateSolid;
            let box_r = Rect::from_min_max(
                pos2(c.x - r * 0.78, c.y - r * 0.34),
                pos2(c.x + r * 0.78, c.y + r * 0.78),
            );
            seg(
                p,
                pos2(c.x - r * 0.54, c.y - r * 0.64),
                pos2(c.x + r * 0.54, c.y - r * 0.64),
                sw,
                col,
            );
            if solid {
                p.rect_filled(box_r, s * 0.14, col);
                p.line_segment(
                    [
                        pos2(c.x - r * 0.28, box_r.center().y),
                        pos2(c.x + r * 0.28, box_r.center().y),
                    ],
                    Stroke::new(sw * 1.1, Color32::from_rgba_unmultiplied(0, 0, 0, 175)),
                );
            } else {
                p.rect_stroke(box_r, s * 0.14, st);
                seg(
                    p,
                    pos2(c.x - r * 0.26, box_r.center().y),
                    pos2(c.x + r * 0.26, box_r.center().y),
                    sw * 0.9,
                    col,
                );
            }
        }
        MobIcon::Play => {
            let ox = s * 0.06;
            let a = pos2(c.x - r * 0.46 + ox, c.y - r * 0.58);
            let b = pos2(c.x + r * 0.58 + ox, c.y);
            let d = pos2(c.x - r * 0.46 + ox, c.y + r * 0.58);
            let cr = s * 0.085;
            p.add(Shape::convex_polygon(vec![a, b, d], col, Stroke::NONE));
            p.circle_filled(a, cr, col);
            p.circle_filled(b, cr, col);
            p.circle_filled(d, cr, col);
            p.line_segment([a, b], Stroke::new(cr * 2.0, col));
            p.line_segment([b, d], Stroke::new(cr * 2.0, col));
            p.line_segment([d, a], Stroke::new(cr * 2.0, col));
        }
        MobIcon::Pause => {
            let bw = s * 0.22;
            let bh = s * 0.66;
            let gap = s * 0.18;
            p.rect_filled(
                Rect::from_center_size(pos2(c.x - gap, c.y), vec2(bw, bh)),
                bw * 0.42,
                col,
            );
            p.rect_filled(
                Rect::from_center_size(pos2(c.x + gap, c.y), vec2(bw, bh)),
                bw * 0.42,
                col,
            );
        }
        MobIcon::Next => {
            let pts = vec![
                pos2(c.x - r * 0.56, c.y - r * 0.56),
                pos2(c.x + r * 0.28, c.y),
                pos2(c.x - r * 0.56, c.y + r * 0.56),
            ];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            let bar = Rect::from_center_size(pos2(c.x + r * 0.50, c.y), vec2(s * 0.12, s * 0.56));
            p.rect_filled(bar, s * 0.06, col);
        }
        MobIcon::Prev => {
            let pts = vec![
                pos2(c.x + r * 0.56, c.y - r * 0.56),
                pos2(c.x - r * 0.28, c.y),
                pos2(c.x + r * 0.56, c.y + r * 0.56),
            ];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            let bar = Rect::from_center_size(pos2(c.x - r * 0.50, c.y), vec2(s * 0.12, s * 0.56));
            p.rect_filled(bar, s * 0.06, col);
        }
        MobIcon::Shuffle => {
            let x0 = c.x - r * 0.72;
            let x1 = c.x + r * 0.66;
            let yt = c.y - r * 0.36;
            let yb = c.y + r * 0.36;
            let xm0 = c.x - r * 0.16;
            let xm1 = c.x + r * 0.16;
            seg(p, pos2(x0, yt), pos2(xm0, yt), sw, col);
            seg(p, pos2(xm0, yt), pos2(xm1, yb), sw, col);
            seg(p, pos2(xm1, yb), pos2(x1, yb), sw, col);

            seg(p, pos2(x0, yb), pos2(xm0, yb), sw, col);
            seg(p, pos2(xm0, yb), pos2(xm1, yt), sw, col);
            seg(p, pos2(xm1, yt), pos2(x1, yt), sw, col);

            let ah = r * 0.23;
            seg(p, pos2(x1 - ah, yt - ah), pos2(x1, yt), sw, col);
            seg(p, pos2(x1 - ah, yt + ah), pos2(x1, yt), sw, col);
            seg(p, pos2(x1 - ah, yb - ah), pos2(x1, yb), sw, col);
            seg(p, pos2(x1 - ah, yb + ah), pos2(x1, yb), sw, col);
        }
        MobIcon::Repeat | MobIcon::RepeatOne => {
            let x0 = c.x - r * 0.68;
            let x1 = c.x + r * 0.68;
            let yt = c.y - r * 0.38;
            let yb = c.y + r * 0.38;
            let ah = r * 0.22;
            seg(p, pos2(x0, c.y - r * 0.06), pos2(x0, yt), sw, col);
            seg(p, pos2(x0, yt), pos2(x1, yt), sw, col);
            seg(p, pos2(x1 - ah, yt - ah), pos2(x1, yt), sw, col);
            seg(p, pos2(x1 - ah, yt + ah), pos2(x1, yt), sw, col);

            seg(p, pos2(x1, c.y + r * 0.06), pos2(x1, yb), sw, col);
            seg(p, pos2(x1, yb), pos2(x0, yb), sw, col);
            seg(p, pos2(x0 + ah, yb - ah), pos2(x0, yb), sw, col);
            seg(p, pos2(x0 + ah, yb + ah), pos2(x0, yb), sw, col);

            if icon == MobIcon::RepeatOne {
                p.text(c, Align2::CENTER_CENTER, "1", FontId::proportional(s * 0.44), col);
            }
        }
        MobIcon::Heart | MobIcon::HeartSolid => {
            if icon == MobIcon::HeartSolid {
                let lr = s * 0.22;
                let lx = c.x - s * 0.175;
                let rx = c.x + s * 0.175;
                let ly = c.y - s * 0.10;
                p.circle_filled(pos2(lx, ly), lr, col);
                p.circle_filled(pos2(rx, ly), lr, col);
                let wedge = vec![
                    pos2(lx - lr * 0.88, ly + lr * 0.48),
                    pos2(c.x, ly - lr * 0.18),
                    pos2(rx + lr * 0.88, ly + lr * 0.48),
                    pos2(c.x, c.y + s * 0.42),
                ];
                p.add(Shape::convex_polygon(wedge, col, Stroke::NONE));
            } else {
                let pts = heart_points(c, s);
                p.add(Shape::closed_line(pts, st));
            }
        }
        MobIcon::Lyrics => {
            let x0 = c.x - r * 0.66;
            seg(p, pos2(x0, c.y - r * 0.44), pos2(c.x + r * 0.66, c.y - r * 0.44), sw * 1.1, col);
            seg(p, pos2(x0, c.y), pos2(c.x + r * 0.34, c.y), sw * 1.1, col);
            seg(p, pos2(x0, c.y + r * 0.44), pos2(c.x + r * 0.56, c.y + r * 0.44), sw * 1.1, col);
        }
        MobIcon::Queue => {
            let x0 = c.x - r * 0.66;
            let x1 = c.x + r * 0.68;
            seg(p, pos2(x0, c.y - r * 0.44), pos2(x1, c.y - r * 0.44), sw, col);
            seg(p, pos2(x0, c.y), pos2(x1, c.y), sw, col);
            seg(p, pos2(x0, c.y + r * 0.44), pos2(c.x + r * 0.16, c.y + r * 0.44), sw, col);
            let tri = vec![
                pos2(c.x + r * 0.34, c.y + r * 0.22),
                pos2(c.x + r * 0.74, c.y + r * 0.44),
                pos2(c.x + r * 0.34, c.y + r * 0.66),
            ];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
        }
        MobIcon::Console => {
            let xs = [-0.46, 0.0, 0.46];
            let ks = [-0.22, 0.24, -0.06];
            for (&dx, &ky) in xs.iter().zip(ks.iter()) {
                let x = c.x + dx * r;
                seg(p, pos2(x, c.y - r * 0.68), pos2(x, c.y + r * 0.68), sw * 0.85, col);
                let knob = Rect::from_center_size(pos2(x, c.y + ky * r), vec2(s * 0.24, s * 0.13));
                p.rect_filled(knob, s * 0.05, col);
            }
        }
        MobIcon::Tune => {
            let mut hex = Vec::with_capacity(6);
            for i in 0..6 {
                let a = (i as f32 / 6.0) * TAU - std::f32::consts::FRAC_PI_6;
                hex.push(pos2(c.x + a.cos() * r * 0.78, c.y + a.sin() * r * 0.78));
            }
            p.add(Shape::closed_line(hex, st));
            p.circle_stroke(c, r * 0.28, st);
        }
        MobIcon::Speaker | MobIcon::SpeakerMute => {
            let cone = vec![
                pos2(c.x - r * 0.68, c.y - r * 0.24),
                pos2(c.x - r * 0.34, c.y - r * 0.24),
                pos2(c.x + r * 0.04, c.y - r * 0.58),
                pos2(c.x + r * 0.04, c.y + r * 0.58),
                pos2(c.x - r * 0.34, c.y + r * 0.24),
                pos2(c.x - r * 0.68, c.y + r * 0.24),
            ];
            p.add(Shape::closed_line(cone, st));
            if icon == MobIcon::SpeakerMute {
                seg(p, pos2(c.x + r * 0.28, c.y - r * 0.24), pos2(c.x + r * 0.72, c.y + r * 0.24), sw, col);
                seg(p, pos2(c.x + r * 0.72, c.y - r * 0.24), pos2(c.x + r * 0.28, c.y + r * 0.24), sw, col);
            } else {
                let mut arc1 = Vec::new();
                let mut arc2 = Vec::new();
                for i in 0..=8 {
                    let a = -0.85 + (i as f32 / 8.0) * 1.70;
                    arc1.push(pos2(c.x + r * 0.06 + a.cos() * r * 0.36, c.y + a.sin() * r * 0.36));
                    arc2.push(pos2(c.x + r * 0.06 + a.cos() * r * 0.64, c.y + a.sin() * r * 0.64));
                }
                p.add(Shape::line(arc1, st));
                p.add(Shape::line(arc2, st));
            }
        }
        MobIcon::Dots => {
            let rad = (s * 0.095).max(1.6_f32);
            p.circle_filled(pos2(c.x - r * 0.54, c.y), rad, col);
            p.circle_filled(c, rad, col);
            p.circle_filled(pos2(c.x + r * 0.54, c.y), rad, col);
        }
        MobIcon::Back => {
            seg(p, pos2(c.x + r * 0.56, c.y), pos2(c.x - r * 0.52, c.y), sw, col);
            seg(p, pos2(c.x - r * 0.06, c.y - r * 0.46), pos2(c.x - r * 0.54, c.y), sw, col);
            seg(p, pos2(c.x - r * 0.06, c.y + r * 0.46), pos2(c.x - r * 0.54, c.y), sw, col);
        }
        MobIcon::ArrowRight => {
            seg(p, pos2(c.x - r * 0.56, c.y), pos2(c.x + r * 0.52, c.y), sw, col);
            seg(p, pos2(c.x + r * 0.06, c.y - r * 0.44), pos2(c.x + r * 0.54, c.y), sw, col);
            seg(p, pos2(c.x + r * 0.06, c.y + r * 0.44), pos2(c.x + r * 0.54, c.y), sw, col);
        }
        MobIcon::Down => {
            seg(p, pos2(c.x - r * 0.52, c.y - r * 0.20), pos2(c.x, c.y + r * 0.30), sw, col);
            seg(p, pos2(c.x, c.y + r * 0.30), pos2(c.x + r * 0.52, c.y - r * 0.20), sw, col);
        }
        MobIcon::Forward => {
            seg(p, pos2(c.x - r * 0.20, c.y - r * 0.44), pos2(c.x + r * 0.26, c.y), sw, col);
            seg(p, pos2(c.x + r * 0.26, c.y), pos2(c.x - r * 0.20, c.y + r * 0.44), sw, col);
        }
        MobIcon::Close => {
            let d = r * 0.48;
            seg(p, pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d), sw, col);
            seg(p, pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d), sw, col);
        }
        MobIcon::Plus => {
            let d = r * 0.54;
            seg(p, pos2(c.x - d, c.y), pos2(c.x + d, c.y), sw, col);
            seg(p, pos2(c.x, c.y - d), pos2(c.x, c.y + d), sw, col);
        }
        MobIcon::Check => {
            seg(p, pos2(c.x - r * 0.52, c.y + r * 0.04), pos2(c.x - r * 0.12, c.y + r * 0.42), sw * 1.1, col);
            seg(p, pos2(c.x - r * 0.12, c.y + r * 0.42), pos2(c.x + r * 0.56, c.y - r * 0.38), sw * 1.1, col);
        }
        MobIcon::Import => {
            let yt = c.y - r * 0.28;
            let yb = c.y + r * 0.28;
            seg(p, pos2(c.x - r * 0.58, yt), pos2(c.x + r * 0.54, yt), sw, col);
            seg(p, pos2(c.x + r * 0.24, yt - r * 0.26), pos2(c.x + r * 0.56, yt), sw, col);
            seg(p, pos2(c.x + r * 0.24, yt + r * 0.26), pos2(c.x + r * 0.56, yt), sw, col);
            seg(p, pos2(c.x + r * 0.58, yb), pos2(c.x - r * 0.54, yb), sw, col);
            seg(p, pos2(c.x - r * 0.24, yb - r * 0.26), pos2(c.x - r * 0.56, yb), sw, col);
            seg(p, pos2(c.x - r * 0.24, yb + r * 0.26), pos2(c.x - r * 0.56, yb), sw, col);
        }
        MobIcon::Download => {
            seg(p, pos2(c.x, c.y - r * 0.62), pos2(c.x, c.y + r * 0.28), sw, col);
            seg(p, pos2(c.x - r * 0.36, c.y - r * 0.04), pos2(c.x, c.y + r * 0.30), sw, col);
            seg(p, pos2(c.x + r * 0.36, c.y - r * 0.04), pos2(c.x, c.y + r * 0.30), sw, col);
            seg(p, pos2(c.x - r * 0.56, c.y + r * 0.62), pos2(c.x + r * 0.56, c.y + r * 0.62), sw, col);
        }
        MobIcon::Encore => {
            let xs = [-0.46, -0.15, 0.16, 0.47];
            let hs = [0.34, 0.72, 0.52, 0.94];
            let base_y = c.y + r * 0.56;
            for (&dx, &h) in xs.iter().zip(hs.iter()) {
                let x = c.x + dx * r;
                let rect = Rect::from_min_max(
                    pos2(x - s * 0.075, base_y - h * r * 1.15),
                    pos2(x + s * 0.075, base_y),
                );
                p.rect_filled(rect, s * 0.04, col);
            }
        }
        MobIcon::Spark => {
            let s0 = pos2(c.x, c.y - r * 0.80);
            let s1 = pos2(c.x + r * 0.22, c.y - r * 0.22);
            let s2 = pos2(c.x + r * 0.80, c.y);
            let s3 = pos2(c.x + r * 0.22, c.y + r * 0.22);
            let s4 = pos2(c.x, c.y + r * 0.80);
            let s5 = pos2(c.x - r * 0.22, c.y + r * 0.22);
            let s6 = pos2(c.x - r * 0.80, c.y);
            let s7 = pos2(c.x - r * 0.22, c.y - r * 0.22);
            p.add(Shape::convex_polygon(vec![s0, s1, s3, s4, s5, s7], col, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![s1, s2, s3, s5, s6, s7], col, Stroke::NONE));
        }
        MobIcon::Disc => {
            p.circle_stroke(c, r * 0.76, st);
            p.circle_stroke(c, r * 0.24, st);
            p.circle_filled(c, sw * 0.55, col);
        }
        MobIcon::Mic => {
            let cap = Rect::from_center_size(pos2(c.x, c.y - r * 0.18), vec2(s * 0.34, s * 0.52));
            p.rect_stroke(cap, s * 0.17, st);
            let mut u = Vec::new();
            for i in 0..=10 {
                let a = (i as f32 / 10.0) * std::f32::consts::PI;
                u.push(pos2(c.x + a.cos() * r * 0.44, c.y - r * 0.02 + a.sin() * r * 0.44));
            }
            p.add(Shape::line(u, st));
            seg(p, pos2(c.x, c.y + r * 0.42), pos2(c.x, c.y + r * 0.72), sw, col);
        }
        MobIcon::Folder => {
            let pts = vec![
                pos2(c.x - r * 0.72, c.y - r * 0.48),
                pos2(c.x - r * 0.16, c.y - r * 0.48),
                pos2(c.x + r * 0.02, c.y - r * 0.26),
                pos2(c.x + r * 0.72, c.y - r * 0.26),
                pos2(c.x + r * 0.72, c.y + r * 0.58),
                pos2(c.x - r * 0.72, c.y + r * 0.58),
            ];
            p.add(Shape::closed_line(pts, st));
        }
        MobIcon::Clock => {
            p.circle_stroke(c, r * 0.74, st);
            seg(p, c, pos2(c.x, c.y - r * 0.38), sw, col);
            seg(p, c, pos2(c.x + r * 0.30, c.y + r * 0.14), sw, col);
        }
        MobIcon::User => {
            p.circle_stroke(pos2(c.x, c.y - r * 0.30), r * 0.30, st);
            let mut arc = Vec::new();
            for i in 0..=10 {
                let a = std::f32::consts::PI + (i as f32 / 10.0) * std::f32::consts::PI;
                arc.push(pos2(c.x + a.cos() * r * 0.62, c.y + r * 0.72 + a.sin() * r * 0.44));
            }
            p.add(Shape::line(arc, st));
        }
        MobIcon::Shield => {
            let pts = vec![
                pos2(c.x, c.y - r * 0.76),
                pos2(c.x + r * 0.64, c.y - r * 0.46),
                pos2(c.x + r * 0.56, c.y + r * 0.20),
                pos2(c.x, c.y + r * 0.76),
                pos2(c.x - r * 0.56, c.y + r * 0.20),
                pos2(c.x - r * 0.64, c.y - r * 0.46),
            ];
            p.add(Shape::closed_line(pts, st));
        }
        MobIcon::Info => {
            p.circle_stroke(c, r * 0.74, st);
            p.circle_filled(pos2(c.x, c.y - r * 0.30), sw * 0.72, col);
            seg(p, pos2(c.x, c.y - r * 0.04), pos2(c.x, c.y + r * 0.38), sw, col);
        }
        MobIcon::Trash => {
            seg(p, pos2(c.x - r * 0.58, c.y - r * 0.44), pos2(c.x + r * 0.58, c.y - r * 0.44), sw, col);
            seg(p, pos2(c.x - r * 0.22, c.y - r * 0.66), pos2(c.x + r * 0.22, c.y - r * 0.66), sw, col);
            let body = Rect::from_min_max(pos2(c.x - r * 0.44, c.y - r * 0.44), pos2(c.x + r * 0.44, c.y + r * 0.64));
            p.rect_stroke(body, s * 0.08, st);
        }
        MobIcon::ArrowUp => {
            seg(p, pos2(c.x, c.y + r * 0.48), pos2(c.x, c.y - r * 0.44), sw, col);
            seg(p, pos2(c.x - r * 0.36, c.y - r * 0.10), pos2(c.x, c.y - r * 0.46), sw, col);
            seg(p, pos2(c.x + r * 0.36, c.y - r * 0.10), pos2(c.x, c.y - r * 0.46), sw, col);
        }
        MobIcon::ArrowDown => {
            seg(p, pos2(c.x, c.y - r * 0.48), pos2(c.x, c.y + r * 0.44), sw, col);
            seg(p, pos2(c.x - r * 0.36, c.y + r * 0.10), pos2(c.x, c.y + r * 0.46), sw, col);
            seg(p, pos2(c.x + r * 0.36, c.y + r * 0.10), pos2(c.x, c.y + r * 0.46), sw, col);
        }
        MobIcon::Note => {
            let head = pos2(c.x - r * 0.18, c.y + r * 0.38);
            p.circle_filled(head, r * 0.26, col);
            seg(p, pos2(head.x + r * 0.20, head.y), pos2(head.x + r * 0.20, c.y - r * 0.56), sw, col);
            seg(p, pos2(head.x + r * 0.20, c.y - r * 0.56), pos2(c.x + r * 0.48, c.y - r * 0.34), sw * 1.1, col);
        }
    }
}

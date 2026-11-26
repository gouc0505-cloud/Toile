//! Toile's icon set and logo, drawn as vectors in the style of the logo mark: chalk-white line
//! work, dashed stitch lines and a tailor's-chalk pink accent. No font glyphs are needed, so
//! every icon renders the same on every system.

use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    // workspaces and tabs
    Table,
    Sheets,
    Catwalk,
    // files
    New,
    Open,
    Save,
    SaveAs,
    Body,
    Pattern,
    Fabric,
    // table tools
    Edit,
    Sew,
    Draw,
    Pen,
    Rect,
    Fold,
    Mirror,
    Curve,
    Construct,
    Measure,
    Dimension,
    // constraints
    Equal,
    Perpendicular,
    Parallel,
    Horizontal,
    Vertical,
    /// A point held at the middle of a line (Fusion's triangle).
    Midpoint,
    /// A set angle between two lines.
    Angle,
    // symmetry
    MirrorLeft,
    MirrorRight,
    /// Top–bottom mirror axis.
    MirrorUd,
    /// Rebuild the bottom half from the top / the top from the bottom.
    MirrorTop,
    MirrorBottom,
    /// Add garments from the wardrobe.
    AddGarment,
    /// A reference picture on the table.
    Image,
    /// Draw a circle.
    Circle,
    /// Cut a hole out of a piece.
    Hole,
    // layout and files
    Fit,
    Arrange,
    Rotate,
    RemovePrint,
    Restore,
    Pdf,
    Page,
    // fitting
    Redrape,
    Pause,
    Play,
    Export,
}

/// The logo mark's outline (a T-shirt pattern piece shaped like a T) in a 100×100 box.
fn mark_outline() -> Vec<[f32; 2]> {
    // M38 16 Q50 31 62 16 L88 25 L97 46 L72 51 L74 91 L26 91 L28 51 L3 46 L12 25 Z
    let mut v = Vec::new();
    for k in 0..=10 {
        let t = k as f32 / 10.0;
        let u = 1.0 - t;
        v.push([u * u * 38.0 + 2.0 * u * t * 50.0 + t * t * 62.0, u * u * 16.0 + 2.0 * u * t * 31.0 + t * t * 16.0]);
    }
    v.extend_from_slice(&[[88.0, 25.0], [97.0, 46.0], [72.0, 51.0], [74.0, 91.0], [26.0, 91.0], [28.0, 51.0], [3.0, 46.0], [12.0, 25.0]]);
    v
}

/// Paint the Toile mark in `rect` (square). `detail` adds the stitch line and seam dots.
pub fn paint_mark(p: &Painter, rect: Rect, detail: bool) {
    let s = rect.width().min(rect.height()) / 100.0;
    let o = rect.center() - vec2(50.0 * s, 52.0 * s);
    let at = |q: [f32; 2]| pos2(o.x + q[0] * s, o.y + q[1] * s);
    let ol: Vec<Pos2> = mark_outline().into_iter().map(at).collect();
    // the outline is not convex: triangulate it for the fill
    let poly: Vec<[f64; 2]> = mark_outline().into_iter().map(|q| [q[0] as f64, q[1] as f64]).collect();
    let mut mesh = egui::epaint::Mesh::default();
    for q in &ol {
        mesh.colored_vertex(*q, style::MAT);
    }
    for t in toile_core::geom::ear_clip(&poly) {
        mesh.add_triangle(t[0], t[1], t[2]);
    }
    p.add(Shape::mesh(mesh));
    let mut closed = ol.clone();
    closed.push(ol[0]);
    let w = (2.6 * s).max(1.2);
    p.add(Shape::line(closed, Stroke::new(w, style::INK)));
    if detail {
        let inner: Vec<Pos2> = mark_outline().into_iter().map(|q| at([50.0 + (q[0] - 50.0) * 0.86, 53.0 + (q[1] - 53.0) * 0.86])).collect();
        let mut ic = inner.clone();
        ic.push(inner[0]);
        p.extend(Shape::dashed_line(&ic, Stroke::new((1.1 * s).max(0.8), style::MUTED), 2.4 * s, 2.2 * s));
    }
    let seam = Stroke::new((4.2 * s).max(1.6), style::PINK);
    p.line_segment([at([72.0, 51.0]), at([74.0, 91.0])], seam);
    p.line_segment([at([88.0, 25.0]), at([97.0, 46.0])], seam);
    if detail {
        p.circle_filled(at([73.0, 71.0]), 4.6 * s, style::PINK);
        p.circle_filled(at([92.5, 35.5]), 4.6 * s, style::PINK);
    }
}

/// Paint `icon` into `rect` with line colour `ink` and accent `acc`.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, ink: Color32, acc: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - vec2(s / 2.0, s / 2.0);
    // unit coordinates (0..1) to screen
    let u = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let lw = (s / 12.0).clamp(1.2, 2.2);
    let st = Stroke::new(lw, ink);
    let ac = Stroke::new(lw * 1.25, acc);
    let line = |pts: &[(f32, f32)], stroke: Stroke| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| u(x, y)).collect(), stroke));
    };
    let dashed = |pts: &[(f32, f32)], stroke: Stroke| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| u(x, y)).collect();
        p.extend(Shape::dashed_line(&v, stroke, s * 0.09, s * 0.07));
    };
    let quad = |a: (f32, f32), c: (f32, f32), b: (f32, f32)| -> Vec<(f32, f32)> {
        (0..=12)
            .map(|k| {
                let t = k as f32 / 12.0;
                let m = 1.0 - t;
                (m * m * a.0 + 2.0 * m * t * c.0 + t * t * b.0, m * m * a.1 + 2.0 * m * t * c.1 + t * t * b.1)
            })
            .collect()
    };
    let dot = |x: f32, y: f32, r: f32, c: Color32| {
        p.circle_filled(u(x, y), r * s, c);
    };
    let square = |x: f32, y: f32, r: f32, fill: Color32, stroke: Stroke| {
        let rr = Rect::from_center_size(u(x, y), vec2(2.0 * r * s, 2.0 * r * s));
        p.rect_filled(rr, 0.0, fill);
        p.rect_stroke(rr, 0.0, stroke);
    };
    let tee = |sc: f32, cx: f32, cy: f32| -> Vec<(f32, f32)> {
        mark_outline().into_iter().map(|q| (cx + (q[0] - 50.0) / 100.0 * sc, cy + (q[1] - 53.0) / 100.0 * sc)).collect()
    };
    let closed = |mut v: Vec<(f32, f32)>| {
        if let Some(&f) = v.first() {
            v.push(f);
        }
        v
    };
    // an open arrow head at `tip` pointing along unit direction `d`
    let arrow_head = |line: &dyn Fn(&[(f32, f32)], Stroke), tip: (f32, f32), d: (f32, f32), stroke: Stroke| {
        let (bx, by) = (tip.0 - d.0 * 0.16, tip.1 - d.1 * 0.16);
        let (nx, ny) = (-d.1 * 0.11, d.0 * 0.11);
        line(&[(bx + nx, by + ny), tip, (bx - nx, by - ny)], stroke);
    };
    match icon {
        Icon::Table => {
            for k in 1..4 {
                let t = k as f32 * 0.25;
                line(&[(t, 0.1), (t, 0.9)], Stroke::new(lw * 0.5, ink.gamma_multiply(0.5)));
                line(&[(0.1, t), (0.9, t)], Stroke::new(lw * 0.5, ink.gamma_multiply(0.5)));
            }
            line(&closed(tee(0.62, 0.5, 0.52)), st);
            line(&[(0.72, 0.53), (0.73, 0.8)], ac);
        }
        Icon::Sheets => {
            line(&[(0.32, 0.12), (0.88, 0.12), (0.88, 0.74)], Stroke::new(lw * 0.8, ink.gamma_multiply(0.55)));
            line(&[(0.12, 0.26), (0.72, 0.26), (0.72, 0.9), (0.12, 0.9), (0.12, 0.26)], st);
            dashed(&[(0.22, 0.42), (0.6, 0.42), (0.6, 0.78), (0.22, 0.78), (0.22, 0.42)], Stroke::new(lw * 0.7, ink));
            dot(0.6, 0.6, 0.06, acc);
        }
        Icon::Catwalk => {
            // a runway in perspective with a spotlit figure and a flash
            line(&[(0.36, 0.2), (0.12, 0.92)], st);
            line(&[(0.64, 0.2), (0.88, 0.92)], st);
            p.circle_stroke(u(0.5, 0.26), 0.06 * s, st);
            line(&[(0.5, 0.33), (0.42, 0.58), (0.58, 0.58), (0.5, 0.33)], ac);
            line(&[(0.46, 0.58), (0.44, 0.8)], st);
            line(&[(0.54, 0.58), (0.58, 0.78)], st);
            for (x, y) in [(0.86, 0.16)] {
                line(&[(x - 0.1, y), (x + 0.1, y)], Stroke::new(lw * 0.8, acc));
                line(&[(x, y - 0.1), (x, y + 0.1)], Stroke::new(lw * 0.8, acc));
            }
        }
        Icon::New => {
            line(&[(0.2, 0.08), (0.62, 0.08), (0.8, 0.26), (0.8, 0.92), (0.2, 0.92), (0.2, 0.08)], st);
            line(&[(0.62, 0.08), (0.62, 0.26), (0.8, 0.26)], Stroke::new(lw * 0.7, ink));
            line(&[(0.5, 0.42), (0.5, 0.76)], ac);
            line(&[(0.33, 0.59), (0.67, 0.59)], ac);
        }
        Icon::Open => {
            line(&[(0.08, 0.26), (0.38, 0.26), (0.46, 0.36), (0.86, 0.36), (0.86, 0.84), (0.08, 0.84), (0.08, 0.26)], st);
            line(&[(0.08, 0.84), (0.22, 0.5), (0.98, 0.5), (0.86, 0.84)], ac);
        }
        Icon::Save | Icon::SaveAs => {
            line(&[(0.14, 0.12), (0.72, 0.12), (0.88, 0.28), (0.88, 0.88), (0.14, 0.88), (0.14, 0.12)], st);
            line(&[(0.3, 0.12), (0.3, 0.36), (0.64, 0.36), (0.64, 0.12)], Stroke::new(lw * 0.8, ink));
            line(&[(0.28, 0.88), (0.28, 0.58), (0.74, 0.58), (0.74, 0.88)], ac);
            if icon == Icon::SaveAs {
                dot(0.88, 0.88, 0.1, acc);
            }
        }
        Icon::Construct => {
            dashed(&[(0.1, 0.84), (0.9, 0.18)], Stroke::new(lw, Color32::from_rgb(228, 166, 43)));
            p.circle_stroke(u(0.1, 0.84), 0.07 * s, st);
            p.circle_filled(u(0.9, 0.18), 0.07 * s, acc);
            line(&[(0.5, 0.92), (0.9, 0.92)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.6)));
        }
        Icon::Measure => {
            // a ruler with ticks and a pink span
            line(&[(0.06, 0.62), (0.94, 0.62), (0.94, 0.86), (0.06, 0.86), (0.06, 0.62)], st);
            for k in 1..8 {
                let x = 0.06 + k as f32 * 0.11;
                line(&[(x, 0.62), (x, if k % 2 == 0 { 0.74 } else { 0.69 })], Stroke::new(lw * 0.6, ink));
            }
            line(&[(0.17, 0.36), (0.83, 0.36)], ac);
            line(&[(0.17, 0.24), (0.17, 0.48)], ac);
            line(&[(0.83, 0.24), (0.83, 0.48)], ac);
        }
        Icon::Dimension => {
            // a dimension line with arrows over an edge, value box
            line(&[(0.1, 0.84), (0.9, 0.84)], st);
            line(&[(0.1, 0.5), (0.1, 0.92)], Stroke::new(lw * 0.6, ink));
            line(&[(0.9, 0.5), (0.9, 0.92)], Stroke::new(lw * 0.6, ink));
            line(&[(0.12, 0.62), (0.88, 0.62)], ac);
            line(&[(0.22, 0.55), (0.12, 0.62), (0.22, 0.69)], ac);
            line(&[(0.78, 0.55), (0.88, 0.62), (0.78, 0.69)], ac);
            line(&[(0.3, 0.12), (0.7, 0.12), (0.7, 0.4), (0.3, 0.4), (0.3, 0.12)], Stroke::new(lw * 0.8, ink));
        }
        Icon::Body => {
            // a dress form on its stand
            p.circle_stroke(u(0.5, 0.12), 0.07 * s, st);
            line(&[(0.44, 0.24), (0.56, 0.24)], st);
            line(&quad((0.22, 0.34), (0.5, 0.2), (0.78, 0.34)), st);
            line(&quad((0.78, 0.34), (0.62, 0.5), (0.72, 0.7)), st);
            line(&quad((0.22, 0.34), (0.38, 0.5), (0.28, 0.7)), st);
            line(&[(0.28, 0.7), (0.72, 0.7)], st);
            line(&[(0.39, 0.5), (0.61, 0.5)], ac);
            line(&[(0.5, 0.7), (0.5, 0.9)], st);
            line(&[(0.34, 0.92), (0.66, 0.92)], st);
        }
        Icon::Pattern => {
            line(&closed(tee(0.86, 0.5, 0.52)), st);
            dashed(&closed(tee(0.66, 0.5, 0.54)), Stroke::new(lw * 0.6, ink.gamma_multiply(0.7)));
            line(&[(0.72, 0.53), (0.74, 0.88)], ac);
        }
        Icon::Fabric => {
            let wave = |y: f32| -> Vec<(f32, f32)> { (0..=16).map(|k| { let x = 0.12 + k as f32 / 16.0 * 0.76; (x, y + (x * 9.0).sin() * 0.05) }).collect() };
            let top = wave(0.24);
            let bot = wave(0.76);
            let mut ol = top.clone();
            ol.extend(bot.iter().rev());
            ol.push(top[0]);
            line(&ol, st);
            line(&wave(0.5), Stroke::new(lw * 0.6, ink.gamma_multiply(0.6)));
            line(&[(0.88, 0.24 + (0.88f32 * 9.0).sin() * 0.05), (0.88, 0.76 + (0.88f32 * 9.0).sin() * 0.05)], ac);
        }
        Icon::Edit => {
            line(&[(0.2, 0.12), (0.2, 0.78), (0.37, 0.62), (0.5, 0.9), (0.6, 0.85), (0.47, 0.58), (0.7, 0.58), (0.2, 0.12)], st);
            square(0.8, 0.22, 0.08, acc, Stroke::NONE);
        }
        Icon::Sew => {
            // a needle trailing pink thread into a row of stitches
            line(&[(0.3, 0.62), (0.86, 0.1)], Stroke::new(lw * 1.5, ink));
            p.circle_filled(u(0.8, 0.16), lw * 0.45, Color32::from_rgb(19, 28, 25));
            line(&quad((0.8, 0.16), (0.98, 0.42), (0.7, 0.62)), Stroke::new(lw, acc));
            dashed(&[(0.7, 0.62), (0.4, 0.84), (0.08, 0.84)], Stroke::new(lw * 1.1, acc));
        }
        Icon::Draw => {
            // a pen nib drawing a pink line
            line(&[(0.62, 0.12), (0.88, 0.38), (0.42, 0.84), (0.16, 0.86), (0.18, 0.6), (0.62, 0.12)], st);
            line(&[(0.18, 0.6), (0.42, 0.84)], Stroke::new(lw * 0.7, ink));
            line(&[(0.52, 0.22), (0.78, 0.48)], Stroke::new(lw * 0.7, ink));
            line(&[(0.1, 0.94), (0.5, 0.94)], ac);
        }
        Icon::Pen => {
            line(&quad((0.12, 0.8), (0.4, 0.05), (0.88, 0.5)), st);
            line(&[(0.4, 0.05), (0.12, 0.8)], Stroke::new(lw * 0.5, acc));
            square(0.12, 0.8, 0.07, Color32::TRANSPARENT, st);
            square(0.88, 0.5, 0.07, Color32::TRANSPARENT, st);
            dot(0.4, 0.05 + 0.06, 0.06, acc);
        }
        Icon::Rect => {
            line(&[(0.14, 0.24), (0.86, 0.24), (0.86, 0.78), (0.14, 0.78), (0.14, 0.24)], st);
            square(0.86, 0.78, 0.08, acc, Stroke::NONE);
            square(0.14, 0.24, 0.07, Color32::TRANSPARENT, st);
        }
        Icon::Fold => {
            dashed(&[(0.5, 0.06), (0.5, 0.94)], Stroke::new(lw, acc));
            line(&[(0.5, 0.18), (0.82, 0.3), (0.74, 0.86), (0.5, 0.86)], st);
            dashed(&[(0.5, 0.18), (0.18, 0.3), (0.26, 0.86), (0.5, 0.86)], Stroke::new(lw * 0.7, ink.gamma_multiply(0.6)));
        }
        Icon::Mirror => {
            dashed(&[(0.5, 0.06), (0.5, 0.94)], Stroke::new(lw * 0.8, ink.gamma_multiply(0.7)));
            line(&[(0.42, 0.22), (0.12, 0.78), (0.42, 0.78), (0.42, 0.22)], st);
            line(&[(0.58, 0.22), (0.88, 0.78), (0.58, 0.78), (0.58, 0.22)], ac);
        }
        Icon::AddGarment => {
            // a little tee with a plus
            line(&[(0.36, 0.12), (0.14, 0.22), (0.04, 0.44), (0.16, 0.50), (0.22, 0.40), (0.22, 0.88), (0.56, 0.88)], st);
            line(&[(0.36, 0.12), (0.46, 0.20), (0.56, 0.12), (0.78, 0.22), (0.84, 0.36)], st);
            line(&[(0.78, 0.52), (0.78, 0.92)], ac);
            line(&[(0.58, 0.72), (0.98, 0.72)], ac);
        }
        Icon::MirrorUd => {
            dashed(&[(0.06, 0.5), (0.94, 0.5)], Stroke::new(lw * 0.8, ink.gamma_multiply(0.7)));
            line(&[(0.22, 0.42), (0.78, 0.12), (0.78, 0.42), (0.22, 0.42)], st);
            line(&[(0.22, 0.58), (0.78, 0.88), (0.78, 0.58), (0.22, 0.58)], ac);
        }
        Icon::MirrorTop | Icon::MirrorBottom => {
            // kept half solid, rebuilt half dashed pink, about a dashed horizontal axis
            let top = icon == Icon::MirrorTop;
            let half = [(0.14, 0.5), (0.2, 0.2), (0.5, 0.1), (0.8, 0.26), (0.86, 0.5)];
            let flip = |q: &(f32, f32)| (q.0, 1.0 - q.1);
            let up: Vec<(f32, f32)> = half.to_vec();
            let down: Vec<(f32, f32)> = half.iter().map(flip).collect();
            let (kept, made) = if top { (up, down) } else { (down, up) };
            line(&kept, st);
            dashed(&made, Stroke::new(lw * 0.8, acc));
            dashed(&[(0.04, 0.5), (0.96, 0.5)], Stroke::new(lw * 0.5, ink.gamma_multiply(0.6)));
        }
        Icon::Curve => {
            line(&quad((0.12, 0.82), (0.5, 0.0), (0.88, 0.82)), st);
            dashed(&[(0.12, 0.82), (0.5, 0.18), (0.88, 0.82)], Stroke::new(lw * 0.6, acc));
            dot(0.5, 0.18, 0.07, acc);
        }
        Icon::Equal => {
            line(&[(0.14, 0.36), (0.86, 0.36)], st);
            line(&[(0.14, 0.64), (0.86, 0.64)], st);
            for x in [0.14, 0.86] {
                line(&[(x, 0.26), (x, 0.46)], Stroke::new(lw * 0.8, acc));
                line(&[(x, 0.54), (x, 0.74)], Stroke::new(lw * 0.8, acc));
            }
        }
        Icon::Perpendicular => {
            line(&[(0.14, 0.84), (0.86, 0.84)], st);
            line(&[(0.5, 0.14), (0.5, 0.84)], st);
            line(&[(0.5, 0.66), (0.68, 0.66), (0.68, 0.84)], Stroke::new(lw * 0.9, acc));
        }
        Icon::Parallel => {
            line(&[(0.18, 0.86), (0.48, 0.14)], st);
            line(&[(0.52, 0.86), (0.82, 0.14)], st);
            line(&[(0.26, 0.5), (0.74, 0.5)], Stroke::new(lw * 0.6, acc));
        }
        Icon::Horizontal => {
            line(&[(0.1, 0.62), (0.9, 0.62)], st);
            dashed(&[(0.1, 0.36), (0.9, 0.36)], Stroke::new(lw * 0.7, ink.gamma_multiply(0.6)));
            line(&[(0.1, 0.5), (0.1, 0.74)], ac);
            line(&[(0.9, 0.5), (0.9, 0.74)], ac);
        }
        Icon::Vertical => {
            line(&[(0.38, 0.1), (0.38, 0.9)], st);
            dashed(&[(0.64, 0.1), (0.64, 0.9)], Stroke::new(lw * 0.7, ink.gamma_multiply(0.6)));
            line(&[(0.26, 0.1), (0.5, 0.1)], ac);
            line(&[(0.26, 0.9), (0.5, 0.9)], ac);
        }
        Icon::Midpoint => {
            line(&[(0.1, 0.72), (0.9, 0.72)], st);
            line(&[(0.1, 0.6), (0.1, 0.84)], st);
            line(&[(0.9, 0.6), (0.9, 0.84)], st);
            line(&[(0.5, 0.24), (0.32, 0.56), (0.68, 0.56), (0.5, 0.24)], ac);
            dot(0.5, 0.72, 0.075, acc);
        }
        Icon::Angle => {
            line(&[(0.88, 0.84), (0.12, 0.84), (0.72, 0.16)], st);
            // the arc between them
            let arc: Vec<(f32, f32)> = (0..=8).map(|k| {
                let a = -(k as f32 / 8.0) * 0.85;
                (0.12 + 0.42 * a.cos(), 0.84 + 0.42 * a.sin())
            }).collect();
            line(&arc, ac);
        }
        Icon::MirrorLeft | Icon::MirrorRight => {
            // the kept half of a tee drawn solid, the rebuilt half dashed pink, about a dashed axis
            let left = icon == Icon::MirrorLeft;
            let mut half: Vec<[f32; 2]> = vec![[50.0, 91.0], [26.0, 91.0], [28.0, 51.0], [3.0, 46.0], [12.0, 25.0]];
            half.extend(mark_outline().into_iter().take(6)); // neck curve from the left shoulder to the middle
            let to_u = |q: [f32; 2], flip: bool| {
                let x = if flip { 100.0 - q[0] } else { q[0] };
                (0.5 + (x - 50.0) / 100.0 * 0.82, 0.52 + (q[1] - 53.0) / 100.0 * 0.82)
            };
            let kept: Vec<(f32, f32)> = half.iter().map(|&q| to_u(q, !left)).collect();
            let made: Vec<(f32, f32)> = half.iter().map(|&q| to_u(q, left)).collect();
            line(&kept, st);
            dashed(&made, Stroke::new(lw * 0.8, acc));
            dashed(&[(0.5, 0.04), (0.5, 0.96)], Stroke::new(lw * 0.5, ink.gamma_multiply(0.6)));
        }
        Icon::Fit => {
            for (x, y, dx, dy) in [(0.12, 0.12, 1.0, 1.0), (0.88, 0.12, -1.0, 1.0), (0.88, 0.88, -1.0, -1.0), (0.12, 0.88, 1.0, -1.0)] {
                line(&[(x, y + 0.24 * dy), (x, y), (x + 0.24 * dx, y)], st);
            }
            square(0.5, 0.5, 0.12, Color32::TRANSPARENT, ac);
        }
        Icon::Circle => {
            let pts: Vec<(f32, f32)> = (0..=32).map(|k| { let a = k as f32 / 32.0 * std::f32::consts::TAU; (0.5 + 0.36 * a.cos(), 0.5 + 0.36 * a.sin()) }).collect();
            line(&pts, st);
            p.circle_filled(u(0.5, 0.5), s * 0.05, acc);
            line(&[(0.5, 0.5), (0.86, 0.5)], ac);
        }
        Icon::Hole => {
            line(&[(0.12, 0.16), (0.88, 0.16), (0.88, 0.84), (0.12, 0.84), (0.12, 0.16)], st);
            let pts: Vec<(f32, f32)> = (0..=28).map(|k| { let a = k as f32 / 28.0 * std::f32::consts::TAU; (0.5 + 0.2 * a.cos(), 0.5 + 0.2 * a.sin()) }).collect();
            dashed(&pts, ac);
        }
        Icon::Image => {
            line(&[(0.1, 0.18), (0.9, 0.18), (0.9, 0.82), (0.1, 0.82), (0.1, 0.18)], st);
            line(&[(0.16, 0.74), (0.4, 0.46), (0.56, 0.62), (0.68, 0.52), (0.84, 0.74)], ac);
            p.circle_filled(u(0.66, 0.34), s * 0.07, acc);
        }
        Icon::Arrange => {
            line(&[(0.12, 0.12), (0.46, 0.12), (0.46, 0.46), (0.12, 0.46), (0.12, 0.12)], st);
            line(&[(0.54, 0.12), (0.88, 0.12), (0.88, 0.34), (0.54, 0.34), (0.54, 0.12)], st);
            line(&[(0.12, 0.54), (0.36, 0.54), (0.36, 0.88), (0.12, 0.88), (0.12, 0.54)], st);
            line(&[(0.44, 0.42), (0.88, 0.42), (0.88, 0.88), (0.44, 0.88), (0.44, 0.42)], ac);
        }
        Icon::Rotate => {
            let (a0, a1) = (-0.3f32, 4.3f32);
            let arc: Vec<(f32, f32)> = (0..=18).map(|k| { let a = a0 + k as f32 / 18.0 * (a1 - a0); (0.5 + a.cos() * 0.34, 0.5 + a.sin() * 0.34) }).collect();
            line(&arc, st);
            arrow_head(&line, arc[arc.len() - 1], (-a1.sin(), a1.cos()), ac);
        }
        Icon::RemovePrint | Icon::Restore | Icon::Pdf | Icon::Page => {
            line(&[(0.2, 0.08), (0.62, 0.08), (0.8, 0.26), (0.8, 0.92), (0.2, 0.92), (0.2, 0.08)], st);
            line(&[(0.62, 0.08), (0.62, 0.26), (0.8, 0.26)], Stroke::new(lw * 0.7, ink));
            match icon {
                Icon::RemovePrint => line(&[(0.34, 0.58), (0.66, 0.58)], ac),
                Icon::Restore => {
                    line(&quad((0.64, 0.7), (0.66, 0.44), (0.36, 0.46)), ac);
                    line(&[(0.46, 0.36), (0.34, 0.46), (0.46, 0.56)], ac);
                }
                Icon::Pdf => {
                    line(&[(0.5, 0.38), (0.5, 0.76)], ac);
                    line(&[(0.36, 0.62), (0.5, 0.76), (0.64, 0.62)], ac);
                }
                _ => dashed(&[(0.32, 0.4), (0.68, 0.4), (0.68, 0.8), (0.32, 0.8), (0.32, 0.4)], Stroke::new(lw * 0.6, acc)),
            }
        }
        Icon::Redrape => {
            let (a0, a1) = (0.6f32, 5.6f32);
            let arc: Vec<(f32, f32)> = (0..=18).map(|k| { let a = a0 + k as f32 / 18.0 * (a1 - a0); (0.5 + a.cos() * 0.34, 0.5 + a.sin() * 0.34) }).collect();
            line(&arc, st);
            arrow_head(&line, arc[arc.len() - 1], (-a1.sin(), a1.cos()), st);
            dot(0.5, 0.5, 0.08, acc);
        }
        Icon::Pause => {
            line(&[(0.36, 0.2), (0.36, 0.8)], Stroke::new(lw * 1.6, ink));
            line(&[(0.64, 0.2), (0.64, 0.8)], Stroke::new(lw * 1.6, acc));
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![u(0.3, 0.18), u(0.8, 0.5), u(0.3, 0.82)], acc, Stroke::NONE));
        }
        Icon::Export => {
            line(&[(0.5, 0.1), (0.86, 0.3), (0.86, 0.7), (0.5, 0.9), (0.14, 0.7), (0.14, 0.3), (0.5, 0.1)], st);
            line(&[(0.14, 0.3), (0.5, 0.5), (0.86, 0.3)], Stroke::new(lw * 0.8, ink));
            line(&[(0.5, 0.5), (0.5, 0.9)], ac);
        }
    }
}

/// A flat button with an icon and an optional label; `selected` draws the pink selection fill.
pub struct IconButton {
    icon: Icon,
    label: Option<String>,
    selected: bool,
    size: f32,
    min_width: f32,
    key: Option<&'static str>,
}

impl IconButton {
    pub fn new(icon: Icon) -> Self {
        IconButton { icon, label: None, selected: false, size: 18.0, min_width: 0.0, key: None }
    }
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    /// Show the keyboard shortcut as a small key cap at the right.
    pub fn key(mut self, k: &'static str) -> Self {
        self.key = Some(k);
        self
    }
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }
}

impl egui::Widget for IconButton {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let pad = vec2(8.0, 5.0);
        let font = FontId::proportional(14.5);
        let galley = self.label.as_ref().map(|l| ui.painter().layout_no_wrap(l.clone(), font, style::INK));
        let text_w = galley.as_ref().map_or(0.0, |g| g.size().x + 7.0);
        let key_w = if self.key.is_some() { 24.0 } else { 0.0 };
        let desired = vec2((pad.x * 2.0 + self.size + text_w + key_w).max(self.min_width), (self.size + pad.y * 2.0).max(28.0));
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
        let p = ui.painter();
        let bg = if self.selected {
            style::ACCENT.gamma_multiply(0.62)
        } else if resp.hovered() {
            style::HOVER
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 6.0, bg);
        let ink = style::INK;
        let acc = if self.selected { Color32::WHITE } else { style::ACCENT };
        let ir = Rect::from_min_size(pos2(rect.min.x + pad.x, rect.center().y - self.size / 2.0), vec2(self.size, self.size));
        paint(p, ir, self.icon, ink, acc);
        if let Some(g) = galley {
            let gs = g.size();
            p.galley(pos2(ir.max.x + 7.0, rect.center().y - gs.y / 2.0), g, ink);
        }
        if let Some(k) = self.key {
            let kr = Rect::from_center_size(pos2(rect.max.x - pad.x - 8.0, rect.center().y), vec2(17.0, 17.0));
            let kc = if self.selected { Color32::WHITE.gamma_multiply(0.85) } else { style::MUTED };
            p.rect_stroke(kr, 3.5, Stroke::new(1.0_f32, kc));
            p.text(kr.center(), egui::Align2::CENTER_CENTER, k, FontId::monospace(10.5), kc);
        }
        resp
    }
}

/// A flat sketch of a garment (like a fashion "flat"), for the garment picker: the outline with a
/// soft fill, seams and stitching in the accent colour.
pub fn paint_garment(p: &Painter, rect: Rect, g: toile_core::Garment, ink: Color32, acc: Color32) {
    use toile_core::Garment;
    let s = rect.width().min(rect.height());
    let o = rect.center() - vec2(s / 2.0, s / 2.0);
    let u = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let lw = (s / 48.0).clamp(1.1, 1.8);
    let st = Stroke::new(lw, ink);
    let seam = Stroke::new(lw * 0.85, acc);
    let stitch = Stroke::new(lw * 0.7, acc.gamma_multiply(0.85));
    let q = |a: (f32, f32), c: (f32, f32), b: (f32, f32)| -> Vec<(f32, f32)> {
        (0..=10)
            .map(|k| {
                let t = k as f32 / 10.0;
                let m = 1.0 - t;
                (m * m * a.0 + 2.0 * m * t * c.0 + t * t * b.0, m * m * a.1 + 2.0 * m * t * c.1 + t * t * b.1)
            })
            .collect()
    };
    // a closed outline: soft fill (ear-clipped, works for any simple shape), then the line
    let shape = |pts: &[(f32, f32)]| {
        let poly: Vec<[f64; 2]> = pts.iter().map(|&(x, y)| [x as f64, -(y as f64)]).collect();
        let mut mesh = egui::epaint::Mesh::default();
        let fill = ink.gamma_multiply(0.13);
        for &(x, y) in pts {
            mesh.colored_vertex(u(x, y), fill);
        }
        for t in toile_core::geom::ear_clip(&poly) {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        p.add(Shape::mesh(mesh));
        let mut v: Vec<Pos2> = pts.iter().map(|&(x, y)| u(x, y)).collect();
        v.push(v[0]);
        p.add(Shape::line(v, st));
    };
    let line = |pts: &[(f32, f32)], stroke: Stroke| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| u(x, y)).collect(), stroke));
    };
    let dashed = |pts: &[(f32, f32)], stroke: Stroke| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| u(x, y)).collect();
        p.extend(Shape::dashed_line(&v, stroke, s * 0.025, s * 0.02));
    };
    let mir = |v: &[(f32, f32)]| -> Vec<(f32, f32)> { v.iter().map(|&(x, y)| (1.0 - x, y)).collect() };
    match g {
        Garment::Tshirt => {
            let mut o: Vec<(f32, f32)> = vec![(0.40, 0.12), (0.24, 0.17), (0.08, 0.40), (0.20, 0.47), (0.28, 0.36), (0.28, 0.90), (0.72, 0.90), (0.72, 0.36), (0.80, 0.47), (0.92, 0.40), (0.76, 0.17), (0.60, 0.12)];
            o.extend(q((0.60, 0.12), (0.50, 0.24), (0.40, 0.12)).into_iter().skip(1).take(9));
            shape(&o);
            // set-in sleeve seams, neckband, hems
            line(&q((0.24, 0.17), (0.29, 0.27), (0.28, 0.36)), seam);
            line(&q((0.76, 0.17), (0.71, 0.27), (0.72, 0.36)), seam);
            line(&q((0.37, 0.13), (0.50, 0.28), (0.63, 0.13)), seam);
            dashed(&[(0.28, 0.86), (0.72, 0.86)], stitch);
            dashed(&[(0.11, 0.42), (0.21, 0.47)], stitch);
            dashed(&mir(&[(0.11, 0.42), (0.21, 0.47)]), stitch);
        }
        Garment::Tee => {
            let mut o: Vec<(f32, f32)> = vec![(0.41, 0.14), (0.05, 0.30), (0.09, 0.47), (0.29, 0.44), (0.29, 0.88), (0.71, 0.88), (0.71, 0.44), (0.91, 0.47), (0.95, 0.30), (0.59, 0.14)];
            o.extend(q((0.59, 0.14), (0.50, 0.25), (0.41, 0.14)).into_iter().skip(1).take(9));
            shape(&o);
            // cut in one with the body: only the shoulder/overarm seam and the hems
            line(&[(0.41, 0.14), (0.05, 0.30)], seam);
            line(&[(0.59, 0.14), (0.95, 0.30)], seam);
            dashed(&[(0.29, 0.84), (0.71, 0.84)], stitch);
            dashed(&[(0.08, 0.43), (0.27, 0.40)], stitch);
            dashed(&mir(&[(0.08, 0.43), (0.27, 0.40)]), stitch);
        }
        Garment::Dress => {
            let mut o: Vec<(f32, f32)> = vec![(0.33, 0.24), (0.50, 0.34), (0.67, 0.24), (0.69, 0.37), (0.65, 0.50), (0.83, 0.92)];
            o.extend(q((0.83, 0.92), (0.50, 0.97), (0.17, 0.92)).into_iter().skip(1).take(9));
            o.extend([(0.17, 0.92), (0.35, 0.50), (0.31, 0.37)]);
            shape(&o);
            line(&[(0.35, 0.25), (0.39, 0.05)], st);
            line(&[(0.65, 0.25), (0.61, 0.05)], st);
            line(&q((0.35, 0.50), (0.50, 0.52), (0.65, 0.50)), seam);
            dashed(&q((0.20, 0.89), (0.50, 0.94), (0.80, 0.89)), stitch);
        }
        Garment::Skirt => {
            shape(&[(0.30, 0.10), (0.70, 0.10), (0.70, 0.18), (0.30, 0.18)]);
            let mut o: Vec<(f32, f32)> = vec![(0.30, 0.18), (0.70, 0.18), (0.87, 0.86)];
            o.extend(q((0.87, 0.86), (0.50, 0.93), (0.13, 0.86)).into_iter().skip(1).take(9));
            o.push((0.13, 0.86));
            shape(&o);
            line(&[(0.30, 0.18), (0.70, 0.18)], seam);
            line(&[(0.56, 0.18), (0.58, 0.42)], seam);
            dashed(&q((0.16, 0.83), (0.50, 0.89), (0.84, 0.83)), stitch);
        }
        Garment::TankTop => {
            let mut o: Vec<(f32, f32)> = vec![(0.33, 0.08), (0.40, 0.08)];
            o.extend(q((0.40, 0.08), (0.50, 0.36), (0.60, 0.08)).into_iter().skip(1).take(9));
            o.extend([(0.60, 0.08), (0.67, 0.08)]);
            o.extend(q((0.67, 0.08), (0.65, 0.33), (0.76, 0.37)).into_iter().skip(1).take(9));
            o.extend([(0.76, 0.37), (0.78, 0.92), (0.22, 0.92), (0.24, 0.37)]);
            o.extend(q((0.24, 0.37), (0.35, 0.33), (0.33, 0.08)).into_iter().skip(1).take(9));
            shape(&o);
            line(&q((0.38, 0.09), (0.50, 0.40), (0.62, 0.09)), seam);
            dashed(&[(0.22, 0.88), (0.78, 0.88)], stitch);
        }
        Garment::Raglan => {
            let mut o: Vec<(f32, f32)> = vec![(0.40, 0.12), (0.24, 0.17), (0.08, 0.40), (0.20, 0.47), (0.28, 0.36), (0.28, 0.90), (0.72, 0.90), (0.72, 0.36), (0.80, 0.47), (0.92, 0.40), (0.76, 0.17), (0.60, 0.12)];
            o.extend(q((0.60, 0.12), (0.50, 0.24), (0.40, 0.12)).into_iter().skip(1).take(9));
            shape(&o);
            // raglan seams run from the neck to the underarm
            line(&q((0.42, 0.15), (0.33, 0.20), (0.28, 0.36)), seam);
            line(&q((0.58, 0.15), (0.67, 0.20), (0.72, 0.36)), seam);
            dashed(&[(0.28, 0.86), (0.72, 0.86)], stitch);
            dashed(&[(0.11, 0.42), (0.21, 0.47)], stitch);
            dashed(&mir(&[(0.11, 0.42), (0.21, 0.47)]), stitch);
        }
        Garment::Hoodie => {
            let mut o: Vec<(f32, f32)> = vec![(0.36, 0.20), (0.21, 0.24), (0.04, 0.76), (0.13, 0.80), (0.28, 0.44), (0.28, 0.93), (0.72, 0.93), (0.72, 0.44), (0.87, 0.80), (0.96, 0.76), (0.79, 0.24), (0.64, 0.20)];
            o.extend(q((0.64, 0.20), (0.67, 0.02), (0.50, 0.03)).into_iter().skip(1));
            o.extend(q((0.50, 0.03), (0.33, 0.02), (0.36, 0.20)).into_iter().skip(1).take(9));
            shape(&o);
            // face opening, drawstrings, kangaroo pocket, cuffs and hem band
            line(&q((0.41, 0.23), (0.50, 0.05), (0.59, 0.23)), seam);
            line(&q((0.41, 0.23), (0.50, 0.29), (0.59, 0.23)), seam);
            line(&[(0.46, 0.27), (0.45, 0.40)], st);
            line(&[(0.54, 0.27), (0.55, 0.40)], st);
            line(&[(0.35, 0.80), (0.39, 0.60), (0.61, 0.60), (0.65, 0.80)], seam);
            line(&[(0.28, 0.85), (0.72, 0.85)], seam);
            line(&[(0.06, 0.70), (0.15, 0.74)], seam);
            line(&mir(&[(0.06, 0.70), (0.15, 0.74)]), seam);
        }
        Garment::Shirt => {
            let mut o: Vec<(f32, f32)> = vec![(0.41, 0.10), (0.24, 0.16), (0.06, 0.80), (0.15, 0.83), (0.29, 0.38), (0.29, 0.84)];
            o.extend(q((0.29, 0.84), (0.40, 0.95), (0.50, 0.93)).into_iter().skip(1));
            o.extend(q((0.50, 0.93), (0.60, 0.95), (0.71, 0.84)).into_iter().skip(1));
            o.extend([(0.71, 0.38), (0.85, 0.83), (0.94, 0.80), (0.76, 0.16), (0.59, 0.10)]);
            shape(&o);
            // collar points, button stand and buttons, cuffs, a chest pocket
            line(&[(0.41, 0.10), (0.45, 0.22), (0.50, 0.15), (0.55, 0.22), (0.59, 0.10)], seam);
            line(&[(0.50, 0.15), (0.50, 0.93)], stitch);
            for y in [0.30, 0.44, 0.58, 0.72] {
                p.circle_filled(u(0.505, y), lw * 1.2, acc);
            }
            line(&[(0.08, 0.74), (0.17, 0.77)], seam);
            line(&mir(&[(0.08, 0.74), (0.17, 0.77)]), seam);
            line(&[(0.33, 0.30), (0.33, 0.38), (0.42, 0.38), (0.42, 0.30)], seam);
        }
        Garment::Blazer => {
            let mut o: Vec<(f32, f32)> = vec![(0.41, 0.09), (0.20, 0.15), (0.06, 0.82), (0.15, 0.85), (0.28, 0.38), (0.28, 0.88)];
            o.extend(q((0.28, 0.88), (0.44, 0.90), (0.48, 0.80)).into_iter().skip(1));
            o.extend([(0.50, 0.66), (0.52, 0.80)]);
            o.extend(q((0.52, 0.80), (0.56, 0.90), (0.72, 0.88)).into_iter().skip(1));
            o.extend([(0.72, 0.38), (0.85, 0.85), (0.94, 0.82), (0.80, 0.15), (0.59, 0.09)]);
            shape(&o);
            // lapels with notches down to the break, buttons, pocket flaps
            line(&[(0.41, 0.09), (0.36, 0.20), (0.40, 0.22), (0.50, 0.55), (0.60, 0.22), (0.64, 0.20), (0.59, 0.09)], seam);
            line(&[(0.41, 0.09), (0.50, 0.55), (0.59, 0.09)], st);
            p.circle_filled(u(0.50, 0.60), lw * 1.3, acc);
            p.circle_filled(u(0.50, 0.70), lw * 1.3, acc);
            line(&[(0.31, 0.70), (0.43, 0.70)], seam);
            line(&[(0.57, 0.70), (0.69, 0.70)], seam);
            line(&[(0.08, 0.76), (0.17, 0.79)], stitch);
            line(&mir(&[(0.08, 0.76), (0.17, 0.79)]), stitch);
        }
        Garment::MedicalGown => {
            let mut o: Vec<(f32, f32)> = vec![(0.42, 0.07), (0.25, 0.12), (0.06, 0.78), (0.15, 0.81), (0.30, 0.36), (0.24, 0.95)];
            o.extend(q((0.24, 0.95), (0.50, 0.99), (0.76, 0.95)).into_iter().skip(1));
            o.extend([(0.70, 0.36), (0.85, 0.81), (0.94, 0.78), (0.75, 0.12), (0.58, 0.07)]);
            o.extend(q((0.58, 0.07), (0.50, 0.15), (0.42, 0.07)).into_iter().skip(1));
            shape(&o);
            // the bound neck, set-in sleeves and rib cuffs
            line(&q((0.40, 0.09), (0.50, 0.19), (0.60, 0.09)), seam);
            line(&[(0.25, 0.12), (0.30, 0.36)], stitch);
            line(&mir(&[(0.25, 0.12), (0.30, 0.36)]), stitch);
            for k in 0..3 {
                let t = k as f32 * 0.025;
                line(&[(0.075 + t * 0.4, 0.73 + t), (0.165 + t * 0.4, 0.76 + t)], seam);
                line(&mir(&[(0.075 + t * 0.4, 0.73 + t), (0.165 + t * 0.4, 0.76 + t)]), seam);
            }
        }
        Garment::WrapDress => {
            let mut o: Vec<(f32, f32)> = vec![(0.36, 0.07), (0.50, 0.32), (0.64, 0.07), (0.70, 0.11), (0.68, 0.32), (0.64, 0.47), (0.84, 0.94)];
            o.extend(q((0.84, 0.94), (0.50, 0.99), (0.16, 0.94)).into_iter().skip(1).take(9));
            o.extend([(0.16, 0.94), (0.36, 0.47), (0.32, 0.32), (0.30, 0.11)]);
            shape(&o);
            // the crossover fronts and the waist seam
            line(&[(0.50, 0.32), (0.62, 0.47)], seam);
            line(&[(0.40, 0.40), (0.38, 0.47)], stitch);
            line(&q((0.36, 0.47), (0.50, 0.49), (0.64, 0.47)), seam);
            dashed(&q((0.19, 0.91), (0.50, 0.96), (0.81, 0.91)), stitch);
        }
        Garment::PencilSkirt => {
            shape(&[(0.30, 0.08), (0.70, 0.08), (0.70, 0.15), (0.30, 0.15)]);
            let mut o: Vec<(f32, f32)> = vec![(0.30, 0.15), (0.70, 0.15)];
            o.extend(q((0.70, 0.15), (0.76, 0.24), (0.75, 0.40)).into_iter().skip(1));
            o.extend([(0.71, 0.92), (0.29, 0.92), (0.25, 0.40)]);
            o.extend(q((0.25, 0.40), (0.24, 0.24), (0.30, 0.15)).into_iter().skip(1).take(9));
            shape(&o);
            line(&[(0.30, 0.15), (0.70, 0.15)], seam);
            line(&[(0.40, 0.15), (0.41, 0.32)], seam);
            line(&[(0.60, 0.15), (0.59, 0.32)], seam);
            line(&[(0.50, 0.92), (0.50, 0.80)], st);
            dashed(&[(0.30, 0.89), (0.70, 0.89)], stitch);
        }
        Garment::CircleSkirt => {
            shape(&[(0.38, 0.08), (0.62, 0.08), (0.62, 0.15), (0.38, 0.15)]);
            let mut o: Vec<(f32, f32)> = vec![(0.38, 0.15), (0.62, 0.15), (0.97, 0.80)];
            o.extend(q((0.97, 0.80), (0.50, 0.98), (0.03, 0.80)).into_iter().skip(1).take(9));
            o.push((0.03, 0.80));
            shape(&o);
            line(&[(0.38, 0.15), (0.62, 0.15)], seam);
            // soft folds falling from the waist
            for (x0, x1) in [(0.44, 0.30), (0.50, 0.50), (0.56, 0.70)] {
                line(&[(x0, 0.17), (x1, 0.88)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.5)));
            }
            dashed(&q((0.06, 0.78), (0.50, 0.94), (0.94, 0.78)), stitch);
        }
        Garment::Chinos => {
            shape(&[(0.28, 0.05), (0.72, 0.05), (0.72, 0.12), (0.28, 0.12)]);
            shape(&[(0.28, 0.12), (0.72, 0.12), (0.75, 0.32), (0.72, 0.95), (0.535, 0.95), (0.51, 0.42), (0.49, 0.42), (0.465, 0.95), (0.28, 0.95), (0.25, 0.32)]);
            line(&[(0.28, 0.12), (0.72, 0.12)], seam);
            // slant pockets, fly, pressed creases, belt loops
            line(&[(0.34, 0.12), (0.26, 0.26)], seam);
            line(&[(0.66, 0.12), (0.74, 0.26)], seam);
            line(&q((0.47, 0.12), (0.47, 0.36), (0.505, 0.39)), stitch);
            line(&[(0.375, 0.20), (0.375, 0.94)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.55)));
            line(&[(0.625, 0.20), (0.625, 0.94)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.55)));
            for x in [0.33, 0.50, 0.67] {
                line(&[(x, 0.04), (x, 0.13)], Stroke::new(lw * 1.2, ink));
            }
        }
        Garment::Shorts => {
            shape(&[(0.27, 0.12), (0.73, 0.12), (0.73, 0.20), (0.27, 0.20)]);
            shape(&[(0.27, 0.20), (0.73, 0.20), (0.77, 0.38), (0.80, 0.74), (0.54, 0.76), (0.51, 0.50), (0.49, 0.50), (0.46, 0.76), (0.20, 0.74), (0.23, 0.38)]);
            line(&[(0.27, 0.20), (0.73, 0.20)], seam);
            line(&q((0.47, 0.20), (0.47, 0.40), (0.505, 0.44)), stitch);
            line(&q((0.33, 0.20), (0.34, 0.29), (0.245, 0.31)), seam);
            line(&q((0.67, 0.20), (0.66, 0.29), (0.755, 0.31)), seam);
            dashed(&[(0.21, 0.70), (0.46, 0.72)], stitch);
            dashed(&[(0.54, 0.72), (0.79, 0.70)], stitch);
        }
        Garment::Leggings => {
            shape(&[(0.31, 0.05), (0.69, 0.05), (0.69, 0.14), (0.31, 0.14)]);
            shape(&[(0.31, 0.14), (0.69, 0.14), (0.71, 0.32), (0.64, 0.95), (0.54, 0.95), (0.51, 0.42), (0.49, 0.42), (0.46, 0.95), (0.36, 0.95), (0.29, 0.32)]);
            line(&[(0.31, 0.14), (0.69, 0.14)], seam);
            // stretchy: a wide elastic waist and long seams down the legs
            dashed(&[(0.31, 0.10), (0.69, 0.10)], stitch);
            line(&[(0.40, 0.42), (0.41, 0.94)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.5)));
            line(&[(0.60, 0.42), (0.59, 0.94)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.5)));
        }
        Garment::Jeans => {
            shape(&[(0.27, 0.05), (0.73, 0.05), (0.73, 0.12), (0.27, 0.12)]);
            shape(&[(0.27, 0.12), (0.73, 0.12), (0.76, 0.32), (0.71, 0.95), (0.535, 0.95), (0.51, 0.42), (0.49, 0.42), (0.465, 0.95), (0.29, 0.95), (0.24, 0.32)]);
            line(&[(0.27, 0.12), (0.73, 0.12)], seam);
            // fly stitching, front pockets, belt loops, hems
            line(&[(0.47, 0.12), (0.47, 0.31)], stitch);
            line(&q((0.47, 0.31), (0.47, 0.37), (0.505, 0.39)), stitch);
            line(&[(0.505, 0.12), (0.505, 0.40)], seam);
            line(&q((0.33, 0.12), (0.34, 0.21), (0.255, 0.23)), seam);
            line(&q((0.67, 0.12), (0.66, 0.21), (0.745, 0.23)), seam);
            for x in [0.32, 0.50, 0.68] {
                line(&[(x, 0.04), (x, 0.13)], Stroke::new(lw * 1.2, ink));
            }
            dashed(&[(0.295, 0.91), (0.465, 0.91)], stitch);
            dashed(&[(0.535, 0.91), (0.705, 0.91)], stitch);
        }
        Garment::Beanie => {
            // a dome of six gores over a ribbed cuff
            let mut dome = q((0.22, 0.62), (0.20, 0.17), (0.5, 0.17));
            dome.extend(q((0.5, 0.17), (0.80, 0.17), (0.78, 0.62)).into_iter().skip(1));
            shape(&dome);
            shape(&[(0.19, 0.60), (0.81, 0.60), (0.81, 0.80), (0.19, 0.80)]);
            line(&[(0.19, 0.60), (0.81, 0.60)], seam);
            line(&q((0.5, 0.17), (0.36, 0.25), (0.34, 0.60)), seam);
            line(&q((0.5, 0.17), (0.64, 0.25), (0.66, 0.60)), seam);
            for k in 0..9 {
                let x = 0.24 + k as f32 * 0.065;
                line(&[(x, 0.635), (x, 0.765)], Stroke::new(lw * 0.6, ink.gamma_multiply(0.5)));
            }
        }
        Garment::EarHood => {
            // a snug hood framing the face, with two little rounded ears
            for cx in [0.28f32, 0.72] {
                let mut ear = q((cx - 0.085, 0.29), (cx - 0.095, 0.13), (cx, 0.13));
                ear.extend(q((cx, 0.13), (cx + 0.095, 0.13), (cx + 0.085, 0.29)).into_iter().skip(1));
                shape(&ear);
            }
            let mut hood = q((0.22, 0.82), (0.16, 0.16), (0.5, 0.16));
            hood.extend(q((0.5, 0.16), (0.84, 0.16), (0.78, 0.82)).into_iter().skip(1));
            shape(&hood);
            // the face opening
            let mut face = q((0.33, 0.80), (0.30, 0.36), (0.5, 0.36));
            face.extend(q((0.5, 0.36), (0.70, 0.36), (0.67, 0.80)).into_iter().skip(1));
            line(&face, seam);
            line(&q((0.5, 0.16), (0.5, 0.26), (0.5, 0.36)), stitch);
        }
        Garment::BucketHat => {
            // a rounded crown and a wide brim sloping down all round
            let mut crown = q((0.31, 0.60), (0.30, 0.26), (0.5, 0.25));
            crown.extend(q((0.5, 0.25), (0.70, 0.26), (0.69, 0.60)).into_iter().skip(1));
            shape(&crown);
            let mut brim = vec![(0.31, 0.58)];
            brim.extend(q((0.69, 0.58), (0.80, 0.62), (0.92, 0.78)));
            brim.extend(q((0.92, 0.78), (0.5, 0.88), (0.08, 0.78)).into_iter().skip(1));
            let back = q((0.08, 0.78), (0.20, 0.62), (0.31, 0.58));
            brim.extend(back[1..back.len() - 1].iter().copied());
            shape(&brim);
            line(&[(0.31, 0.585), (0.69, 0.585)], seam);
            line(&q((0.5, 0.25), (0.45, 0.40), (0.44, 0.585)), seam);
            line(&q((0.5, 0.25), (0.55, 0.40), (0.56, 0.585)), seam);
            dashed(&q((0.86, 0.75), (0.5, 0.835), (0.14, 0.75)), stitch);
            dashed(&q((0.80, 0.71), (0.5, 0.79), (0.20, 0.71)), stitch);
        }
    }
}

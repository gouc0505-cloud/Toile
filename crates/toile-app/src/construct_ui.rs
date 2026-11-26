//! Construction lines, the Measure tool and dimension (length / distance) constraints on the
//! pattern table.
//!
//! Construction lines are straight drafting guides like Fusion 360's: they snap to the corners of
//! any piece (and stay glued to them), take the same constraints as piece edges, and are never
//! printed or simulated.

use crate::app::{DimEntry, DimPick, Selection, TableDrag, Tool, ToileApp};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, Rect, Shape};
use toile_core::pattern::{is_mid, mid_ref, Anchor, ConstraintKind};

pub const LINE_COLOR: Color32 = Color32::from_rgb(232, 168, 56);

pub fn scr(app: &ToileApp, o: Pos2, q: [f64; 2]) -> Pos2 {
    let v = &app.table;
    pos2(o.x + (v.off[0] + q[0] * v.scale) as f32, o.y + (v.off[1] - q[1] * v.scale) as f32)
}

fn to_table(app: &ToileApp, o: Pos2, p: Pos2) -> [f64; 2] {
    app.table.to_table([(p.x - o.x) as f64, (p.y - o.y) as f64])
}

/// Nearest piece corner or construction-line end under the pointer (within 10 px):
/// the point reference and its table position.
pub fn point_hit(app: &ToileApp, o: Pos2, p: Pos2) -> Option<((u32, usize), [f64; 2])> {
    let mut best: Option<((u32, usize), [f64; 2], f32)> = None;
    let mut consider = |r: (u32, usize), q: [f64; 2]| {
        let d = (scr(app, o, q) - p).length();
        if d < 10.0 && best.map_or(true, |b| d < b.2) {
            best = Some((r, q, d));
        }
    };
    for pc in &app.pat.pieces {
        for (i, c) in pc.corners.iter().enumerate() {
            consider((pc.id, i), [c[0] + pc.layout[0], c[1] + pc.layout[1]]);
        }
    }
    for l in &app.pat.lines {
        for k in 0..2 {
            if let Some(q) = app.pat.point_pos((l.id, k)) {
                // a glued end is the corner itself: report the corner
                consider(app.pat.canonical((l.id, k)), q);
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// The midpoint of a piece edge or construction line under the pointer (within 9 px): the
/// midpoint reference and its table position.
pub fn mid_hit(app: &ToileApp, o: Pos2, p: Pos2) -> Option<((u32, usize), [f64; 2])> {
    let mut best: Option<((u32, usize), [f64; 2], f32)> = None;
    let mut consider = |r: (u32, usize), q: [f64; 2]| {
        let d = (scr(app, o, q) - p).length();
        if d < 9.0 && best.map_or(true, |b| d < b.2) {
            best = Some((r, q, d));
        }
    };
    for pc in &app.pat.pieces {
        for e in 0..pc.n() {
            if let Some(q) = app.pat.point_pos(mid_ref((pc.id, e))) {
                consider(mid_ref((pc.id, e)), q);
            }
        }
    }
    for l in &app.pat.lines {
        if let Some(q) = app.pat.point_pos(mid_ref((l.id, 0))) {
            consider(mid_ref((l.id, 0)), q);
        }
    }
    best.map(|b| (b.0, b.1))
}

/// A small filled triangle: the "midpoint" snap marker.
pub fn mid_marker(painter: &egui::Painter, s: Pos2, col: Color32) {
    let r = 6.5;
    let pts = vec![s + vec2(0.0, -r), s + vec2(r * 0.87, r * 0.5), s + vec2(-r * 0.87, r * 0.5)];
    painter.add(Shape::convex_polygon(pts, col, style::stroke(1.0, style::PANEL)));
}

/// Construction line under the pointer (within 6 px of it).
pub fn line_hit(app: &ToileApp, o: Pos2, p: Pos2) -> Option<u32> {
    app.pat
        .lines
        .iter()
        .filter_map(|l| {
            let pts: Vec<Pos2> = app.pat.seg_points((l.id, 0), 24)?.into_iter().map(|q| scr(app, o, q)).collect();
            let d = pts.windows(2).map(|w| {
                let (sa, ab) = (w[0], w[1] - w[0]);
                let t = ((p - sa).x * ab.x + (p - sa).y * ab.y) / ab.length_sq().max(1e-6);
                (p - (sa + ab * t.clamp(0.0, 1.0))).length()
            }).fold(f32::INFINITY, f32::min);
            (d < 6.0).then_some((l.id, d))
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .map(|x| x.0)
}

/// Where a click goes for drawing: a corner/line end (glued), or a grid-snapped free point.
/// Shift keeps the new segment at 45° steps from `from`.
pub fn snap_point(app: &ToileApp, o: Pos2, p: Pos2, from: Option<[f64; 2]>, shift: bool, alt: bool) -> (Anchor, [f64; 2]) {
    if !alt {
        if let Some((r, q)) = point_hit(app, o, p) {
            if app.pat.piece(r.0).is_some() {
                return (Anchor::Vertex(r.0, r.1), q);
            }
            return (Anchor::Free(q), q);
        }
        // the middle of an edge or line (marked with a triangle)
        if let Some((_, q)) = mid_hit(app, o, p) {
            return (Anchor::Free(q), q);
        }
    }
    let raw = to_table(app, o, p);
    let mut q = if alt { raw } else { toile_core::sketch::snap(raw, app.units.draw_snap()) };
    if let (true, Some(f)) = (shift, from) {
        q = toile_core::sketch::constrain45(f, raw);
    }
    (Anchor::Free(q), q)
}

/// Construct tool: click to start, click to end (chains on from the end); Esc, a right-click
/// or a double-click stops the chain.
pub fn interact_construct(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let from = app.construct_from.map(|f| f.1);
    app.snap_hover = resp.hover_pos().map(|p| snap_point(app, o, p, from, shift, alt));
    if let Some((a, q)) = app.snap_hover {
        let snapped = if matches!(a, Anchor::Vertex(..)) { "  ·  snapped to a corner (the line will stay glued to it)" } else { "" };
        app.foot = match from {
            Some(f) => {
                let (l, ang) = toile_core::sketch::measure(f, q);
                format!("construction line {} at {ang:.0}°{snapped}   ·   click to place the end, Esc or right-click to stop", app.units.len(l))
            }
            None => format!("Construction lines: click a start point (corners snap){snapped}   ·   Shift 45°, Alt places freely"),
        };
    }
    if resp.secondary_clicked() || resp.double_clicked() {
        app.construct_from = None;
        app.construct_fold = None;
        return;
    }
    if resp.clicked() {
        let Some(pp) = resp.interact_pointer_pos() else { return };
        let (a, q) = snap_point(app, o, pp, from, shift, alt);
        match app.construct_from {
            None => {
                app.construct_from = Some((a, q));
                // Fold: the chain's first point sets the centre fold
                app.construct_fold = app.draw_fold.then_some(q[0]);
            }
            Some((fa, fq)) => {
                if (fq[0] - q[0]).hypot(fq[1] - q[1]) < 0.05 {
                    return;
                }
                app.checkpoint();
                let id = app.pat.add_line(fa, a);
                // its mirror image across the fold (unless it lies on the fold)
                if let Some(f) = app.construct_fold {
                    let m = |p: [f64; 2]| [2.0 * f - p[0], p[1]];
                    if (fq[0] - f).abs() > 1e-6 || (q[0] - f).abs() > 1e-6 {
                        app.pat.add_line(Anchor::Free(m(fq)), Anchor::Free(m(q)));
                    }
                }
                app.sel_line = Some(id);
                app.construct_from = Some((a, q));
            }
        }
    }
}

/// Measure tool: click two points; the measurement stays until the next one or Esc.
pub fn interact_measure(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let from = app.measure.and_then(|m| if m.1.is_none() { Some(m.0) } else { None });
    app.snap_hover = resp.hover_pos().map(|p| snap_point(app, o, p, from, shift, alt));
    let u = app.units;
    let describe = |a: [f64; 2], b: [f64; 2]| {
        let (l, ang) = toile_core::sketch::measure(a, b);
        format!("distance {}   ·   across {}   ·   up {}   ·   {ang:.1}°", u.len(l), u.len((b[0] - a[0]).abs()), u.len((b[1] - a[1]).abs()))
    };
    // between measurements, a click on an edge or line (not on a point) measures its length
    let seg_under = |app: &ToileApp, p: Pos2| -> Option<(u32, usize)> {
        if from.is_some() || point_hit(app, o, p).is_some() || mid_hit(app, o, p).is_some() {
            return None;
        }
        seg_hit(app, o, p)
    };
    let hover_seg = resp.hover_pos().and_then(|p| seg_under(app, p));
    app.measure_hover = hover_seg;
    let seg_text = |app: &ToileApp, s: (u32, usize)| {
        let name = app.pat.piece(s.0).map_or("Line".to_string(), |p| p.edge_names.get(s.1).cloned().unwrap_or_default());
        let l = app.pat.seg_len(s).unwrap_or(0.0);
        let chord = app.pat.seg_pts_pub(s).map_or(0.0, |[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]));
        if app.pat.seg_curved(s) {
            format!("{name}: {} along the curve   ·   {} straight across", u.len(l), u.len(chord))
        } else {
            format!("{name}: {}", u.len(l))
        }
    };
    app.foot = match (app.measure, app.snap_hover, app.measure_seg, hover_seg) {
        (Some((a, Some(b))), ..) => format!("{}   ·   click to measure again, Esc clears", describe(a, b)),
        (Some((a, None)), Some((_, h)), ..) => describe(a, h),
        (None, _, _, Some(s)) => format!("{}   ·   click to keep it", seg_text(app, s)),
        (None, _, Some(s), None) => format!("{}   ·   click a point or another edge, Esc clears", seg_text(app, s)),
        _ => "Measure: click two points for the distance between them, or an edge or line for its length (curves along the curve)".into(),
    };
    if resp.clicked() {
        let Some(pp) = resp.interact_pointer_pos() else { return };
        if let Some(s) = (app.measure.map_or(true, |m| m.1.is_some())).then(|| seg_under(app, pp)).flatten() {
            app.measure = None;
            app.measure_seg = Some(s);
            return;
        }
        app.measure_seg = None;
        let (_, q) = snap_point(app, o, pp, from, shift, alt);
        app.measure = match app.measure {
            Some((a, None)) => Some((a, Some(q))),
            _ => Some((q, None)),
        };
    }
    if resp.secondary_clicked() {
        app.measure = None;
        app.measure_seg = None;
    }
}

/// The edge or construction line under the pointer.
pub fn seg_hit(app: &ToileApp, o: Pos2, p: Pos2) -> Option<(u32, usize)> {
    line_hit(app, o, p).map(|l| (l, 0)).or_else(|| match app.table.hit(&app.pat, app.sel.piece, false, [(p.x - o.x) as f64, (p.y - o.y) as f64]) {
        Some(toile_core::table::Hit::Edge { piece, i, .. }) => Some((piece, i)),
        _ => None,
    })
}

/// What the Dimension tool picks under the pointer: corners and line ends first, then segment
/// midpoints, then lines and edges.
fn dim_pick(app: &ToileApp, o: Pos2, p: Pos2) -> Option<DimPick> {
    if let Some((r, q)) = point_hit(app, o, p) {
        return Some(DimPick::Point(r, q));
    }
    if let Some((r, q)) = mid_hit(app, o, p) {
        return Some(DimPick::Point(r, q));
    }
    line_hit(app, o, p).map(|l| DimPick::Seg((l, 0))).or_else(|| match app.table.hit(&app.pat, app.sel.piece, false, [(p.x - o.x) as f64, (p.y - o.y) as f64]) {
        Some(toile_core::table::Hit::Edge { piece, i, .. }) => Some(DimPick::Seg((piece, i))),
        _ => None,
    })
}

/// Which way a two-point dimension measures, chosen by where the pointer is (like Fusion 360):
/// above or below the pair → across (horizontal), beside it → up (vertical), elsewhere →
/// straight between them.
pub fn dim_axis(pa: [f64; 2], pb: [f64; 2], m: [f64; 2]) -> ConstraintKind {
    let (x0, x1) = (pa[0].min(pb[0]), pa[0].max(pb[0]));
    let (y0, y1) = (pa[1].min(pb[1]), pa[1].max(pb[1]));
    let in_x = m[0] >= x0 && m[0] <= x1;
    let in_y = m[1] >= y0 && m[1] <= y1;
    if in_x && !in_y && x1 - x0 > 0.05 {
        ConstraintKind::DistanceX
    } else if in_y && !in_x && y1 - y0 > 0.05 {
        ConstraintKind::DistanceY
    } else {
        ConstraintKind::Distance
    }
}

fn dim_value(app: &ToileApp, kind: ConstraintKind, a: (u32, usize), b: (u32, usize)) -> f64 {
    let c = toile_core::pattern::Constraint { id: 0, kind, a, b, value: None };
    app.pat.constraint_measure(&c).unwrap_or(0.0)
}

/// Dimension tool (Constrain(Length)), Fusion-style:
/// - click a line or edge, then click anywhere off it to place its length — or click a point to
///   dimension the point's distance from that line;
/// - click a point, then a line: the distance from the point to the line;
/// - click two points, then move the mouse to choose horizontal, vertical or straight-line
///   distance, and click to place it.
/// Edge and line midpoints snap (a triangle shows it). A value box opens when it's placed.
pub fn interact_dimension(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let hover = resp.hover_pos();
    app.mouse_table = hover.map(|p| to_table(app, o, p));
    app.dim_hover = if app.dim_place.is_some() { None } else { hover.and_then(|p| dim_pick(app, o, p)) };
    app.snap_hover = match app.dim_hover {
        Some(DimPick::Point(r, q)) if !is_mid(r) => Some((Anchor::Vertex(r.0, r.1), q)),
        _ => None,
    };
    let u = app.units;
    app.foot = match (app.dim_place, app.dim_first_point, app.dim_first_seg) {
        (Some((a, b)), _, _) => {
            let m = hover.map(|p| to_table(app, o, p)).unwrap_or([0.0; 2]);
            let (pa, pb) = (app.pat.point_pos(a).unwrap_or_default(), app.pat.point_pos(b).unwrap_or_default());
            let k = dim_axis(pa, pb, m);
            format!("{} {}", match k {
                ConstraintKind::DistanceX => "horizontal",
                ConstraintKind::DistanceY => "vertical",
                _ => "aligned",
            }, u.len(dim_value(app, k, a, b)))
        }
        _ => String::new(),
    };
    if !resp.clicked() || app.dim_entry.is_some() {
        return;
    }
    let Some(pp) = resp.interact_pointer_pos() else { return };
    let pick = dim_pick(app, o, pp);
    // placing a two-point dimension: the click chooses its direction
    if let Some((a, b)) = app.dim_place.take() {
        let (pa, pb) = (app.pat.point_pos(a).unwrap_or_default(), app.pat.point_pos(b).unwrap_or_default());
        let k = dim_axis(pa, pb, to_table(app, o, pp));
        app.dim_entry = Some(DimEntry { kind: k, a, b, editing: None, text: u.num(dim_value(app, k, a, b)), at: pp, focus: true, pick: 0 });
        return;
    }
    if let Some(s) = app.dim_first_seg {
        match pick {
            Some(DimPick::Point(r, _)) => {
                app.dim_first_seg = None;
                let on_line = app.pat.seg_ends(s).map_or(false, |e| e.iter().any(|x| app.pat.canonical(*x) == app.pat.canonical(r))) || r == mid_ref(s);
                if on_line {
                    app.toast("That point is on the line itself: pick a point off it, or click empty space to dimension the line's length.");
                    app.dim_first_seg = Some(s);
                    return;
                }
                let v = dim_value(app, ConstraintKind::PointLine, r, s);
                app.dim_entry = Some(DimEntry { kind: ConstraintKind::PointLine, a: r, b: s, editing: None, text: u.num(v), at: pp, focus: true, pick: 0 });
            }
            Some(DimPick::Seg(s2)) if s2 != s => app.dim_first_seg = Some(s2),
            _ => {
                // same line again, or empty space: its length
                app.dim_first_seg = None;
                let l = app.pat.seg_len(s).unwrap_or(0.0);
                app.dim_entry = Some(DimEntry { kind: ConstraintKind::Length, a: s, b: s, editing: None, text: u.num(l), at: pp, focus: true, pick: 0 });
            }
        }
        return;
    }
    if let Some(a) = app.dim_first_point {
        match pick {
            Some(DimPick::Point(r, _)) if app.pat.canonical(r) != app.pat.canonical(a) => {
                app.dim_first_point = None;
                app.dim_place = Some((a, r));
            }
            Some(DimPick::Seg(s)) => {
                app.dim_first_point = None;
                let on_line = app.pat.seg_ends(s).map_or(false, |e| e.iter().any(|x| app.pat.canonical(*x) == app.pat.canonical(a))) || a == mid_ref(s);
                if on_line {
                    app.toast("That point is on the line itself: pick a line it isn't on.");
                    app.dim_first_point = Some(a);
                    return;
                }
                let v = dim_value(app, ConstraintKind::PointLine, a, s);
                app.dim_entry = Some(DimEntry { kind: ConstraintKind::PointLine, a, b: s, editing: None, text: u.num(v), at: pp, focus: true, pick: 0 });
            }
            _ => {}
        }
        return;
    }
    match pick {
        Some(DimPick::Point(r, _)) => app.dim_first_point = Some(r),
        Some(DimPick::Seg(s)) => app.dim_first_seg = Some(s),
        None => {}
    }
}

/// Midpoint tool, Fusion-style: click a line or edge, then another: the first slides (whole,
/// with any piece it's glued to) so its middle sits on the middle of the second. Or click a
/// point, then a line: the point goes to the line's middle. Clicking near a line's middle picks
/// the line.
fn mid_pick(app: &ToileApp, o: Pos2, p: Pos2) -> Option<DimPick> {
    match dim_pick(app, o, p) {
        Some(DimPick::Point(r, _)) if is_mid(r) => Some(DimPick::Seg((r.0, r.1 - toile_core::pattern::MID))),
        x => x,
    }
}

pub fn interact_midpoint(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let hover = resp.hover_pos();
    app.mouse_table = hover.map(|p| to_table(app, o, p));
    app.dim_hover = hover.and_then(|p| mid_pick(app, o, p));
    app.snap_hover = match app.dim_hover {
        Some(DimPick::Point(r, q)) if !is_mid(r) => Some((Anchor::Vertex(r.0, r.1), q)),
        _ => None,
    };
    app.foot = String::new();
    if !resp.clicked() {
        return;
    }
    let Some(pp) = resp.interact_pointer_pos() else { return };
    match (mid_pick(app, o, pp), app.dim_first_point, app.dim_first_seg) {
        // line, then another line: the first one moves
        (Some(DimPick::Seg(s)), None, Some(f)) if s != f => {
            app.dim_first_seg = None;
            app.add_constraint(ConstraintKind::Midpoint, mid_ref(f), s);
        }
        (Some(DimPick::Seg(s)), Some(a), _) => {
            app.dim_first_point = None;
            app.add_constraint(ConstraintKind::Midpoint, a, s);
        }
        (Some(DimPick::Point(r, _)), _, Some(s)) => {
            app.dim_first_seg = None;
            app.add_constraint(ConstraintKind::Midpoint, r, s);
        }
        (Some(DimPick::Point(r, _)), _, None) => app.dim_first_point = Some(r),
        (Some(DimPick::Seg(s)), None, None) => app.dim_first_seg = Some(s),
        (Some(DimPick::Seg(_)), None, Some(_)) => {}
        (None, ..) => {
            app.dim_first_point = None;
            app.dim_first_seg = None;
        }
    }
}

/// Where a dimension is drawn (table space): the dimension line's two ends, and extension
/// lines from the measured geometry out to it.
pub fn dim_geometry(app: &ToileApp, kind: ConstraintKind, a: (u32, usize), b: (u32, usize), toward: Option<[f64; 2]>) -> Option<([f64; 2], [f64; 2], Vec<([f64; 2], [f64; 2])>)> {
    let off = 14.0 / app.table.scale; // the dimension line sits a little away from the points
    match kind {
        ConstraintKind::Length => {
            let e = app.pat.seg_ends(a)?;
            Some((app.pat.point_pos(e[0])?, app.pat.point_pos(e[1])?, vec![]))
        }
        ConstraintKind::Distance => Some((app.pat.point_pos(a)?, app.pat.point_pos(b)?, vec![])),
        ConstraintKind::DistanceX => {
            let (pa, pb) = (app.pat.point_pos(a)?, app.pat.point_pos(b)?);
            let y = toward.map_or(pa[1].max(pb[1]) + off, |m| m[1]);
            let (da, db) = ([pa[0], y], [pb[0], y]);
            Some((da, db, vec![(pa, da), (pb, db)]))
        }
        ConstraintKind::DistanceY => {
            let (pa, pb) = (app.pat.point_pos(a)?, app.pat.point_pos(b)?);
            let x = toward.map_or(pa[0].max(pb[0]) + off, |m| m[0]);
            let (da, db) = ([x, pa[1]], [x, pb[1]]);
            Some((da, db, vec![(pa, da), (pb, db)]))
        }
        ConstraintKind::PointLine => {
            let p = app.pat.point_pos(a)?;
            let (d, n) = app.pat.point_line_offset(a, b)?;
            let foot = [p[0] - n[0] * d, p[1] - n[1] * d];
            // extend the line (dashed) to the foot when it falls beyond the segment's ends
            let e = app.pat.seg_ends(b)?;
            let (ea, eb) = (app.pat.point_pos(e[0])?, app.pat.point_pos(e[1])?);
            let t = {
                let (dx, dy) = (eb[0] - ea[0], eb[1] - ea[1]);
                ((foot[0] - ea[0]) * dx + (foot[1] - ea[1]) * dy) / (dx * dx + dy * dy).max(1e-12)
            };
            let ext = if t < 0.0 {
                vec![(ea, foot)]
            } else if t > 1.0 {
                vec![(eb, foot)]
            } else {
                vec![]
            };
            Some((p, foot, ext))
        }
        ConstraintKind::Angle => {
            // an arc across the corner (the arc's pieces come back as `ext`), or, for lines that
            // don't meet, a line between their middles
            let (ang, corner) = app.pat.seg_angle(a, b)?;
            match corner {
                Some(p) => {
                    let (pa, pb) = (app.pat.seg_pts_pub(a)?, app.pat.seg_pts_pub(b)?);
                    let far = |s: [[f64; 2]; 2]| if (s[0][0] - p[0]).hypot(s[0][1] - p[1]) < 1e-6 { s[1] } else { s[0] };
                    let (qa, qb) = (far(pa), far(pb));
                    let (la, lb) = ((qa[0] - p[0]).hypot(qa[1] - p[1]), (qb[0] - p[0]).hypot(qb[1] - p[1]));
                    let r = (34.0 / app.table.scale).min(0.45 * la.min(lb));
                    let a0 = (qa[1] - p[1]).atan2(qa[0] - p[0]);
                    let pt = |t: f64| [p[0] + r * (a0 + ang * t).cos(), p[1] + r * (a0 + ang * t).sin()];
                    let arc: Vec<([f64; 2], [f64; 2])> = (0..16).map(|k| (pt(k as f64 / 16.0), pt((k + 1) as f64 / 16.0))).collect();
                    let _ = lb;
                    Some((pt(0.0), pt(1.0), arc))
                }
                None => Some((app.pat.point_pos(toile_core::pattern::mid_ref(a))?, app.pat.point_pos(toile_core::pattern::mid_ref(b))?, vec![])),
            }
        }
        _ => None,
    }
}

/// Labels of dimension constraints: (constraint id, screen rect, text, dimension line ends,
/// extension lines), all in screen space.
pub fn dimension_labels(app: &ToileApp, o: Pos2) -> Vec<(u32, Rect, String, Pos2, Pos2, Vec<(Pos2, Pos2)>)> {
    let mut out = Vec::new();
    for c in &app.pat.constraints {
        if !c.kind.is_dimension() {
            continue;
        }
        let Some((pa, pb, ext)) = dim_geometry(app, c.kind, c.a, c.b, None) else { continue };
        let (sa, sb) = (scr(app, o, pa), scr(app, o, pb));
        // label sits off the middle of the line, on the side away from the piece's centre
        let mid = sa + (sb - sa) * 0.5;
        let dir = (sb - sa).normalized();
        let mut nrm = vec2(-dir.y, dir.x);
        if let Some(p) = app.pat.piece(c.a.0).filter(|_| c.kind == ConstraintKind::Length) {
            let bb = toile_core::geom::bbox(&p.outline(8));
            let cen = scr(app, o, [(bb[0] + bb[2]) / 2.0 + p.layout[0], (bb[1] + bb[3]) / 2.0 + p.layout[1]]);
            if (mid - cen).x * nrm.x + (mid - cen).y * nrm.y < 0.0 {
                nrm = -nrm;
            }
        }
        // zoomed out, labels shrink (and drop the formula) so they don't crowd the pieces
        let k = label_scale(app);
        // a dimension driven by a formula shows it, Fusion-style: `tshirt.length = 59.2 cm`
        let text = if c.kind == ConstraintKind::Angle {
            format!("{:.1}°", c.value.unwrap_or(0.0))
        } else {
            match app.pat.expr_of(c.id).filter(|e| k > 0.8 && toile_core::expr::is_formula(&e.expr)) {
            Some(e) => format!("{} = {}", toile_core::expr::display(&e.expr, app.units.is_imperial()), app.units.len(c.value.unwrap_or(0.0))),
            None => app.units.len(c.value.unwrap_or(0.0)),
            }
        };
        let w = (text.chars().count() as f32 * 7.2 + 14.0) * k;
        let mut at = mid + nrm * 16.0 * k;
        // an angle's label sits just outside the middle of its arc
        if let (ConstraintKind::Angle, Some((_, Some(cn)))) = (c.kind, app.pat.seg_angle(c.a, c.b)) {
            if let Some((x, _)) = ext.get(ext.len() / 2) {
                let (m, cs) = (scr(app, o, *x), scr(app, o, cn));
                at = m + (m - cs).normalized() * (w * 0.5 + 6.0);
            }
        }
        let ext_s = ext.iter().map(|(x, y)| (scr(app, o, *x), scr(app, o, *y))).collect();
        out.push((c.id, Rect::from_center_size(at, vec2(w, 18.0 * k)), text, sa, sb, ext_s));
    }
    out
}

/// Size of dimension labels for the table zoom: full size from 5 px per cm, down to half.
fn label_scale(app: &ToileApp) -> f32 {
    ((app.table.scale / 5.0) as f32).clamp(0.5, 1.0)
}

pub fn label_at(app: &ToileApp, o: Pos2, p: Pos2) -> Option<u32> {
    dimension_labels(app, o).into_iter().find(|l| l.1.expand(3.0).contains(p)).map(|l| l.0)
}

/// Edit-tool handling for lines and dimension labels. Returns true when it used the input.
pub fn interact_edit_extras(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) -> bool {
    let hp = resp.hover_pos();
    // dimension labels: click selects, double-click edits the value
    if let Some(p) = resp.interact_pointer_pos().or(hp) {
        if let Some(cid) = label_at(app, o, p) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if resp.double_clicked() {
                if let Some(c) = app.pat.constraints.iter().find(|c| c.id == cid).copied() {
                    let text = match app.pat.expr_of(cid) {
                        _ if c.kind == ConstraintKind::Angle => format!("{:.1}", c.value.unwrap_or(0.0)),
                        Some(e) => toile_core::expr::display(&e.expr, app.units.is_imperial()),
                        None => app.units.num(c.value.unwrap_or(0.0)),
                    };
                    app.dim_entry = Some(DimEntry { kind: c.kind, a: c.a, b: c.b, editing: Some(cid), text, at: p, focus: true, pick: 0 });
                }
                return true;
            }
            if resp.clicked() {
                app.sel_constraint = Some(cid);
                app.sel_line = None;
                app.sel.seam = None;
                return true;
            }
        }
    }
    // dragging a construction line's end (corners have their own handles)
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(o);
        for l in &app.pat.lines {
            for k in 0..2 {
                if matches!(l.ends[k], Anchor::Free(_)) {
                    if let Some(q) = app.pat.point_pos((l.id, k)) {
                        if (scr(app, o, q) - origin).length() < 8.0 {
                            let lid = l.id;
                            app.checkpoint();
                            app.sel_line = Some(lid);
                            app.drag_anchor = Some((origin, q));
                            app.tdrag = Some(TableDrag::LineEnd { lid, end: k });
                            return true;
                        }
                    }
                }
            }
        }
    }
    if let Some(TableDrag::LineEnd { lid, end }) = app.tdrag.clone() {
        let alt = ui.input(|i| i.modifiers.alt);
        if let (Some(pp), Some((s0, t0))) = (resp.interact_pointer_pos(), app.drag_anchor) {
            let sc = app.table.scale;
            let raw = [t0[0] + (pp.x - s0.x) as f64 / sc, t0[1] - (pp.y - s0.y) as f64 / sc];
            let q = if alt { raw } else { toile_core::sketch::snap(raw, app.units.draw_snap()) };
            app.pat.set_point((lid, end), q);
            app.pat.solve_constraints(&[(lid, end)]);
            app.foot = format!("line end {}, {}   ·   drop on a corner to glue it", app.units.num(q[0]), app.units.len(q[1]));
        }
        if resp.drag_stopped() {
            // dropped on a corner: glue it there
            if let Some(pp) = resp.interact_pointer_pos() {
                if let Some(((pid, c), _)) = point_hit(app, o, pp).filter(|(r, _)| app.pat.piece(r.0).is_some()) {
                    if let Some(l) = app.pat.lines.iter_mut().find(|l| l.id == lid) {
                        l.ends[end] = Anchor::Vertex(pid, c);
                    }
                }
            }
            app.tdrag = None;
            app.resim_soon();
        }
        return true;
    }
    // clicking a line selects it
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            if let Some(lid) = line_hit(app, o, p) {
                app.sel_line = Some(lid);
                app.sel_constraint = None;
                app.sel = Selection::default();
                app.picked.clear();
                return true;
            }
            app.sel_line = None;
        }
    }
    false
}

pub fn draw(app: &ToileApp, painter: &egui::Painter, o: Pos2) {
    // construction lines: dashed amber, glued ends filled
    for l in &app.pat.lines {
        let (Some(a), Some(b)) = (app.pat.point_pos((l.id, 0)), app.pat.point_pos((l.id, 1))) else { continue };
        let (sa, sb) = (scr(app, o, a), scr(app, o, b));
        let sel = app.sel_line == Some(l.id);
        let col = if sel { style::ACCENT } else { LINE_COLOR };
        let path: Vec<Pos2> = app.pat.seg_points((l.id, 0), 32).unwrap_or_default().into_iter().map(|q| scr(app, o, q)).collect();
        painter.extend(Shape::dashed_line(&path, style::stroke(if sel { 2.2 } else { 1.5 }, col), 7.0, 4.0));
        for (k, s) in [(0, sa), (1, sb)] {
            match l.ends[k] {
                Anchor::Vertex(..) => {
                    painter.circle_filled(s, 4.0, col);
                }
                Anchor::Free(_) => {
                    painter.circle_filled(s, 3.5, style::MAT);
                    painter.circle_stroke(s, 3.5, style::stroke(1.4, col));
                }
            }
        }
    }
    // dimension constraints: red dimension lines with their values
    for (cid, r, text, sa, sb, ext) in dimension_labels(app, o) {
        let sel = app.sel_constraint == Some(cid);
        let c = app.pat.constraints.iter().find(|c| c.id == cid).copied();
        // the selection's dimensions in full; the rest stay faint
        let lit = c.map_or(true, |c| crate::table_ui::constraint_lit(app, &c));
        let red = if lit { style::CONSTRAINT } else { style::CONSTRAINT.gamma_multiply(0.3) };
        let kind = c.map(|c| c.kind);
        if kind == Some(ConstraintKind::Angle) && !ext.is_empty() {
            for (x, y) in &ext {
                painter.line_segment([*x, *y], style::stroke(1.3, red.gamma_multiply(0.85)));
            }
        } else if kind != Some(ConstraintKind::Length) {
            for (x, y) in &ext {
                painter.extend(Shape::dashed_line(&[*x, *y], style::stroke(1.0, red.gamma_multiply(0.55)), 3.0, 3.0));
            }
            painter.line_segment([sa, sb], style::stroke(1.3, red.gamma_multiply(0.85)));
            painter.circle_filled(sa, 3.0, red);
            painter.circle_filled(sb, 3.0, red);
        }
        // a midpoint used by a dimension keeps its triangle
        if let Some(c) = c {
            for r in [c.a, c.b] {
                if is_mid(r) {
                    if let Some(q) = app.pat.point_pos(r) {
                        mid_marker(painter, scr(app, o, q), red);
                    }
                }
            }
        }
        painter.line_segment([r.center(), sa + (sb - sa) * 0.5], style::stroke(1.0, red.gamma_multiply(0.6)));
        let k = r.height() / 18.0;
        // small labels (zoomed out) are also fainter, unless selected
        let fade = if sel { 1.0 } else { (0.35 + 0.65 * (k - 0.5) / 0.5).clamp(0.35, 1.0) };
        painter.rect_filled(r, 4.0 * k, if sel { style::INK } else { red.gamma_multiply(fade) });
        painter.text(r.center(), egui::Align2::CENTER_CENTER, text, FontId::monospace(11.0 * k), if sel { style::CONSTRAINT } else { style::CONSTRAINT_INK.gamma_multiply(if lit { fade.max(0.6) } else { 0.5 }) });
    }
    // live previews
    let u = app.units;
    match app.tool {
        Tool::Construct => {
            // the centre fold (Fold on): set by the chain's first point, else follows the pointer
            if app.draw_fold && app.draw_mode == crate::app::DrawMode::Pen {
                if let Some(fx) = app.construct_fold.or(app.snap_hover.map(|h| h.1[0])) {
                    let x = scr(app, o, [fx, 0.0]).x;
                    let clip = painter.clip_rect();
                    painter.extend(Shape::dashed_line(&[pos2(x, clip.top()), pos2(x, clip.bottom())], style::stroke(1.5, style::ACCENT.gamma_multiply(0.8)), 8.0, 5.0));
                    painter.text(pos2(x + 5.0, clip.top() + 18.0), egui::Align2::LEFT_TOP, "FOLD", FontId::monospace(10.0), style::ACCENT);
                    // the mirror image of the line being drawn
                    if let (Some((_, f)), Some((_, h)), Some(cf)) = (app.construct_from, app.snap_hover, app.construct_fold) {
                        let m = |p: [f64; 2]| scr(app, o, [2.0 * cf - p[0], p[1]]);
                        painter.extend(Shape::dashed_line(&[m(f), m(h)], style::stroke(1.0, LINE_COLOR.gamma_multiply(0.5)), 5.0, 4.0));
                    }
                }
            }
            if let (Some((_, f)), Some((_, h))) = (app.construct_from, app.snap_hover) {
                painter.extend(Shape::dashed_line(&[scr(app, o, f), scr(app, o, h)], style::stroke(1.5, LINE_COLOR.gamma_multiply(0.8)), 7.0, 4.0));
                let (l, ang) = toile_core::sketch::measure(f, h);
                painter.text(scr(app, o, h) + vec2(12.0, -14.0), egui::Align2::LEFT_CENTER, format!("{} · {ang:.0}°", u.len(l)), FontId::monospace(11.0), style::INK);
            }
        }
        Tool::Measure => {
            // a measured (or hovered) edge or line, lit along its length with its length beside it
            for (s, strong) in [(app.measure_seg, true), (app.measure_hover.filter(|h| Some(*h) != app.measure_seg), false)] {
                let Some(s) = s else { continue };
                let Some(pts) = app.pat.seg_points(s, 32) else { continue };
                let ink = Color32::from_rgb(150, 200, 230).gamma_multiply(if strong { 1.0 } else { 0.55 });
                let sp: Vec<Pos2> = pts.iter().map(|q| scr(app, o, *q)).collect();
                painter.add(Shape::line(sp.clone(), style::stroke(if strong { 3.0 } else { 2.0 }, ink)));
                if strong {
                    let m = sp[sp.len() / 2];
                    let txt = u.len(app.pat.seg_len(s).unwrap_or(0.0));
                    let g = painter.layout_no_wrap(txt, FontId::monospace(12.0), style::PANEL);
                    let r = Rect::from_min_size(m + vec2(10.0, -26.0), g.size() + vec2(12.0, 6.0));
                    painter.rect_filled(r, 4.0, ink);
                    painter.galley(r.min + vec2(6.0, 3.0), g, style::PANEL);
                }
            }
            let pts = match (app.measure, app.snap_hover) {
                (Some((a, Some(b))), _) => Some((a, b)),
                (Some((a, None)), Some((_, h))) => Some((a, h)),
                _ => None,
            };
            if let Some((a, b)) = pts {
                let (sa, sb) = (scr(app, o, a), scr(app, o, b));
                let ink = Color32::from_rgb(120, 200, 255);
                painter.line_segment([sa, sb], style::stroke(1.6, ink));
                // projection guides (across / up)
                let corner = scr(app, o, [b[0], a[1]]);
                painter.extend(Shape::dashed_line(&[sa, corner, sb], style::stroke(1.0, ink.gamma_multiply(0.5)), 4.0, 4.0));
                for s in [sa, sb] {
                    painter.circle_filled(s, 3.5, ink);
                }
                let (l, ang) = toile_core::sketch::measure(a, b);
                let txt = format!("{}  ·  {ang:.1}°", u.len(l));
                let at = sa + (sb - sa) * 0.5 + vec2(10.0, -16.0);
                let g = painter.layout_no_wrap(txt, FontId::monospace(12.0), style::PANEL);
                let r = Rect::from_min_size(at, g.size() + vec2(12.0, 6.0));
                painter.rect_filled(r, 4.0, ink);
                painter.galley(r.min + vec2(6.0, 3.0), g, style::PANEL);
            }
        }
        Tool::Constrain(ConstraintKind::Midpoint) => {
            let red = style::CONSTRAINT;
            if let Some(a) = app.dim_first_point.and_then(|r| app.pat.point_pos(r)) {
                painter.circle_stroke(scr(app, o, a), 7.0, style::stroke(2.0, red));
            }
            if let Some(e) = app.dim_first_seg.and_then(|s| app.pat.seg_ends(s)) {
                if let (Some(a), Some(b)) = (app.pat.point_pos(e[0]), app.pat.point_pos(e[1])) {
                    painter.line_segment([scr(app, o, a), scr(app, o, b)], style::stroke(4.0, red.gamma_multiply(0.5)));
                }
            }
            match app.dim_hover {
                Some(DimPick::Seg(s)) => {
                    if let Some(e) = app.pat.seg_ends(s) {
                        if let (Some(a), Some(b)) = (app.pat.point_pos(e[0]), app.pat.point_pos(e[1])) {
                            painter.line_segment([scr(app, o, a), scr(app, o, b)], style::stroke(3.0, red.gamma_multiply(0.4)));
                        }
                    }
                    if let Some(m) = app.pat.point_pos(mid_ref(s)) {
                        mid_marker(painter, scr(app, o, m), red);
                    }
                }
                Some(DimPick::Point(_, q)) => {
                    painter.circle_stroke(scr(app, o, q), 6.0, style::stroke(1.5, red));
                }
                None => {}
            }
        }
        Tool::Constrain(ConstraintKind::Length) => {
            let red = style::CONSTRAINT;
            let hp = app.dim_hover;
            // the first pick
            if let Some(a) = app.dim_first_point.and_then(|r| app.pat.point_pos(r)) {
                let sa = scr(app, o, a);
                painter.circle_stroke(sa, 7.0, style::stroke(2.0, red));
                match hp {
                    Some(DimPick::Point(_, h)) => painter.extend(Shape::dashed_line(&[sa, scr(app, o, h)], style::stroke(1.2, red), 4.0, 3.0)),
                    Some(DimPick::Seg(s)) => {
                        if let Some(r) = app.dim_first_point {
                            if let Some((x, y, _)) = dim_geometry(app, ConstraintKind::PointLine, r, s, None) {
                                painter.extend(Shape::dashed_line(&[scr(app, o, x), scr(app, o, y)], style::stroke(1.2, red), 4.0, 3.0));
                            }
                        }
                    }
                    None => {}
                }
            }
            if let Some(s) = app.dim_first_seg {
                if let Some(e) = app.pat.seg_ends(s) {
                    if let (Some(a), Some(b)) = (app.pat.point_pos(e[0]), app.pat.point_pos(e[1])) {
                        painter.line_segment([scr(app, o, a), scr(app, o, b)], style::stroke(4.0, red.gamma_multiply(0.5)));
                    }
                }
                if let Some(DimPick::Point(r, _)) = hp {
                    if let Some((x, y, _)) = dim_geometry(app, ConstraintKind::PointLine, r, s, None) {
                        painter.extend(Shape::dashed_line(&[scr(app, o, x), scr(app, o, y)], style::stroke(1.2, red), 4.0, 3.0));
                    }
                }
            }
            // placing a two-point dimension: preview whichever direction the pointer picks
            if let (Some((a, b)), Some(m)) = (app.dim_place, app.mouse_table) {
                if let (Some(pa), Some(pb)) = (app.pat.point_pos(a), app.pat.point_pos(b)) {
                    let k = dim_axis(pa, pb, m);
                    let toward = match k {
                        ConstraintKind::Distance => None,
                        _ => Some(m),
                    };
                    if let Some((x, y, ext)) = dim_geometry(app, k, a, b, toward) {
                        for (p, q) in ext {
                            painter.extend(Shape::dashed_line(&[scr(app, o, p), scr(app, o, q)], style::stroke(1.0, red.gamma_multiply(0.6)), 3.0, 3.0));
                        }
                        let (sx, sy) = (scr(app, o, x), scr(app, o, y));
                        painter.line_segment([sx, sy], style::stroke(1.5, red));
                        painter.circle_filled(sx, 3.0, red);
                        painter.circle_filled(sy, 3.0, red);
                        let v = dim_value(app, k, a, b);
                        let txt = format!("{}  {}", match k {
                            ConstraintKind::DistanceX => "horizontal",
                            ConstraintKind::DistanceY => "vertical",
                            _ => "aligned",
                        }, u.len(v));
                        let g = painter.layout_no_wrap(txt, FontId::monospace(11.5), style::CONSTRAINT_INK);
                        let at = sx + (sy - sx) * 0.5 + vec2(10.0, -22.0);
                        let rr = Rect::from_min_size(at, g.size() + vec2(12.0, 6.0));
                        painter.rect_filled(rr, 4.0, red);
                        painter.galley(rr.min + vec2(6.0, 3.0), g, style::CONSTRAINT_INK);
                    }
                }
            }
            // what's under the pointer: a point ring, a midpoint triangle, or the line lit up
            match hp {
                Some(DimPick::Point(r, q)) => {
                    let s = scr(app, o, q);
                    if is_mid(r) {
                        mid_marker(painter, s, style::ACCENT);
                    } else {
                        painter.circle_stroke(s, 7.0, style::stroke(1.8, style::ACCENT));
                    }
                }
                Some(DimPick::Seg(s)) => {
                    if let Some(e) = app.pat.seg_ends(s) {
                        if let (Some(a), Some(b)) = (app.pat.point_pos(e[0]), app.pat.point_pos(e[1])) {
                            painter.line_segment([scr(app, o, a), scr(app, o, b)], style::stroke(3.0, style::ACCENT.gamma_multiply(0.6)));
                        }
                    }
                }
                None => {}
            }
        }
        _ => {}
    }
    // snap marker
    if matches!(app.tool, Tool::Construct | Tool::Measure) {
        if let Some((a, h)) = app.snap_hover {
            let s = scr(app, o, h);
            let on_mid = matches!(a, Anchor::Free(_)) && app.pat.pieces.iter().any(|p| (0..p.n()).any(|e| app.pat.point_pos(mid_ref((p.id, e))).map_or(false, |m| (m[0] - h[0]).abs() < 1e-9 && (m[1] - h[1]).abs() < 1e-9)))
                || app.pat.lines.iter().any(|l| app.pat.point_pos(mid_ref((l.id, 0))).map_or(false, |m| (m[0] - h[0]).abs() < 1e-9 && (m[1] - h[1]).abs() < 1e-9));
            if on_mid {
                mid_marker(painter, s, style::ACCENT);
            } else if matches!(a, Anchor::Vertex(..)) {
                painter.circle_stroke(s, 7.0, style::stroke(1.8, style::ACCENT));
            } else {
                crate::table_ui::snap_dot(painter, s, app.hover_scr);
            }
        }
    }
}

/// The value box for a dimension, floating where it was asked for.
/// The trailing name being typed (letters, digits, _ and . after the last operator or space).
fn trailing_name(text: &str) -> &str {
    let k = text.char_indices().rev().take_while(|(_, c)| c.is_alphanumeric() || *c == '_' || *c == '.').last().map_or(text.len(), |(i, _)| i);
    &text[k..]
}

/// Variables (and body measurements) to offer for what's being typed: (name, description).
fn suggestions(app: &ToileApp, text: &str) -> Vec<(String, String)> {
    let u = app.units;
    let mut all: Vec<(String, String)> = app
        .pat
        .vars
        .iter()
        .map(|v| {
            let what = match &v.group {
                Some(g) => format!("{g} · {}", v.label),
                None => "your variable".to_string(),
            };
            (v.name.clone(), format!("{what} · {}", u.len(v.value)))
        })
        .collect();
    for (n, v) in toile_core::pattern::body_names(&app.m) {
        all.push((n.to_string(), format!("body · {}", u.len(v))));
    }
    let tok = trailing_name(text);
    let typing = tok.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_');
    if !typing {
        return all;
    }
    let t = tok.to_lowercase();
    let mut first: Vec<(String, String)> = Vec::new();
    let mut then: Vec<(String, String)> = Vec::new();
    for (n, d) in all {
        let ln = n.to_lowercase();
        // `len` finds `tshirt.length` too: match the start of the name or of any part of it
        if ln.starts_with(&t) || ln.split('.').any(|p| p.starts_with(&t)) {
            first.push((n, d));
        } else if ln.contains(&t) || d.to_lowercase().contains(&t) {
            then.push((n, d));
        }
    }
    first.extend(then);
    first
}

/// Put `name` in place of what's being typed (or of a plain number), cursor at the end.
fn complete(app: &ToileApp, text: &str, name: &str) -> String {
    let tok = trailing_name(text);
    if tok.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_') {
        format!("{}{name}", &text[..text.len() - tok.len()])
    } else if text.trim().is_empty() || app.units.parse(text).is_some() && !toile_core::expr::is_formula(text) && !text.trim_end().ends_with(['+', '-', '*', '/', '(']) {
        name.to_string()
    } else if text.ends_with(' ') || text.ends_with('(') {
        format!("{text}{name}")
    } else {
        format!("{text} {name}")
    }
}

pub fn dim_entry_ui(app: &mut ToileApp, ctx: &egui::Context) {
    let Some(mut d) = app.dim_entry.clone() else { return };
    let mut apply = false;
    let mut cancel = false;
    let what = match d.kind {
        ConstraintKind::Distance => "Distance",
        ConstraintKind::DistanceX => "Horizontal",
        ConstraintKind::DistanceY => "Vertical",
        ConstraintKind::PointLine => "To line",
        ConstraintKind::Angle => "Angle (°)",
        _ => "Length",
    };
    let sugg = suggestions(app, &d.text);
    let mut completed: Option<String> = None;
    let mut text_id = None;
    egui::Area::new(egui::Id::new("dim-entry")).fixed_pos(d.at + vec2(12.0, 8.0)).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(what).strong());
                let w = (ui.painter().layout_no_wrap(d.text.clone(), egui::FontId::proportional(14.0), egui::Color32::WHITE).size().x + 24.0).clamp(90.0, 260.0);
                // autocomplete keys go to the list, not the text box: ↑ ↓ pick, Tab (or Enter on
                // a half-typed name) completes
                if !sugg.is_empty() {
                    let (down, up, tab) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)));
                    if down {
                        d.pick = (d.pick + 1).min(sugg.len() - 1);
                    }
                    if up {
                        d.pick = d.pick.saturating_sub(1);
                    }
                    let tok = trailing_name(&d.text).to_string();
                    let half = tok.chars().next().map_or(false, |c| c.is_alphabetic()) && sugg.get(d.pick).map_or(false, |s| s.0 != tok);
                    if tab || (half && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) {
                        completed = sugg.get(d.pick).map(|s| s.0.clone());
                    }
                }
                let r = ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(w)).on_hover_text("A value, a variable or a formula: length, length + 2, width / 2, hip * 0.25");
                text_id = Some(r.id);
                if r.changed() {
                    d.pick = 0;
                }
                if d.focus {
                    r.request_focus();
                    d.focus = false;
                }
                ui.label(app.units.label());
                if completed.is_none() && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
                if ui.button("Set").clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
            });
            // the variables that fit what's typed
            if !sugg.is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new("VARIABLES · ↑↓ pick · Tab completes").monospace().size(10.0).color(style::MUTED));
                egui::ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                    for (k, (n, desc)) in sugg.iter().enumerate() {
                        let on = k == d.pick.min(sugg.len() - 1);
                        let text = egui::RichText::new(format!("{n}   ")).monospace().size(12.5);
                        let r = ui.horizontal(|ui| {
                            let r = ui.selectable_label(on, text);
                            ui.label(egui::RichText::new(desc).size(11.5).color(style::MUTED));
                            r
                        });
                        if r.inner.clicked() {
                            completed = Some(n.clone());
                        }
                    }
                });
            }
        });
    });
    if cancel {
        app.dim_entry = None;
        return;
    }
    if let Some(n) = completed {
        d.text = complete(app, &d.text, &n);
        d.pick = 0;
        d.focus = true;
        // the cursor goes after the inserted name
        if let Some(id) = text_id {
            if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
                let end = egui::text::CCursor::new(d.text.chars().count());
                st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                st.store(ctx, id);
            }
        }
    }
    app.dim_entry = Some(d);
    if apply {
        app.apply_dim_entry();
    }
}

//! The 2D pattern table: drafting-mat grid, pieces with seam allowance, grainlines, notches,
//! and direct manipulation of points, curve handles and pieces.

use crate::app::{DrawMode, Selection, TableDrag, Tool, ToileApp};
use toile_core::pattern::ConstraintKind;
use crate::icons::{Icon, IconButton};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, RichText, Sense, Shape};
use toile_core::geom::{bbox, ear_clip, point_in_poly, poly_area, quad};
use toile_core::sketch::{self, Sketch};
use toile_core::table::Hit;
use toile_core::{Piece, Side};

fn p2(s: [f64; 2], o: Pos2) -> Pos2 {
    pos2(o.x + s[0] as f32, o.y + s[1] as f32)
}

pub fn table(app: &mut ToileApp, ui: &mut egui::Ui) {
    // keep everything this panel draws inside it (nothing spills under the Fitting panel)
    let clip = ui.max_rect();
    ui.set_clip_rect(clip);
    // header: row 1 = title, workspace switch and actions; row 2 = the workspace's tools
    egui::Frame::none().inner_margin(egui::Margin::symmetric(12.0, 6.0)).show(ui, |ui| {
        // row 1 holds only the title and the workspace switch, so nothing on it can collide;
        // each workspace's actions live on the wrapping tool rows below
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Pattern table").italics().size(19.0));
            ui.add_space(10.0);
            if ui.add(IconButton::new(Icon::Table).label("Table").selected(!app.sheets && !app.catwalk)).on_hover_text("Draft and edit the pieces").clicked() {
                crate::catwalk_ui::set_active(app, false);
                app.sheets = false;
            }
            if ui.add(IconButton::new(Icon::Sheets).label("Sheets").selected(app.sheets)).on_hover_text("Lay the pieces out on printer paper for the PDF").clicked() {
                crate::catwalk_ui::set_active(app, false);
                app.sheets = true;
                app.sheet_fitted = false;
            }
            if ui.add(IconButton::new(Icon::Catwalk).label("Catwalk").selected(app.catwalk)).on_hover_text("Watch the model walk the garment down the runway").clicked() {
                crate::catwalk_ui::set_active(app, true);
            }
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if app.sheets {
                crate::sheets_ui::tools(app, ui);
                ui.separator();
                crate::sheets_ui::actions(app, ui);
                return;
            }
            if app.catwalk {
                crate::catwalk_ui::tools(app, ui);
                return;
            }
            for (t, icon, label, key, tip) in [
                (Tool::Edit, Icon::Edit, "Edit", "V", "Edit (V): drag a point to move it · drag an edge to move it · drag inside a piece to move the piece · Shift-click points or edges to pick several, even on different pieces · Alt-drag a box to pick points · drag on empty table to box-select pieces"),
                (Tool::Sew, Icon::Sew, "Sew", "S", "Sew (S): click an edge, then the edge it joins"),
                (Tool::Draw, Icon::Draw, "Draw", "D", "Draw (D): click for corners, drag for curves; click the first point or press Enter to close. Turn on Construction to draw construction lines (G)."),
                (Tool::Measure, Icon::Measure, "Measure", "M", "Measure (M): click two points"),
            ] {
                // construction lines are drawn with Draw (its Construction toggle)
                let on = app.tool == t || (t == Tool::Draw && app.tool == Tool::Construct);
                if ui.add(IconButton::new(icon).label(label).key(key).selected(on)).on_hover_text(tip).clicked() {
                    set_tool(app, if t == Tool::Draw { draw_tool(app) } else { t });
                }
            }
            ui.separator();
            if ui.add(IconButton::new(Icon::Fit).label("Fit")).on_hover_text("Fit all pieces in view").clicked() {
                app.table_fitted = false;
            }
            // reference pictures: click one on the table to move, resize or turn it
            if ui.add(IconButton::new(Icon::Image).label("Add image")).on_hover_text("Import a picture of a pattern to trace over (table view only). Click a picture on the table to move, resize or turn it; opacity, calibration and locking are in the Pattern tab.").clicked() {
                let view = app.canvas_rect;
                crate::refimg_ui::import_dialog(app, view, None);
            }
            if matches!(app.tool, Tool::Draw | Tool::Construct) {
                for (m, icon, label, tip) in [(DrawMode::Pen, Icon::Pen, "Pen", "Click for corners, drag for curves (with Construction: click to chain straight guides; corners snap and stay glued)"), (DrawMode::Rect, Icon::Rect, "Rectangle", "Drag from corner to corner"), (DrawMode::Circle, Icon::Circle, "Circle", "Drag from the centre out")] {
                    if ui.add(IconButton::new(icon).label(label).selected(app.draw_mode == m)).on_hover_text(tip).clicked() {
                        app.draw_mode = m;
                        app.sketch = None;
                        set_tool(app, draw_tool(app));
                    }
                }
                ui.separator();
                if ui.add(IconButton::new(Icon::Construct).label("Construction").selected(app.draw_construct)).on_hover_text("Draw construction geometry with the pen, rectangle or circle: guides that take constraints and are never cut, printed or sewn (G)").clicked() {
                    app.draw_construct = !app.draw_construct;
                    app.sketch = None;
                    set_tool(app, draw_tool(app));
                }
            }
            if matches!(app.tool, Tool::Draw | Tool::Construct) {
                // construction geometry is never cut: no holes then (greyed out), but it can fold
                let cons = app.draw_construct;
                let hole = ui
                    .add_enabled(!cons, IconButton::new(Icon::Hole).label("Cut a hole").selected(app.draw_hole && !cons))
                    .on_hover_text("Draw on a piece to cut a hole out of it (pen, rectangle or circle); it can run off an edge to make a notch. Turn off to draw new pieces.")
                    .on_disabled_hover_text("Construction lines aren't cut, so they can't make a hole. Turn Construction off to cut one.");
                if hole.clicked() {
                    app.draw_hole = !app.draw_hole;
                    app.sketch = None;
                }
                let tip = if cons { "Draw half a construction shape against a centre fold (pen): it closes on the fold and is mirrored into one guide shape" } else { "Draw half a piece against a centre fold; it is mirrored when you finish" };
                if ui.add(IconButton::new(Icon::Fold).label("Fold").selected(app.draw_fold)).on_hover_text(tip).clicked() {
                    app.draw_fold = !app.draw_fold;
                    app.sketch = None;
                    set_tool(app, draw_tool(app));
                }
            } else if !matches!(app.tool, Tool::Draw | Tool::Construct) {
                if let (Some(pid), Some(e)) = (app.sel.piece, app.sel.edge) {
                    let curved = app.pat.piece(pid).map_or(false, |p| e < p.n() && p.ctrls[e].is_some());
                    if ui.add(IconButton::new(Icon::Curve).label(if curved { "Straighten edge" } else { "Curve edge" })).on_hover_text("Toggle a curve on the selected edge (C). Alt-drag any edge to bend it.").clicked() {
                        app.toggle_curve(pid, e);
                    }
                }
            }
        });
    });
    let avail = ui.available_size();
    let (rect, resp) = ui.allocate_exact_size(vec2(avail.x, avail.y.max(100.0)), Sense::click_and_drag());
    let o = rect.min;
    // the header above can wrap onto another line (or lose one) as tools change: shift the view
    // by the same amount so the pattern stays exactly where it was on screen
    if let Some(prev) = app.canvas_min {
        let d = rect.min - prev;
        if d != vec2(0.0, 0.0) {
            for v in [&mut app.table, &mut app.sheet_view] {
                v.off[0] -= d.x as f64;
                v.off[1] -= d.y as f64;
            }
            if let Some(TableDrag::Pan { off, .. }) = app.tdrag.as_mut() {
                off[0] -= d.x as f64;
                off[1] -= d.y as f64;
            }
        }
    }
    app.canvas_min = Some(rect.min);
    app.canvas_rect = Some(rect);
    app.foot.clear();
    if app.sheets {
        crate::sheets_ui::canvas(app, ui, &resp, rect);
        let painter = ui.painter_at(rect);
        if let Some(hp) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            if app.tdrag.is_some() {
                pointer_label(&painter, rect, hp, &app.foot);
            } else {
                coords_pill(&painter, rect, &app.foot);
            }
        }
        return;
    }
    if app.catwalk {
        crate::catwalk_ui::canvas(app, ui, rect);
        return;
    }
    if !app.table_fitted && rect.width() > 10.0 {
        app.table.fit(&app.pat, rect.width() as f64, rect.height() as f64);
        app.table_fitted = true;
    }
    // adjusting or calibrating the reference picture takes the table's input
    if !crate::refimg_ui::interact(app, ui, &resp, o) {
        interact(app, ui, &resp, o);
    }
    app.hover_scr = resp.hover_pos();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, style::MAT);
    draw_grid(app, &painter, rect);
    crate::refimg_ui::draw(app, ui.ctx(), &painter, o);
    draw_pieces(app, &painter, o);
    draw_pair_link(app, &painter, o);
    crate::construct_ui::draw(app, &painter, o);
    crate::refimg_ui::draw_overlay(app, &painter, o, resp.hover_pos());
    if app.tool == Tool::Draw {
        draw_sketch(app, &painter, o, rect);
    }
    // box selection and resize handles
    if let (Some(TableDrag::Box { start, .. }), Some(pp)) = (&app.tdrag, resp.interact_pointer_pos()) {
        let r = egui::Rect::from_two_pos(*start, pp);
        painter.rect_filled(r, 0.0, style::ACCENT.gamma_multiply(0.08));
        painter.rect_stroke(r, 0.0, style::stroke(1.0, style::ACCENT));
    }
    if let Some((_, hs)) = resize_handles(app, o) {
        let (tl, br) = (hs[0], hs[4]);
        painter.extend(Shape::dashed_line(&[tl, pos2(br.x, tl.y), br, pos2(tl.x, br.y), tl], style::stroke(1.0, style::ACCENT.gamma_multiply(0.8)), 5.0, 4.0));
        for h in hs {
            let r = egui::Rect::from_center_size(h, vec2(8.0, 8.0));
            painter.rect_filled(r, 1.5, style::PANEL);
            painter.rect_stroke(r, 1.5, style::stroke(1.4, style::ACCENT));
        }
    }
    // selected points
    for &(pid, c) in &app.sel_pts {
        if let Some(q) = app.pat.point_pos((pid, c)) {
            let s = crate::construct_ui::scr(app, o, q);
            let rr = egui::Rect::from_center_size(s, vec2(10.0, 10.0));
            painter.rect_filled(rr, 1.0, style::ACCENT);
            painter.rect_stroke(rr, 1.0, style::stroke(1.3, style::INK));
        }
    }
    if let (Some(TableDrag::BoxPoints { start, .. }), Some(pp)) = (&app.tdrag, resp.interact_pointer_pos()) {
        let r = egui::Rect::from_two_pos(*start, pp);
        painter.rect_filled(r, 0.0, style::INK.gamma_multiply(0.05));
        painter.extend(Shape::dashed_line(&[r.min, pos2(r.max.x, r.min.y), r.max, pos2(r.min.x, r.max.y), r.min], style::stroke(1.0, style::INK), 4.0, 3.0));
    }
    // cursor coordinates (only), and a live readout by the pointer while dragging or measuring
    if let Some(hp) = resp.hover_pos().or(resp.interact_pointer_pos()) {
        let w = app.table.to_table(local(&resp, o, hp));
        coords_pill(&painter, rect, &format!("x {}   y {}", app.units.len(w[0]), app.units.len(w[1])));
        let live = app.tdrag.is_some()
            || (app.tool == Tool::Measure && app.measure.is_some())
            || (app.tool == Tool::Construct && app.construct_from.is_some())
            || app.tool == Tool::Draw;
        if live && !app.foot.is_empty() {
            let first = app.foot.split("   ·   ").next().unwrap_or("").to_string();
            pointer_label(&painter, rect, hp, &first);
        }
    }
    constraint_menu(app, ui, rect);
    crate::construct_ui::dim_entry_ui(app, ui.ctx());
    crate::refimg_ui::calibration_entry(app, ui.ctx(), o);
    rename_ui(app, ui.ctx());
}

/// The little name box after double-clicking a piece.
fn rename_ui(app: &mut ToileApp, ctx: &egui::Context) {
    let Some((pid, mut text, focus, at)) = app.piece_rename.clone() else { return };
    let edge = app.rename_edge;
    if app.pat.piece(pid).map_or(true, |p| edge.map_or(false, |e| e >= p.n())) {
        app.piece_rename = None;
        app.rename_edge = None;
        return;
    }
    let (mut done, mut cancel) = (false, false);
    egui::Area::new(egui::Id::new("piece-rename")).fixed_pos(at + vec2(10.0, 8.0)).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if edge.is_some() { "Edge name" } else { "Name" }).strong());
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(180.0));
                if focus {
                    r.request_focus();
                }
                if r.lost_focus() {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    } else {
                        done = true;
                    }
                }
                if ui.button("Rename").clicked() {
                    done = true;
                }
            });
        });
    });
    if cancel {
        app.piece_rename = None;
        app.rename_edge = None;
        return;
    }
    if done {
        app.piece_rename = None;
        app.rename_edge = None;
        let name = text.trim().to_string();
        let old = app.pat.piece(pid).map(|p| match edge {
            Some(e) => p.edge_names[e].clone(),
            None => p.name.clone(),
        });
        if !name.is_empty() && old.map_or(false, |o| o != name) {
            app.checkpoint();
            if let Some(p) = app.pat.piece_mut(pid) {
                match edge {
                    Some(e) => p.edge_names[e] = name,
                    None => p.name = name,
                }
            }
        }
        return;
    }
    app.piece_rename = Some((pid, text, false, at));
}

/// The cursor coordinates, in a small pill in the canvas's bottom-left corner.
fn coords_pill(painter: &egui::Painter, rect: egui::Rect, txt: &str) {
    if txt.is_empty() {
        return;
    }
    let g = painter.layout_no_wrap(txt.to_string(), FontId::monospace(11.5), style::INK);
    let size = g.size() + vec2(16.0, 8.0);
    let r = egui::Rect::from_min_size(pos2(rect.left() + 10.0, rect.bottom() - size.y - 10.0), size);
    painter.rect_filled(r, 6.0, style::PANEL.gamma_multiply(0.9));
    painter.rect_stroke(r, 6.0, style::stroke(1.0, style::LINE));
    painter.galley(r.min + vec2(8.0, 4.0), g, style::INK);
}

/// A short live readout next to the pointer (a drag's distance, a measured length).
fn pointer_label(painter: &egui::Painter, rect: egui::Rect, hp: Pos2, txt: &str) {
    if txt.is_empty() {
        return;
    }
    let g = painter.layout_no_wrap(txt.to_string(), FontId::monospace(11.0), style::INK);
    let size = g.size() + vec2(12.0, 6.0);
    let mut at = hp + vec2(18.0, 18.0);
    if at.x + size.x > rect.right() - 4.0 {
        at.x = hp.x - size.x - 14.0;
    }
    if at.y + size.y > rect.bottom() - 4.0 {
        at.y = hp.y - size.y - 14.0;
    }
    let r = egui::Rect::from_min_size(at, size);
    painter.rect_filled(r, 4.0, style::PANEL.gamma_multiply(0.92));
    painter.galley(r.min + vec2(6.0, 3.0), g, style::INK);
}

/// Floating Constraints menu in the table's top-right corner. A constraint tool is one-shot:
/// pick two edges, the constraint is applied and the table goes back to Edit.
fn constraint_menu(app: &mut ToileApp, ui: &mut egui::Ui, table: egui::Rect) {
    let w = 184.0;
    let active = match app.tool {
        Tool::Constrain(k) => Some(k),
        _ => None,
    };
    let items = [
        (ConstraintKind::Equal, Icon::Equal, "Equal length", "Two edges keep the same length, on any pieces (E)"),
        (ConstraintKind::Perpendicular, Icon::Perpendicular, "Right angle", "Two edges stay at 90° (L)"),
        (ConstraintKind::Parallel, Icon::Parallel, "Parallel", "Two straight edges stay parallel, on any pieces (P)"),
        (ConstraintKind::Horizontal, Icon::Horizontal, "Horizontal", "Click a straight edge or construction line to make it perfectly level (H)"),
        (ConstraintKind::Vertical, Icon::Vertical, "Vertical", "Click a straight edge or construction line to make it perfectly upright (I)"),
        (ConstraintKind::Angle, Icon::Angle, "Angle", "Angle (A): click two edges or lines, then type the angle; edges that meet measure inside their corner"),
        (ConstraintKind::Midpoint, Icon::Midpoint, "Midpoint", "Midpoint (J), like Fusion 360's: click a line or edge, then another: the first slides, with any piece glued to it, so the two middles meet · or click a point, then a line"),
        (ConstraintKind::Length, Icon::Dimension, "Dimension", "Dimension (K): click an edge or line, then empty space for its length, or a point for the distance to it · click two points, then move the mouse to choose horizontal, vertical or aligned and click · midpoints of edges and lines snap (triangle)"),
    ];
    // a floating overlay on top of the table: it never takes room in the layout
    egui::Area::new(egui::Id::new("constraint-menu")).fixed_pos(pos2(table.max.x - w - 12.0, table.min.y + 12.0)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        egui::Frame::none().fill(style::PANEL.gamma_multiply(0.95)).rounding(10.0).stroke(style::stroke(1.0, style::LINE)).inner_margin(egui::Margin::same(6.0)).show(ui, |ui| {
            ui.set_width(w - 12.0);
            // a Blender-style panel header: click it to fold the list away
            let (hr, hresp) = ui.allocate_exact_size(vec2(w - 12.0, 24.0), Sense::click());
            if ui.is_rect_visible(hr) {
                let p = ui.painter();
                if hresp.hovered() {
                    p.rect_filled(hr, 6.0, style::RAISED);
                }
                let c = pos2(hr.left() + 12.0, hr.center().y);
                let tri = if app.cons_open {
                    vec![c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5), c + vec2(0.0, 3.5)]
                } else {
                    vec![c + vec2(-2.5, -4.5), c + vec2(-2.5, 4.5), c + vec2(3.5, 0.0)]
                };
                p.add(egui::Shape::convex_polygon(tri, style::MUTED, egui::Stroke::NONE));
                p.text(pos2(hr.left() + 24.0, hr.center().y), egui::Align2::LEFT_CENTER, "CONSTRAINTS", egui::FontId::monospace(10.5), style::MUTED);
                if !app.cons_open {
                    if let Some((_, icon, ..)) = items.iter().find(|x| Some(x.0) == active) {
                        crate::icons::paint(p, egui::Rect::from_center_size(pos2(hr.right() - 14.0, hr.center().y), vec2(16.0, 16.0)), *icon, style::ACCENT, style::ACCENT);
                    }
                }
            }
            if hresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if app.cons_open { "Fold the constraints away" } else { "Show the constraints (the shortcuts E L P H I K work either way)" }).clicked() {
                app.cons_open = !app.cons_open;
                crate::app::settings::save("cons_open", if app.cons_open { "1" } else { "0" });
            }
            let open = app.cons_open;
            for (kind, icon, label, tip) in items.into_iter().filter(|_| open) {
                let resp = ui.add(IconButton::new(icon).label(label).selected(active == Some(kind)).min_width(w - 12.0)).on_hover_text(tip);
                if resp.clicked() {
                    if active == Some(kind) {
                        set_tool(app, Tool::Edit);
                    } else {
                        set_tool(app, Tool::Constrain(kind));
                    }
                }
            }
            if let Some(k) = active {
                let step = match (k, app.constrain_first.is_some() || app.dim_first_point.is_some()) {
                    (ConstraintKind::Length, _) if app.dim_place.is_some() => "Move to pick horizontal, vertical or aligned, then click",
                    (ConstraintKind::Length, _) if app.dim_first_seg.is_some() => "Click a point for its distance to this line, or empty space for its length",
                    (ConstraintKind::Length, false) => "Click an edge, line, point or midpoint",
                    (ConstraintKind::Length, true) => "Click a second point, or a line",
                    (ConstraintKind::Horizontal | ConstraintKind::Vertical, _) => "Click an edge or line",
                    (ConstraintKind::Midpoint, _) if app.dim_first_point.is_some() => "Now click the line it goes to the middle of",
                    (ConstraintKind::Midpoint, _) if app.dim_first_seg.is_some() => "Now click the line to centre it on",
                    (ConstraintKind::Midpoint, _) => "Click the line (or point) to move",
                    (_, true) => "Now click the second edge",
                    _ => "Click the first edge",
                };
                ui.add_space(2.0);
                ui.label(RichText::new(format!("  {step}")).size(12.5).color(style::ACCENT));
                ui.label(RichText::new("  Esc cancels").monospace().size(10.0).color(style::MUTED));
            }
        });
    });
}

/// The Draw tool as its row is set: construction lines from the pen are the Construct tool.
pub fn draw_tool(app: &ToileApp) -> Tool {
    // folded construction is drawn like a folded piece (it closes on the fold, as one shape)
    if app.draw_construct && app.draw_mode == DrawMode::Pen && !app.draw_fold {
        Tool::Construct
    } else {
        Tool::Draw
    }
}

pub fn set_tool(app: &mut ToileApp, t: Tool) {
    app.tool = t;
    app.constrain_first = None;
    app.construct_from = None;
    app.construct_fold = None;
    app.dim_first_point = None;
    app.dim_first_seg = None;
    app.dim_place = None;
    app.dim_hover = None;
    app.snap_hover = None;
    if t != Tool::Measure {
        app.measure = None;
        app.measure_seg = None;
        app.measure_hover = None;
    }
    app.sew_first = None;
    app.sketch = None;
    app.pen_press = None;
    app.rect_start = None;
    // a line or edge (or point) already selected counts as the constraint's first pick
    if let Tool::Constrain(k) = t {
        let seg = match (app.sel_line, app.sel.piece, app.sel.edge) {
            (Some(l), ..) if app.pat.line(l).is_some() => Some((l, 0)),
            (None, Some(p), Some(e)) if app.pat.piece(p).map_or(false, |pc| e < pc.n()) => Some((p, e)),
            _ => None,
        };
        let point = match (app.sel.piece, app.sel.corner) {
            (Some(p), Some(c)) if seg.is_none() && app.pat.piece(p).map_or(false, |pc| c < pc.n()) => Some((p, c)),
            _ => None,
        };
        match k {
            ConstraintKind::Horizontal | ConstraintKind::Vertical => {
                if let Some(s) = seg {
                    app.add_constraint(k, s, s);
                }
            }
            ConstraintKind::Length | ConstraintKind::Midpoint => {
                app.dim_first_seg = seg;
                app.dim_first_point = point;
            }
            _ => app.constrain_first = seg,
        }
    }
}

fn local(r: &egui::Response, o: Pos2, p: Pos2) -> [f64; 2] {
    let _ = r;
    [(p.x - o.x) as f64, (p.y - o.y) as f64]
}

/// Constraint badges: (constraint id, number, kind, screen position), two per constraint.
pub fn constraint_badges(app: &ToileApp, o: Pos2) -> Vec<(u32, usize, ConstraintKind, Pos2)> {
    let mut out = Vec::new();
    for (k, c) in app.pat.constraints.iter().enumerate() {
        if c.kind.is_dimension() {
            continue;
        }
        if c.kind == ConstraintKind::Midpoint {
            // one badge, just beside the point
            if let Some(q) = app.pat.point_pos(c.a) {
                out.push((c.id, k + 1, c.kind, crate::construct_ui::scr(app, o, q) + vec2(11.0, -11.0)));
            }
            continue;
        }
        let sides: Vec<(usize, (u32, usize))> = if c.kind.single() { vec![(2, c.a)] } else { vec![(0, c.a), (1, c.b)] };
        for (side, e) in sides {
            // sit a little to the side of the segment, away from the seam disc in the middle
            let t = match side {
                0 => 0.28,
                1 => 0.72,
                _ => 0.38,
            };
            let (m, a, b, ccw) = if let Some(p) = app.pat.piece(e.0) {
                if e.1 >= p.n() {
                    continue;
                }
                let lay = p.layout;
                let at = |t: f64| {
                    let q = p.edge_at(e.1, t);
                    [q[0] + lay[0], q[1] + lay[1]]
                };
                (at(t), at((t - 0.02f64).max(0.0)), at((t + 0.02f64).min(1.0)), if poly_area(&p.outline(8)) > 0.0 { 1.0 } else { -1.0 })
            } else {
                let (Some(pa), Some(pb)) = (app.pat.point_pos((e.0, 0)), app.pat.point_pos((e.0, 1))) else { continue };
                let at = |t: f64| [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
                (at(t), pa, pb, 1.0)
            };
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-9);
            let off = 11.0 / app.table.scale;
            let q = [m[0] - dy / l * ccw * off, m[1] + dx / l * ccw * off];
            out.push((c.id, k + 1, c.kind, crate::construct_ui::scr(app, o, q)));
        }
    }
    out
}

fn badge_at(app: &ToileApp, o: Pos2, p: Pos2) -> Option<u32> {
    constraint_badges(app, o).into_iter().find(|b| (b.3 - p).length() < 9.0).map(|b| b.0)
}

/// Screen-space resize handles around the selection: (position, index 0..8 clockwise from top-left).
pub fn resize_handles(app: &ToileApp, o: Pos2) -> Option<([f64; 4], Vec<Pos2>)> {
    if app.tool != Tool::Edit || app.picked.is_empty() {
        return None;
    }
    let bb = app.pat.bbox_of(&app.picked)?;
    let v = &app.table;
    let sx = |x: f64| o.x + (v.off[0] + x * v.scale) as f32;
    let sy = |y: f64| o.y + (v.off[1] - y * v.scale) as f32;
    // well clear of the outline, so the piece's own points stay easy to grab
    let pad = 24.0;
    let (l, r, t, b) = (sx(bb[0]) - pad, sx(bb[2]) + pad, sy(bb[3]) - pad, sy(bb[1]) + pad);
    let (mx, my) = ((l + r) / 2.0, (t + b) / 2.0);
    Some((bb, vec![pos2(l, t), pos2(mx, t), pos2(r, t), pos2(r, my), pos2(r, b), pos2(mx, b), pos2(l, b), pos2(l, my)]))
}

fn handle_at(app: &ToileApp, o: Pos2, p: Pos2) -> Option<usize> {
    let (_, hs) = resize_handles(app, o)?;
    hs.iter().position(|h| (*h - p).length() < 8.0)
}

/// Table-space handle position for a bbox (same order as `resize_handles`).
fn handle_point(bb: [f64; 4], h: usize) -> [f64; 2] {
    let (mx, my) = ((bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0);
    [[bb[0], bb[3]], [mx, bb[3]], [bb[2], bb[3]], [bb[2], my], [bb[2], bb[1]], [mx, bb[1]], [bb[0], bb[1]], [bb[0], my]][h % 8]
}

fn interact(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    let edit = app.tool == Tool::Edit;
    // hover feedback
    if app.tdrag.is_none() && app.tool != Tool::Draw {
        if let Some(hp) = resp.hover_pos() {
            let h = app.table.hit(&app.pat, app.sel.piece, edit, local(resp, o, hp));
            app.hover_edge = match h {
                Some(Hit::Edge { piece, i, .. }) => Some((piece, i)),
                _ => None,
            };
            let icon = match (handle_at(app, o, hp), h) {
                (Some(k), _) => {
                    if k % 4 == 0 {
                        egui::CursorIcon::ResizeNwSe
                    } else if k % 4 == 2 {
                        egui::CursorIcon::ResizeNeSw
                    } else if k % 4 == 1 {
                        egui::CursorIcon::ResizeVertical
                    } else {
                        egui::CursorIcon::ResizeHorizontal
                    }
                }
                (_, Some(Hit::Corner { .. })) | (_, Some(Hit::Ctrl { .. })) => egui::CursorIcon::Grab,
                (_, Some(Hit::Edge { .. })) if !edit => egui::CursorIcon::Crosshair,
                (_, Some(Hit::Edge { .. })) => egui::CursorIcon::PointingHand,
                (_, Some(Hit::Piece { .. })) if edit => egui::CursorIcon::Move,
                _ => egui::CursorIcon::Default,
            };
            ui.ctx().set_cursor_icon(icon);
        } else {
            app.hover_edge = None;
        }
    }
    // zoom
    if resp.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = (scroll as f64 * 0.0018).exp() * zoom as f64;
        if (f - 1.0).abs() > 1e-4 {
            if let Some(hp) = resp.hover_pos() {
                app.table.zoom_at(local(resp, o, hp), f);
            }
        }
    }
    if app.tool == Tool::Draw {
        draw_interact(app, ui, resp, o);
        return;
    }
    if matches!(app.tool, Tool::Construct | Tool::Measure | Tool::Constrain(ConstraintKind::Length | ConstraintKind::Midpoint)) {
        // right/middle-drag still pans
        if resp.drag_started() && ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down()) {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(o);
            app.tdrag = Some(TableDrag::Pan { start: origin, off: app.table.off });
        }
        if let Some(TableDrag::Pan { start, off }) = app.tdrag.clone() {
            if let Some(pp) = resp.interact_pointer_pos() {
                app.table.off = [off[0] + (pp.x - start.x) as f64, off[1] + (pp.y - start.y) as f64];
            }
            if resp.drag_stopped() {
                app.tdrag = None;
            }
            return;
        }
        match app.tool {
            Tool::Construct => crate::construct_ui::interact_construct(app, ui, resp, o),
            Tool::Measure => crate::construct_ui::interact_measure(app, ui, resp, o),
            Tool::Constrain(ConstraintKind::Midpoint) => crate::construct_ui::interact_midpoint(app, ui, resp, o),
            _ => crate::construct_ui::interact_dimension(app, ui, resp, o),
        }
        return;
    }
    if edit && crate::construct_ui::interact_edit_extras(app, ui, resp, o) {
        return;
    }
    let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
    // right-click: remember what is under the pointer for the context menu
    if resp.secondary_clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            app.ctx_hit = app.table.hit(&app.pat, app.sel.piece, false, local(resp, o, pp));
            if let Some(Hit::Edge { piece, .. } | Hit::Piece { piece } | Hit::Corner { piece, .. } | Hit::Ctrl { piece, .. }) = app.ctx_hit {
                if !app.picked.contains(&piece) {
                    let h = app.ctx_hit;
                    select_hit(app, h);
                }
            }
        }
    }
    // right-click inside a hole: its menu offers to delete it
    if resp.secondary_clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            match hole_at(app, o, pp) {
                Some((pid, k, _)) => {
                    app.sel.piece = Some(pid);
                    app.sel_hole = Some((pid, k));
                }
                None => app.sel_hole = None,
            }
        }
    }
    resp.context_menu(|ui| context_menu(app, ui));
    // double click: add a point on an edge
    if resp.double_clicked() && edit {
        if let Some(pp) = resp.interact_pointer_pos() {
            let hit = app.table.hit(&app.pat, app.sel.piece, false, local(resp, o, pp));
            // double-click inside a piece: rename it
            if let Some(Hit::Piece { piece }) = hit {
                if let Some(p) = app.pat.piece(piece) {
                    app.piece_rename = Some((piece, p.name.clone(), true, pp));
                    app.rename_edge = None;
                }
            }
            if let Some(Hit::Edge { piece, i, t }) = hit {
                let before = (app.pat.clone(), app.m);
                if let Some((k, lost)) = app.pat.insert_corner_linked(piece, i, t, true) {
                    app.history.push(before);
                    app.sel = Selection { piece: Some(piece), corner: Some(k), ..Default::default() };
                    app.picked = vec![piece];
                    if lost > 0 {
                        app.toast("The seam on that edge was unpicked. Sew the two halves again if needed.");
                    }
                    app.resim_now();
                }
            }
        }
        return;
    }
    // clicks (no drag)
    if resp.clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            if let Some(cid) = badge_at(app, o, pp) {
                app.sel_constraint = if app.sel_constraint == Some(cid) { None } else { Some(cid) };
                app.sel.seam = None;
                app.sel.corner = None;
                return;
            }
            app.sel_constraint = None;
            let h = app.table.hit(&app.pat, app.sel.piece, edit, local(resp, o, pp));
            if let Tool::Constrain(kind) = app.tool {
                // construction lines first, then piece edges
                let seg = crate::construct_ui::line_hit(app, o, pp).map(|l| (l, 0)).or(match h {
                    Some(Hit::Edge { piece, i, .. }) => Some((piece, i)),
                    _ => None,
                });
                if let Some(sg) = seg {
                    if kind.single() {
                        app.add_constraint(kind, sg, sg);
                    } else {
                        match app.constrain_first.take() {
                            None => app.constrain_first = Some(sg),
                            // an angle asks for its value first (it opens at the current one)
                            Some(a) if kind == ConstraintKind::Angle => {
                                if a == sg {
                                    app.constrain_first = Some(a);
                                } else if let Some((ang, _)) = app.pat.seg_angle(a, sg) {
                                    app.dim_entry = Some(crate::app::DimEntry { kind, a, b: sg, editing: None, text: format!("{:.1}", ang.abs().to_degrees()), at: pp, focus: true, pick: 0 });
                                }
                            }
                            Some(a) => app.add_constraint(kind, a, sg),
                        }
                    }
                }
            } else if app.tool == Tool::Sew {
                match h {
                    Some(Hit::Edge { piece, i, .. }) => match app.sew_first.take() {
                        None => app.sew_first = Some((piece, i)),
                        Some(a) => app.add_seam(a, (piece, i)),
                    },
                    None => app.sel.seam = None,
                    _ => {}
                }
            } else if shift && edit && matches!(h, Some(Hit::Corner { .. }) | Some(Hit::Edge { .. })) {
                // Shift-click points (or an edge, for both its ends) to pick several, on any pieces
                let pts: Vec<(u32, usize)> = match h {
                    Some(Hit::Corner { piece, i }) => vec![(piece, i)],
                    Some(Hit::Edge { piece, i, .. }) => app.pat.seg_ends((piece, i)).map(|e| e.to_vec()).unwrap_or_default(),
                    _ => vec![],
                };
                if app.sel_pts.is_empty() {
                    if let (Some(pid), Some(c)) = (app.sel.piece, app.sel.corner) {
                        app.sel_pts.push((pid, c));
                    }
                }
                let all_in = pts.iter().all(|p| app.sel_pts.contains(p));
                for p in pts {
                    if all_in {
                        app.sel_pts.retain(|q| *q != p);
                    } else if !app.sel_pts.contains(&p) {
                        app.sel_pts.push(p);
                    }
                }
                if let Some(&(pid, _)) = app.sel_pts.last() {
                    app.sel.piece = Some(pid);
                }
                app.sel.corner = None;
                app.sel.edge = None;
            } else if shift {
                if let Some(Hit::Piece { piece } | Hit::Edge { piece, .. } | Hit::Corner { piece, .. }) = h {
                    if let Some(k) = app.picked.iter().position(|&id| id == piece) {
                        app.picked.remove(k);
                        if app.sel.piece == Some(piece) {
                            app.sel = Selection { piece: app.picked.last().copied(), ..Default::default() };
                        }
                    } else {
                        app.picked.push(piece);
                        app.sel = Selection { piece: Some(piece), ..Default::default() };
                    }
                }
            } else {
                select_hit(app, h);
            }
        }
    }
    // holes: grab a hole's point to reshape it, or the inside of a hole to move it; a click
    // inside one selects it (Delete removes it)
    if edit && !alt && !ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down()) {
        let at = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()) } else if resp.clicked() { resp.interact_pointer_pos() } else { None };
        if let Some(at) = at {
            if let Some((pid, k, corner)) = hole_at(app, o, at) {
                app.select_only(Some(pid));
                app.sel_hole = Some((pid, k));
                if resp.drag_started() {
                    app.checkpoint();
                    let orig = app.pat.piece(pid).unwrap().holes[k].clone();
                    app.drag_anchor = Some((at, app.table.to_table(local(resp, o, at))));
                    app.tdrag = Some(TableDrag::Hole { pid, k, corner, orig, start: app.table.to_table(local(resp, o, at)) });
                }
                return;
            }
        }
    }
    if let Some(TableDrag::Hole { pid, k, corner, orig, start }) = app.tdrag.clone() {
        if let Some(pp) = resp.interact_pointer_pos() {
            let q = app.table.to_table(local(resp, o, pp));
            let (fine, coarse) = app.units.snap_steps();
            let step = if shift { coarse } else { fine };
            let d = [((q[0] - start[0]) / step).round() * step, ((q[1] - start[1]) / step).round() * step];
            if let Some(h) = app.pat.piece_mut(pid).and_then(|p| p.holes.get_mut(k)) {
                *h = match corner {
                    None => orig.translated(d),
                    Some(i) => {
                        let mut h2 = orig.clone();
                        let n = h2.n();
                        h2.corners[i] = [orig.corners[i][0] + d[0], orig.corners[i][1] + d[1]];
                        // the curves on either side follow halfway
                        for e in [(i + n - 1) % n, i] {
                            if let Some(c) = h2.ctrls[e].as_mut() {
                                c[0] += d[0] / 2.0;
                                c[1] += d[1] / 2.0;
                            }
                        }
                        h2
                    }
                };
            }
            app.foot = format!("hole {} by {}, {}", if corner.is_some() { "point" } else { "moved" }, app.units.num(d[0]), app.units.len(d[1]));
        }
        if resp.drag_stopped() {
            app.tdrag = None;
            // it must still cover part of the piece (it may run off an edge) and miss other holes
            let res = match app.pat.piece(pid).and_then(|p| p.holes.get(k)) {
                Some(h) => app.pat.hole_ok(pid, h, Some(k)),
                None => Err("That hole no longer exists."),
            };
            let ok = res.is_ok();
            if !ok {
                if let Some(h) = app.pat.piece_mut(pid).and_then(|p| p.holes.get_mut(k)) {
                    *h = orig;
                }
                app.toast(res.err().unwrap_or_default());
            }
            app.resim_soon();
        }
        return;
    }
    // drags
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(o);
        // everything during the drag is measured from here, so a panel or layout shift mid-drag
        // can't make the dragged geometry jump
        app.drag_anchor = Some((origin, app.table.to_table(local(resp, o, origin))));
        let secondary = ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down());
        let handle = if secondary { None } else { handle_at(app, o, origin) };
        let h = if secondary || handle.is_some() { None } else { app.table.hit(&app.pat, app.sel.piece, edit, local(resp, o, origin)) };
        app.tdrag = Some(if secondary {
            TableDrag::Pan { start: origin, off: app.table.off }
        } else if let (Some(k), Some(bb)) = (handle, app.pat.bbox_of(&app.picked)) {
            app.checkpoint();
            let originals = app.pat.pieces.iter().filter(|p| app.picked.contains(&p.id)).cloned().collect();
            TableDrag::Resize { handle: k, bb, originals }
        } else {
            let hit_pts: Vec<(u32, usize)> = match h {
                Some(Hit::Corner { piece, i }) => vec![(piece, i)],
                Some(Hit::Edge { piece, i, .. }) => app.pat.seg_ends((piece, i)).map(|e| e.to_vec()).unwrap_or_default(),
                _ => vec![],
            };
            let in_multi = app.sel_pts.len() > 1 && !hit_pts.is_empty() && hit_pts.iter().all(|p| app.sel_pts.contains(p));
            match (edit, h) {
                (true, Some(Hit::Corner { .. }) | Some(Hit::Edge { .. })) if !alt && in_multi => {
                    // move every selected point together, whichever pieces they're on
                    app.checkpoint();
                    let pts = app.sel_pts.clone();
                    points_drag(app, &pts, true)
                }
                (true, Some(Hit::Corner { piece, i })) => {
                    app.checkpoint();
                    select_hit(app, h);
                    points_drag(app, &[(piece, i)], true)
                }
                (true, Some(Hit::Ctrl { piece, i })) => {
                    app.checkpoint();
                    ctrl_drag(app, piece, i, false)
                }
                (true, Some(Hit::Edge { piece, i, .. })) if alt => {
                    // Alt-drag an edge: bend it so the curve passes through the pointer
                    app.checkpoint();
                    select_hit(app, h);
                    if let Some(p) = app.pat.piece_mut(piece) {
                        if p.ctrls[i].is_none() {
                            let (a, b) = (p.corners[i], p.corners[p.next(i)]);
                            p.ctrls[i] = Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
                        }
                    }
                    ctrl_drag(app, piece, i, true)
                }
                (true, Some(Hit::Edge { piece, i, .. })) if !shift => {
                    // drag an edge: both its corners (and its curve) move with the pointer; the
                    // mirror partner follows with Mirror edits on
                    app.checkpoint();
                    select_hit(app, h);
                    let ends = hit_pts.clone();
                    app.sel.piece = Some(piece);
                    app.sel.edge = Some(i);
                    points_drag(app, &ends, true)
                }
                (true, Some(Hit::Edge { piece, .. })) | (true, Some(Hit::Piece { piece })) => {
                    app.checkpoint();
                    app.sel_pts.clear();
                    if !app.picked.contains(&piece) {
                        if shift {
                            app.picked.push(piece);
                        } else {
                            select_hit(app, h);
                        }
                    }
                    app.sel.piece = Some(piece);
                    let items = app.pat.pieces.iter().filter(|p| app.picked.contains(&p.id)).map(|p| (p.id, p.layout)).collect();
                    TableDrag::Move { start: origin, items }
                }
                _ if alt && edit => TableDrag::BoxPoints { start: origin, add: shift },
                _ => TableDrag::Box { start: origin, add: shift },
            }
        });
    }
    if resp.drag_started() && matches!(app.tdrag, Some(TableDrag::Points { .. } | TableDrag::Ctrl { .. })) {
        // a drag may not undo a constraint (a dimension keeps its length, Fusion-style): note how
        // well they're met now, and only accept moves that keep them so
        app.drag_r0 = app.pat.residual();
        app.drag_ok = [0.0, 0.0];
    }
    let (anchor_s, anchor_t) = app.drag_anchor.unwrap_or((o, app.table.to_table([0.0, 0.0])));
    let sc = app.table.scale;
    // table point under the pointer, from the drag start and how far the mouse has moved
    let ptab = move |pp: Pos2| [anchor_t[0] + (pp.x - anchor_s.x) as f64 / sc, anchor_t[1] - (pp.y - anchor_s.y) as f64 / sc];
    if let Some(d) = app.tdrag.take() {
        if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
            let (fine, coarse) = app.units.snap_steps();
            let snap = if shift { coarse } else { fine };
            let sn = |v: f64| (v / snap).round() * snap;
            match &d {
                TableDrag::Rotate { .. } | TableDrag::LineEnd { .. } | TableDrag::Hole { .. } => {}
                TableDrag::BoxPoints { .. } => {
                    app.foot = "Alt box: picks the corners inside it · Shift adds".into();
                }
                TableDrag::Points { items, ctrls, lock } => {
                    let q = ptab(pp);
                    let dx = if lock[0] { 0.0 } else { sn(q[0] - anchor_t[0]) };
                    let dy = if lock[1] { 0.0 } else { sn(q[1] - anchor_t[1]) };
                    let apply = |app: &mut ToileApp, dx: f64, dy: f64| -> f64 {
                        for (r, p0, s) in items {
                            app.pat.set_point(*r, [p0[0] + dx * s[0], p0[1] + dy * s[1]]);
                        }
                        for (pid, e, c0, f) in ctrls {
                            if let Some(p) = app.pat.piece_mut(*pid) {
                                if *e < p.n() {
                                    p.ctrls[*e] = Some([c0[0] + dx * f[0], c0[1] + dy * f[1]]);
                                }
                            }
                        }
                        let locked: Vec<(u32, usize)> = items.iter().map(|x| x.0).collect();
                        app.pat.solve_constraints(&locked)
                    };
                    let (dx, dy) = if app.pat.constraints.is_empty() {
                        apply(app, dx, dy);
                        (dx, dy)
                    } else {
                        // constraints hold: try the move, else slide along just one axis, else
                        // stay where the last allowed move left it
                        let base = app.pat.clone();
                        let last = app.drag_ok;
                        let mut done = None;
                        for (k, (tx, ty)) in [(dx, dy), (dx, last[1]), (last[0], dy)].into_iter().enumerate() {
                            if k > 0 {
                                app.pat = base.clone();
                            }
                            if apply(app, tx, ty) <= app.drag_r0 + 0.02 {
                                done = Some((tx, ty));
                                break;
                            }
                        }
                        match done {
                            Some(d) => {
                                app.drag_ok = [d.0, d.1];
                                d
                            }
                            None => {
                                app.pat = base;
                                (last[0], last[1])
                            }
                        }
                    };
                    let direct: Vec<&((u32, usize), [f64; 2], [f64; 2])> = items.iter().filter(|x| x.2 == [1.0, 1.0]).collect();
                    let along = match lock {
                        [true, false] => "   ·   on the middle line: moves up and down only",
                        [false, true] => "   ·   on the middle line: moves sideways only",
                        [true, true] => "   ·   held by its symmetry",
                        _ => "",
                    };
                    app.foot = match direct.as_slice() {
                        [one] => {
                            let ((pid, c), _, _) = **one;
                            let u = app.units;
                            match app.pat.piece(pid).filter(|p| c < p.n()) {
                                Some(p) => {
                                    let (n, q) = (p.n(), p.corners[c]);
                                    let pe = (c + n - 1) % n;
                                    format!("point {}, {}   ·   {} {}   ·   {} {}{along}", u.num(q[0]), u.len(q[1]), p.edge_names[pe], u.len(p.edge_len(pe)), p.edge_names[c], u.len(p.edge_len(c)))
                                }
                                None => String::new(),
                            }
                        }
                        _ => format!("{} points by {}, {}{along}", direct.len(), app.units.num(dx), app.units.len(dy)),
                    };
                }
                TableDrag::Pan { start, off } => {
                    app.table.off = [off[0] + (pp.x - start.x) as f64, off[1] + (pp.y - start.y) as f64];
                }
                TableDrag::Move { start, items } => {
                    let sc = app.table.scale;
                    let (dx, dy) = (sn((pp.x - start.x) as f64 / sc), sn(-(pp.y - start.y) as f64 / sc));
                    for (id, l) in items {
                        if let Some(p) = app.pat.piece_mut(*id) {
                            p.layout = [l[0] + dx, l[1] + dy];
                        }
                    }
                    // constraints that tie these pieces to others (a line centred on another,
                    // a distance across pieces) pull the others along
                    if app.pat.constraints.iter().any(|c| matches!(c.kind, ConstraintKind::Midpoint | ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY | ConstraintKind::PointLine)) {
                        let locked: Vec<(u32, usize)> = items.iter().flat_map(|(id, _)| (0..app.pat.piece(*id).map_or(0, |p| p.n())).map(move |k| (*id, k))).collect();
                        app.pat.solve_constraints(&locked);
                    }
                    app.foot = format!("moving {} piece{} by {}, {}", items.len(), if items.len() == 1 { "" } else { "s" }, app.units.num(dx), app.units.len(dy));
                }
                TableDrag::Box { start, .. } => {
                    let _ = start;
                    let (a, b) = (anchor_t, ptab(pp));
                    let n = app.pat.pieces_in_rect(a, b).len();
                    app.foot = format!("box select · {n} piece{} · Shift adds to the selection", if n == 1 { "" } else { "s" });
                }
                TableDrag::Resize { handle, bb, originals } => {
                    let q = ptab(pp);
                    let hp = handle_point(*bb, *handle);
                    let an = handle_point(*bb, handle + 4);
                    let fx = |q: f64| if (hp[0] - an[0]).abs() > 1e-6 { ((q - an[0]) / (hp[0] - an[0])).max(0.15) } else { 1.0 };
                    let fy = |q: f64| if (hp[1] - an[1]).abs() > 1e-6 { ((q - an[1]) / (hp[1] - an[1])).max(0.15) } else { 1.0 };
                    let (mut sx, mut sy) = (fx(q[0]), fy(q[1]));
                    let (w0, h0) = (bb[2] - bb[0], bb[3] - bb[1]);
                    // snap the resulting size to the fine step (coarse with Shift held on edge handles)
                    let step = if shift && handle % 2 == 1 { coarse } else { fine };
                    sx = ((w0 * sx / step).round() * step / w0).max(0.15);
                    sy = ((h0 * sy / step).round() * step / h0).max(0.15);
                    if shift {
                        // uniform: corners follow the larger change, edges drive both axes
                        let u = match handle % 4 {
                            1 => sy,
                            3 => sx,
                            _ => {
                                if (sx - 1.0).abs() > (sy - 1.0).abs() {
                                    sx
                                } else {
                                    sy
                                }
                            }
                        };
                        sx = u;
                        sy = u;
                    }
                    app.pat.scale_pieces(originals, an, sx, sy);
                    // pieces tied to these by constraints follow as you scale
                    if !app.pat.constraints.is_empty() {
                        let locked: Vec<(u32, usize)> = originals.iter().flat_map(|p| (0..p.n()).map(move |k| (p.id, k))).collect();
                        app.pat.solve_constraints(&locked);
                    }
                    app.foot = format!("{} × {}  ({:+.0}% × {:+.0}%)   ·   Shift keeps proportions", app.units.num(w0 * sx), app.units.len(h0 * sy), (sx - 1.0) * 100.0, (sy - 1.0) * 100.0);
                }
                TableDrag::Ctrl { pid, i, imgs, ax, bend } => {
                    let (pid, i, bend) = (*pid, *i, *bend);
                    let before = if app.pat.constraints.is_empty() { None } else { Some(app.pat.clone()) };
                    let u = app.units;
                    let pt = ptab(pp);
                    if let Some(p) = app.pat.piece_mut(pid) {
                        let l = [pt[0] - p.layout[0], pt[1] - p.layout[1]];
                        let mut q = [sn(l[0]), sn(l[1])];
                        if bend {
                            // the quadratic's midpoint is (a + 2c + b) / 4: put it under the pointer
                            let (a, b) = (p.corners[i], p.corners[p.next(i)]);
                            q = [2.0 * l[0] - (a[0] + b[0]) / 2.0, 2.0 * l[1] - (a[1] + b[1]) / 2.0];
                        }
                        // an edge that is its own mirror image keeps its handle on that axis
                        for (j, s) in imgs.iter() {
                            if *j == i {
                                if s[0] < 0.0 {
                                    q[0] = ax[0].unwrap_or(q[0]);
                                }
                                if s[1] < 0.0 {
                                    q[1] = ax[1].unwrap_or(q[1]);
                                }
                            }
                        }
                        p.ctrls[i] = Some(q);
                        for (j, s) in imgs.iter() {
                            if *j != i && *j < p.n() {
                                p.ctrls[*j] = Some(toile_core::Piece::reflect(q, *s, *ax));
                            }
                        }
                        app.foot = format!("curve {}   ·   {} {}", if bend { "bend" } else { "handle" }, p.edge_names[i], u.len(p.edge_len(i)));
                    }
                    // keep constraints satisfied while dragging, with the dragged geometry fixed; a
                    // dimensioned edge keeps its length (its ends give way), or the bend is refused
                    if !app.pat.constraints.is_empty() {
                        let n = app.pat.piece(pid).map_or(0, |p| p.n()).max(1);
                        let mut locked = vec![(pid, i), (pid, (i + 1) % n)];
                        for (j, _) in imgs.iter() {
                            locked.push((pid, *j));
                            locked.push((pid, (j + 1) % n));
                        }
                        let bent = app.pat.clone();
                        if app.pat.solve_constraints(&locked) > app.drag_r0 + 0.02 {
                            app.pat = bent.clone();
                            if app.pat.solve_constraints(&[]) > app.drag_r0 + 0.02 {
                                if let Some(b) = before {
                                    app.pat = b;
                                }
                            }
                        }
                    }
                }
            }
        }
        if resp.drag_stopped() {
            match d {
                TableDrag::Ctrl { .. } | TableDrag::Points { .. } => app.resim_soon(),
                TableDrag::BoxPoints { add, .. } => {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let (a, b) = (anchor_t, ptab(pp));
                        let (x0, x1, y0, y1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
                        if !add {
                            app.sel_pts.clear();
                        }
                        for p in &app.pat.pieces {
                            for (i, c) in p.corners.iter().enumerate() {
                                let q = [c[0] + p.layout[0], c[1] + p.layout[1]];
                                if q[0] >= x0 && q[0] <= x1 && q[1] >= y0 && q[1] <= y1 && !app.sel_pts.contains(&(p.id, i)) {
                                    app.sel_pts.push((p.id, i));
                                }
                            }
                        }
                        app.sel.corner = None;
                        app.sel.edge = None;
                        if let Some(&(pid, _)) = app.sel_pts.last() {
                            app.sel.piece = Some(pid);
                        }
                        if !app.sel_pts.is_empty() {
                            let n = app.sel_pts.len();
                            app.toast(format!("{n} point{} picked: drag any of them to move them together, Delete removes them.", if n == 1 { "" } else { "s" }));
                        }
                    }
                }
                TableDrag::Resize { originals, .. } => {
                    let locked: Vec<(u32, usize)> = originals.iter().flat_map(|p| (0..p.n()).map(move |k| (p.id, k))).collect();
                    app.solve(&locked);
                    app.resim_soon();
                }
                TableDrag::Box { start, add } => {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let _ = start;
                        let (a, b) = (anchor_t, ptab(pp));
                        let ids = app.pat.pieces_in_rect(a, b);
                        if !add {
                            app.picked.clear();
                        }
                        for id in ids {
                            if !app.picked.contains(&id) {
                                app.picked.push(id);
                            }
                        }
                        app.sel = Selection { piece: app.picked.last().copied(), ..Default::default() };
                    }
                }
                _ => {}
            }
        } else {
            app.tdrag = Some(d);
        }
    }
}

/// Right-click menu on the table: actions for the edge, point or piece under the pointer.
fn context_menu(app: &mut ToileApp, ui: &mut egui::Ui) {
    if let Some((hp, hk)) = app.sel_hole {
        if ui.button(RichText::new("Delete hole").color(style::BAD)).clicked() {
            if app.pat.piece(hp).map_or(false, |p| hk < p.holes.len()) {
                app.checkpoint();
                app.pat.piece_mut(hp).unwrap().holes.remove(hk);
                app.sel_hole = None;
                app.resim_now();
            }
            ui.close_menu();
            return;
        }
        ui.separator();
    }
    let Some(hit) = app.ctx_hit else {
        ui.label(RichText::new("Right-click a piece or an edge").color(style::MUTED));
        if ui.button("Fit to view").clicked() {
            app.table_fitted = false;
            ui.close_menu();
        }
        return;
    };
    let pid = match hit {
        Hit::Edge { piece, .. } | Hit::Piece { piece } | Hit::Corner { piece, .. } | Hit::Ctrl { piece, .. } => piece,
    };
    let Some(p) = app.pat.piece(pid).cloned() else { return };
    ui.label(RichText::new(&p.name).strong());
    if let Hit::Edge { i, t, .. } = hit {
        ui.label(RichText::new(format!("{} · {}", p.edge_names[i], app.units.len(p.edge_len(i)))).monospace().size(11.5).color(style::MUTED));
        if ui.button(if p.ctrls[i].is_some() { "Straighten edge  (C)" } else { "Curve edge  (C)" }).clicked() {
            app.toggle_curve(pid, i);
            ui.close_menu();
        }
        if ui.button("Rename edge…").clicked() {
            let at = ui.ctx().input(|inp| inp.pointer.interact_pos()).unwrap_or(pos2(200.0, 200.0));
            app.piece_rename = Some((pid, p.edge_names[i].clone(), true, at));
            app.rename_edge = Some(i);
            ui.close_menu();
        }
        if ui.button("Add a point here").clicked() {
            let before = (app.pat.clone(), app.m);
            if let Some((k, _)) = app.pat.insert_corner_linked(pid, i, t, true) {
                app.history.push(before);
                app.sel = Selection { piece: Some(pid), corner: Some(k), ..Default::default() };
                app.resim_now();
            }
            ui.close_menu();
        }
        if ui.button("Equal length to another edge…").clicked() {
            set_tool(app, Tool::Constrain(ConstraintKind::Equal));
            app.constrain_first = Some((pid, i));
            ui.close_menu();
        }
        if ui.button("Right angle to another edge…").clicked() {
            set_tool(app, Tool::Constrain(ConstraintKind::Perpendicular));
            app.constrain_first = Some((pid, i));
            ui.close_menu();
        }
        if p.ctrls[i].is_none() && ui.button("Parallel to another edge…").clicked() {
            set_tool(app, Tool::Constrain(ConstraintKind::Parallel));
            app.constrain_first = Some((pid, i));
            ui.close_menu();
        }
        if p.ctrls[i].is_none() {
            if ui.button("Make horizontal").clicked() {
                app.add_constraint(ConstraintKind::Horizontal, (pid, i), (pid, i));
                ui.close_menu();
            }
            if ui.button("Make vertical").clicked() {
                app.add_constraint(ConstraintKind::Vertical, (pid, i), (pid, i));
                ui.close_menu();
            }
        }
        if let Some(k) = app.pat.seam_on(pid, i) {
            if ui.button(format!("Unpick seam {}", k + 1)).clicked() {
                app.sel.seam = Some(app.pat.seams[k].id);
                app.sel.corner = None;
                app.delete_selection();
                ui.close_menu();
            }
        }
        ui.separator();
    }
    if let Hit::Corner { i, .. } = hit {
        if ui.button("Delete point").clicked() {
            app.sel = Selection { piece: Some(pid), corner: Some(i), ..Default::default() };
            app.sel_constraint = None;
            app.delete_selection();
            ui.close_menu();
        }
        ui.separator();
    }
    if p.sym[0] {
        if ui.add(IconButton::new(Icon::Mirror).label("Break left–right symmetry")).clicked() {
            app.break_symmetry(pid, 0);
            ui.close_menu();
        }
    } else {
        if ui.add(IconButton::new(Icon::MirrorLeft).label("Make symmetric from the left half")).on_hover_text("Rebuild the right half as a mirror image of the left half").clicked() {
            app.make_symmetric(pid, false);
            ui.close_menu();
        }
        if ui.add(IconButton::new(Icon::MirrorRight).label("Make symmetric from the right half")).on_hover_text("Rebuild the left half as a mirror image of the right half").clicked() {
            app.make_symmetric(pid, true);
            ui.close_menu();
        }
    }
    if p.sym[1] {
        if ui.add(IconButton::new(Icon::MirrorUd).label("Break top–bottom symmetry")).clicked() {
            app.break_symmetry(pid, 1);
            ui.close_menu();
        }
    } else {
        if ui.add(IconButton::new(Icon::MirrorTop).label("Make symmetric from the top half")).on_hover_text("Rebuild the bottom half as a mirror image of the top half").clicked() {
            app.make_symmetric_any(pid, true, true);
            ui.close_menu();
        }
        if ui.add(IconButton::new(Icon::MirrorBottom).label("Make symmetric from the bottom half")).on_hover_text("Rebuild the top half as a mirror image of the bottom half").clicked() {
            app.make_symmetric_any(pid, true, false);
            ui.close_menu();
        }
    }
    if ui.button(format!("Duplicate as {} (mirrored pair)", p.side.flip().label())).clicked() {
        app.checkpoint();
        if let Some(id) = app.pat.duplicate_opposite(pid) {
            app.select_only(Some(id));
            app.resim_now();
        }
        ui.close_menu();
    }
    if p.twin.is_some() {
        if ui.button("Unpair from its mirror twin").clicked() {
            app.unpair(pid);
            ui.close_menu();
        }
    } else {
        if ui.button("Duplicate as left (mirrored pair)").clicked() {
            app.duplicate_mirrored(pid, true);
            ui.close_menu();
        }
        if ui.button("Duplicate as right (mirrored pair)").clicked() {
            app.duplicate_mirrored(pid, false);
            ui.close_menu();
        }
    }
    if ui.button(RichText::new("Delete piece").color(style::BAD)).clicked() {
        app.select_only(Some(pid));
        app.sel_constraint = None;
        app.delete_selection();
        ui.close_menu();
    }
}

/// Start moving `pts` together. With `mirror`, on pieces that keep a symmetry their mirror
/// images move the mirrored way, and a move that would break the symmetry (a point on an axis,
/// or a point dragged together with its own image) is held to slide along the axis.
fn points_drag(app: &ToileApp, pts: &[(u32, usize)], mirror: bool) -> TableDrag {
    let mut items: Vec<((u32, usize), [f64; 2], [f64; 2])> = pts.iter().filter_map(|&r| app.pat.point_pos(r).map(|q| (r, q, [1.0, 1.0]))).collect();
    let mut lock = [false, false];
    if mirror {
        for &(pid, c) in pts {
            let Some(p) = app.pat.piece(pid).filter(|p| c < p.n()) else { continue };
            let on = p.on_axes(c);
            lock[0] |= on[0];
            lock[1] |= on[1];
            for (j, s) in p.corner_images(c) {
                if pts.contains(&(pid, j)) {
                    // dragged together with its own image: only the shared direction is free
                    lock[0] |= s[0] < 0.0;
                    lock[1] |= s[1] < 0.0;
                } else if !items.iter().any(|x| x.0 == (pid, j)) {
                    if let Some(q) = app.pat.point_pos((pid, j)) {
                        items.push(((pid, j), q, s));
                    }
                }
            }
        }
    }
    // curve handles of edges whose ends move: fully when both ends move the same way (per axis),
    // halfway when only one does
    let mut ctrls = Vec::new();
    for p in &app.pat.pieces {
        for e in 0..p.n() {
            let Some(c) = p.ctrls[e] else { continue };
            let (a, b) = (items.iter().find(|x| x.0 == (p.id, e)), items.iter().find(|x| x.0 == (p.id, p.next(e))));
            match (a, b) {
                (Some(x), Some(y)) => {
                    let f = |k: usize| if x.2[k] == y.2[k] { x.2[k] } else { 0.0 };
                    ctrls.push((p.id, e, c, [f(0), f(1)]));
                }
                (Some(x), None) | (None, Some(x)) => ctrls.push((p.id, e, c, [x.2[0] * 0.5, x.2[1] * 0.5])),
                _ => {}
            }
        }
    }
    TableDrag::Points { items, ctrls, lock }
}

/// Start dragging edge `i`'s curve handle (or bending the edge, with `bend`), mirrored on a
/// symmetric piece.
fn ctrl_drag(app: &ToileApp, pid: u32, i: usize, bend: bool) -> TableDrag {
    let (imgs, ax) = match app.pat.piece(pid) {
        Some(p) => (p.edge_images(i), p.axes()),
        None => (Vec::new(), [None, None]),
    };
    TableDrag::Ctrl { pid, i, imgs, ax, bend }
}

fn select_hit(app: &mut ToileApp, h: Option<Hit>) {
    app.sel_pts.clear();
    let seam_of = |app: &ToileApp, piece: u32, i: usize| app.pat.seam_on(piece, i).map(|k| app.pat.seams[k].id);
    app.sel = match h {
        None => Selection::default(),
        Some(Hit::Corner { piece, i }) => Selection { piece: Some(piece), corner: Some(i), ..Default::default() },
        Some(Hit::Ctrl { piece, .. }) => Selection { piece: Some(piece), ..app.sel },
        Some(Hit::Edge { piece, i, .. }) => Selection { piece: Some(piece), edge: Some(i), seam: seam_of(app, piece, i), ..Default::default() },
        Some(Hit::Piece { piece }) => Selection { piece: Some(piece), ..Default::default() },
    };
    app.picked = app.sel.piece.into_iter().collect();
}

fn draw_grid(app: &ToileApp, painter: &egui::Painter, rect: egui::Rect) {
    let v = &app.table;
    let o = rect.min;
    let w0 = v.to_table([0.0, rect.height() as f64]);
    let w1 = v.to_table([rect.width() as f64, 0.0]);
    let lines = |step: f64, color: Color32| {
        if step * v.scale < 8.0 {
            return;
        }
        let mut x = (w0[0] / step).floor() * step;
        while x <= w1[0] {
            let sx = o.x + (v.off[0] + x * v.scale) as f32;
            painter.line_segment([pos2(sx, rect.top()), pos2(sx, rect.bottom())], style::stroke(1.0, color));
            x += step;
        }
        let mut y = (w0[1] / step).floor() * step;
        while y <= w1[1] {
            let sy = o.y + (v.off[1] - y * v.scale) as f32;
            painter.line_segment([pos2(rect.left(), sy), pos2(rect.right(), sy)], style::stroke(1.0, color));
            y += step;
        }
    };
    let [g1, g2, g3] = app.units.grid();
    lines(g1, style::GRID);
    lines(g2, style::GRID5);
    lines(g3, style::GRID10);
    let lab = app.units.label_step(v.scale);
    let mut x = (w0[0] / lab).ceil() * lab;
    while x <= w1[0] {
        painter.text(pos2(o.x + (v.off[0] + x * v.scale) as f32 + 3.0, rect.top() + 3.0), egui::Align2::LEFT_TOP, app.units.grid_label(x), FontId::monospace(10.0), style::RULER);
        x += lab;
    }
    let mut y = (w0[1] / lab).ceil() * lab;
    while y <= w1[1] {
        painter.text(pos2(rect.left() + 4.0, o.y + (v.off[1] - y * v.scale) as f32 - 2.0), egui::Align2::LEFT_BOTTOM, app.units.grid_label(y), FontId::monospace(10.0), style::RULER);
        y += lab;
    }
}

fn outline_screen(app: &ToileApp, p: &Piece, o: Pos2, n: usize) -> (Vec<[f64; 2]>, Vec<Pos2>) {
    let ol = p.outline(n);
    let sp = ol.iter().map(|&c| p2(app.table.to_screen(p, c), o)).collect();
    (ol, sp)
}

/// The hole under a screen point: (piece, hole, the corner grabbed if near one). Corners of the
/// selected piece's holes count first; inside a hole counts for any piece.
fn hole_at(app: &ToileApp, o: Pos2, s: Pos2) -> Option<(u32, usize, Option<usize>)> {
    let v = &app.table;
    for p in app.pat.pieces.iter().rev() {
        if app.sel.piece != Some(p.id) {
            continue;
        }
        for (k, h) in p.holes.iter().enumerate() {
            for (i, c) in h.corners.iter().enumerate() {
                if (p2(v.to_screen(p, *c), o) - s).length() < 8.0 {
                    return Some((p.id, k, Some(i)));
                }
            }
        }
    }
    let q = v.to_table([(s.x - o.x) as f64, (s.y - o.y) as f64]);
    for p in app.pat.pieces.iter().rev() {
        let l = [q[0] - p.layout[0], q[1] - p.layout[1]];
        if p.holes.is_empty() || !point_in_poly(l, &p.outline(16)) {
            continue;
        }
        for (k, h) in p.holes.iter().enumerate() {
            if h.contains(l) {
                return Some((p.id, k, None));
            }
        }
    }
    None
}

/// Thin diagonal lines across a (screen) outline, the way a back piece is marked.
fn hatch(painter: &egui::Painter, pts: &[Pos2], col: Color32) {
    if pts.len() < 3 {
        return;
    }
    let (lo, hi) = pts.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, p| (a.0.min(p.x + p.y), a.1.max(p.x + p.y)));
    let step = 9.0;
    let mut c = (lo / step).ceil() * step;
    while c < hi {
        // where the line x + y = c crosses the outline, paired up inside-outside
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (fa, fb) = (a.x + a.y - c, b.x + b.y - c);
            if (fa < 0.0) != (fb < 0.0) {
                let t = fa / (fa - fb);
                xs.push(a.x + (b.x - a.x) * t);
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pr in xs.chunks(2) {
            if let [x0, x1] = pr {
                painter.line_segment([pos2(*x0, c - x0), pos2(*x1, c - x1)], egui::Stroke::new(1.0_f32, col));
            }
        }
        c += step;
    }
}

/// With something selected, the rest of the table steps back (outlines, no handles, faded
/// constraint marks). Whether anything is selected, and whether `owner` (a piece or line) is.
pub fn focus_on(app: &ToileApp) -> bool {
    app.sel.piece.is_some() || !app.picked.is_empty() || app.sel_line.is_some()
}
pub fn in_focus(app: &ToileApp, owner: u32) -> bool {
    if app.sel.piece == Some(owner) || app.picked.contains(&owner) || app.sel_line == Some(owner) {
        return true;
    }
    // a line glued to a selected piece
    app.pat.line(owner).map_or(false, |l| l.ends.iter().any(|e| matches!(e, toile_core::pattern::Anchor::Vertex(p, _) if app.sel.piece == Some(*p) || app.picked.contains(p))))
}
/// Whether a constraint's marks show at full strength: nothing is selected, or it touches what is.
pub fn constraint_lit(app: &ToileApp, c: &toile_core::pattern::Constraint) -> bool {
    !focus_on(app) || app.sel_constraint == Some(c.id) || in_focus(app, c.a.0) || in_focus(app, c.b.0)
}

fn draw_pieces(app: &ToileApp, painter: &egui::Painter, o: Pos2) {
    let v = &app.table;
    let sel = app.sel;
    for p in &app.pat.pieces {
        let (ol, sp) = outline_screen(app, p, o, 24);
        let active = app.picked.contains(&p.id) || Some(p.id) == sel.piece;
        let dim = false;
        // construction shapes: a dashed guide outline (one solid part), no cloth, no labels
        if p.construction {
            let col = if active { style::ACCENT } else { crate::construct_ui::LINE_COLOR };
            let mut mesh = egui::epaint::Mesh::default();
            for q in &sp {
                mesh.colored_vertex(*q, col.gamma_multiply(if active { 0.10 } else { 0.05 }));
            }
            for t in ear_clip(&ol) {
                mesh.add_triangle(t[0], t[1], t[2]);
            }
            painter.add(Shape::mesh(mesh));
            let mut closed = sp.clone();
            closed.push(sp[0]);
            painter.extend(Shape::dashed_line(&closed, style::stroke(if active { 2.2 } else { 1.5 }, col), 7.0, 4.0));
            continue;
        }
        // fill
        let mut mesh = egui::epaint::Mesh::default();
        // the piece's own surface colour (or the fabric's), a little darker for back pieces
        let look = p.look.unwrap_or(app.fabric.look());
        // back pieces: clearly darker, and hatched (they lie on the table as seen from behind)
        let back = p.side == Side::Back;
        let k = if back { 0.6 } else { 1.0 };
        let a = if dim { 0.4f32 } else { 0.78f32 };
        let fill = Color32::from_rgba_premultiplied(
            (look.color[0] as f32 * k * a) as u8,
            (look.color[1] as f32 * k * a) as u8,
            (look.color[2] as f32 * k * a) as u8,
            (255.0 * a) as u8,
        );
        // the colour as it shows over the mat, to pick readable label colours
        let shown = [0, 1, 2].map(|i| look.color[i] as f32 * k * a + [26.0, 55.0, 46.0][i] * (1.0 - a));
        let light = (0.2126 * shown[0] + 0.7152 * shown[1] + 0.0722 * shown[2]) / 255.0 > 0.5;
        let (label_ink, label_muted) = if light { (style::PANEL, Color32::from_rgb(52, 62, 58)) } else { (style::INK, style::MUTED) };
        for q in &sp {
            mesh.colored_vertex(*q, fill);
        }
        for t in ear_clip(&ol) {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        painter.add(Shape::mesh(mesh));
        if back {
            hatch(painter, &sp, if light { Color32::from_rgba_premultiplied(0, 0, 0, 40) } else { Color32::from_rgba_premultiplied(255, 255, 255, 26) });
        }
        // holes: the table shows through, ringed by their stitching line and (inside) the cut.
        // A hole may run off the piece's edge (a notch): only its part on the piece shows, and
        // the piece's own lines stop where it begins.
        let allow = app.pat.print.allowance_cm;
        let show_allow = v.scale > 1.2 && allow > 0.0;
        let cut_ol = toile_core::print::offset_outline(&ol, allow);
        let mut hole_cuts: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut hole_rings: Vec<Vec<[f64; 2]>> = Vec::new();
        for (hk, hole) in p.holes.iter().enumerate() {
            let hol = hole.outline(24);
            let scr = |c: &[f64; 2]| p2(v.to_screen(p, *c), o);
            let mut hm = egui::epaint::Mesh::default();
            for part in toile_core::geom::intersection_parts(&hol, &ol) {
                let base = hm.vertices.len() as u32;
                for q in &part {
                    hm.colored_vertex(scr(q), style::MAT);
                }
                for k in 1..part.len() as u32 - 1 {
                    hm.add_triangle(base, base + k, base + k + 1);
                }
            }
            painter.add(Shape::mesh(hm));
            let on = app.sel_hole == Some((p.id, hk));
            for run in toile_core::geom::ring_runs(&hol, |q| point_in_poly(q, &ol)) {
                painter.add(Shape::line(run.iter().map(scr).collect(), style::stroke(if on { 2.2 } else { 1.3 }, if on { style::ACCENT } else { style::INK })));
            }
            let ins = toile_core::print::offset_outline(&hol, -allow);
            let ins_ok = allow > 0.0 && poly_area(&ins).abs() > 0.2 && poly_area(&ins).signum() == poly_area(&hol).signum();
            if show_allow && ins_ok {
                for run in toile_core::geom::ring_runs(&ins, |q| point_in_poly(q, &cut_ol)) {
                    let pts: Vec<Pos2> = run.iter().map(scr).collect();
                    painter.extend(Shape::dashed_line(&pts, style::stroke(1.0, style::MUTED.gamma_multiply(0.7)), 4.0, 4.0));
                }
            }
            hole_cuts.push(if ins_ok { ins } else { hol.clone() });
            hole_rings.push(hol);
            // its points, to reshape it, when its piece is selected
            if sel.piece == Some(p.id) && app.tool == Tool::Edit {
                for c in &hole.corners {
                    let s = p2(v.to_screen(p, *c), o);
                    let r = egui::Rect::from_center_size(s, vec2(7.0, 7.0));
                    painter.rect_filled(r, 3.5, if on { style::ACCENT } else { style::PANEL });
                    painter.rect_stroke(r, 3.5, style::stroke(1.2, style::INK));
                }
            }
        }
        // seam allowance (same mitred offset as the printed cutting line)
        if show_allow {
            for run in toile_core::geom::ring_runs(&cut_ol, |q| !hole_cuts.iter().any(|h| point_in_poly(q, h))) {
                let pts: Vec<Pos2> = run.iter().map(|c| p2(v.to_screen(p, *c), o)).collect();
                painter.extend(Shape::dashed_line(&pts, style::stroke(1.0, style::MUTED.gamma_multiply(0.7)), 4.0, 4.0));
            }
        }
        // the selection is ringed in chalk; the rest in quiet grey, fainter when stepped back
        let ol_stroke = if active {
            style::stroke(2.4, if app.picked.len() > 1 { style::ACCENT } else { style::INK })
        } else {
            style::stroke(1.3, style::INK.gamma_multiply(0.6))
        };
        if hole_rings.is_empty() {
            let mut closed = sp.clone();
            closed.push(sp[0]);
            painter.add(Shape::line(closed, ol_stroke));
        } else {
            for run in toile_core::geom::ring_runs(&ol, |q| !hole_rings.iter().any(|h| point_in_poly(q, h))) {
                painter.add(Shape::line(run.iter().map(|c| p2(v.to_screen(p, *c), o)).collect(), ol_stroke));
            }
        }
        // grainline and label
        let bb = bbox(&ol);
        let (cx0, cy) = ((bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0);
        let cx = if point_in_poly([cx0, cy], &ol) { cx0 } else { ol.iter().map(|c| c[0]).sum::<f64>() / ol.len() as f64 };
        let gh = (bb[3] - bb[1]) * 0.3;
        let g0 = p2(v.to_screen(p, [cx, cy + gh]), o);
        let g1 = p2(v.to_screen(p, [cx, cy - gh]), o);
        let gs = style::stroke(1.0, label_muted);
        painter.line_segment([g0, g1], gs);
        for (pt, d) in [(g0, 1.0), (g1, -1.0)] {
            painter.line_segment([pt, pt + vec2(-4.0, 7.0 * d)], gs);
            painter.line_segment([pt, pt + vec2(4.0, 7.0 * d)], gs);
        }
        if v.scale > 1.1 {
            let lp = p2(v.to_screen(p, [cx, cy]), o);
            // zoomed out, like the dimension labels: smaller, fainter, and only the name
            let k = ((v.scale / 6.0) as f32).clamp(0.5, 1.0);
            let fs = 13.0 * k;
            let fade = (0.45 + 0.55 * (k - 0.5) / 0.5).clamp(0.45, 1.0) * if dim { 0.55 } else { 1.0 };
            let (ink, muted) = (label_ink.gamma_multiply(fade), label_muted.gamma_multiply(fade));
            // on a soft backing so it reads on any fabric (dark backs, white muslin, prints)
            let g1 = painter.layout_no_wrap(p.name.clone(), FontId::proportional(fs), ink);
            let g2 = (k > 0.75).then(|| painter.layout_no_wrap(format!("{} · CUT 1 · {}", p.side.label().to_uppercase(), app.units.area(poly_area(&ol).abs())), FontId::monospace((fs - 3.5).max(8.0)), muted));
            let w = g1.size().x.max(g2.as_ref().map_or(0.0, |g| g.size().x));
            let h2 = g2.as_ref().map_or(0.0, |g| g.size().y + 2.0);
            let top = lp + vec2(8.0 * k, -fs * 0.6 - g1.size().y / 2.0);
            let pad = 5.0 * k;
            let back_r = egui::Rect::from_min_size(top - vec2(pad, pad * 0.6), vec2(w + 2.0 * pad, g1.size().y + h2 + pad * 1.4));
            let backing = if light { Color32::from_rgba_unmultiplied(255, 255, 255, (120.0 * fade) as u8) } else { Color32::from_rgba_unmultiplied(12, 20, 17, (140.0 * fade) as u8) };
            painter.rect_filled(back_r, 4.0 * k, backing);
            let h1 = g1.size().y;
            painter.galley(top, g1, ink);
            if let Some(g2) = g2 {
                painter.galley(top + vec2(0.0, h1 + 2.0), g2, muted);
            }
        }
        // symmetric pieces: each kept mirror axis as a pale dotted line with a symmetry symbol
        let axes = p.axes();
        let pale = if light { Color32::from_rgba_premultiplied(30, 40, 36, 120) } else { Color32::from_rgba_premultiplied(200, 210, 205, 110) };
        let lines: Vec<([f64; 2], [f64; 2])> = [
            axes[0].map(|ax| ([ax, bb[3] + 1.5], [ax, bb[1] - 1.5])),
            axes[1].map(|ay| ([bb[0] - 1.5, ay], [bb[2] + 1.5, ay])),
        ]
        .into_iter()
        .flatten()
        .collect();
        for (k, (a, b)) in lines.iter().enumerate() {
            let (sa, sb) = (p2(v.to_screen(p, *a), o), p2(v.to_screen(p, *b), o));
            painter.extend(Shape::dashed_line(&[sa, sb], style::stroke(1.2, pale), 2.0, 4.0));
            // badge a little off-centre so two axes' badges don't sit on each other
            let mid = sa + (sb - sa) * if k == 0 { 0.5 } else { 0.18 };
            let r = 9.0;
            painter.circle_filled(mid, r, if light { Color32::from_rgba_premultiplied(240, 240, 236, 220) } else { Color32::from_rgba_premultiplied(19, 28, 25, 220) });
            painter.circle_stroke(mid, r, style::stroke(1.0, pale));
            crate::icons::paint(painter, egui::Rect::from_center_size(mid, vec2(12.0, 12.0)), if k == 0 && axes[0].is_some() { Icon::Mirror } else { Icon::MirrorUd }, if light { style::PANEL } else { style::INK }, style::ACCENT);
        }
    }
    // seams with numbered notches
    for (si, s) in app.pat.seams.iter().enumerate() {
        let (Some(pa), Some(pb)) = (app.pat.piece(s.a.0), app.pat.piece(s.b.0)) else { continue };
        let lit = !focus_on(app) || in_focus(app, pa.id) || in_focus(app, pb.id) || Some(s.id) == sel.seam;
        let col = style::SEAM_COLORS[si % style::SEAM_COLORS.len()].gamma_multiply(if lit { 1.0 } else { 0.4 });
        let (la, lb) = (pa.edge_len(s.a.1), pb.edge_len(s.b.1));
        let mism = (la - lb).abs() > 0.3;
        for (p, e) in [(pa, s.a.1), (pb, s.b.1)] {
            let es: Vec<Pos2> = v.edge_screen(p, e).into_iter().map(|q| p2(q, o)).collect();
            painter.add(Shape::line(es.clone(), style::stroke(if Some(s.id) == sel.seam { 5.0 } else { 3.0 }, col)));
            let ep = p.edge_points(e, 20);
            let (a, b) = (ep[0], ep[ep.len() - 1]);
            let mid = p.edge_at(e, 0.5);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-9);
            let ccw = if poly_area(&p.outline(8)) > 0.0 { 1.0 } else { -1.0 };
            let (nx, ny) = ((dy / l * ccw) as f32, (-dx / l * ccw) as f32);
            let m = p2(v.to_screen(p, mid), o);
            painter.line_segment([m, m + vec2(nx * 9.0, -ny * 9.0)], style::stroke(2.0, col));
            let tag = m + vec2(-nx * 13.0, ny * 13.0);
            painter.circle_filled(tag, 8.0, col);
            painter.text(tag, egui::Align2::CENTER_CENTER, format!("{}", si + 1), FontId::monospace(10.0), Color32::WHITE.gamma_multiply(if lit { 1.0 } else { 0.5 }));
            if mism {
                painter.text(tag + vec2(0.0, 15.0), egui::Align2::CENTER_CENTER, format!("Δ{}", app.units.num((la - lb).abs())), FontId::monospace(10.0), style::WARN);
            }
        }
    }
    // constraint markers: small red icons on both edges
    for (cid, _k, kind, q) in constraint_badges(app, o) {
        let on = app.sel_constraint == Some(cid);
        // only the selection's constraints show (all of them when nothing is selected)
        if !app.pat.constraints.iter().find(|c| c.id == cid).map_or(false, |c| constraint_lit(app, c)) {
            continue;
        }
        painter.circle_filled(q, 8.0, style::CONSTRAINT);
        if on {
            painter.circle_stroke(q, 10.5, style::stroke(2.0, style::INK));
        }
        let icon = match kind {
            ConstraintKind::Equal => Icon::Equal,
            ConstraintKind::Perpendicular => Icon::Perpendicular,
            ConstraintKind::Parallel => Icon::Parallel,
            ConstraintKind::Length | ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY | ConstraintKind::PointLine => Icon::Dimension,
            ConstraintKind::Horizontal => Icon::Horizontal,
            ConstraintKind::Vertical => Icon::Vertical,
            ConstraintKind::Midpoint => Icon::Midpoint,
            ConstraintKind::Angle => Icon::Angle,
        };
        crate::icons::paint(&painter, egui::Rect::from_center_size(q, vec2(11.0, 11.0)), icon, style::CONSTRAINT_INK, style::CONSTRAINT_INK);
    }
    // pending constraint edge (or construction line)
    if let Some((pid, e)) = app.constrain_first {
        if let Some(p) = app.pat.piece(pid).filter(|p| e < p.n()) {
            let es: Vec<Pos2> = v.edge_screen(p, e).into_iter().map(|q| p2(q, o)).collect();
            painter.extend(Shape::dashed_line(&es, style::stroke(5.0, style::INK), 7.0, 5.0));
        } else if let (Some(a), Some(b)) = (app.pat.point_pos((pid, 0)), app.pat.point_pos((pid, 1))) {
            let (sa, sb) = (crate::construct_ui::scr(app, o, a), crate::construct_ui::scr(app, o, b));
            painter.extend(Shape::dashed_line(&[sa, sb], style::stroke(5.0, style::INK), 7.0, 5.0));
        }
    }
    // pending sew edge
    if let Some((pid, e)) = app.sew_first {
        if let Some(p) = app.pat.piece(pid) {
            let es: Vec<Pos2> = v.edge_screen(p, e).into_iter().map(|q| p2(q, o)).collect();
            painter.extend(Shape::dashed_line(&es, style::stroke(5.0, style::ACCENT), 7.0, 5.0));
        }
    }
    // hovered / selected edge
    if let Some((pid, e)) = app.hover_edge {
        if let Some(p) = app.pat.piece(pid) {
            let es: Vec<Pos2> = v.edge_screen(p, e).into_iter().map(|q| p2(q, o)).collect();
            painter.add(Shape::line(es, style::stroke(3.0, style::ACCENT.gamma_multiply(0.6))));
            let m = p2(v.to_screen(p, p.edge_at(e, 0.5)), o);
            let txt = format!("{} · {}", p.edge_names[e], app.units.len(p.edge_len(e)));
            let galley = painter.layout_no_wrap(txt, FontId::monospace(11.0), style::PANEL);
            let r = egui::Rect::from_min_size(m + vec2(10.0, -24.0), galley.size() + vec2(10.0, 6.0));
            painter.rect_filled(r, 4.0, style::INK);
            painter.galley(r.min + vec2(5.0, 3.0), galley, style::PANEL);
        }
    }
    if let (Some(pid), Some(e)) = (sel.piece, sel.edge) {
        if let Some(p) = app.pat.piece(pid).filter(|p| e < p.n()) {
            let es: Vec<Pos2> = v.edge_screen(p, e).into_iter().map(|q| p2(q, o)).collect();
            painter.add(Shape::line(es, style::stroke(3.5, style::PINK)));
        }
    }
    // handles
    for p in &app.pat.pieces {
        let is_sel = Some(p.id) == sel.piece;
        for (i, c) in p.corners.iter().enumerate() {
            let q = p2(v.to_screen(p, *c), o);
            let r = if is_sel { 4.5 } else { 2.5 };
            let rr = egui::Rect::from_center_size(q, vec2(r * 2.0, r * 2.0));
            painter.rect_filled(rr, 0.0, if is_sel && sel.corner == Some(i) { style::ACCENT } else { style::MAT });
            painter.rect_stroke(rr, 0.0, style::stroke(1.3, if is_sel { style::INK } else { style::INK.gamma_multiply(0.6) }));
        }
        if is_sel && app.tool == Tool::Edit {
            for (i, c) in p.ctrls.iter().enumerate() {
                let Some(c) = c else { continue };
                let k = p2(v.to_screen(p, *c), o);
                let a = p2(v.to_screen(p, p.corners[i]), o);
                let b = p2(v.to_screen(p, p.corners[p.next(i)]), o);
                painter.extend(Shape::dashed_line(&[a, k, b], style::stroke(1.0, style::ACCENT), 3.0, 3.0));
                painter.circle_filled(k, 4.5, style::MAT);
                painter.circle_stroke(k, 4.5, style::stroke(1.3, style::ACCENT));
            }
        }
    }
}

/// Snap/constrain a raw table point for drawing.
fn place_point(app: &ToileApp, raw: [f64; 2], shift: bool, alt: bool) -> [f64; 2] {
    let last = app.sketch.as_ref().and_then(|s| s.last());
    let mut p = if alt { raw } else { sketch::snap(raw, app.units.draw_snap()) };
    if shift {
        if let Some(l) = last {
            p = sketch::constrain45(l, raw);
            if !alt {
                // keep the constrained direction, snap the length to 5 mm
                let (len, ang) = sketch::measure(l, p);
                let st = app.units.draw_snap();
                let len = (len / st).round() * st;
                let a = ang.to_radians();
                p = [l[0] + len * a.cos(), l[1] + len * a.sin()];
            }
        }
    }
    let tol = 8.0 / app.table.scale;
    match app.sketch.as_ref() {
        Some(sk) => sk.adjust(p, tol),
        None => p,
    }
}

fn draw_interact(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
    let secondary = ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down());
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let raw_at = |app: &ToileApp, p: Pos2| app.table.to_table(local(resp, o, p));
    app.draw_hover = resp.hover_pos().map(|p| {
        let r = raw_at(app, p);
        place_point(app, r, shift, alt)
    });
    if let Some(h) = app.draw_hover {
        let last = app.sketch.as_ref().and_then(|s| s.last()).or(app.rect_start);
        app.foot = match (app.draw_mode, last) {
            (DrawMode::Rect, Some(a)) => format!("{} × {}", app.units.num((h[0] - a[0]).abs()), app.units.len((h[1] - a[1]).abs())),
            (DrawMode::Circle, Some(a)) => format!("⌀ {}", app.units.len(2.0 * (h[0] - a[0]).hypot(h[1] - a[1]))),
            (DrawMode::Pen, Some(a)) => {
                let (l, ang) = sketch::measure(a, h);
                format!("{} at {ang:.0}°", app.units.len(l))
            }
            _ => String::new(),
        };
    }
    // panning with the right or middle button
    if resp.drag_started() && secondary {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(o);
        app.tdrag = Some(TableDrag::Pan { start: origin, off: app.table.off });
    }
    if let Some(TableDrag::Pan { start, off }) = app.tdrag {
        if let Some(pp) = resp.interact_pointer_pos() {
            app.table.off = [off[0] + (pp.x - start.x) as f64, off[1] + (pp.y - start.y) as f64];
        }
        if resp.drag_stopped() {
            app.tdrag = None;
        }
        return;
    }
    let tol = 10.0 / app.table.scale;
    match app.draw_mode {
        DrawMode::Pen => {
            if resp.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(o);
                let r = raw_at(app, origin);
                app.pen_press = Some(place_point(app, r, shift, alt));
            }
            let commit = |app: &mut ToileApp, p: [f64; 2], drag: Option<[f64; 2]>| {
                let fold = app.draw_fold;
                let sk = app.sketch.get_or_insert_with(|| Sketch::new(fold));
                if sk.closes_at(p, tol) {
                    if sk.fold_mode {
                        let q = sk.adjust(p, tol);
                        sk.add(q, drag);
                        app.finish_sketch(None);
                    } else {
                        app.finish_sketch(drag);
                    }
                } else {
                    sk.add(p, drag);
                }
            };
            if resp.drag_stopped() {
                if let (Some(p), Some(pp)) = (app.pen_press.take(), resp.interact_pointer_pos()) {
                    let d = raw_at(app, pp);
                    commit(app, p, Some(d));
                }
            } else if resp.clicked() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    let r = raw_at(app, pp);
                    let p = place_point(app, r, shift, alt);
                    commit(app, p, None);
                }
            }
        }
        DrawMode::Circle => {
            if resp.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(o);
                let r = raw_at(app, origin);
                app.rect_start = Some(if alt { r } else { sketch::snap(r, app.units.draw_snap()) });
            }
            if resp.drag_stopped() {
                if let (Some(c), Some(pp)) = (app.rect_start.take(), resp.interact_pointer_pos()) {
                    let q = raw_at(app, pp);
                    let mut r = (q[0] - c[0]).hypot(q[1] - c[1]);
                    if !alt {
                        let s = app.units.draw_snap();
                        r = (r / s).round() * s;
                    }
                    if r >= 0.5 {
                        app.add_circle(c, r);
                    } else {
                        app.toast("Drag further out from the centre.");
                    }
                }
            }
        }
        DrawMode::Rect => {
            if resp.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(o);
                let r = raw_at(app, origin);
                app.rect_start = Some(if alt { r } else { sketch::snap(r, app.units.draw_snap()) });
            }
            if resp.drag_stopped() {
                if let (Some(a), Some(pp)) = (app.rect_start.take(), resp.interact_pointer_pos()) {
                    let r = raw_at(app, pp);
                    let b = if alt { r } else { sketch::snap(r, app.units.draw_snap()) };
                    if (a[0] - b[0]).abs() >= 2.0 && (a[1] - b[1]).abs() >= 2.0 {
                        app.add_rectangle(a, b);
                    } else {
                        app.toast(format!("Drag further: a rectangle needs at least {} on each side.", app.units.len(2.0)));
                    }
                }
            }
        }
    }
}

fn draw_sketch(app: &ToileApp, painter: &egui::Painter, o: Pos2, rect: egui::Rect) {
    let v = &app.table;
    let scr = |c: [f64; 2]| pos2(o.x + (v.off[0] + c[0] * v.scale) as f32, o.y + (v.off[1] - c[1] * v.scale) as f32);
    let accent = style::ACCENT;
    // fold line
    if app.draw_mode == DrawMode::Pen && app.draw_fold {
        let fx = app.sketch.as_ref().and_then(|s| s.fold).or(app.draw_hover.map(|h| h[0]));
        if let Some(fx) = fx {
            let x = scr([fx, 0.0]).x;
            painter.extend(Shape::dashed_line(&[pos2(x, rect.top()), pos2(x, rect.bottom())], style::stroke(1.5, accent.gamma_multiply(0.8)), 8.0, 5.0));
            painter.text(pos2(x + 5.0, rect.top() + 18.0), egui::Align2::LEFT_TOP, "FOLD", FontId::monospace(10.0), accent);
        }
    }
    let hover = app.draw_hover;
    if let Some(sk) = &app.sketch {
        let path: Vec<Pos2> = sk.preview().into_iter().map(scr).collect();
        if path.len() > 1 {
            painter.add(Shape::line(path.clone(), style::stroke(2.0, accent)));
            if let Some(f) = sk.fold {
                // faint mirrored half
                let m: Vec<Pos2> = sk.preview().into_iter().map(|c| scr([2.0 * f - c[0], c[1]])).collect();
                painter.extend(Shape::dashed_line(&m, style::stroke(1.2, accent.gamma_multiply(0.45)), 5.0, 4.0));
            }
        }
        // rubber band (or the curve being pulled out)
        if let (Some(last), Some(h)) = (sk.last(), hover) {
            match (app.pen_press, app.draw_hover) {
                (Some(press), Some(drag)) => {
                    let pts: Vec<Pos2> = match sketch::curve_ctrl(last, press, drag) {
                        Some(c) => (0..=20).map(|k| scr(quad(last, c, press, k as f64 / 20.0))).collect(),
                        None => vec![scr(last), scr(press)],
                    };
                    painter.add(Shape::line(pts, style::stroke(2.0, accent.gamma_multiply(0.7))));
                    let (pp, dd) = (scr(press), scr(drag));
                    painter.line_segment([pp + (pp - dd), dd], style::stroke(1.0, accent));
                    painter.circle_filled(dd, 3.5, accent);
                    painter.circle_filled(pp + (pp - dd), 3.5, accent);
                }
                _ => {
                    painter.extend(Shape::dashed_line(&[scr(last), scr(h)], style::stroke(1.5, accent.gamma_multiply(0.8)), 6.0, 4.0));
                    let (l, ang) = sketch::measure(last, h);
                    let mid = scr([(last[0] + h[0]) / 2.0, (last[1] + h[1]) / 2.0]);
                    painter.text(mid + vec2(8.0, -14.0), egui::Align2::LEFT_CENTER, format!("{} · {ang:.0}°", app.units.len(l)), FontId::monospace(11.0), style::INK);
                }
            }
        }
        for (i, q) in sk.pts.iter().enumerate() {
            let c = scr(q.p);
            let r = egui::Rect::from_center_size(c, vec2(8.0, 8.0));
            painter.rect_filled(r, 0.0, if i == 0 { accent } else { style::MAT });
            painter.rect_stroke(r, 0.0, style::stroke(1.3, style::INK));
        }
        // closing hint
        if let Some(h) = hover {
            if sk.closes_at(h, 10.0 / v.scale) {
                let target = if sk.fold_mode { scr(h) } else { scr(sk.first().unwrap()) };
                painter.circle_stroke(target, 9.0, style::stroke(2.0, accent));
            }
        }
    } else if let (Some(c), Some(h), DrawMode::Circle) = (app.rect_start, hover, app.draw_mode) {
        let r = (h[0] - c[0]).hypot(h[1] - c[1]);
        let pts: Vec<Pos2> = (0..=48).map(|k| { let a = k as f64 / 48.0 * std::f64::consts::TAU; scr([c[0] + r * a.cos(), c[1] + r * a.sin()]) }).collect();
        painter.add(Shape::line(pts, style::stroke(2.0, accent)));
        painter.line_segment([scr(c), scr(h)], style::stroke(1.0, accent.gamma_multiply(0.7)));
        painter.text(scr(h) + vec2(10.0, 10.0), egui::Align2::LEFT_TOP, format!("⌀ {}", app.units.len(2.0 * r)), FontId::monospace(11.0), style::INK);
    } else if let (Some(a), Some(h), DrawMode::Rect) = (app.rect_start, hover, app.draw_mode) {
        let corners: Vec<Pos2> = sketch::rectangle(a, h).into_iter().map(scr).collect();
        let mut closed = corners.clone();
        closed.push(corners[0]);
        painter.add(Shape::line(closed, style::stroke(2.0, accent)));
        painter.text(scr(h) + vec2(10.0, 10.0), egui::Align2::LEFT_TOP, format!("{} × {}", app.units.num((h[0] - a[0]).abs()), app.units.len((h[1] - a[1]).abs())), FontId::monospace(11.0), style::INK);
    }
    // where the point will land, when snapping puts it away from the pointer (the system
    // cursor is the only cursor: a second drawn one would trail it)
    if let Some(h) = hover {
        snap_dot(painter, scr(h), app.hover_scr);
    }
}

/// A small ring where a snapped point lands, if that's away from the pointer.
pub fn snap_dot(painter: &egui::Painter, at: Pos2, pointer: Option<Pos2>) {
    if pointer.map_or(false, |p| (p - at).length() < 2.5) {
        return;
    }
    painter.circle_filled(at, 2.0, style::INK);
    painter.circle_stroke(at, 4.5, style::stroke(1.0, style::INK.gamma_multiply(0.7)));
}

/// With a paired piece selected, a dashed link to its mirrored twin (the two share their shape).
fn draw_pair_link(app: &ToileApp, painter: &egui::Painter, o: Pos2) {
    let Some(p) = app.sel.piece.and_then(|id| app.pat.piece(id)) else { return };
    let Some(q) = p.twin.and_then(|t| app.pat.piece(t.0)) else { return };
    let centre = |p: &toile_core::Piece| {
        let bb = toile_core::geom::bbox(&p.outline(8));
        crate::construct_ui::scr(app, o, [(bb[0] + bb[2]) / 2.0 + p.layout[0], (bb[1] + bb[3]) / 2.0 + p.layout[1]])
    };
    let (a, b) = (centre(p), centre(q));
    painter.extend(Shape::dashed_line(&[a, b], style::stroke(1.4, style::ACCENT.gamma_multiply(0.8)), 6.0, 5.0));
    let m = a + (b - a) * 0.5;
    painter.circle_filled(m, 11.0, style::PANEL);
    painter.circle_stroke(m, 11.0, style::stroke(1.2, style::ACCENT));
    crate::icons::paint(painter, egui::Rect::from_center_size(m, vec2(14.0, 14.0)), Icon::Mirror, style::ACCENT, style::ACCENT);
}

//! Print layout ("Sheets") view of the pattern table: the pieces placed on a grid of printer
//! sheets, ready to export as a tiled PDF. Works like the unfold view in Pepakura: drag pieces
//! between sheets, rotate them with the corner handles, leave mirror twins off, auto-arrange.

use crate::app::{TableDrag, ToileApp};
use crate::icons::{Icon, IconButton};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, RichText, Shape};
use toile_core::geom::{bbox, ear_clip, poly_area};
use toile_core::print::{norm_deg, PrintItem, PrintLayout, PAPERS};
use toile_core::Side;

/// Print-space (cm, y up; sheet row r spans y ∈ [-(r+1)h, -r h]) to screen.
fn scr(app: &ToileApp, o: Pos2, c: [f64; 2]) -> Pos2 {
    let v = &app.sheet_view;
    pos2(o.x + (v.off[0] + c[0] * v.scale) as f32, o.y + (v.off[1] - c[1] * v.scale) as f32)
}

fn to_print(app: &ToileApp, o: Pos2, p: Pos2) -> [f64; 2] {
    app.sheet_view.to_table([(p.x - o.x) as f64, (p.y - o.y) as f64])
}

/// Make sure every piece has a place on the sheets (new pieces, deleted pieces).
pub fn ensure_synced(app: &mut ToileApp) {
    if app.pat.print.needs_sync(&app.pat) {
        let pat = app.pat.clone();
        app.pat.print.sync(&pat);
    }
}

/// Re-pack every printed piece (undoable).
pub fn auto_arrange(app: &mut ToileApp) {
    app.checkpoint();
    let pat = app.pat.clone();
    app.pat.print.arrange(&pat);
    app.sheet_fitted = false;
    let n = app.pat.print.used_sheets(&app.pat).len();
    app.toast(format!("Arranged on {n} {} sheet{}.", app.pat.print.page.paper.label(), if n == 1 { "" } else { "s" }));
}

/// Change page settings, then re-arrange so nothing straddles the new sheet edges.
pub fn set_page(app: &mut ToileApp, f: impl FnOnce(&mut PrintLayout)) {
    app.checkpoint();
    f(&mut app.pat.print);
    let pat = app.pat.clone();
    app.pat.print.arrange(&pat);
    app.sheet_fitted = false;
}

/// Leave the selected pieces off the printout (they stay in the pattern).
pub fn hide_picked(app: &mut ToileApp) {
    let ids: Vec<u32> = if app.picked.is_empty() { app.sel.piece.into_iter().collect() } else { app.picked.clone() };
    let ids: Vec<u32> = ids.into_iter().filter(|id| !app.pat.print.is_hidden(*id)).collect();
    if ids.is_empty() {
        app.toast("Select pieces on the sheets to leave them off the printout.");
        return;
    }
    app.checkpoint();
    for id in &ids {
        app.pat.print.hidden.insert(*id);
    }
    app.select_only(None);
    // explain what happens to each removed piece
    let notes: Vec<String> = ids
        .iter()
        .filter_map(|&id| {
            let name = app.pat.piece(id)?.name.clone();
            Some(match app.pat.print.twin_of(&app.pat, id).and_then(|t| app.pat.piece(t.shown).map(|s| (t.mirrored, s.name.clone()))) {
                Some((true, s)) => format!("{name} will be cut from {s} with the pattern flipped over"),
                Some((false, s)) => format!("{name} will be cut from {s}"),
                None => format!("{name} won't be printed"),
            })
        })
        .collect();
    app.toast(format!("{}. Restore all brings them back.", notes.join("; ")));
}

pub fn restore_all(app: &mut ToileApp) {
    if app.pat.print.hidden.is_empty() {
        return;
    }
    app.checkpoint();
    let n = app.pat.print.hidden.len();
    app.pat.print.hidden.clear();
    // restored pieces keep their old place; anything that never had one gets packed in
    let pat = app.pat.clone();
    app.pat.print.sync(&pat);
    app.toast(format!("Restored {n} piece{} to the sheets.", if n == 1 { "" } else { "s" }));
}

/// Second header row in Sheets mode: a Page setup menu, then the layout tools.
pub fn tools(app: &mut ToileApp, ui: &mut egui::Ui) {
    ensure_synced(app);
    let pg = app.pat.print.page;
    let summary = format!("{} · {} · allowance {}", pg.paper.label(), if pg.landscape { "landscape" } else { "portrait" }, app.units.len(app.pat.print.allowance_cm));
    ui.menu_button(RichText::new(format!("Page setup: {summary}")), |ui| {
        ui.set_min_width(260.0);
        ui.label(RichText::new("PAPER").monospace().size(10.5).color(style::MUTED));
        ui.horizontal_wrapped(|ui| {
            for p in PAPERS {
                if ui.selectable_label(pg.paper == p, p.label()).clicked() && pg.paper != p {
                    set_page(app, |l| l.page.paper = p);
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.selectable_label(!pg.landscape, "Portrait").clicked() && pg.landscape {
                set_page(app, |l| l.page.landscape = false);
            }
            if ui.selectable_label(pg.landscape, "Landscape").clicked() && !pg.landscape {
                set_page(app, |l| l.page.landscape = true);
            }
        });
        ui.add_space(4.0);
        let units = app.units;
        let (mut margin, mut allow) = (app.pat.print.page.margin_mm / 10.0, app.pat.print.allowance_cm);
        ui.label(RichText::new("PRINTER MARGIN").monospace().size(10.5).color(style::MUTED));
        let r1 = crate::panels::len_slider_compact(ui, &mut margin, 0.5..=2.0, units);
        ui.label(RichText::new("SEAM ALLOWANCE (CUTTING LINE)").monospace().size(10.5).color(style::MUTED));
        let r2 = crate::panels::len_slider_compact(ui, &mut allow, 0.0..=3.0, units);
        if r1.changed() || r2.changed() {
            if r1.drag_started() || r2.drag_started() || (!r1.dragged() && !r2.dragged()) {
                app.checkpoint();
            }
            app.pat.print.page.margin_mm = margin * 10.0;
            app.pat.print.allowance_cm = allow;
        }
        if r1.drag_stopped() || r2.drag_stopped() || ((r1.changed() || r2.changed()) && !r1.dragged() && !r2.dragged()) {
            let pat = app.pat.clone();
            app.pat.print.arrange(&pat);
            app.sheet_fitted = false;
        }
    });
    ui.separator();
    if ui.add(IconButton::new(Icon::Arrange).label("Auto-arrange")).on_hover_text("Pack all printed pieces onto the fewest sheets").clicked() {
        auto_arrange(app);
    }
    if ui.add(IconButton::new(Icon::Rotate).label("Rotate 90°")).on_hover_text("Rotate the selected pieces a quarter turn (R). Drag the round corner handles to rotate freely.").clicked() {
        app.rotate_picked();
    }
    if ui.add(IconButton::new(Icon::RemovePrint).label("Remove")).on_hover_text("Leave the selected pieces off the PDF (Delete). Use it for a mirror twin: print one and flip it to cut the other.").clicked() {
        hide_picked(app);
    }
    let hidden = app.pat.print.hidden.len();
    if hidden > 0 {
        let names: Vec<String> = app.pat.print.hidden.iter().filter_map(|id| app.pat.piece(*id).map(|p| p.name.clone())).collect();
        if ui.add(IconButton::new(Icon::Restore).label(format!("Restore all ({hidden})"))).on_hover_text(format!("Put back: {}", names.join(", "))).clicked() {
            restore_all(app);
        }
    }
    if ui.add(IconButton::new(Icon::Fit).label("Fit")).on_hover_text("Fit all sheets in view").clicked() {
        app.sheet_fitted = false;
    }
}

/// Right side of the first header row in Sheets mode (laid out right to left).
pub fn actions(app: &mut ToileApp, ui: &mut egui::Ui) {
    ensure_synced(app);
    let n = app.pat.print.used_sheets(&app.pat).len();
    ui.label(RichText::new(format!("{n} sheet{} to print", if n == 1 { "" } else { "s" })).monospace().color(style::MUTED));
    if ui
        .add(IconButton::new(Icon::Pdf).label("Export PDF…").selected(true))
        .on_hover_text(format!("Choose where to save the tiled PDF (last: {})", app.pdf_path))
        .clicked()
    {
        app.export_pdf_dialog();
    }
}

/// Print-space bounding box of the selected printed pieces.
fn picked_bbox(app: &ToileApp) -> Option<[f64; 4]> {
    let pts: Vec<[f64; 2]> = app.picked.iter().filter_map(|id| app.pat.piece(*id)).filter_map(|p| app.pat.print.cut_line(p, 12)).flatten().collect();
    (!pts.is_empty()).then(|| bbox(&pts))
}

/// Round rotation handles just outside the selection's corners (screen positions).
fn rotate_handles(app: &ToileApp, o: Pos2) -> Option<([f64; 2], Vec<Pos2>)> {
    let b = picked_bbox(app)?;
    let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let (tl, br) = (scr(app, o, [b[0], b[3]]), scr(app, o, [b[2], b[1]]));
    let off = 12.0;
    Some((c, vec![tl + vec2(-off, -off), pos2(br.x + off, tl.y - off), br + vec2(off, off), pos2(tl.x - off, br.y + off)]))
}

pub fn canvas(app: &mut ToileApp, ui: &mut egui::Ui, resp: &egui::Response, rect: egui::Rect) {
    ensure_synced(app);
    let o = rect.min;
    let (pw, ph) = app.pat.print.page.printable_cm();
    let (cols, rows) = app.pat.print.grid(&app.pat);
    if !app.sheet_fitted && rect.width() > 10.0 {
        let (w, h) = (cols as f64 * pw, rows as f64 * ph);
        let pad = 40.0;
        let s = ((rect.width() as f64 - 2.0 * pad) / w).min((rect.height() as f64 - 2.0 * pad) / h).clamp(0.4, 40.0);
        app.sheet_view.scale = s;
        app.sheet_view.off = [rect.width() as f64 / 2.0 - w / 2.0 * s, rect.height() as f64 / 2.0 - h / 2.0 * s];
        app.sheet_fitted = true;
    }
    interact(app, ui, resp, o);

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, style::MAT);
    // sheets (one extra row and column so pieces can be dragged onto new sheets)
    let used = app.pat.print.used_sheets(&app.pat);
    for r in 0..=rows {
        for c in 0..=cols {
            let a = scr(app, o, [c as f64 * pw, -(r as f64) * ph]);
            let b = scr(app, o, [(c + 1) as f64 * pw, -((r + 1) as f64) * ph]);
            let sr = egui::Rect::from_two_pos(a, b);
            let on = used.contains(&(c, r));
            if on {
                painter.rect_filled(sr, 0.0, Color32::WHITE);
                painter.rect_stroke(sr, 0.0, style::stroke(1.0, style::MUTED));
                painter.text(sr.min + vec2(5.0, 4.0), egui::Align2::LEFT_TOP, PrintLayout::page_name(c, r), FontId::monospace(12.0), style::MUTED);
            } else if r < rows && c < cols {
                painter.rect_filled(sr, 0.0, Color32::WHITE.gamma_multiply(0.35));
                painter.extend(Shape::dashed_line(&[sr.min, pos2(sr.max.x, sr.min.y), sr.max, pos2(sr.min.x, sr.max.y), sr.min], style::stroke(1.0, style::MUTED.gamma_multiply(0.5)), 5.0, 5.0));
                painter.text(sr.center(), egui::Align2::CENTER_CENTER, "not printed", FontId::monospace(10.0), style::MUTED.gamma_multiply(0.6));
            } else {
                painter.extend(Shape::dashed_line(&[sr.min, pos2(sr.max.x, sr.min.y), sr.max, pos2(sr.min.x, sr.max.y), sr.min], style::stroke(1.0, style::MUTED.gamma_multiply(0.25)), 3.0, 6.0));
            }
        }
    }
    // pieces
    let pr = &app.pat.print;
    for p in &app.pat.pieces {
        let (Some(cut), Some(seam), Some(it)) = (pr.cut_line(p, 24), pr.seam_line(p, 24), pr.item(p.id)) else { continue };
        let picked = app.picked.contains(&p.id);
        let cs: Vec<Pos2> = cut.iter().map(|&c| scr(app, o, c)).collect();
        let mut mesh = egui::epaint::Mesh::default();
        let base = if p.side == Side::Back { style::BACK_FILL } else { style::FRONT_FILL };
        let fill = if picked { style::ACCENT.gamma_multiply(0.18) } else { base };
        for q in &cs {
            mesh.colored_vertex(*q, fill);
        }
        for t in ear_clip(&cut) {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        painter.add(Shape::mesh(mesh));
        // holes (on the sheet): stitching line and the cut inside it. One running off the edge
        // stops the piece's lines, and shows only its part on the piece.
        let holes: Vec<(Vec<[f64; 2]>, Vec<[f64; 2]>)> = p
            .holes
            .iter()
            .map(|hole| {
                let ol = hole.outline(24);
                let ins = toile_core::print::offset_outline(&ol, -pr.allowance_cm);
                let cut_h = if poly_area(&ins).abs() > 0.2 && poly_area(&ins).signum() == poly_area(&ol).signum() { ins } else { ol.clone() };
                (ol.iter().map(|&c| it.apply(c)).collect(), cut_h.iter().map(|&c| it.apply(c)).collect())
            })
            .collect();
        let pts = |run: Vec<[f64; 2]>| -> Vec<Pos2> { run.into_iter().map(|c| scr(app, o, c)).collect() };
        let cut_st = style::stroke(if picked { 2.4 } else { 1.4 }, if picked { style::ACCENT } else { style::INK });
        for run in toile_core::geom::ring_runs(&cut, |q| !holes.iter().any(|h| toile_core::geom::point_in_poly(q, &h.1))) {
            painter.add(Shape::line(pts(run), cut_st));
        }
        for run in toile_core::geom::ring_runs(&seam, |q| !holes.iter().any(|h| toile_core::geom::point_in_poly(q, &h.0))) {
            painter.extend(Shape::dashed_line(&pts(run), style::stroke(1.0, style::MUTED), 4.0, 3.0));
        }
        for (seam_h, cut_h) in &holes {
            for run in toile_core::geom::ring_runs(cut_h, |q| toile_core::geom::point_in_poly(q, &cut)) {
                painter.add(Shape::line(pts(run), style::stroke(1.4, style::INK)));
            }
            for run in toile_core::geom::ring_runs(seam_h, |q| toile_core::geom::point_in_poly(q, &seam)) {
                painter.extend(Shape::dashed_line(&pts(run), style::stroke(1.0, style::MUTED), 4.0, 3.0));
            }
        }
        // edge numbers (seam numbers, including hidden twins' seams; else the edge letter)
        let nums = pr.edge_seam_numbers(&app.pat, p);
        let ccw = if poly_area(&p.outline(8)) > 0.0 { 1.0 } else { -1.0 };
        for e in 0..p.n() {
            let m = p.edge_at(e, 0.5);
            let ep = p.edge_points(e, 8);
            let (a, b) = (ep[0], ep[ep.len() - 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let inward = [m[0] - (b[1] - a[1]) / l * ccw * 2.2, m[1] + (b[0] - a[0]) / l * ccw * 2.2];
            let q = scr(app, o, it.apply(inward));
            match nums[e].first() {
                Some(&n) => {
                    let col = style::SEAM_COLORS[(n - 1) % style::SEAM_COLORS.len()];
                    let txt = nums[e].iter().map(|k| k.to_string()).collect::<Vec<_>>().join("/");
                    let half = (txt.len() as f32 * 3.2 - 3.0).max(0.0);
                    painter.rect_filled(egui::Rect::from_center_size(q, vec2(15.0 + 2.0 * half, 15.0)), 7.5, col);
                    painter.text(q, egui::Align2::CENTER_CENTER, txt, FontId::monospace(10.0), Color32::WHITE);
                }
                None if app.sheet_view.scale > 1.5 => {
                    painter.text(q, egui::Align2::CENTER_CENTER, format!("{}", (b'a' + (e % 26) as u8) as char), FontId::monospace(10.0), style::MUTED);
                }
                None => {}
            }
        }
        let bb = bbox(&cut);
        let c = scr(app, o, [(bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0]);
        painter.text(c, egui::Align2::CENTER_CENTER, &p.name, FontId::proportional(13.0), style::INK);
        painter.text(c + vec2(0.0, 15.0), egui::Align2::CENTER_CENTER, format!("{} · {:.0}°", p.side.label().to_uppercase(), it.rot), FontId::monospace(9.5), style::MUTED);
        for (k, (h, t)) in pr.twins_for(&app.pat, p.id).iter().enumerate() {
            let hn = app.pat.piece(*h).map(|q| q.name.clone()).unwrap_or_default();
            painter.text(
                c + vec2(0.0, 29.0 + 13.0 * k as f32),
                egui::Align2::CENTER_CENTER,
                format!("+ cut {hn}{}", if t.mirrored { " (flipped)" } else { "" }),
                FontId::monospace(9.5),
                style::ACCENT,
            );
        }
    }
    if let (Some(TableDrag::Box { start, .. }), Some(pp)) = (&app.tdrag, resp.interact_pointer_pos()) {
        let r = egui::Rect::from_two_pos(*start, pp);
        painter.rect_filled(r, 0.0, style::ACCENT.gamma_multiply(0.08));
        painter.rect_stroke(r, 0.0, style::stroke(1.0, style::ACCENT));
    }
    // rotation handles around the selection
    if let Some((_, hs)) = rotate_handles(app, o) {
        let (tl, br) = (hs[0] + vec2(12.0, 12.0), hs[2] - vec2(12.0, 12.0));
        painter.extend(Shape::dashed_line(&[tl, pos2(br.x, tl.y), br, pos2(tl.x, br.y), tl], style::stroke(1.0, style::ACCENT.gamma_multiply(0.7)), 5.0, 4.0));
        for h in hs {
            painter.circle_filled(h, 6.5, style::PANEL);
            painter.circle_stroke(h, 6.5, style::stroke(1.5, style::ACCENT));
            // a small curved arrow
            let arc: Vec<Pos2> = (0..=8).map(|k| {
                let a = -0.6 + k as f32 / 8.0 * 3.4;
                h + vec2(a.cos() * 3.2, a.sin() * 3.2)
            }).collect();
            painter.add(Shape::line(arc, style::stroke(1.2, style::ACCENT)));
        }
    }
    if let Some(TableDrag::Rotate { centre, .. }) = &app.tdrag {
        let c = scr(app, o, *centre);
        painter.circle_stroke(c, 4.0, style::stroke(1.5, style::ACCENT));
        if let Some(pp) = resp.interact_pointer_pos() {
            painter.extend(Shape::dashed_line(&[c, pp], style::stroke(1.0, style::ACCENT), 4.0, 4.0));
        }
    }
}

fn interact(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    let shift = ui.input(|i| i.modifiers.shift);
    let handle_at = |app: &ToileApp, p: Pos2| rotate_handles(app, o).and_then(|(c, hs)| hs.iter().any(|h| (*h - p).length() < 9.0).then_some(c));
    if let Some(hp) = resp.hover_pos() {
        let q = to_print(app, o, hp);
        let (pw, ph) = app.pat.print.page.printable_cm();
        let (c, r) = ((q[0] / pw).floor().max(0.0) as usize, (-q[1] / ph).floor().max(0.0) as usize);
        let on = app.pat.print.hit(&app.pat, q);
        if app.tdrag.is_none() {
            let icon = if handle_at(app, hp).is_some() {
                egui::CursorIcon::Alias
            } else if on.is_some() {
                egui::CursorIcon::Move
            } else {
                egui::CursorIcon::Default
            };
            ui.ctx().set_cursor_icon(icon);
            app.foot = format!(
                "sheet {}   x {}   y {}",
                PrintLayout::page_name(c, r),
                app.units.len(q[0] - c as f64 * pw),
                app.units.len(-q[1] - r as f64 * ph)
            );
        }
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = (scroll as f64 * 0.0018).exp() * zoom as f64;
        if resp.hovered() && (f - 1.0).abs() > 1e-4 {
            app.sheet_view.zoom_at([(hp.x - o.x) as f64, (hp.y - o.y) as f64], f);
        }
    }
    if resp.double_clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            if let Some(id) = app.pat.print.hit(&app.pat, to_print(app, o, pp)) {
                app.picked = vec![id];
                app.sel.piece = Some(id);
                app.rotate_picked();
            }
        }
        return;
    }
    if resp.clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            let hit = app.pat.print.hit(&app.pat, to_print(app, o, pp));
            match (hit, shift) {
                (Some(id), true) => {
                    if let Some(k) = app.picked.iter().position(|&x| x == id) {
                        app.picked.remove(k);
                    } else {
                        app.picked.push(id);
                    }
                }
                (Some(id), false) => app.select_only(Some(id)),
                (None, false) => {
                    if handle_at(app, pp).is_none() {
                        app.select_only(None)
                    }
                }
                (None, true) => {}
            }
        }
    }
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(o);
        let secondary = ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down());
        app.drag_anchor = Some((origin, to_print(app, o, origin)));
        let rot_centre = if secondary { None } else { handle_at(app, origin) };
        let hit = if secondary || rot_centre.is_some() { None } else { app.pat.print.hit(&app.pat, to_print(app, o, origin)) };
        app.tdrag = Some(if secondary {
            TableDrag::Pan { start: origin, off: app.sheet_view.off }
        } else if let Some(centre) = rot_centre {
            app.checkpoint();
            let q = to_print(app, o, origin);
            let start_angle = (q[1] - centre[1]).atan2(q[0] - centre[0]).to_degrees();
            let originals: Vec<(u32, PrintItem)> = app.picked.iter().filter_map(|id| app.pat.print.item(*id).map(|it| (*id, *it))).collect();
            TableDrag::Rotate { centre, start_angle, originals }
        } else if let Some(id) = hit {
            app.checkpoint();
            if !app.picked.contains(&id) {
                if shift {
                    app.picked.push(id);
                } else {
                    app.select_only(Some(id));
                }
            }
            let items = app.picked.iter().filter_map(|id| app.pat.print.item(*id).map(|it| (*id, it.pos))).collect();
            TableDrag::Move { start: origin, items }
        } else {
            TableDrag::Box { start: origin, add: shift }
        });
    }
    let Some(d) = app.tdrag.take() else { return };
    let (anchor_s, anchor_t) = app.drag_anchor.unwrap_or((o, to_print(app, o, o)));
    let sc = app.sheet_view.scale;
    let ptab = move |pp: Pos2| [anchor_t[0] + (pp.x - anchor_s.x) as f64 / sc, anchor_t[1] - (pp.y - anchor_s.y) as f64 / sc];
    if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
        match &d {
            TableDrag::Pan { start, off } => {
                app.sheet_view.off = [off[0] + (pp.x - start.x) as f64, off[1] + (pp.y - start.y) as f64];
            }
            TableDrag::Move { start, items } => {
                let sc = app.sheet_view.scale;
                let snap = if shift { 1.0 } else { 0.1 };
                let sn = |v: f64| (v / snap).round() * snap;
                let (dx, dy) = (sn((pp.x - start.x) as f64 / sc), sn(-(pp.y - start.y) as f64 / sc));
                for (id, p0) in items {
                    if let Some(it) = app.pat.print.items.get_mut(id) {
                        it.pos = [p0[0] + dx, p0[1] + dy];
                    }
                }
            }
            TableDrag::Rotate { centre, start_angle, originals } => {
                let q = ptab(pp);
                let now = (q[1] - centre[1]).atan2(q[0] - centre[0]).to_degrees();
                let step = if shift { 15.0 } else { 0.5 };
                let mut delta = ((now - start_angle) / step).round() * step;
                // snap gently to whole quarter turns of the first piece
                if !shift {
                    if let Some((_, it0)) = originals.first() {
                        let abs = norm_deg(it0.rot + delta);
                        let nearest = (abs / 90.0).round() * 90.0;
                        if (abs - nearest).abs() < 2.0 {
                            delta += nearest - abs;
                        }
                    }
                }
                app.pat.print.rotate_group(originals, *centre, delta);
                let abs = originals.first().map_or(0.0, |(_, it)| norm_deg(it.rot + delta));
                app.foot = format!("rotating {} piece{} by {delta:+.1}°  ·  now at {abs:.1}°  ·  Shift snaps to 15°", originals.len(), if originals.len() == 1 { "" } else { "s" });
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        match d {
            TableDrag::Box { start, add } => {
                if let Some(pp) = resp.interact_pointer_pos() {
                    let _ = start;
                    let ids = app.pat.print.in_rect(&app.pat, anchor_t, ptab(pp));
                    if !add {
                        app.picked.clear();
                    }
                    for id in ids {
                        if !app.picked.contains(&id) {
                            app.picked.push(id);
                        }
                    }
                    app.sel.piece = app.picked.last().copied();
                }
            }
            TableDrag::Move { .. } | TableDrag::Rotate { .. } => {
                // keep the layout in positive sheet space: shift everything if dragged off the top/left
                let pat = app.pat.clone();
                let (mut minx, mut maxy) = (f64::INFINITY, f64::NEG_INFINITY);
                for p in &pat.pieces {
                    if let Some(b) = app.pat.print.piece_bbox(p) {
                        minx = minx.min(b[0]);
                        maxy = maxy.max(b[3]);
                    }
                }
                let (pw, ph) = app.pat.print.page.printable_cm();
                let sx = if minx < 0.0 { (-minx / pw).ceil() * pw } else { 0.0 };
                let sy = if maxy > 0.0 { (maxy / ph).ceil() * ph } else { 0.0 };
                if sx > 0.0 || sy > 0.0 {
                    for it in app.pat.print.items.values_mut() {
                        it.pos = [it.pos[0] + sx, it.pos[1] - sy];
                    }
                    app.sheet_view.off = [app.sheet_view.off[0] - sx * app.sheet_view.scale, app.sheet_view.off[1] - sy * app.sheet_view.scale];
                }
            }
            _ => {}
        }
    } else {
        app.tdrag = Some(d);
    }
}

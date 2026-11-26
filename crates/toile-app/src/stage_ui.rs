//! The 3D fitting stage: software-rendered drape, orbit/pan/zoom, pulling fabric, overlays.

use crate::app::{StageDrag, ToileApp};
use crate::icons::{Icon, IconButton};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, RichText, Sense};
use std::time::Instant;
use toile_core::geom::*;
use toile_core::runner::{Command, Phase};
use toile_core::scene::View;

pub fn stage(app: &mut ToileApp, ui: &mut egui::Ui) {
    egui::Frame::none().inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Fitting").italics().size(19.0));
            ui.add_space(6.0);
            if ui.add(IconButton::new(if app.running { Icon::Pause } else { Icon::Play }).label(if app.running { "Pause" } else { "Resume" })).clicked() {
                app.running = !app.running;
                app.sim.send(Command::Run(app.running));
            }
            if ui.add(IconButton::new(Icon::Redrape).label("Re-drape").selected(app.stale)).on_hover_text("Rebuild the garment from the pattern and drape it again (Ctrl+R)").clicked() {
                app.force_resim();
            }
            if ui
                .checkbox(&mut app.auto_drape, "Auto-drape")
                .on_hover_text("Re-drape automatically after every pattern edit. Turn off to make several edits, then press Re-drape.")
                .changed()
                && app.auto_drape
                && app.stale
            {
                app.force_resim();
            }
            ui.separator();
            for (v, l) in [(View::Fabric, "Fabric"), (View::Stretch, "Stretch"), (View::Mesh, "Mesh")] {
                if ui.selectable_label(app.view == v, RichText::new(l).strong()).clicked() {
                    app.view = v;
                    app.render_key = None;
                }
            }
            ui.separator();
            // straight-on views: front, side (from the model's left, looking at her right side) and from above
            for (l, tip, theta, phi) in [("Front", "Look straight at the front", 0.0_f32, std::f32::consts::FRAC_PI_2), ("Side", "Look straight at the side", std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2), ("Top", "Look straight down from above", 0.0, 0.0)] {
                if ui.button(l).on_hover_text(tip).clicked() {
                    app.cam.theta = theta;
                    app.cam.phi = phi;
                    app.frame_body();
                    if phi == 0.0 {
                        // from above, aim at the shoulders and stand back far enough for the skirt hems
                        app.cam.target = [0.0, (app.body.h * 0.5) as f32, 0.0];
                    }
                    app.render_key = None;
                }
            }
            ui.separator();
            if ui.checkbox(&mut app.show_form, "Avatar").changed() {
                app.render_key = None;
            }
            if ui.add(IconButton::new(Icon::Export).label("Export OBJ")).on_hover_text("Write the draped garment to the OBJ path below the view").clicked() {
                app.awaiting_obj = true;
                app.sim.send(Command::ExportObj);
            }
        });
    });
    let avail = ui.available_size();
    let (rect, resp) = ui.allocate_exact_size(vec2(avail.x, (avail.y - 34.0).max(120.0)), Sense::click_and_drag());
    interact(app, ui, &resp, rect);
    render(app, ui, rect);
    overlays(app, ui, rect);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new("OBJ path").monospace().size(11.0).color(style::MUTED));
        ui.add(egui::TextEdit::singleline(&mut app.obj_path).desired_width(220.0));
    });
}

fn interact(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, rect: egui::Rect) {
    let (w, h) = (rect.width(), rect.height());
    let to_local = |p: egui::Pos2| (p.x - rect.min.x, p.y - rect.min.y);
    if resp.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = (-scroll * 0.0015).exp() / zoom.max(0.01);
        if (f - 1.0).abs() > 1e-4 {
            app.cam.dist = (app.cam.dist * f).clamp(60.0, 1400.0);
        }
    }
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(rect.center());
        let (secondary, shift) = ui.input(|i| (i.pointer.secondary_down() || i.pointer.middle_down(), i.modifiers.shift));
        let mut mode = if secondary || shift { StageDrag::Pan } else { StageDrag::Orbit };
        if matches!(mode, StageDrag::Orbit) {
            if let Some(s) = &app.snap {
                let (lx, ly) = to_local(origin);
                let (o, d) = app.cam.ray(lx, ly, w, h);
                if let Some((k, hit)) = toile_core::sim::pick(&s.pos, &s.topo.tris, o, d) {
                    let (_, _, fwd) = app.cam.basis();
                    mode = StageDrag::Grab { point: hit, normal: fwd };
                    app.sim.send(Command::Grab(Some((k, hit))));
                    if !app.running {
                        app.running = true;
                        app.sim.send(Command::Run(true));
                    }
                }
            }
        }
        app.sdrag = Some(mode);
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        match app.sdrag {
            Some(StageDrag::Orbit) => {
                app.cam.theta -= d.x * 0.008;
                app.cam.phi = (app.cam.phi - d.y * 0.006).clamp(0.0, 1.62);
            }
            Some(StageDrag::Pan) => app.cam.pan(d.x, d.y, h),
            Some(StageDrag::Grab { point, normal }) => {
                if let Some(p) = resp.interact_pointer_pos() {
                    let (lx, ly) = to_local(p);
                    let (o, dir) = app.cam.ray(lx, ly, w, h);
                    let den = dot3(dir, normal);
                    if den.abs() > 1e-6 {
                        let t = dot3(sub3(point, o), normal) / den;
                        let mut q = add3(o, scale3(dir, t));
                        q[1] = q[1].max(0.5);
                        app.sim.send(Command::MoveGrab(q));
                    }
                }
            }
            None => {}
        }
    }
    if resp.drag_stopped() {
        if let Some(StageDrag::Grab { .. }) = app.sdrag {
            app.sim.send(Command::Grab(None));
        }
        app.sdrag = None;
    }
    if resp.double_clicked() {
        app.frame_body();
    }
    let icon = match app.sdrag {
        Some(StageDrag::Grab { .. }) => egui::CursorIcon::Grabbing,
        Some(_) => egui::CursorIcon::AllScroll,
        None => egui::CursorIcon::Default,
    };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(icon);
    }
}

fn render(app: &mut ToileApp, ui: &egui::Ui, rect: egui::Rect) {
    // while the Catwalk drives the simulation with a walking body, hold the last still image
    if app.catwalk {
        if let Some(t) = &app.tex {
            ui.painter_at(rect).image(t.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(0.45));
        }
        ui.painter_at(rect).text(rect.center(), egui::Align2::CENTER_CENTER, "On the catwalk\nthe fitting resumes when you leave it", FontId::proportional(15.0), style::INK);
        return;
    }
    let ppp = ui.ctx().pixels_per_point();
    // once the drape has settled, sub-millimetre jitter doesn't warrant re-rendering
    let frame = app.snap.as_ref().map_or(0, |s| if s.phase == Phase::Settled { s.topo.version << 40 } else { s.frame ^ (s.topo.version << 40) });
    let cam = app.cam;
    let cam_key = [cam.theta.to_bits(), cam.phi.to_bits(), cam.dist.to_bits(), cam.target[0].to_bits(), cam.target[1].to_bits(), cam.target[2].to_bits()];
    // render at 1x while things move, then refine at 2x once the view is still
    let moving = app.sdrag.is_some() || app.snap.as_ref().map_or(false, |s| !matches!(s.phase, Phase::Settled | Phase::Paused));
    let (lw, lh) = ((rect.width() as usize).max(16), (rect.height() as usize).max(16));
    let key_now = (frame, cam_key, lw, lh, 1usize);
    let scene_key = (key_now.0, key_now.1, key_now.2, key_now.3);
    if app.scene_key != Some(scene_key) || app.render_key.is_none() {
        app.scene_key = Some(scene_key);
        app.last_change = Instant::now();
    }
    let still = !moving && app.last_change.elapsed().as_millis() >= 250;
    // moving: logical resolution, no supersampling. still: physical resolution, supersampled on 1x screens
    let (pw, ph, want_ss) = if still {
        (((rect.width() * ppp) as usize).max(16), ((rect.height() * ppp) as usize).max(16), if ppp >= 1.5 { 1 } else { 2 })
    } else {
        (lw, lh, 1)
    };
    let key = (frame, cam_key, pw, ph, want_ss + 10 * still as usize);
    if app.render_key != Some(key) {
        // while sleeves are being put on, the arms are still on their way down: draw the body
        // the cloth is actually on
        match app.snap.as_ref().and_then(|s| s.dress_body) {
            Some(m) => app.scene.update_body(&toile_core::Body::new(m)),
            None => app.scene.update_body(&app.body),
        }
        if let Some(s) = &app.snap {
            app.scene.update_cloth(&s.topo, &s.pos, &s.normals, &s.strain);
        } else {
            app.scene.clear_cloth();
        }
        let t0 = Instant::now();
        let looks: Vec<(u32, toile_core::fabric::Look)> = app.pat.pieces.iter().filter_map(|p| p.look.map(|l| (p.id, l))).collect();
        let list = app.scene.draw_list_looks(&app.fabric, &looks, app.view, app.show_form);
        let px = app.renderer.render(&cam, &list, &app.theme, pw, ph, want_ss);
        let img = egui::ColorImage::from_rgba_unmultiplied([pw, ph], px);
        match &mut app.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => app.tex = Some(ui.ctx().load_texture("fitting", img, egui::TextureOptions::LINEAR)),
        }
        app.render_ms = t0.elapsed().as_secs_f32() * 1000.0;
        app.render_key = Some(key);
        if !still && !moving {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
    if let Some(t) = &app.tex {
        ui.painter_at(rect).image(t.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

fn overlays(app: &ToileApp, ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter_at(rect);
    // phase pill
    let (phase, seams) = app.snap.as_ref().map_or((Phase::Idle, 0), |s| (s.phase, s.seams));
    let text = match phase {
        Phase::Sewing => format!("Sewing {seams} seam{}", if seams == 1 { "" } else { "s" }),
        p => p.label().to_string(),
    };
    let dot = match phase {
        Phase::Settled => style::OK,
        Phase::Sewing => style::ACCENT,
        Phase::Idle | Phase::Paused => style::MUTED,
        _ => style::WARN,
    };
    let g = painter.layout_no_wrap(text, FontId::monospace(12.0), style::INK);
    let pill = egui::Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(g.size().x + 34.0, 26.0));
    painter.rect_filled(pill, 13.0, style::RAISED);
    painter.circle_filled(pill.left_center() + vec2(13.0, 0.0), 4.0, dot);
    painter.galley(pill.min + vec2(24.0, 13.0 - g.size().y / 2.0), g, style::INK);
    // mouse hints sit under the status pills, so the three never overlap
    painter.text(
        pill.left_bottom() + vec2(2.0, 8.0),
        egui::Align2::LEFT_TOP,
        "drag fabric to pull · drag space to orbit · right-drag to pan\nscroll to zoom · double-click to reframe",
        FontId::monospace(10.5),
        style::MUTED,
    );
    draw_preview(app, &painter, rect);
    draw_placement(app, ui, &painter, rect);
    if app.stale {
        let g = painter.layout_no_wrap("Pattern changed · press Re-drape".to_string(), FontId::monospace(12.0), style::PANEL);
        let r = egui::Rect::from_min_size(pos2(pill.right() + 8.0, pill.top()), vec2(g.size().x + 28.0, 26.0));
        painter.rect_filled(r, 13.0, style::ACCENT);
        painter.galley(r.min + vec2(14.0, 13.0 - g.size().y / 2.0), g, style::PANEL);
    }
    if app.pat.pieces.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "No pieces on the table.\nDraft a garment or open a pattern to start fitting.", FontId::proportional(14.0), style::MUTED);
        return;
    }
    // strain legend
    if app.view == View::Stretch {
        let mono = |s: f32| FontId::monospace(s);
        let lr = egui::Rect::from_min_size(rect.right_bottom() + vec2(-190.0, -66.0), vec2(178.0, 54.0));
        painter.rect_filled(lr, 10.0, style::RAISED);
        painter.text(lr.min + vec2(10.0, 8.0), egui::Align2::LEFT_TOP, "Fabric stretch", mono(10.5), style::MUTED);
        let bar = egui::Rect::from_min_size(lr.min + vec2(10.0, 24.0), vec2(158.0, 8.0));
        let n = 40;
        for i in 0..n {
            let e = i as f32 / (n - 1) as f32 * 0.16;
            let c = toile_core::render::strain_color(e);
            let col = Color32::from_rgb((c[0].sqrt() * 255.0) as u8, (c[1].sqrt() * 255.0) as u8, (c[2].sqrt() * 255.0) as u8);
            let x0 = bar.left() + bar.width() * i as f32 / n as f32;
            painter.rect_filled(egui::Rect::from_min_max(pos2(x0, bar.top()), pos2(x0 + bar.width() / n as f32 + 0.5, bar.bottom())), 0.0, col);
        }
        for (k, l) in ["0%", "5%", "10%", "15%+"].iter().enumerate() {
            let x = bar.left() + bar.width() * k as f32 / 3.0;
            let al = match k {
                0 => egui::Align2::LEFT_TOP,
                3 => egui::Align2::RIGHT_TOP,
                _ => egui::Align2::CENTER_TOP,
            };
            painter.text(pos2(x, bar.bottom() + 4.0), al, *l, mono(10.0), style::MUTED);
        }
    }
}

/// While drawing a new piece on the table, show where it will start on the body: the outline
/// wrapped around the form exactly as the drape will place it (front, top at shoulder height).
fn draw_preview(app: &ToileApp, painter: &egui::Painter, rect: egui::Rect) {
    use crate::app::{DrawMode, Tool};
    use toile_core::sketch;
    if app.sheets || app.tool != Tool::Draw {
        return;
    }
    // outline in table coordinates, and whether it is closed
    let (mut pts, closed, fold): (Vec<[f64; 2]>, bool, Option<f64>) = match (app.draw_mode, &app.sketch, app.rect_start, app.draw_hover) {
        (DrawMode::Rect, _, Some(a), Some(h)) => (sketch::rectangle(a, h), true, None),
        (DrawMode::Pen, Some(sk), _, hover) if !sk.is_empty() => {
            let mut v = sk.preview();
            if let Some(h) = hover {
                v.push(h);
            }
            (v, false, sk.fold)
        }
        _ => return,
    };
    if pts.len() < 2 {
        return;
    }
    // half pattern on a fold: preview the mirrored whole
    if let Some(f) = fold {
        let back: Vec<[f64; 2]> = pts.iter().rev().map(|q| [2.0 * f - q[0], q[1]]).collect();
        pts.extend(back);
    }
    let bb = bbox(&pts);
    let cx = fold.unwrap_or((bb[0] + bb[2]) / 2.0);
    let top = (app.body.y.shoulder + 2.0).round();
    let dy = top - bb[3];
    // densify so the wrap follows the body's curve
    let mut ring = pts.clone();
    if closed || fold.is_some() {
        ring.push(pts[0]);
    }
    // densify segment by segment (keeps the corners sharp)
    let densify = |pl: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for w in pl.windows(2) {
            let n = ((w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) / 1.5).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                out.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
            }
        }
        if let Some(l) = pl.last() {
            out.push(*l);
        }
        out
    };
    let dense = densify(&ring);
    let (w, h) = (rect.width(), rect.height());
    let to_screen = |q: [f64; 2]| {
        let p3 = toile_core::sim::wrap_point(&app.body, q[0] - cx, q[1] + dy, toile_core::Side::Front);
        app.cam.project(p3, w, h).map(|(x, y, _)| pos2(rect.min.x + x, rect.min.y + y))
    };
    let accent = style::ACCENT;
    // translucent fill once there is an area
    if closed || fold.is_some() || pts.len() >= 3 {
        let poly = pts.clone();
        if poly.len() >= 3 && poly_area(&poly).abs() > 1.0 {
            let mut mesh = egui::epaint::Mesh::default();
            let fill = accent.gamma_multiply(0.22);
            let mut ok = true;
            for q in &poly {
                match to_screen(*q) {
                    Some(s) => mesh.colored_vertex(s, fill),
                    None => ok = false,
                }
            }
            if ok {
                for t in ear_clip(&poly) {
                    mesh.add_triangle(t[0], t[1], t[2]);
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
    let line: Vec<egui::Pos2> = dense.iter().filter_map(|q| to_screen(*q)).collect();
    if line.len() >= 2 {
        painter.add(egui::Shape::line(line, style::stroke(2.0, accent)));
    }
    if !closed && fold.is_none() {
        // dashed closing edge back to the first point
        let close = densify(&[pts[pts.len() - 1], pts[0]]);
        let cl: Vec<egui::Pos2> = close.iter().filter_map(|q| to_screen(*q)).collect();
        painter.extend(egui::Shape::dashed_line(&cl, style::stroke(1.2, accent.gamma_multiply(0.7)), 5.0, 4.0));
    }
    let size = format!("{} × {}", app.units.num(bb[2] - bb[0]), app.units.len(bb[3] - bb[1]));
    if let Some(anchor) = to_screen([cx, bb[3]]) {
        painter.text(anchor + vec2(0.0, -10.0), egui::Align2::CENTER_BOTTOM, format!("new piece · {size}"), FontId::monospace(11.0), accent);
    }
}

/// While a piece is being resized or reshaped on the table, or its placement sliders are
/// touched, show where it will land on the body: its outline wrapped around the form exactly as
/// the next drape will start it.
fn draw_placement(app: &ToileApp, ui: &egui::Ui, painter: &egui::Painter, rect: egui::Rect) {
    use crate::app::TableDrag;
    if app.sheets || app.catwalk {
        return;
    }
    let mut ids: Vec<u32> = match &app.tdrag {
        Some(TableDrag::Resize { originals, .. }) => originals.iter().map(|p| p.id).collect(),
        Some(TableDrag::Ctrl { pid, .. }) => vec![*pid],
        Some(TableDrag::Points { items, .. }) => items.iter().map(|x| x.0 .0).collect(),
        _ => Vec::new(),
    };
    if let Some((pid, at)) = app.place_preview {
        let age = at.elapsed().as_secs_f32();
        if age < 1.2 {
            ids.push(pid);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
    if let Some((ps, at)) = &app.shape_preview {
        if at.elapsed().as_secs_f32() < 1.2 {
            ids.extend(ps.iter().copied());
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
    ids.sort_unstable();
    ids.dedup();
    let (w, h) = (rect.width(), rect.height());
    for id in ids {
        let Some(p) = app.pat.piece(id) else { continue };
        let out = p.outline(16);
        if out.len() < 3 {
            continue;
        }
        let side = p.side;
        let to_screen = |q: [f64; 2]| {
            let p3 = toile_core::sim::place_point(&app.body, p, q);
            app.cam.project(p3, w, h).map(|(x, y, _)| pos2(rect.min.x + x, rect.min.y + y))
        };
        let back = side == toile_core::Side::Back;
        let col = style::ACCENT;
        // fill
        let mut mesh = egui::epaint::Mesh::default();
        let fill = col.gamma_multiply(if back { 0.10 } else { 0.20 });
        let mut ok = true;
        for q in &out {
            match to_screen(*q) {
                Some(s) => mesh.colored_vertex(s, fill),
                None => ok = false,
            }
        }
        if ok {
            for t in ear_clip(&out) {
                mesh.add_triangle(t[0], t[1], t[2]);
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        // outline, densified so straight edges follow the body's curve
        let mut ring = out.clone();
        ring.push(out[0]);
        let mut dense = Vec::new();
        for w2 in ring.windows(2) {
            let n = ((w2[0][0] - w2[1][0]).hypot(w2[0][1] - w2[1][1]) / 1.5).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                dense.push([w2[0][0] + (w2[1][0] - w2[0][0]) * t, w2[0][1] + (w2[1][1] - w2[0][1]) * t]);
            }
        }
        dense.push(out[0]);
        let line: Vec<egui::Pos2> = dense.iter().filter_map(|q| to_screen(*q)).collect();
        if line.len() >= 2 {
            if back {
                painter.extend(egui::Shape::dashed_line(&line, style::stroke(1.6, col), 6.0, 4.0));
            } else {
                painter.add(egui::Shape::line(line, style::stroke(2.0, col)));
            }
        }
        // label at the top of the piece
        let bb = bbox(&out);
        if let Some(anchor) = to_screen([(bb[0] + bb[2]) / 2.0, bb[3]]) {
            let txt = format!("{}{} · lands here", p.name, if back { " (back)" } else { "" });
            painter.text(anchor + vec2(0.0, -10.0), egui::Align2::CENTER_BOTTOM, txt, FontId::monospace(11.0), col);
        }
    }
}

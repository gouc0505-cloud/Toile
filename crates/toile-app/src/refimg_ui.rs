//! The reference picture on the table: import, draw under the pieces (table view only), move,
//! resize and turn it by hand, and calibrate its scale from two points and a real distance.

use crate::app::{TableDrag, ToileApp};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, RichText, Sense};
use toile_core::geom::V2;
use toile_core::refimage::RefImage;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mode {
    /// The picture just sits under the pieces.
    #[default]
    Off,
    /// Move, resize (corners) and turn (round handle) it.
    Adjust,
    /// Click two points on it, then type the real distance between them.
    Calibrate,
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    Move { grab: V2, c0: V2 },
    /// Corner `k` dragged; the opposite one stays put.
    Scale { fixed: V2, d0: f64, w0: f64, c0: V2 },
    Rotate { a0: f64, rot0: f64 },
}

/// One picture and its texture.
pub struct Pic {
    pub img: RefImage,
    tex: Option<egui::TextureHandle>,
    /// Which picture data the texture shows (pointer of the shared bytes).
    tex_of: usize,
    failed: Option<String>,
}

impl Pic {
    fn new(img: RefImage) -> Pic {
        Pic { img, tex: None, tex_of: 0, failed: None }
    }
}

#[derive(Default)]
pub struct ImgUi {
    /// Bottom one first.
    pub pics: Vec<Pic>,
    /// The picture being adjusted, calibrated or shown in the panel.
    pub sel: Option<usize>,
    pub mode: Mode,
    drag: Option<Drag>,
    /// Calibration: the points clicked so far, then the distance being typed.
    pts: Vec<V2>,
    entry: Option<String>,
}

impl ImgUi {
    pub fn fingerprint(&self) -> u64 {
        self.pics.iter().fold(self.pics.len() as u64, |h, p| (h ^ p.img.fingerprint()).wrapping_mul(0x100000001b3))
    }
    pub fn clear(&mut self) {
        *self = ImgUi::default();
    }
    /// Show these pictures (e.g. from a project file); each is decoded when first drawn.
    pub fn set(&mut self, pics: Vec<RefImage>) {
        self.clear();
        self.pics = pics.into_iter().map(Pic::new).collect();
    }
    /// The pictures, for saving.
    pub fn images(&self) -> Vec<RefImage> {
        self.pics.iter().map(|p| p.img.clone()).collect()
    }
    pub fn selected(&self) -> Option<&RefImage> {
        self.sel.and_then(|k| self.pics.get(k)).map(|p| &p.img)
    }
    pub fn selected_mut(&mut self) -> Option<&mut RefImage> {
        self.sel.and_then(|k| self.pics.get_mut(k)).map(|p| &mut p.img)
    }
    /// Remove the selected picture.
    pub fn remove_selected(&mut self) -> bool {
        match self.sel.filter(|k| *k < self.pics.len()) {
            Some(k) => {
                self.pics.remove(k);
                self.sel = None;
                self.mode = Mode::Off;
                self.drag = None;
                true
            }
            None => false,
        }
    }
}

/// Decode an image file (PNG, JPEG, …) to RGBA pixels.
fn decode(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((w as usize, h as usize, rgba.into_raw()))
}

/// Pick an image file and lay it on the table, centred in view (or in place of picture `replace`).
pub fn import_dialog(app: &mut ToileApp, view: Option<egui::Rect>, replace: Option<usize>) {
    let Some(path) = rfd::FileDialog::new().set_title("Import a reference image").add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]).pick_file() else { return };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            app.toast(format!("Couldn't read {}: {e}", path.display()));
            return;
        }
    };
    let (w, h) = match decode(&bytes) {
        Ok((w, h, _)) => (w, h),
        Err(e) => {
            app.toast(format!("Couldn't open that image: {e}"));
            return;
        }
    };
    // centred in the table view, filling most of it; calibrate for the true scale
    let (center, width) = match view {
        Some(r) if r.width() > 10.0 => {
            let a = app.table.to_table([0.0, 0.0]);
            let b = app.table.to_table([r.width() as f64, r.height() as f64]);
            let (vw, vh) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
            let fit = (vw * 0.7).min(vh * 0.7 * w as f64 / h.max(1) as f64);
            ([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], fit.max(5.0))
        }
        _ => ([0.0, 100.0], 60.0),
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "reference".into());
    let img = RefImage::new(&name, bytes, [w, h], center, width);
    // replacing: the new picture takes the old one's place, turn and opacity
    match replace.and_then(|k| app.refimg.pics.get_mut(k)) {
        Some(p) => {
            let old = &p.img;
            let img = RefImage { center: old.center, rot: old.rot, opacity: old.opacity, ..img };
            *p = Pic::new(img);
        }
        None => {
            app.refimg.pics.push(Pic::new(img));
            app.refimg.sel = Some(app.refimg.pics.len() - 1);
        }
    }
    app.refimg.mode = Mode::Adjust;
    app.select_only(None);
    app.toast("Reference image added. Drag it into place, then Calibrate: click two points on it and type the real distance.");
}

/// The texture for picture `k`, decoded (and shrunk for the GPU) the first time it's needed.
fn texture(app: &mut ToileApp, ctx: &egui::Context, k: usize) -> Option<egui::TextureId> {
    let pic = app.refimg.pics.get_mut(k)?;
    let key = std::sync::Arc::as_ptr(&pic.img.data) as usize;
    if pic.tex.is_none() || pic.tex_of != key {
        if pic.failed.is_some() && pic.tex_of == key {
            return None;
        }
        pic.tex_of = key;
        match decode(&pic.img.data) {
            Ok((w, h, px)) => {
                pic.img.px = [w, h];
                let (w, h, px) = toile_core::refimage::downscale(w, h, &px, 4096);
                let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
                pic.tex = Some(ctx.load_texture(format!("reference-image-{k}"), img, egui::TextureOptions::LINEAR));
                pic.failed = None;
            }
            Err(e) => {
                pic.failed = Some(e);
                pic.tex = None;
                return None;
            }
        }
    }
    pic.tex.as_ref().map(|t| t.id())
}

fn scr(app: &ToileApp, o: Pos2, q: V2) -> Pos2 {
    crate::construct_ui::scr(app, o, q)
}

fn to_t(app: &ToileApp, o: Pos2, p: Pos2) -> V2 {
    app.table.to_table([(p.x - o.x) as f64, (p.y - o.y) as f64])
}

/// Screen positions of the corner handles and the turn handle (above the top edge).
fn handles(app: &ToileApp, o: Pos2, pic: &RefImage) -> ([Pos2; 4], Pos2, Pos2) {
    let c = pic.corners().map(|q| scr(app, o, q));
    let top = pos2((c[0].x + c[1].x) / 2.0, (c[0].y + c[1].y) / 2.0);
    let mid = scr(app, o, pic.center);
    let d = top - mid;
    let n = if d.length() > 1e-3 { d / d.length() } else { vec2(0.0, -1.0) };
    (c, top, top + n * 28.0)
}

/// Draw the pictures under the pieces (table view only).
pub fn draw(app: &mut ToileApp, ctx: &egui::Context, painter: &egui::Painter, o: Pos2) {
    for k in 0..app.refimg.pics.len() {
        if !app.refimg.pics[k].img.visible {
            continue;
        }
        let Some(tex) = texture(app, ctx, k) else {
            let p = &app.refimg.pics[k];
            if let Some(e) = &p.failed {
                painter.text(scr(app, o, p.img.center), egui::Align2::CENTER_CENTER, format!("Couldn't show {}: {e}", p.img.name), egui::FontId::proportional(13.0), style::MUTED);
            }
            continue;
        };
        let pic = &app.refimg.pics[k].img;
        let alpha = (pic.opacity.clamp(0.0, 1.0) * 255.0) as u8;
        let c = pic.corners().map(|q| scr(app, o, q));
        let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        let col = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
        let mut mesh = egui::Mesh::with_texture(tex);
        for i in 0..4 {
            mesh.vertices.push(egui::epaint::Vertex { pos: c[i], uv: uv[i], color: col });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Handles and calibration marks, drawn over the pieces.
pub fn draw_overlay(app: &ToileApp, painter: &egui::Painter, o: Pos2, hover: Option<Pos2>) {
    let Some(pic) = app.refimg.selected() else { return };
    let shift = painter.ctx().input(|i| i.modifiers.shift);
    match app.refimg.mode {
        Mode::Off => {}
        Mode::Adjust => {
            let (c, top, rot) = handles(app, o, pic);
            painter.extend(egui::Shape::dashed_line(&[c[0], c[1], c[2], c[3], c[0]], style::stroke(1.2, style::ACCENT), 6.0, 4.0));
            painter.line_segment([top, rot], style::stroke(1.2, style::ACCENT));
            for h in c {
                let r = egui::Rect::from_center_size(h, vec2(10.0, 10.0));
                painter.rect_filled(r, 2.0, style::PANEL);
                painter.rect_stroke(r, 2.0, style::stroke(1.6, style::ACCENT));
            }
            painter.circle_filled(rot, 6.5, style::PANEL);
            painter.circle_stroke(rot, 6.5, style::stroke(1.6, style::ACCENT));
            let mid = scr(app, o, pic.center);
            painter.text(mid + vec2(0.0, 0.0), egui::Align2::CENTER_CENTER, "drag to move · corners resize · ○ turns", egui::FontId::monospace(11.0), style::INK);
        }
        Mode::Calibrate => {
            let pts: Vec<Pos2> = app.refimg.pts.iter().map(|q| scr(app, o, *q)).collect();
            if let (Some(a), None, Some(h)) = (pts.first(), pts.get(1), hover) {
                let h = if shift { scr(app, o, snap45(app.refimg.pts[0], to_t(app, o, h))) } else { h };
                painter.line_segment([*a, h], style::stroke(1.5, style::ACCENT));
                painter.circle_stroke(h, 4.0, style::stroke(1.2, style::ACCENT));
            }
            if pts.len() == 2 {
                painter.line_segment([pts[0], pts[1]], style::stroke(2.0, style::ACCENT));
            }
            for p in &pts {
                painter.circle_filled(*p, 5.0, style::ACCENT);
                painter.circle_stroke(*p, 5.0, style::stroke(1.5, style::PANEL));
            }
            let hint = match pts.len() {
                0 => "Calibrate: click a point on the picture whose distance to another you know",
                1 => "Now click the second point (Shift: level, upright or 45°)",
                _ => "Type the real distance between the two points",
            };
            let r = painter.clip_rect();
            let g = painter.layout_no_wrap(hint.to_string(), egui::FontId::proportional(13.5), style::PANEL);
            let b = egui::Rect::from_center_size(pos2(r.center().x, r.top() + 30.0), g.size() + vec2(24.0, 12.0));
            painter.rect_filled(b, 8.0, style::ACCENT);
            painter.galley(b.min + vec2(12.0, 6.0), g, style::PANEL);
        }
    }
}

/// `q` moved so the line from `a` is level, upright or at 45° (its length along that direction).
fn snap45(a: V2, q: V2) -> V2 {
    let d = [q[0] - a[0], q[1] - a[1]];
    let ang = (d[1].atan2(d[0]) / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
    let u = [ang.cos(), ang.sin()];
    let l = d[0] * u[0] + d[1] * u[1];
    [a[0] + u[0] * l, a[1] + u[1] * l]
}

/// Zoom with the wheel (when the picture tools take the table's input).
fn zoom(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) {
    if resp.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = (scroll as f64 * 0.0018).exp() * zoom as f64;
        if (f - 1.0).abs() > 1e-4 {
            if let Some(hp) = resp.hover_pos() {
                app.table.zoom_at([(hp.x - o.x) as f64, (hp.y - o.y) as f64], f);
            }
        }
    }
}

/// The topmost unlocked, visible picture under table point `q`.
fn pic_at(app: &ToileApp, q: V2) -> Option<usize> {
    (0..app.refimg.pics.len()).rev().find(|&k| {
        let p = &app.refimg.pics[k].img;
        p.visible && !p.locked && p.contains(q)
    })
}

/// Table input for the pictures: click an (unlocked) picture to select it and drag it, its
/// corners or its turn handle; calibrate. Pieces drawn over a picture win. Returns true when it
/// took the input (the pieces then don't react).
pub fn interact(app: &mut ToileApp, ui: &egui::Ui, resp: &egui::Response, o: Pos2) -> bool {
    let n = app.refimg.pics.len();
    if app.refimg.sel.map_or(false, |k| k >= n) {
        app.refimg.sel = None;
    }
    if app.refimg.sel.is_none() || app.refimg.selected().map_or(false, |p| p.locked) && app.refimg.mode == Mode::Adjust {
        app.refimg.mode = Mode::Off;
        app.refimg.drag = None;
    }
    if n == 0 {
        return false;
    }
    let mode = app.refimg.mode;
    if mode != Mode::Off && ui.input(|i| i.key_pressed(egui::Key::Escape)) && app.refimg.entry.is_none() {
        app.refimg.mode = Mode::Off;
        app.refimg.pts.clear();
        app.refimg.drag = None;
        return true;
    }
    // right/middle-drag pans as usual
    if ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down()) || matches!(app.tdrag, Some(TableDrag::Pan { .. })) {
        return false;
    }
    if mode == Mode::Calibrate {
        zoom(app, ui, resp, o);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if app.refimg.entry.is_none() && resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let mut q = to_t(app, o, p);
                // Shift: a level, upright or 45° line from the first point
                if let (Some(a), true) = (app.refimg.pts.first(), ui.input(|i| i.modifiers.shift)) {
                    q = snap45(*a, q);
                }
                app.refimg.pts.push(q);
                if app.refimg.pts.len() == 2 {
                    let (a, b) = (app.refimg.pts[0], app.refimg.pts[1]);
                    app.refimg.entry = Some(app.units.num((b[0] - a[0]).hypot(b[1] - a[1])));
                }
            }
        }
        return true;
    }
    // a picture drag under way
    if let Some(d) = app.refimg.drag {
        zoom(app, ui, resp, o);
        if let Some(pp) = resp.interact_pointer_pos() {
            let q = to_t(app, o, pp);
            let shift = ui.input(|i| i.modifiers.shift);
            let units = app.units;
            if let Some(pic) = app.refimg.selected_mut() {
                match d {
                    Drag::Move { grab, c0 } => pic.center = [c0[0] + q[0] - grab[0], c0[1] + q[1] - grab[1]],
                    Drag::Scale { fixed, d0, w0, c0 } => {
                        // keep the proportions: scale by how far the corner is from the fixed one
                        let f = ((q[0] - fixed[0]).hypot(q[1] - fixed[1]) / d0).max(0.02);
                        pic.width = w0 * f;
                        pic.center = [fixed[0] + (c0[0] - fixed[0]) * f, fixed[1] + (c0[1] - fixed[1]) * f];
                    }
                    Drag::Rotate { a0, rot0 } => {
                        let a = (q[1] - pic.center[1]).atan2(q[0] - pic.center[0]);
                        let mut r = rot0 + (a - a0).to_degrees();
                        if shift {
                            r = (r / 15.0).round() * 15.0;
                        }
                        pic.rot = r.rem_euclid(360.0);
                    }
                }
                let foot = match d {
                    Drag::Rotate { .. } => format!("turned {:.0}°", pic.rot),
                    _ => format!("{} × {}", units.len(pic.width), units.len(pic.height())),
                };
                app.foot = foot;
            }
        }
        if resp.drag_stopped() || !resp.dragged() {
            app.refimg.drag = None;
        }
        return true;
    }
    let edit = app.tool == crate::app::Tool::Edit;
    // the selected picture's handles
    let handle_at = |app: &ToileApp, p: Pos2| -> Option<usize> {
        if app.refimg.mode != Mode::Adjust {
            return None;
        }
        let pic = app.refimg.selected()?;
        let (c, _, rot) = handles(app, o, pic);
        if (p - rot).length() < 10.0 {
            return Some(4);
        }
        (0..4).find(|&k| (p - c[k]).length() < 10.0)
    };
    let piece_at = |app: &ToileApp, p: Pos2| app.table.hit(&app.pat, app.sel.piece, edit, [(p.x - o.x) as f64, (p.y - o.y) as f64]).is_some();
    // hover: cursors over handles and pictures (the pieces handle their own)
    if let Some(hp) = resp.hover_pos() {
        if edit && !resp.dragged() {
            match handle_at(app, hp) {
                Some(4) => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Alias);
                    zoom(app, ui, resp, o);
                    if !resp.drag_started() && !resp.clicked() {
                        return true;
                    }
                }
                Some(k) => {
                    ui.ctx().set_cursor_icon(if k % 2 == 0 { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw });
                    zoom(app, ui, resp, o);
                    if !resp.drag_started() && !resp.clicked() {
                        return true;
                    }
                }
                None => {}
            }
        }
    }
    if !(resp.drag_started() || resp.clicked()) {
        return false;
    }
    let origin = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()).unwrap_or(o) } else { resp.interact_pointer_pos().unwrap_or(o) };
    if !edit {
        return false;
    }
    if let (Some(h), Some(pic)) = (handle_at(app, origin), app.refimg.selected().cloned()) {
        if resp.drag_started() {
            let q = to_t(app, o, origin);
            app.refimg.drag = Some(if h == 4 {
                Drag::Rotate { a0: (q[1] - pic.center[1]).atan2(q[0] - pic.center[0]), rot0: pic.rot }
            } else {
                let fixed = pic.corners()[(h + 2) % 4];
                let c = pic.corners()[h];
                Drag::Scale { fixed, d0: (c[0] - fixed[0]).hypot(c[1] - fixed[1]).max(1e-6), w0: pic.width, c0: pic.center }
            });
        }
        return true;
    }
    if piece_at(app, origin) {
        // the pieces lie on top: they get the click
        app.refimg.mode = Mode::Off;
        return false;
    }
    let q = to_t(app, o, origin);
    match pic_at(app, q) {
        Some(k) => {
            if app.refimg.sel != Some(k) || app.refimg.mode != Mode::Adjust {
                app.select_only(None);
            }
            app.refimg.sel = Some(k);
            app.refimg.mode = Mode::Adjust;
            if resp.drag_started() {
                let c0 = app.refimg.pics[k].img.center;
                app.refimg.drag = Some(Drag::Move { grab: q, c0 });
            }
            true
        }
        None => {
            app.refimg.mode = Mode::Off;
            false
        }
    }
}

/// The "real distance" box after two calibration points.
pub fn calibration_entry(app: &mut ToileApp, ctx: &egui::Context, o: Pos2) {
    let Some(mut text) = app.refimg.entry.clone() else { return };
    if app.refimg.pts.len() < 2 {
        app.refimg.entry = None;
        return;
    }
    let at = scr(app, o, app.refimg.pts[1]) + vec2(14.0, 10.0);
    let (mut apply, mut cancel) = (false, false);
    egui::Area::new(egui::Id::new("calib-entry")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Real distance").strong());
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(80.0));
                r.request_focus();
                ui.label(app.units.label());
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
                if ui.button("Set").clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
            });
        });
    });
    app.refimg.entry = Some(text.clone());
    if cancel {
        app.refimg.entry = None;
        app.refimg.pts.clear();
        return;
    }
    if apply {
        let Some(v) = app.units.parse(&text) else {
            app.toast(format!("Couldn't read \"{text}\" as a length."));
            return;
        };
        let (a, b) = (app.refimg.pts[0], app.refimg.pts[1]);
        let res = app.refimg.selected_mut().map(|p| p.calibrate(a, b, v));
        app.refimg.entry = None;
        app.refimg.pts.clear();
        match res {
            Some(Ok(())) => {
                app.refimg.mode = Mode::Off;
                let w = app.refimg.selected().map_or(0.0, |p| p.width);
                app.toast(format!("Calibrated: the picture is now {} wide, true to scale.", app.units.len(w)));
            }
            Some(Err(e)) => app.toast(e),
            None => {}
        }
    }
}

/// The Reference images section of the Pattern tab.
pub fn panel(app: &mut ToileApp, ui: &mut egui::Ui) {
    crate::style::section(ui, "Reference images");
    let view = app.canvas_rect;
    if app.refimg.pics.is_empty() {
        ui.label(RichText::new("Trace over photos or scans of patterns: they show on the table only, under the pieces, and are saved in the project. Click one on the table to move, resize or turn it.").size(12.5).color(style::MUTED));
    }
    // the list: select, show, lock
    let mut pick = None;
    for k in (0..app.refimg.pics.len()).rev() {
        let on = app.refimg.sel == Some(k);
        ui.horizontal(|ui| {
            let p = &mut app.refimg.pics[k].img;
            ui.checkbox(&mut p.visible, "").on_hover_text("Show it on the table");
            let name = if p.name.chars().count() > 26 { format!("{}…", p.name.chars().take(25).collect::<String>()) } else { p.name.clone() };
            if ui.selectable_label(on, RichText::new(name).size(13.0)).clicked() {
                pick = Some(k);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lock = if p.locked { "Locked" } else { "Lock" };
                if ui.selectable_label(p.locked, RichText::new(lock).size(11.5)).on_hover_text("A locked picture can't be clicked on the table, so it can't be moved by accident").clicked() {
                    p.locked = !p.locked;
                }
            });
        });
    }
    if let Some(k) = pick {
        if app.refimg.sel == Some(k) {
            app.refimg.sel = None;
            app.refimg.mode = Mode::Off;
        } else {
            app.refimg.sel = Some(k);
            app.refimg.mode = if app.refimg.pics[k].img.locked { Mode::Off } else { Mode::Adjust };
        }
    }
    if ui.button("Add image…").on_hover_text("PNG, JPEG, WebP, BMP or GIF").clicked() {
        import_dialog(app, view, None);
    }
    let Some(k) = app.refimg.sel.filter(|k| *k < app.refimg.pics.len()) else { return };
    ui.add_space(6.0);
    let (px, w, h) = {
        let p = &app.refimg.pics[k].img;
        (p.px, p.width, p.height())
    };
    ui.label(RichText::new(format!("{} × {} px · {} × {} on the table", px[0], px[1], app.units.len(w), app.units.len(h))).monospace().size(11.0).color(style::MUTED));
    ui.label(RichText::new("Click it on the table to move it, drag a corner to resize, the round handle to turn.").size(11.5).color(style::MUTED));
    {
        let pic = &mut app.refimg.pics[k].img;
        ui.label(RichText::new("Opacity").size(13.0));
        let mut pct = pic.opacity * 100.0;
        if ui.add(egui::Slider::new(&mut pct, 5.0..=100.0).suffix(" %").fixed_decimals(0)).changed() {
            pic.opacity = pct / 100.0;
        }
    }
    let locked = app.refimg.pics[k].img.locked;
    ui.horizontal_wrapped(|ui| {
        let calibrating = app.refimg.mode == Mode::Calibrate;
        if ui.add_enabled(!locked, egui::SelectableLabel::new(calibrating, "Calibrate scale")).on_hover_text("Click two points on the picture whose real distance you know (a ruler, a grid square, a marked length), then type it. Shift keeps the line level, upright or at 45°.").clicked() {
            app.refimg.pts.clear();
            app.refimg.entry = None;
            app.refimg.mode = if calibrating { Mode::Off } else { Mode::Calibrate };
            app.refimg.pics[k].img.visible = true;
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Replace…").clicked() {
            import_dialog(app, view, Some(k));
        }
        if ui.button("Remove").on_hover_text("Remove this picture (Delete on the table, while it's selected)").clicked() {
            app.refimg.remove_selected();
            app.toast("Removed the reference image.");
        }
    });
    let _ = Sense::hover();
}

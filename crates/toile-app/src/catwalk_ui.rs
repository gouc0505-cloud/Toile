//! The Catwalk workspace: the model walks the current garment up and down a runway, in an
//! endless loop, in front of a full house. The cloth is simulated live on the walking body
//! (the simulation thread receives the posed body every frame); the venue, camera shots and
//! flashes come from `toile_core::catwalk`.

use crate::app::ToileApp;
use crate::icons::{Icon, IconButton};
use crate::style;
use eframe::egui::{self, pos2, vec2, Color32, FontId, RichText};
use std::time::Instant;
use toile_core::catwalk::{self, Venue};
use toile_core::render::{Renderer, Shade};
use toile_core::runner::Command;
use toile_core::scene::{SceneCache, View};

pub struct CatwalkState {
    pub t: f32,
    pub playing: bool,
    pub speed: f32,
    /// What the simulation was last told: (model, clock speed, cover shoot).
    sent: Option<(toile_core::Measurements, f32, bool)>,
    /// Restart the show clock here with the next walk command.
    restart: Option<f32>,
    venue: Option<Venue>,
    moved: Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>)>,
    scene: SceneCache,
    renderer: Renderer,
    tex: Option<egui::TextureHandle>,
    /// The magazine-cover shoot in the studio, instead of the runway.
    pub cover: bool,
    /// The cover photo kept (frozen), with the show time it was taken at.
    frozen: Option<(egui::TextureHandle, egui::TextureHandle, f32)>,
    /// The model on her own (see-through around her), laid over the masthead.
    tex_model: Option<egui::TextureHandle>,
    last_model: Option<Vec<u8>>,
    /// The studio backdrop, for this paper colour.
    studio: Option<([u8; 3], (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[u32; 3]>, toile_core::render::Shade))>,
    /// The last cover photo rendered (to freeze it).
    last_px: Option<(usize, usize, Vec<u8>)>,
    /// Where the cover sits on screen (for exporting it).
    cover_rect: Option<egui::Rect>,
    /// Exporting: the file the screenshot of the cover goes to.
    export: Option<std::path::PathBuf>,
    pub render_ms: f32,
}

impl Default for CatwalkState {
    fn default() -> Self {
        CatwalkState { t: 0.0, playing: true, speed: 1.0, sent: None, restart: None, venue: None, moved: Vec::new(), scene: SceneCache::default(), renderer: Renderer::new(), tex: None, render_ms: 0.0, cover: false, frozen: None, studio: None, tex_model: None, last_model: None, last_px: None, cover_rect: None, export: None }
    }
}

/// Switch the workspace on or off. Leaving puts the standing body back into the simulation.
pub fn set_active(app: &mut ToileApp, on: bool) {
    if app.catwalk == on {
        return;
    }
    app.catwalk = on;
    if on {
        app.sheets = false;
        app.cw.sent = None;
        app.cw.restart = Some(app.cw.t);
        if app.cw.venue.is_none() {
            app.cw.venue = Some(Venue::new());
        }
        if !app.running {
            app.running = true;
            app.sim.send(Command::Run(true));
        }
        app.toast("On the catwalk: the garment is simulated live on the walking model.");
    } else {
        app.sim.send(Command::Walk(None));
        app.cw.sent = None;
        // back in the fitting pose: re-drape cleanly rather than snapping the arms back up
        // through the garment
        app.force_resim();
        app.render_key = None;
    }
}

/// Second header row in Catwalk mode.
pub fn tools(app: &mut ToileApp, ui: &mut egui::Ui) {
    let cw = &mut app.cw;
    for (c, label, tip) in [(false, "Runway", "The model walks the garment up and down the runway"), (true, "Cover shoot", "A photo shoot in the studio for the cover of TOILE magazine: the model moves through her poses")] {
        if ui.selectable_label(cw.cover == c, RichText::new(label).strong()).on_hover_text(tip).clicked() && cw.cover != c {
            cw.cover = c;
            cw.frozen = None;
            cw.restart = Some(0.0);
        }
    }
    ui.separator();
    if cw.cover {
        if ui.add(IconButton::new(if cw.playing { Icon::Pause } else { Icon::Play }).label(if cw.playing { "Pause" } else { "Play" })).clicked() {
            cw.playing = !cw.playing;
        }
        let label = if cw.frozen.is_some() { "Back to the shoot" } else { "Freeze cover" };
        if ui.add(IconButton::new(Icon::Image).label(label).selected(cw.frozen.is_some())).on_hover_text("Keep this shot on the cover (the shoot carries on behind it)").clicked() {
            if cw.frozen.is_some() {
                cw.frozen = None;
            } else if let (Some((w, h, px)), Some(pm)) = (&cw.last_px, &cw.last_model) {
                let img = egui::ColorImage::from_rgba_unmultiplied([*w, *h], px);
                let im2 = egui::ColorImage::from_rgba_unmultiplied([*w, *h], pm);
                cw.frozen = Some((ui.ctx().load_texture("cover-frozen", img, egui::TextureOptions::LINEAR), ui.ctx().load_texture("cover-frozen-model", im2, egui::TextureOptions::LINEAR), cw.t));
            }
        }
        if ui.add(IconButton::new(Icon::Export).label("Export cover…")).on_hover_text("Save the cover as a PNG").clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title("Save the cover").add_filter("PNG image", &["png"]).set_file_name("toile-cover.png").save_file() {
                cw.export = Some(p);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
        }
        ui.label(RichText::new(format!("render {:.0} ms", cw.render_ms)).monospace().size(11.0).color(style::MUTED));
        return;
    }
    if ui.add(IconButton::new(if cw.playing { Icon::Pause } else { Icon::Play }).label(if cw.playing { "Pause" } else { "Play" })).clicked() {
        cw.playing = !cw.playing;
    }
    ui.separator();
    for (sp, label) in [(0.5f32, "Slow-mo"), (1.0, "1×"), (1.6, "Fast")] {
        if ui.selectable_label((cw.speed - sp).abs() < 1e-3, label).clicked() {
            cw.speed = sp;
        }
    }
    ui.separator();
    if ui.add(IconButton::new(Icon::Rotate).label("From the top")).on_hover_text("Restart the walk from backstage").clicked() {
        cw.t = 0.0;
        cw.restart = Some(0.0);
        cw.sent = None;
    }
    ui.label(RichText::new(format!("render {:.0} ms", cw.render_ms)).monospace().size(11.0).color(style::MUTED));
}

pub fn canvas(app: &mut ToileApp, ui: &mut egui::Ui, rect: egui::Rect) {
    // the simulation runs the show clock and poses the model itself, step by step, so the
    // cloth always collides with the body that's drawn; tell it when anything changes
    let speed = if app.cw.playing { app.cw.speed } else { 0.0 };
    let shoot = app.cw.cover;
    if app.cw.sent != Some((app.m, speed, shoot)) || app.cw.restart.is_some() {
        app.sim.send(Command::Walk(Some(toile_core::runner::Walk { base: app.m, t: app.cw.restart.take(), speed, shoot })));
        app.cw.sent = Some((app.m, speed, shoot));
    }
    if shoot {
        cover_canvas(app, ui, rect);
        return;
    }
    ui.ctx().request_repaint();
    // draw the pose the cloth is on right now (the snapshot carries it), at its show time
    let (t, m) = match app.snap.as_ref().and_then(|s| s.walk) {
        Some((t, m)) => (t, m),
        None => (app.cw.t, catwalk::eased_pose(&app.m, app.cw.t, 0.0)),
    };
    app.cw.t = t;
    let body = toile_core::Body::new(m);
    if app.cw.venue.is_none() {
        app.cw.venue = Some(Venue::new());
    }
    // render at a reduced resolution while it moves (it's a show, not an inspection)
    let ppp = ui.ctx().pixels_per_point();
    let scale = 0.62 * ppp.min(1.5);
    let (w, h) = (((rect.width() * scale) as usize).max(64), ((rect.height() * scale) as usize).max(64));
    let t0 = Instant::now();
    let looks: Vec<(u32, toile_core::fabric::Look)> = app.pat.pieces.iter().filter_map(|p| p.look.map(|l| (p.id, l))).collect();
    let cw = &mut app.cw;
    cw.scene.update_body(&body);
    match &app.snap {
        Some(s) => cw.scene.update_cloth(&s.topo, &s.pos, &s.normals, &s.strain),
        None => cw.scene.clear_cloth(),
    }
    let venue = cw.venue.as_ref().unwrap();
    catwalk::venue_in_model_frame(venue, t, &mut cw.moved);
    let mut list: Vec<_> = cw.scene.draw_list_looks(&app.fabric, &looks, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
    list.extend(catwalk::venue_draw_list(venue, &cw.moved));
    let cam = catwalk::camera_at(t);
    let mut px = cw.renderer.render(&cam, &list, &catwalk::theme(), w, h, 1).to_vec();
    catwalk::paint_flashes(&mut px, w, h, &cam, t, &catwalk::flashes_at(venue, t));
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
    match &mut cw.tex {
        Some(tx) => tx.set(img, egui::TextureOptions::LINEAR),
        None => cw.tex = Some(ui.ctx().load_texture("catwalk", img, egui::TextureOptions::LINEAR)),
    }
    cw.render_ms = t0.elapsed().as_secs_f32() * 1000.0;
    let painter = ui.painter_at(rect);
    if let Some(tx) = &cw.tex {
        painter.image(tx.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    // a little show lettering
    let leg = match catwalk::model_at(t).leg {
        catwalk::Leg::Out => "walking out",
        catwalk::Leg::Pose => "pose!",
        catwalk::Leg::TurnFront | catwalk::Leg::TurnBack => "turn",
        catwalk::Leg::Back => "walking back",
    };
    painter.text(rect.left_top() + vec2(16.0, 14.0), egui::Align2::LEFT_TOP, "TOILE · SPRING SHOW", FontId::monospace(13.0), Color32::from_rgb(255, 150, 190));
    painter.text(rect.left_top() + vec2(16.0, 32.0), egui::Align2::LEFT_TOP, leg, FontId::proportional(13.0), Color32::from_rgb(200, 190, 210));
    if app.pat.pieces.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Nothing to wear yet: draft or draw a garment first.", FontId::proportional(15.0), style::INK);
    }
    let _ = pos2;
}

/// Words for the cover: the garments on the table, nicely put.
fn garment_words(app: &ToileApp) -> String {
    let mut names: Vec<String> = Vec::new();
    for p in &app.pat.pieces {
        let g = p.garment.trim();
        if g.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case(g)) {
            continue;
        }
        names.push(g.to_string());
    }
    let show = |g: &str| -> String {
        match g.to_lowercase().as_str() {
            "drawn" | "import" | "" => "your own design".into(),
            other => other.to_string(),
        }
    };
    match names.len() {
        0 => "your own design".into(),
        1 => show(&names[0]),
        _ => format!("{} & {}", show(&names[0]), show(&names[1])),
    }
}

/// Today's month and year (for the issue date).
fn issue_date() -> (String, i64, i64) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // civil-from-days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    (MONTHS[(m - 1) as usize].to_string(), y, doy)
}

/// Text letter-spaced by `sp`, from `at` (left edge, or right edge when `right`); its width.
fn spaced(p: &egui::Painter, at: egui::Pos2, text: &str, font: FontId, color: Color32, sp: f32, right: bool) -> f32 {
    let ws: Vec<f32> = text.chars().map(|c| p.layout_no_wrap(c.to_string(), font.clone(), color).size().x).collect();
    let total = ws.iter().sum::<f32>() + sp * (ws.len().max(1) - 1) as f32;
    let mut x = if right { at.x - total } else { at.x };
    for (c, w) in text.chars().zip(&ws) {
        p.text(pos2(x, at.y), egui::Align2::LEFT_TOP, c.to_string(), font.clone(), color);
        x += w + sp;
    }
    total
}

/// Text with a soft dark halo, so it reads over the photo (and the gingham).
fn halo_text(p: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str, font: FontId, color: Color32) -> egui::Rect {
    let shade = Color32::from_rgba_unmultiplied(8, 22, 17, 150);
    for d in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(0.0, 1.5)] {
        p.text(at + d, align, text, font.clone(), shade);
    }
    p.text(at, align, text, font, color)
}

/// The cover shoot: the studio photo as a magazine cover, live or frozen. The model is rendered
/// a second time on her own (see-through around her) and laid over the masthead, so the title
/// sits behind her, as on a real cover.
fn cover_canvas(app: &mut ToileApp, ui: &mut egui::Ui, rect: egui::Rect) {
    // the pose the cloth is on right now, at its show time
    let (t, m) = match app.snap.as_ref().and_then(|s| s.walk) {
        Some((t, m)) => (t, m),
        None => (app.cw.t, app.m),
    };
    app.cw.t = t;
    let body = toile_core::Body::new(m);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(12, 20, 17));
    // the cover: portrait, 3:4, as big as fits
    let ch = (rect.height() - 34.0).max(120.0);
    let cwid = (ch * 0.75).min(rect.width() - 28.0);
    let ch = cwid / 0.75;
    let cover = egui::Rect::from_center_size(rect.center() - vec2(0.0, 8.0), vec2(cwid, ch));
    app.cw.cover_rect = Some(cover);
    let ppp = ui.ctx().pixels_per_point();
    let scale = 0.8 * ppp.min(1.5);
    let (w, h) = (((cwid * scale) as usize).max(64), ((ch * scale) as usize).max(64));
    let paper = toile_core::studio::PAPER;
    if app.cw.studio.as_ref().map_or(true, |s| s.0 != paper) {
        app.cw.studio = Some((paper, toile_core::studio::backdrop(paper)));
    }
    let t0 = Instant::now();
    let looks: Vec<(u32, toile_core::fabric::Look)> = app.pat.pieces.iter().filter_map(|p| p.look.map(|l| (p.id, l))).collect();
    let cw = &mut app.cw;
    cw.scene.update_body(&body);
    match &app.snap {
        Some(s) => cw.scene.update_cloth(&s.topo, &s.pos, &s.normals, &s.strain),
        None => cw.scene.clear_cloth(),
    }
    let cam = toile_core::studio::camera_at(t, &body);
    let model: Vec<_> = cw.scene.draw_list_looks(&app.fabric, &looks, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
    let bd = &cw.studio.as_ref().unwrap().1;
    let mut full: Vec<_> = cw.scene.draw_list_looks(&app.fabric, &looks, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
    full.push(toile_core::render::DrawMesh { pos: &bd.0, nrm: &bd.1, uv: None, scalar: None, tris: &bd.2, shade: bd.3, two_sided: true, cast_shadow: false });
    let px = cw.renderer.render(&cam, &full, &toile_core::studio::theme(paper, false), w, h, 1).to_vec();
    let px_model = cw.renderer.render(&cam, &model, &toile_core::studio::theme(paper, true), w, h, 1).to_vec();
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
    let img_model = egui::ColorImage::from_rgba_unmultiplied([w, h], &px_model);
    cw.last_px = Some((w, h, px));
    cw.last_model = Some(px_model);
    match &mut cw.tex {
        Some(tx) => tx.set(img, egui::TextureOptions::LINEAR),
        None => cw.tex = Some(ui.ctx().load_texture("cover", img, egui::TextureOptions::LINEAR)),
    }
    match &mut cw.tex_model {
        Some(tx) => tx.set(img_model, egui::TextureOptions::LINEAR),
        None => cw.tex_model = Some(ui.ctx().load_texture("cover-model", img_model, egui::TextureOptions::LINEAR)),
    }
    cw.render_ms = t0.elapsed().as_secs_f32() * 1000.0;
    let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let (photo, model_tex) = match &cw.frozen {
        Some((a, b, _)) => (a.id(), b.id()),
        None => (cw.tex.as_ref().unwrap().id(), cw.tex_model.as_ref().unwrap().id()),
    };
    painter.image(photo, cover, uv, Color32::WHITE);
    // ---- the magazine ----
    let p = ui.painter_at(cover);
    let s = cwid / 100.0; // a cover "unit"
    let cream = Color32::from_rgb(238, 232, 216);
    let soft = Color32::from_rgb(196, 210, 200);
    let pink = Color32::from_rgb(255, 128, 170);
    let (x0, x1) = (cover.left() + 6.0 * s, cover.right() - 6.0 * s);
    let (month, year, doy) = issue_date();
    // the top line, small and spaced out
    spaced(&p, pos2(x0, cover.top() + 4.0 * s), &format!("Nº {} · {} {year}", 1 + doy / 7, month.to_uppercase()), style::sans(1.7 * s), soft, 0.35 * s, false);
    spaced(&p, pos2(x1, cover.top() + 4.0 * s), "PATTERN & DRAPE", style::sans(1.7 * s), soft, 0.35 * s, true);
    // the masthead, spread across the top, behind the model
    let mast = "TOILE";
    let font = style::serif(30.0 * s);
    let widths: Vec<f32> = mast.chars().map(|c| p.layout_no_wrap(c.to_string(), font.clone(), cream).size().x).collect();
    let gap = ((x1 - x0) - widths.iter().sum::<f32>()) / (mast.len() as f32 - 1.0);
    let mut x = x0;
    for (c, wd) in mast.chars().zip(&widths) {
        p.text(pos2(x, cover.top() + 5.0 * s), egui::Align2::LEFT_TOP, c.to_string(), font.clone(), cream);
        x += wd + gap;
    }
    // the model, in front of the title
    p.image(model_tex, cover, uv, Color32::WHITE);
    // the photographer's flash
    if app.cw.frozen.is_none() {
        let f = toile_core::studio::flash_at(t);
        if f > 0.01 {
            p.rect_filled(cover, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, (f * 90.0) as u8));
        }
    }
    // cover lines down the right: a small pink label, a line in italics
    let garment = garment_words(app);
    let cap = |g: &str| {
        let mut c = g.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    let size_line = app.size.map_or("made to measure".to_string(), |z| format!("cut for size {z}"));
    let lines = [
        ("THE LOOK", format!("{}, {}", cap(&garment), size_line)),
        ("THE CLOTH", format!("{}, and how it moves", app.fabric.label)),
        ("THE PATTERN", format!("{} pieces to print at home", app.pat.pieces.iter().filter(|p| !p.construction).count())),
    ];
    let mut y = cover.top() + 58.0 * s;
    for (label, text) in lines {
        spaced(&p, pos2(x1, y), label, style::sans(1.5 * s), pink, 0.4 * s, true);
        y += 2.4 * s;
        halo_text(&p, pos2(x1, y), egui::Align2::RIGHT_TOP, &text, style::serif_italic(3.0 * s), cream);
        y += 6.2 * s;
    }
    // the headline, bottom left, under a short pink rule
    p.hline(x0..=x0 + 14.0 * s, cover.bottom() - 17.0 * s, egui::Stroke::new((0.25 * s).max(1.0), pink));
    halo_text(&p, pos2(x0, cover.bottom() - 15.8 * s), egui::Align2::LEFT_TOP, &format!("The {}", cap(&garment)), style::serif(6.5 * s), cream);
    halo_text(&p, pos2(x0, cover.bottom() - 8.8 * s), egui::Align2::LEFT_TOP, "issue", style::serif_italic(6.5 * s), cream);
    // a small barcode
    let (bw, bh) = (11.0 * s, 5.0 * s);
    let br = egui::Rect::from_min_size(pos2(x1 - bw, cover.bottom() - 4.5 * s - bh), vec2(bw, bh));
    p.rect_filled(br.expand(0.8 * s), 1.0, cream.gamma_multiply(0.92));
    let mut k = 7u32 + doy as u32;
    let mut bx = br.left();
    while bx < br.right() - 0.5 {
        k = k.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let bwid = (1 + (k >> 16) % 3) as f32 * 0.22 * s;
        if (k >> 8) % 3 != 0 {
            p.rect_filled(egui::Rect::from_min_size(pos2(bx, br.top()), vec2(bwid, bh * 0.8)), 0.0, Color32::from_rgb(18, 30, 26));
        }
        bx += bwid + 0.2 * s;
    }
    // under the cover: which pose
    let (a, _, _) = toile_core::studio::shoot_at(t);
    let what = if app.cw.frozen.is_some() { "frozen cover · the shoot carries on".to_string() } else { format!("live · {}", toile_core::studio::POSES[a].name.to_lowercase()) };
    painter.text(pos2(cover.center().x, cover.bottom() + 6.0), egui::Align2::CENTER_TOP, what, FontId::monospace(11.0), style::MUTED);
    if app.pat.pieces.is_empty() {
        painter.text(cover.center(), egui::Align2::CENTER_CENTER, "Nothing to wear yet: draft or draw a garment first.", FontId::proportional(15.0), style::INK);
    }
    // an export in progress: the screenshot of the window arrives as an event
    if app.cw.export.is_some() {
        let shot = ui.ctx().input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(image) = shot {
            let path = app.cw.export.take().unwrap();
            let r = cover;
            let (iw, ih) = (image.size[0], image.size[1]);
            let (x0, y0) = (((r.left() * ppp) as usize).min(iw), ((r.top() * ppp) as usize).min(ih));
            let (x1, y1) = (((r.right() * ppp) as usize).min(iw), ((r.bottom() * ppp) as usize).min(ih));
            let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
            let mut rgba = Vec::with_capacity(w * h * 4);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    rgba.extend_from_slice(&image.pixels[yy * iw + xx].to_array());
                }
            }
            match std::fs::write(&path, toile_core::png::encode_rgba(w, h, &rgba)) {
                Ok(()) => app.toast(format!("Saved the cover to {}.", path.display())),
                Err(e) => app.toast(format!("Couldn't save the cover: {e}")),
            }
        } else {
            ui.ctx().request_repaint();
        }
    }
}

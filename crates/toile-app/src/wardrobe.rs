//! The wardrobe: the full-window start screen (on launch and after New) with every garment
//! Toile can draft, grouped into Tops, Dresses and Bottoms, plus "Blank table", "Open a
//! project" and recent projects; and the "Add garments" pop-up that brings the same grid over
//! the editor to add garments to the current project.

use crate::app::{settings, ToileApp};
use crate::icons::{self, Icon, IconButton};
use crate::style;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke};
use std::path::PathBuf;
use toile_core::body::{size_preset, SIZE_NAMES};
use toile_core::draft::{Category, Garment, GARMENTS};

/// Most recently used projects (existing files only), newest first.
pub fn recents() -> Vec<PathBuf> {
    settings::load("recent").map(|v| v.split('|').map(PathBuf::from).filter(|p| p.is_file()).collect()).unwrap_or_default()
}

/// Put a project at the front of the recent list.
pub fn remember(path: &std::path::Path) {
    let mut list = recents();
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(8);
    let v: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).filter(|s| !s.contains('|')).collect();
    settings::save("recent", &v.join("|"));
}

/// "27 Oct 2026" for a file's modification time.
fn file_date(p: &std::path::Path) -> String {
    let Ok(t) = std::fs::metadata(p).and_then(|m| m.modified()) else { return String::new() };
    let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) else { return String::new() };
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = (d.as_secs() / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {} {year}", M[(month - 1) as usize])
}

/// Body summary for the size picker: "size M · 168 cm" (or "custom · 171 cm").
fn body_label(app: &ToileApp) -> String {
    format!("Body: {} · {}", app.size.map_or("custom".to_string(), |s| format!("size {s}")), app.units.len(app.m.height))
}

fn set_size(app: &mut ToileApp, s: &'static str) {
    let pose = app.m;
    app.m = size_preset(s);
    app.m.arm_angle = pose.arm_angle;
    app.m.elbow_bend = pose.elbow_bend;
    app.m.leg_spread = pose.leg_spread;
    app.m.stride = pose.stride;
    app.size = Some(s);
    app.body_changed();
    app.frame_body();
    app.remember_body();
}

/// A garment tile: its sketch, name and (optionally) piece count. `on`: selected (pop-up).
fn tile(ui: &mut egui::Ui, g: Garment, w: f32, pic: f32, pieces: Option<usize>, on: bool) -> egui::Response {
    let h = pic + if pieces.is_some() { 58.0 } else { 40.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    let hov = resp.hovered();
    let fill = if on {
        style::ACCENT.gamma_multiply(0.14)
    } else if hov {
        Color32::from_rgb(31, 44, 39)
    } else {
        style::RAISED
    };
    p.rect_filled(r, 12.0, fill);
    p.rect_stroke(r, 12.0, Stroke::new(if on || hov { 1.6_f32 } else { 1.0_f32 }, if on { style::ACCENT } else if hov { style::ACCENT.gamma_multiply(0.6) } else { style::LINE }));
    let pr = Rect::from_center_size(pos2(r.center().x, r.top() + 10.0 + pic / 2.0), vec2(pic, pic));
    icons::paint_garment(p, pr, g, style::INK, style::ACCENT);
    p.text(pos2(r.center().x, pr.bottom() + 16.0), Align2::CENTER_CENTER, g.label(), FontId::proportional(14.5), style::INK);
    if let Some(n) = pieces {
        p.text(pos2(r.center().x, pr.bottom() + 35.0), Align2::CENTER_CENTER, format!("{n} pieces"), FontId::monospace(11.0), style::MUTED);
    }
    if on {
        // a tick in the corner
        let c = pos2(r.right() - 16.0, r.top() + 16.0);
        p.circle_filled(c, 11.0, style::ACCENT);
        p.line_segment([c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0)], Stroke::new(2.2_f32, style::PANEL));
        p.line_segment([c + vec2(-1.5, 4.0), c + vec2(5.0, -3.5)], Stroke::new(2.2_f32, style::PANEL));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A section heading: pink caps with a rule under it, and a count.
fn heading(ui: &mut egui::Ui, title: &str, count: Option<usize>) {
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title.to_uppercase()).size(15.0).strong().extra_letter_spacing(1.4).color(style::ACCENT));
        if let Some(n) = count {
            ui.label(RichText::new(n.to_string()).monospace().size(12.0).color(style::MUTED));
        }
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.left()..=r.right(), r.top() + 1.0, Stroke::new(1.5_f32, style::ACCENT.gamma_multiply(0.45)));
    ui.add_space(12.0);
}

/// Lay garments out as a grid of tiles; returns the one clicked.
fn grid(ui: &mut egui::Ui, items: &[Garment], tw: f32, pic: f32, counts: Option<&[(Garment, usize)]>, picked: &[Garment]) -> Option<Garment> {
    let gap = 14.0;
    let cols = (((ui.available_width() + gap) / (tw + gap)).floor() as usize).max(1);
    // stretch the tiles to fill the row
    let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let mut clicked = None;
    for row in items.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &g in row {
                let n = counts.and_then(|c| c.iter().find(|x| x.0 == g).map(|x| x.1));
                if tile(ui, g, w, pic, n, picked.contains(&g)).clicked() {
                    clicked = Some(g);
                }
            }
        });
        ui.add_space(gap);
    }
    clicked
}

/// A wide card for the Start row (blank table, open, a recent project).
fn card(ui: &mut egui::Ui, w: f32, title: &str, sub: &str, dashed: bool, paint_icon: impl FnOnce(&egui::Painter, Rect)) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 96.0), Sense::click());
    let p = ui.painter();
    let hov = resp.hovered();
    if dashed {
        p.rect_filled(r, 14.0, style::ACCENT.gamma_multiply(if hov { 0.12 } else { 0.06 }));
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, style::ACCENT), 7.0, 5.0));
    } else {
        p.rect_filled(r, 14.0, if hov { Color32::from_rgb(31, 44, 39) } else { style::RAISED });
        p.rect_stroke(r, 14.0, Stroke::new(1.0_f32, if hov { style::ACCENT.gamma_multiply(0.6) } else { style::LINE }));
    }
    let ir = Rect::from_min_size(r.min + vec2(18.0, 20.0), vec2(56.0, 56.0));
    paint_icon(p, ir);
    let tx = ir.right() + 16.0;
    let max_w = r.right() - tx - 12.0;
    let clip = |s: &str, n: usize| if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s.to_string() };
    let chars = ((max_w / 8.0) as usize).max(8);
    p.text(pos2(tx, r.center().y - 10.0), Align2::LEFT_CENTER, clip(title, chars), FontId::proportional(17.0), style::INK);
    p.text(pos2(tx, r.center().y + 13.0), Align2::LEFT_CENTER, clip(sub, (chars as f32 * 1.15) as usize), FontId::proportional(12.5), style::MUTED);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The full-window wardrobe.
pub fn screen(app: &mut ToileApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("wardrobe-top").frame(egui::Frame::none().fill(style::PANEL).inner_margin(egui::Margin::symmetric(24.0, 12.0))).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
            icons::paint_mark(ui.painter(), r, false);
            ui.label(RichText::new("Toile").italics().size(30.0).color(style::INK));
            ui.label(RichText::new("PATTERN & DRAPE STUDIO").monospace().size(11.5).color(style::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(IconButton::new(Icon::Open).label("Open project…")).on_hover_text("Open a .toile project (Ctrl+O)").clicked() {
                    app.open_project_dialog();
                }
                ui.add_space(6.0);
                ui.menu_button(RichText::new(body_label(app)).size(14.0), |ui| {
                    ui.label(RichText::new("Garments are drafted for this body").size(12.0).color(style::MUTED));
                    for s in SIZE_NAMES {
                        if ui.selectable_label(app.size == Some(s), RichText::new(format!("Size {s}")).strong()).clicked() {
                            set_size(app, s);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Custom measurements…").clicked() {
                        app.measure_win = true;
                        ui.close_menu();
                    }
                })
                .response
                .on_hover_text("The body garments are drafted for (remembered for next time)");
            });
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::none().fill(style::PANEL)).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail = ui.available_width();
            let w = (avail - 56.0).min(1240.0);
            let margin = ((avail - w) / 2.0).max(28.0);
            ui.horizontal(|ui| {
                ui.add_space(margin);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(26.0);
                    ui.label(RichText::new("Wardrobe").italics().size(46.0).color(style::INK));
                    ui.label(RichText::new("Pick a garment to start from (drafted to the body's measurements), or start with an empty table.").size(15.0).color(style::MUTED));
                    // start row: blank table, open, recent projects
                    heading(ui, "Start", None);
                    let rec = recents();
                    let gap = 14.0;
                    let cols = (((w + gap) / (270.0 + gap)).floor() as usize).max(1);
                    let cw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    let mut action: Option<StartAction> = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(gap, gap);
                        if card(ui, cw, "Blank table", "Draw your own pieces from scratch", true, |p, r| {
                            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                            p.extend(egui::Shape::dashed_line(&pts.map(|q| q + (r.center() - q) * 0.12), Stroke::new(1.5_f32, style::INK), 4.0, 3.0));
                            p.line_segment([r.center() - vec2(0.0, 11.0), r.center() + vec2(0.0, 11.0)], Stroke::new(2.4_f32, style::ACCENT));
                            p.line_segment([r.center() - vec2(11.0, 0.0), r.center() + vec2(11.0, 0.0)], Stroke::new(2.4_f32, style::ACCENT));
                        })
                        .clicked()
                        {
                            action = Some(StartAction::Blank);
                        }
                        if card(ui, cw, "Open a project", "A .toile file you saved before", false, |p, r| icons::paint(p, r.shrink(8.0), Icon::Open, style::INK, style::ACCENT)).clicked() {
                            action = Some(StartAction::Open);
                        }
                        for path in rec.iter().take(4) {
                            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                            let sub = format!("Recent · {}", file_date(path));
                            if card(ui, cw, &name, &sub, false, |p, r| icons::paint(p, r.shrink(8.0), Icon::Pattern, style::INK, style::ACCENT))
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                action = Some(StartAction::Recent(path.clone()));
                            }
                        }
                    });
                    // the garments, by section
                    for cat in Category::ALL {
                        let items: Vec<Garment> = GARMENTS.iter().copied().filter(|g| g.category() == cat).collect();
                        heading(ui, cat.label(), Some(items.len()));
                        if let Some(g) = grid(ui, &items, 168.0, 112.0, Some(&app.piece_counts), &[]) {
                            action = Some(StartAction::Garment(g));
                        }
                    }
                    ui.add_space(40.0);
                    match action {
                        Some(StartAction::Blank) => app.start_with(None),
                        Some(StartAction::Garment(g)) => app.start_with(Some(g)),
                        Some(StartAction::Open) => app.open_project_dialog(),
                        Some(StartAction::Recent(p)) => app.open_project_path(&p),
                        None => {}
                    }
                });
            });
        });
    });
    measurements_window(app, ctx);
}

enum StartAction {
    Blank,
    Open,
    Recent(PathBuf),
    Garment(Garment),
}

/// Custom measurements, from the wardrobe's body picker.
fn measurements_window(app: &mut ToileApp, ctx: &egui::Context) {
    if !app.measure_win {
        return;
    }
    let mut open = true;
    egui::Window::new("Body measurements").open(&mut open).collapsible(false).resizable(false).default_width(330.0).anchor(Align2::RIGHT_TOP, vec2(-24.0, 72.0)).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            crate::panels::body_tab(app, ui);
        });
        ui.add_space(6.0);
        if ui.button("Done").clicked() {
            app.measure_win = false;
        }
    });
    if !open || !app.measure_win {
        app.measure_win = false;
        app.remember_body();
    }
}

/// The "Add garments" pop-up over the editor: pick one or several, then add them below what's
/// on the table.
pub fn add_dialog(app: &mut ToileApp, ctx: &egui::Context) {
    if !app.add_open {
        return;
    }
    let screen = ctx.screen_rect();
    // dim everything behind, and swallow clicks on it
    egui::Area::new(egui::Id::new("add-dim")).fixed_pos(screen.min).order(egui::Order::Foreground).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(4, 9, 7, 160));
        if resp.clicked() {
            app.add_open = false;
        }
    });
    let w = (screen.width() - 80.0).clamp(360.0, 980.0);
    let h = (screen.height() - 80.0).clamp(300.0, 900.0);
    let mut close = false;
    let mut add = false;
    egui::Area::new(egui::Id::new("add-dialog")).order(egui::Order::Tooltip).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        egui::Frame::none().fill(style::PANEL).rounding(18.0).stroke(Stroke::new(1.0_f32, style::LINE)).inner_margin(egui::Margin::same(24.0)).show(ui, |ui| {
            ui.set_width(w - 48.0);
            ui.set_max_height(h - 48.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Add garments").italics().size(32.0).color(style::INK));
                    ui.label(RichText::new(format!("Drafted to the current body ({}) and placed below what's already on the table. Pick one or several.", body_label(app).trim_start_matches("Body: "))).size(13.5).color(style::MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.add(egui::Button::new(RichText::new("✕").size(16.0)).min_size(vec2(36.0, 36.0))).on_hover_text("Close (Esc)").clicked() {
                        close = true;
                    }
                });
            });
            egui::ScrollArea::vertical().max_height(h - 220.0).auto_shrink([false, true]).show(ui, |ui| {
                for cat in Category::ALL {
                    let items: Vec<Garment> = GARMENTS.iter().copied().filter(|g| g.category() == cat).collect();
                    heading(ui, cat.label(), None);
                    if let Some(g) = grid(ui, &items, 118.0, 78.0, None, &app.add_pick) {
                        if let Some(k) = app.add_pick.iter().position(|x| *x == g) {
                            app.add_pick.remove(k);
                        } else {
                            app.add_pick.push(g);
                        }
                    }
                }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                let n = app.add_pick.len();
                let summary = if n == 0 { "Nothing selected".to_string() } else { format!("{n} selected: {}", app.add_pick.iter().map(|g| g.label()).collect::<Vec<_>>().join(", ")) };
                ui.label(RichText::new(summary).monospace().size(12.5).color(style::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if n <= 1 { "Add garment".to_string() } else { format!("Add {n} garments") };
                    let btn = egui::Button::new(RichText::new(label).strong().color(style::PANEL)).fill(style::ACCENT).min_size(vec2(140.0, 38.0));
                    if ui.add_enabled(n > 0, btn).clicked() {
                        add = true;
                    }
                    if ui.add(egui::Button::new("Cancel").min_size(vec2(90.0, 38.0))).clicked() {
                        close = true;
                    }
                });
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if add {
        let picks = std::mem::take(&mut app.add_pick);
        app.add_garments(&picks);
        close = true;
    }
    if close {
        app.add_open = false;
        app.add_pick.clear();
    }
}

/// "Save changes before starting a new project?" — Save, Don't save, or Cancel.
pub fn save_prompt(app: &mut ToileApp, ctx: &egui::Context) {
    if !app.ask_new {
        return;
    }
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("save-dim")).fixed_pos(screen.min).order(egui::Order::Foreground).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(4, 9, 7, 160));
    });
    #[derive(PartialEq)]
    enum Choice {
        None,
        Save,
        Discard,
        Cancel,
    }
    let mut choice = Choice::None;
    egui::Area::new(egui::Id::new("save-dialog")).order(egui::Order::Tooltip).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        egui::Frame::none().fill(style::PANEL).rounding(16.0).stroke(Stroke::new(1.0_f32, style::LINE)).inner_margin(egui::Margin::same(24.0)).show(ui, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new("Save changes?").italics().size(28.0).color(style::INK));
            ui.add_space(4.0);
            ui.label(RichText::new(format!("“{}” has changes that haven't been saved. Save them before starting a new project?", app.project_name())).size(14.0).color(style::MUTED));
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("Don't save").min_size(vec2(110.0, 38.0))).clicked() {
                    choice = Choice::Discard;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = egui::Button::new(RichText::new("Save").strong().color(style::PANEL)).fill(style::ACCENT).min_size(vec2(110.0, 38.0));
                    if ui.add(btn).clicked() {
                        choice = Choice::Save;
                    }
                    if ui.add(egui::Button::new("Cancel").min_size(vec2(90.0, 38.0))).clicked() {
                        choice = Choice::Cancel;
                    }
                });
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        choice = Choice::Cancel;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        choice = Choice::Save;
    }
    match choice {
        Choice::None => {}
        Choice::Cancel => app.ask_new = false,
        Choice::Discard => app.discard_and_new(),
        Choice::Save => {
            app.ask_new = false;
            app.save_project();
            // only go on if the save went through (the file dialog can be cancelled)
            if !app.dirty() {
                app.discard_and_new();
            }
        }
    }
}

//! Left-hand controls: Body, Pattern and Fabric tabs.

use crate::app::{Selection, Tab, ToileApp, SPACINGS};
use crate::icons::{Icon, IconButton};
use crate::style::{self, section};
use eframe::egui::{self, RichText};
use toile_core::body::{size_preset, POSES, SIZE_NAMES};
use toile_core::fabric::PRINTS;
use toile_core::units::{Units, CM_PER_IN};
use toile_core::runner::Command;
use toile_core::Side;

pub fn controls(app: &mut ToileApp, ui: &mut egui::Ui) {
    // The panel must never grow with its content: a row that got wider (e.g. live seam lengths
    // while dragging a point) used to widen the panel, shifting the table under the pointer.
    let w = ui.available_width();
    ui.set_max_width(w);
    ui.horizontal(|ui| {
        for (t, icon, label) in [(Tab::Body, Icon::Body, "Body"), (Tab::Pattern, Icon::Pattern, "Pattern"), (Tab::Fabric, Icon::Fabric, "Fabric")] {
            if ui.add(IconButton::new(icon).label(label).selected(app.tab == t)).clicked() {
                app.tab = t;
            }
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // inset the content from the scroll area's own clip edge (frames, focus rings and
        // selected buttons reach a pixel or two past their rectangles)
        egui::Frame::none().inner_margin(egui::Margin { left: 4.0, right: 8.0, top: 0.0, bottom: 8.0 }).show(ui, |ui| match app.tab {
            Tab::Body => body_tab(app, ui),
            Tab::Pattern => pattern_tab(app, ui),
            Tab::Fabric => fabric_tab(app, ui),
        });
    });
}

fn slider(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, label: &str, suffix: &str, step: f64) -> egui::Response {
    ui.label(RichText::new(label).size(13.0));
    ui.add(egui::Slider::new(v, range).suffix(suffix).step_by(step).fixed_decimals(if step < 0.1 { 2 } else if step < 1.0 { 1 } else { 0 }))
}

/// A length slider: the value is stored in cm and shown/typed in the current units
/// (imperial: fractions to the nearest 1/16").
fn len_slider(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, label: &str, units: Units, metric_step: f64) -> egui::Response {
    ui.label(RichText::new(label).size(13.0));
    len_widget(ui, v, range, units, metric_step)
}

fn len_widget(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, units: Units, metric_step: f64) -> egui::Response {
    let step = if units.is_imperial() { CM_PER_IN / 16.0 } else { metric_step };
    ui.add(
        egui::Slider::new(v, range)
            .step_by(step)
            .custom_formatter(move |x, _| match units {
                Units::Metric => format!("{} cm", if metric_step < 1.0 { format!("{x:.1}") } else { format!("{x:.0}") }),
                Units::Imperial => units.len(x),
            })
            .custom_parser(move |t| units.parse(t)),
    )
}

/// Compact length slider for header rows.
pub fn len_slider_compact(ui: &mut egui::Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, units: Units) -> egui::Response {
    let old = ui.spacing().slider_width;
    ui.spacing_mut().slider_width = 70.0;
    let r = len_widget(ui, v, range, units, 0.1);
    ui.spacing_mut().slider_width = old;
    r
}

/// Undo checkpoint for a slider: once when a drag starts, or on a single click/keyboard change.
fn slider_checkpoint(app: &mut ToileApp, before: &(toile_core::Pattern, toile_core::body::Measurements), r: &egui::Response) {
    if r.drag_started() || (r.changed() && !r.dragged()) {
        app.history.push(before.clone());
    }
}

pub(crate) fn body_tab(app: &mut ToileApp, ui: &mut egui::Ui) {
    let before = (app.pat.clone(), app.m);
    section(ui, "Size block");
    ui.horizontal(|ui| {
        for s in SIZE_NAMES {
            if ui.selectable_label(app.size == Some(s), RichText::new(s).strong()).clicked() {
                app.history.push(before.clone());
                let pose = app.m;
                app.m = size_preset(s);
                app.m.arm_angle = pose.arm_angle;
                app.m.elbow_bend = pose.elbow_bend;
                app.m.leg_spread = pose.leg_spread;
                app.m.stride = pose.stride;
                app.size = Some(s);
                app.body_changed();
                app.frame_body();
            }
        }
    });
    section(ui, "Measurements");
    let u = app.units;
    let mut changed = false;
    let mut rs = Vec::new();
    rs.push(len_slider(ui, &mut app.m.height, 148.0..=198.0, "Height", u, 0.5));
    rs.push(len_slider(ui, &mut app.m.bust, 72.0..=132.0, "Bust girth", u, 0.5));
    rs.push(len_slider(ui, &mut app.m.waist, 54.0..=124.0, "Waist girth", u, 0.5));
    rs.push(len_slider(ui, &mut app.m.hip, 78.0..=138.0, "Hip girth", u, 0.5));
    rs.push(len_slider(ui, &mut app.m.shoulder, 32.0..=48.0, "Shoulder width", u, 0.5));
    for r in &rs {
        changed |= r.changed();
        slider_checkpoint(app, &before, r);
    }
    if changed {
        app.size = None;
    }
    section(ui, "Pose");
    let current = app.m.pose_name();
    ui.horizontal_wrapped(|ui| {
        for p in POSES.iter() {
            if ui.selectable_label(current == Some(p.name), RichText::new(p.name).strong()).clicked() && current != Some(p.name) {
                app.history.push(before.clone());
                app.m.set_pose(p);
                changed = true;
            }
        }
    });
    let mut ps = Vec::new();
    ps.push(slider(ui, &mut app.m.arm_angle, 10.0..=90.0, "Arm angle from body", "°", 1.0));
    ps.push(slider(ui, &mut app.m.elbow_bend, 0.0..=90.0, "Elbow bend", "°", 1.0));
    ps.push(slider(ui, &mut app.m.leg_spread, 0.0..=15.0, "Leg spread", "°", 0.5));
    ps.push(slider(ui, &mut app.m.stride, 0.0..=25.0, "Walking stride", "°", 0.5));
    for r in &ps {
        changed |= r.changed();
        slider_checkpoint(app, &before, r);
    }
    if changed {
        app.body_changed();
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new("Changing the body or pose re-drapes the garment. The pattern keeps its size, except dimensions whose formulas use a body measurement (height, bust, waist, hip, shoulder): those follow it.")
            .size(12.5)
            .color(style::MUTED),
    );
}

fn pattern_tab(app: &mut ToileApp, ui: &mut egui::Ui) {
    variables_section(app, ui);
    crate::refimg_ui::panel(app, ui);
    let u = app.units;

    section(ui, "Files");
    ui.label(RichText::new("Path for open and save. You can also drop an .svg or .json file onto the window.").size(12.0).color(style::MUTED));
    ui.add(egui::TextEdit::singleline(&mut app.io_path).desired_width(f32::INFINITY));
    ui.horizontal_wrapped(|ui| {
        if ui.button("Open SVG or JSON").clicked() {
            app.import_path();
        }
        if ui.button("Save JSON").clicked() {
            app.save_json();
        }
        if ui.button("Load sample SVG").clicked() {
            app.import_text("sample shell top", toile_core::io::SAMPLE_SVG);
        }
        if ui.button("Copy JSON").clicked() {
            let json = toile_core::io::pattern_to_json(&app.pat, &app.m);
            ui.output_mut(|o| o.copied_text = json);
            app.toast("Pattern JSON copied to the clipboard.");
        }
    });

    section(ui, "Pieces");
    if app.pat.pieces.is_empty() {
        ui.label(RichText::new("No pieces yet. Draft a garment or open a pattern.").color(style::MUTED));
    }
    let rows: Vec<(u32, String, Side, f64, bool)> = app.pat.pieces.iter().map(|p| (p.id, p.name.clone(), p.side, p.area(), p.construction)).collect();
    for (id, name, side, area, guide) in rows {
        let text = if guide { format!("{:<5}  {}", "GUIDE", name) } else { format!("{:<5}  {}   {}", side.label().to_uppercase(), name, u.area(area)) };
        let on = app.sel.piece == Some(id) || app.picked.contains(&id);
        if ui.add(egui::SelectableLabel::new(on, RichText::new(text).size(13.0))).clicked() {
            if ui.input(|i| i.modifiers.shift) {
                if !app.picked.contains(&id) {
                    app.picked.push(id);
                }
                app.sel = Selection { piece: Some(id), ..Default::default() };
            } else {
                app.select_only(Some(id));
            }
        }
    }
    if let Some(pid) = app.sel.piece {
        if app.pat.piece(pid).is_some() {
            inspector(app, ui, pid);
        }
    }

    section(ui, "Seam allowance");
    let mut allow = app.pat.print.allowance_cm;
    let r = len_slider_compact(ui, &mut allow, 0.0..=3.0, u);
    if r.changed() {
        if r.drag_started() || !r.dragged() {
            app.checkpoint();
        }
        app.pat.print.allowance_cm = allow;
    }
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        // the cutting lines grew or shrank: lay the printed sheets out again
        let pat = app.pat.clone();
        app.pat.print.arrange(&pat);
        app.sheet_fitted = false;
    }
    ui.label(RichText::new("Added around every piece (and inside every hole) as the cutting line, on the table and in the PDF.").size(12.0).color(style::MUTED));

    section(ui, "Seams");
    if app.pat.seams.is_empty() {
        ui.label(RichText::new("No seams. Switch the table to Sew and click two edges.").color(style::MUTED));
    }
    let mut remove = None;
    let seams = app.pat.seams.clone();
    for (i, s) in seams.iter().enumerate() {
        let (Some(pa), Some(pb)) = (app.pat.piece(s.a.0), app.pat.piece(s.b.0)) else { continue };
        let (la, lb) = (pa.edge_len(s.a.1), pb.edge_len(s.b.1));
        let d = (la - lb).abs();
        let label = format!("{} · {} ↔ {}", i + 1, pa.edge_names[s.a.1], pb.edge_names[s.b.1]);
        let detail = format!("{} / {}   {} / {}", short(&pa.name), short(&pb.name), u.num(la), u.len(lb));
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 5.0, style::SEAM_COLORS[i % style::SEAM_COLORS.len()]);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Unpick this seam").clicked() {
                    remove = Some(s.id);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    if ui.selectable_label(app.sel.seam == Some(s.id), RichText::new(label).size(13.0)).on_hover_text("Select, then press Delete to unpick").clicked() {
                        app.sel.seam = if app.sel.seam == Some(s.id) { None } else { Some(s.id) };
                        app.sel.corner = None;
                        app.sel_constraint = None;
                    }
                    let line = if d > 0.3 { format!("Δ{}  {detail}", u.num(d)) } else { detail };
                    let col = if d > 0.3 { style::WARN } else { style::MUTED };
                    ui.add(egui::Label::new(RichText::new(line).monospace().size(11.0).color(col)).truncate());
                });
            });
        });
    }
    if let Some(id) = remove {
        app.sel.seam = Some(id);
        app.sel.corner = None;
        app.sel_constraint = None;
        app.delete_selection();
    }
    ui.label(RichText::new("Numbers match the notches on the table. Δ means the two edges differ in length and will ease or pucker when sewn. Select a seam and press Delete to unpick it.").size(12.0).color(style::MUTED));

    constraints_section(app, ui);

    section(ui, "Print & PDF");
    ui.label(RichText::new("Paper size, margins, removing mirror twins and PDF export are in the Sheets workspace on the pattern table.").size(12.0).color(style::MUTED));
    if ui.add(IconButton::new(Icon::Page).label("Open Sheets")).clicked() {
        app.sheets = true;
        app.sheet_fitted = false;
    }
}

fn constraints_section(app: &mut ToileApp, ui: &mut egui::Ui) {
    section(ui, "Constraints");
    if app.pat.constraints.is_empty() {
        ui.label(RichText::new("None. Use the Constraints menu on the table (Equal length, Right angle, Parallel, Horizontal, Vertical, Dimension), or right-click an edge.").color(style::MUTED));
        return;
    }
    let u = app.units;
    let mut remove = None;
    let cons = app.pat.constraints.clone();
    for (k, c) in cons.iter().enumerate() {
        use toile_core::pattern::ConstraintKind as K;
        // what each side names: a piece edge, a piece corner, or a construction line
        let name_of = |r: (u32, usize), kind: toile_core::pattern::RefKind| -> Option<(String, String)> {
            let point = kind == toile_core::pattern::RefKind::Point;
            let mid = toile_core::pattern::is_mid(r);
            let idx = if mid { r.1 - toile_core::pattern::MID } else { r.1 };
            if let Some(p) = app.pat.piece(r.0) {
                if idx >= p.n() {
                    return None;
                }
                let what = match (point, mid) {
                    (true, true) => format!("middle of {}", p.edge_names[idx]),
                    (true, false) => format!("point {}", idx + 1),
                    _ => p.edge_names[idx].clone(),
                };
                return Some((what, short(&p.name)));
            }
            app.pat.is_line(r.0).then(|| {
                let what = match (point, mid) {
                    (true, true) => "middle of a construction line".to_string(),
                    (true, false) => format!("line end {}", idx + 1),
                    _ => "construction line".to_string(),
                };
                (what, "guide".to_string())
            })
        };
        let rk = c.kind.refs();
        let (Some((ea, pa)), Some((eb, pb))) = (name_of(c.a, rk[0]), name_of(c.b, rk[1])) else { continue };
        let label = if c.kind.single() { format!("{} · {}", k + 1, ea) } else { format!("{} · {} / {}", k + 1, ea, eb) };
        let (icon, detail) = match c.kind {
            K::DistanceX => (Icon::Dimension, format!("Horizontal {} · {pa} / {pb}", u.len(c.value.unwrap_or(0.0)))),
            K::DistanceY => (Icon::Dimension, format!("Vertical {} · {pa} / {pb}", u.len(c.value.unwrap_or(0.0)))),
            K::PointLine => (Icon::Dimension, format!("To line {} · {pa} / {pb}", u.len(c.value.unwrap_or(0.0)))),
            K::Equal => (Icon::Equal, format!("Equal · {pa} / {pb}   {}", u.len(app.pat.seg_len(c.a).unwrap_or(0.0)))),
            K::Perpendicular => (Icon::Perpendicular, format!("Right angle · {pa} / {pb}")),
            K::Parallel => (Icon::Parallel, format!("Parallel · {pa} / {pb}")),
            K::Length => (Icon::Dimension, format!("Length {} · {pa}", u.len(c.value.unwrap_or(0.0)))),
            K::Distance => (Icon::Dimension, format!("Distance {} · {pa} / {pb}", u.len(c.value.unwrap_or(0.0)))),
            K::Horizontal => (Icon::Horizontal, format!("Horizontal · {pa}")),
            K::Vertical => (Icon::Vertical, format!("Vertical · {pa}")),
            K::Midpoint => (Icon::Midpoint, format!("Midpoint · {pa} at the middle of {pb}")),
            K::Angle => (Icon::Angle, format!("Angle {:.1}° · {pa} / {pb}", c.value.unwrap_or(0.0))),
        };
        // the formula driving it, if any
        let detail = match app.pat.expr_of(c.id).filter(|e| toile_core::expr::is_formula(&e.expr)) {
            Some(e) => format!("{}  ← {}", detail, toile_core::expr::display(&e.expr, u.is_imperial())),
            None => detail,
        };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 8.0, style::CONSTRAINT);
            crate::icons::paint(ui.painter(), egui::Rect::from_center_size(r.center(), egui::vec2(11.0, 11.0)), icon, style::CONSTRAINT_INK, style::CONSTRAINT_INK);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Remove this constraint").clicked() {
                    remove = Some(c.id);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                if ui.selectable_label(app.sel_constraint == Some(c.id), RichText::new(label).size(13.0)).on_hover_text("Select, then press Delete to remove").clicked() {
                    app.sel_constraint = if app.sel_constraint == Some(c.id) { None } else { Some(c.id) };
                    app.sel.seam = None;
                }
                ui.add(egui::Label::new(RichText::new(detail).monospace().size(11.0).color(style::MUTED)).truncate());
            });
            });
        });
    }
    if let Some(id) = remove {
        app.delete_constraint(id);
    }
}

fn short(s: &str) -> String {
    if s.chars().count() > 14 { s.chars().take(13).collect::<String>() + "…" } else { s.to_string() }
}

fn inspector(app: &mut ToileApp, ui: &mut egui::Ui, pid: u32) {
    let before = (app.pat.clone(), app.m);
    egui::Frame::none().fill(style::RAISED).rounding(8.0).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
        let mut resim = false;
        let mut placement_drag = false;
        let mut action: Option<&str> = None;
        {
            let p = app.pat.piece_mut(pid).unwrap();
            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(f32::INFINITY));
            ui.horizontal(|ui| {
                for side in [Side::Front, Side::Back] {
                    if ui.selectable_label(p.side == side, side.label()).clicked() && p.side != side {
                        p.side = side;
                        resim = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Wraps around").size(13.0));
                for w in toile_core::pattern::Wrap::ALL {
                    if ui.selectable_label(p.wrap == w, w.label()).on_hover_text("Where the piece starts before draping: the torso, or around an arm (for sleeves)").clicked() && p.wrap != w {
                        p.wrap = w;
                        resim = true;
                    }
                }
            });
            let u = app.units;
            let on_arm = p.wrap.is_arm();
            let r1 = len_slider(ui, &mut p.place[1], -60.0..=60.0, if on_arm { "Placement along the arm" } else { "Placement height on body" }, u, 0.5);
            let r2 = len_slider(ui, &mut p.place[0], -40.0..=40.0, if on_arm { "Placement around the arm" } else { "Placement offset" }, u, 0.5);
            let r3 = len_slider(ui, &mut p.lift, 0.0..=4.0, "Starts on top by", u, 0.1).on_hover_text("For layers that overlap another piece (a wrap front, a lapel): how far outside the others it starts before draping");
            if r3.drag_stopped() || (r3.changed() && !r3.dragged()) {
                resim = true;
            }
            if r1.drag_stopped() || r2.drag_stopped() {
                resim = true;
                placement_drag = true;
            } else if (r1.changed() || r2.changed()) && !r1.dragged() && !r2.dragged() {
                resim = true;
            }
            if r1.drag_started() || r2.drag_started() || r3.drag_started() || (r3.changed() && !r3.dragged()) {
                app.history.push(before.clone());
            }
            if r1.dragged() || r2.dragged() || r1.changed() || r2.changed() || r1.hovered() || r2.hovered() {
                app.place_preview = Some((pid, std::time::Instant::now()));
            }
        }
        let p = app.pat.piece(pid).unwrap().clone();
        if let Some(e) = app.sel.edge.filter(|&e| e < p.n()) {
            ui.add_space(4.0);
            let seam = app.pat.seam_on(pid, e).map_or("free".to_string(), |k| format!("#{}", k + 1));
            ui.label(RichText::new(format!("{} · {} · seam {seam}", p.edge_names[e], app.units.len(p.edge_len(e)))).monospace().size(12.0));
            if ui.button(if p.ctrls[e].is_some() { "Straighten edge (C)" } else { "Curve edge (C)" }).clicked() {
                action = Some("curve");
            }
        } else if let Some(c) = app.sel.corner.filter(|&c| c < p.n()) {
            ui.label(RichText::new(format!("Point {}, {}", app.units.num(p.corners[c][0]), app.units.len(p.corners[c][1]))).monospace().size(12.0));
            if ui.button(RichText::new("Delete point").color(style::BAD)).clicked() {
                action = Some("delpt");
            }
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Symmetry").size(12.5).color(style::MUTED));
        if p.sym[0] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Left–right symmetric").size(12.5).color(style::ACCENT));
                if ui.small_button("Break").on_hover_text("Stop mirroring edits across the vertical middle line").clicked() {
                    action = Some("breakLR");
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.add(IconButton::new(Icon::MirrorLeft).label("Mirror left half")).on_hover_text("Rebuild the right half as the mirror image of the left half; edits then stay mirrored").clicked() {
                    action = Some("symL");
                }
                if ui.add(IconButton::new(Icon::MirrorRight).label("Mirror right half")).on_hover_text("Rebuild the left half as the mirror image of the right half; edits then stay mirrored").clicked() {
                    action = Some("symR");
                }
            });
        }
        if p.sym[1] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Top–bottom symmetric").size(12.5).color(style::ACCENT));
                if ui.small_button("Break").on_hover_text("Stop mirroring edits across the horizontal middle line").clicked() {
                    action = Some("breakUD");
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.add(IconButton::new(Icon::MirrorTop).label("Mirror top half")).on_hover_text("Rebuild the bottom half as the mirror image of the top half; edits then stay mirrored").clicked() {
                    action = Some("symT");
                }
                if ui.add(IconButton::new(Icon::MirrorBottom).label("Mirror bottom half")).on_hover_text("Rebuild the top half as the mirror image of the bottom half; edits then stay mirrored").clicked() {
                    action = Some("symB");
                }
            });
        }
        // left/right pair
        ui.add_space(4.0);
        ui.label(RichText::new("Mirrored pair").size(12.5).color(style::MUTED));
        match p.twin.and_then(|t| app.pat.piece(t.0)) {
            Some(q) => {
                let qn = q.name.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("Mirrored with {qn}")).size(12.5).color(style::ACCENT));
                    if ui.small_button("Unpair").on_hover_text("Stop the two from following each other's edits").clicked() {
                        action = Some("unpair");
                    }
                });
            }
            None => {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Duplicate as left").on_hover_text("Add a mirrored copy as the left one (this piece becomes the right one); the two stay paired and share their shape").clicked() {
                        action = Some("dupL");
                    }
                    if ui.button("Duplicate as right").on_hover_text("Add a mirrored copy as the right one (this piece becomes the left one); the two stay paired and share their shape").clicked() {
                        action = Some("dupR");
                    }
                });
            }
        }
        // surface override
        ui.add_space(4.0);
        let mut own = p.look.is_some();
        if ui.checkbox(&mut own, "Own surface").on_hover_text("Give this piece its own print, colour and sheen (the fabric's physics still come from the Fabric tab)").changed() {
            app.history.push(before.clone());
            let fl = app.fabric.look();
            if let Some(q) = app.pat.piece_mut(pid) {
                q.look = own.then_some(q.look.unwrap_or(fl));
            }
            app.render_key = None;
        }
        if let Some(mut look) = app.pat.piece(pid).and_then(|q| q.look) {
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for pr in PRINTS {
                    if ui.selectable_label(look.print == pr, pr.label()).clicked() && look.print != pr {
                        app.history.push(before.clone());
                        look.print = pr;
                        changed = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                let r = ui.color_edit_button_srgb(&mut look.color);
                if r.changed() {
                    changed = true;
                }
                ui.label("Colour");
            });
            let mut sheen = look.sheen as f64;
            if slider(ui, &mut sheen, 0.0..=1.0, "Sheen", "", 0.05).changed() {
                look.sheen = sheen as f32;
                changed = true;
            }
            if changed {
                if let Some(q) = app.pat.piece_mut(pid) {
                    q.look = Some(look);
                }
                app.render_key = None;
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(format!("Duplicate as {}", p.side.flip().label()))
                .on_hover_text("Add the other side's piece: the mirror image, as it lies on the table seen from outside, paired with this one so they keep sharing their shape (unless this piece is already in a pair)")
                .clicked()
            {
                action = Some("dup");
            }
            if ui.button(RichText::new("Delete piece").color(style::BAD)).clicked() {
                action = Some("del");
            }
        });
        match action {
            Some("curve") => {
                if let Some(e) = app.sel.edge {
                    app.toggle_curve(pid, e);
                }
                return;
            }
            Some("dupL") | Some("dupR") => {
                app.duplicate_mirrored(pid, action == Some("dupL"));
                return;
            }
            Some("unpair") => {
                app.unpair(pid);
                return;
            }
            Some("symT") | Some("symB") => {
                app.make_symmetric_any(pid, true, action == Some("symT"));
                return;
            }
            Some("breakLR") | Some("breakUD") => {
                app.break_symmetry(pid, if action == Some("breakLR") { 0 } else { 1 });
                return;
            }
            Some("symL") | Some("symR") => {
                app.make_symmetric(pid, action == Some("symR"));
                return;
            }
            Some("delpt") => {
                if let Some(c) = app.sel.corner {
                    if app.pat.delete_corner_linked(pid, c, true) {
                        app.sel.corner = None;
                        resim = true;
                    } else {
                        app.toast("A piece needs at least three points.");
                    }
                }
            }
            Some("dup") => {
                if let Some(id) = app.pat.duplicate_opposite(pid) {
                    let (a, b) = (p.name.clone(), app.pat.piece(id).map(|q| q.name.clone()).unwrap_or_default());
                    app.sel = Selection { piece: Some(id), ..Default::default() };
                    app.toast(format!("Added {b}. Sew it to {a} with the Sew tool."));
                    resim = true;
                }
            }
            Some("del") => {
                app.pat.delete_piece(pid);
                app.select_only(None);
                resim = true;
            }
            _ => {}
        }
        if (resim || action.is_some()) && !placement_drag && app.pat.fingerprint() != before.0.fingerprint() {
            app.history.push(before.clone());
        }
        if resim {
            app.resim_now();
        }
    });
}

fn fabric_tab(app: &mut ToileApp, ui: &mut egui::Ui) {
    section(ui, "Fabric");
    let presets = app.fabrics.clone();
    for (i, f) in presets.iter().enumerate() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 5.0, style::c32(f.color));
            let txt = RichText::new(format!("{}   {} g/m²", f.label, f.weight)).size(13.0);
            if ui.selectable_label(app.fabric_idx == Some(i), txt).clicked() {
                app.fabric_idx = Some(i);
                app.fabric = f.clone();
                app.fabric_changed();
            }
        });
    }
    section(ui, "Surface");
    let own = app.pat.pieces.iter().filter(|p| p.look.is_some()).count();
    if own > 0 {
        ui.label(RichText::new(format!("{own} piece{} use their own surface (Pattern tab: select a piece, tick Own surface).", if own == 1 { "" } else { "s" })).size(12.0).color(style::MUTED));
    }
    ui.horizontal_wrapped(|ui| {
        for p in PRINTS {
            if ui.selectable_label(app.fabric.print == p, p.label()).clicked() {
                app.fabric.print = p;
                app.render_key = None;
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.color_edit_button_srgb(&mut app.fabric.color).changed() {
            app.render_key = None;
        }
        ui.label("Base colour");
    });
    let mut sheen = app.fabric.sheen as f64;
    if slider(ui, &mut sheen, 0.0..=1.0, "Sheen", "", 0.05).changed() {
        app.fabric.sheen = sheen as f32;
        app.render_key = None;
    }
    section(ui, "Physical properties");
    let mut ch = false;
    ch |= slider(ui, &mut app.fabric.weight, 40.0..=500.0, "Weight", " g/m²", 5.0).changed();
    ch |= slider(ui, &mut app.fabric.stretch, 0.0..=100.0, "Stretch", "", 1.0).changed();
    ch |= slider(ui, &mut app.fabric.bend, 0.0..=130.0, "Bending stiffness", "", 1.0).changed();
    ch |= slider(ui, &mut app.fabric.friction, 0.0..=1.0, "Friction on body", "", 0.05).changed();
    if ch {
        app.fabric_idx = None;
        app.sim.send(Command::SetFabric(app.fabric.clone()));
    }
    section(ui, "Simulation mesh");
    ui.horizontal(|ui| {
        for (label, h) in SPACINGS {
            if ui.selectable_label((app.spacing - h).abs() < 1e-6, label).clicked() && (app.spacing - h).abs() > 1e-6 {
                app.spacing = h;
                app.resim_now();
            }
        }
    });
    ui.label(RichText::new("Particle spacing on the fabric. Finer meshes drape more smoothly and cost more per step.").size(12.0).color(style::MUTED));
}

/// Variables: each garment's own (Length, Width, Sleeve…) grouped under it, then the person's
/// own. Sliders change them; dimensions use them in formulas (`tshirt.length + 2`).
fn variables_section(app: &mut ToileApp, ui: &mut egui::Ui) {
    section(ui, "Variables");
    app.pat.prune_vars();
    let u = app.units;
    let before = (app.pat.clone(), app.m);
    let mut groups: Vec<Option<String>> = Vec::new();
    for v in &app.pat.vars {
        if v.group.is_some() && !groups.contains(&v.group) {
            groups.push(v.group.clone());
        }
    }
    groups.push(None);
    if app.pat.vars.is_empty() {
        ui.label(RichText::new("Garments you add bring their own variables (length, width, sleeve) here. Add your own to use in dimensions.").size(12.5).color(style::MUTED));
    }
    let mut changed = false;
    let mut moved_var: Option<String> = None;
    let mut delete = None;
    let mut rename: Option<(String, String)> = None;
    for g in groups {
        let idx: Vec<usize> = (0..app.pat.vars.len()).filter(|&k| app.pat.vars[k].group == g).collect();
        if g.is_none() && idx.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(gar) = g.as_deref().and_then(|name| toile_core::draft::GARMENTS.iter().copied().find(|x| name == x.label() || name.starts_with(&format!("{} ", x.label())))) {
                let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                crate::icons::paint_garment(ui.painter(), r, gar, style::INK, style::ACCENT);
            }
            ui.label(RichText::new(g.clone().unwrap_or_else(|| "Your variables".into()).to_uppercase()).monospace().size(11.0).color(style::MUTED));
        });
        for k in idx {
            let name = app.pat.vars[k].name.clone();
            ui.horizontal(|ui| {
                let own = app.pat.vars[k].group.is_none();
                match app.var_rename.as_mut().filter(|r| r.0 == name) {
                    Some(r) => {
                        let te = ui.add(egui::TextEdit::singleline(&mut r.1).desired_width(140.0).font(egui::FontId::monospace(12.5)));
                        if r.2 {
                            te.request_focus();
                            r.2 = false;
                        }
                        if te.lost_focus() {
                            rename = Some((name.clone(), r.1.trim().to_string()));
                        }
                    }
                    None => {
                        if own {
                            if ui.add(egui::Label::new(RichText::new(&name).monospace().size(13.0).color(style::INK)).sense(egui::Sense::click())).on_hover_text("Double-click to rename (formulas that use it follow)").double_clicked() {
                                app.var_rename = Some((name.clone(), name.clone(), true));
                            }
                        } else {
                            ui.label(RichText::new(&app.pat.vars[k].label).size(13.0).color(style::INK));
                            ui.label(RichText::new(&name).monospace().size(11.0).color(style::MUTED)).on_hover_text("Use this name in a dimension's formula");
                        }
                    }
                }
                if own {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Delete this variable (dimensions using it keep their current value)").clicked() {
                            delete = Some(name.clone());
                        }
                    });
                }
            });
            let v = &mut app.pat.vars[k];
            let range = v.min..=v.max;
            let r = len_widget(ui, &mut v.value, range, u, 0.1);
            // pushed to an end of its range: once let go, the range grows that way
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                let span = (v.max - v.min).max(1.0);
                if v.value >= v.max - span * 0.002 {
                    v.max = (v.max + span * 0.5).ceil();
                }
                if v.value <= v.min + span * 0.002 && v.min > 0.0 {
                    v.min = (v.min - span * 0.5).max(0.0).floor();
                }
            }
            if r.drag_started() || (r.changed() && !r.dragged()) {
                app.history.push(before.clone());
            }
            if r.changed() {
                changed = true;
                moved_var = Some(name.clone());
            }
        }
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.add(IconButton::new(Icon::Dimension).label("New variable")).on_hover_text("A length you can use in dimensions (type its name in a dimension's value) and change with a slider").clicked() {
            app.checkpoint();
            let name = app.pat.free_var_name("var");
            app.pat.vars.push(toile_core::pattern::Variable { name: name.clone(), label: name.clone(), group: None, value: 10.0, min: 0.0, max: 200.0 });
            app.var_rename = Some((name.clone(), name, true));
        }
    });
    ui.label(RichText::new("In a dimension's value, type a name or a formula: length + 2, tshirt.width / 2, hip * 0.25. Body measurements work too: height, bust, waist, hip, shoulder.").size(11.5).color(style::MUTED));
    if let Some((old, new)) = rename {
        app.var_rename = None;
        if old != new && !new.is_empty() {
            app.checkpoint();
            match app.pat.rename_var(&old, &new) {
                Ok(()) => {
                    if let Some(v) = app.pat.vars.iter_mut().find(|v| v.name == new) {
                        v.label = new.clone();
                    }
                }
                Err(e) => app.toast(e),
            }
        }
    }
    if let Some(n) = delete {
        app.checkpoint();
        app.pat.delete_var(&n);
        app.toast(format!("Deleted {n}; dimensions that used it keep their value."));
    }
    if changed {
        app.vars_changed();
        // show the pieces it changes on the body in the fitting view, as the table edits do
        if let Some(n) = moved_var {
            let ids: Vec<u32> = app
                .pat
                .exprs
                .iter()
                .filter(|e| toile_core::expr::names(&e.expr).contains(&n))
                .filter_map(|e| app.pat.constraints.iter().find(|c| c.id == e.id))
                .flat_map(|c| [c.a.0, c.b.0])
                .filter(|id| app.pat.piece(*id).is_some())
                .collect();
            app.shape_preview = Some((ids, std::time::Instant::now()));
        }
    }
}

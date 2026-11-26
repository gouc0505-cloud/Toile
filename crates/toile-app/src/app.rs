//! Application state and frame orchestration.

use crate::style;
use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant};
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::runner::{Command, SimRunner, Snapshot};
use toile_core::scene::{SceneCache, View};
use toile_core::history::History;
use toile_core::print;
use toile_core::sketch::{self, Sketch};
use toile_core::pattern::{Anchor, ConstraintKind};
use toile_core::table::TableView;
use toile_core::units::Units;
use toile_core::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Body,
    Pattern,
    Fabric,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Edit,
    Sew,
    Draw,
    /// Add a persistent constraint between two edges (Length: also lengths and distances).
    Constrain(ConstraintKind),
    /// Draw straight construction lines that snap to piece corners.
    Construct,
    /// Measure between two points.
    Measure,
}

/// What fills the window: the wardrobe (start screen) or the studio (editor).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Wardrobe,
    Studio,
}

/// Something the Dimension tool can pick: a point (corner, line end or a segment's midpoint,
/// with its table position) or a segment (piece edge or construction line).
#[derive(Clone, Copy, PartialEq)]
pub enum DimPick {
    Point((u32, usize), [f64; 2]),
    Seg((u32, usize)),
}

/// The value box for a dimension being added or edited.
#[derive(Clone)]
pub struct DimEntry {
    pub kind: ConstraintKind,
    pub a: (u32, usize),
    pub b: (u32, usize),
    /// Constraint being edited (None: a new one).
    pub editing: Option<u32>,
    pub text: String,
    pub at: egui::Pos2,
    pub focus: bool,
    /// Highlighted autocomplete suggestion.
    pub pick: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DrawMode {
    Pen,
    Rect,
    /// Drag from the centre out to the radius.
    Circle,
}

#[derive(Clone, Copy, Default)]
pub struct Selection {
    pub piece: Option<u32>,
    pub corner: Option<usize>,
    pub edge: Option<usize>,
    pub seam: Option<u32>,
}

#[derive(Clone)]
pub enum TableDrag {
    Pan { start: egui::Pos2, off: [f64; 2] },
    /// Move every selected piece (table layout, or sheet positions in sheet mode).
    Move { start: egui::Pos2, items: Vec<(u32, [f64; 2])> },
    /// Drag a curve handle; with `bend` the curve itself passes through the pointer (Alt-drag on
    /// an edge). `imgs`: the edges mirroring it on a symmetric piece (with reflection signs; the
    /// edge itself when it crosses an axis, which pins its handle to that axis), about axes `ax`.
    Ctrl { pid: u32, i: usize, imgs: Vec<(usize, [f64; 2])>, ax: [Option<f64>; 2], bend: bool },
    /// Rubber-band selection from a screen point.
    Box { start: egui::Pos2, add: bool },
    /// Resize the selection with handle `handle` (0..8, clockwise from top-left).
    Resize { handle: usize, bb: [f64; 4], originals: Vec<Piece> },
    /// Drag a construction line's end.
    LineEnd { lid: u32, end: usize },
    /// Move points together (a point, an edge, or a multi-point selection): each point with its
    /// start position (table space) and per-axis signs (−1: a mirror image moving the other way);
    /// curve handles of edges whose ends move, with their start and how much they follow per
    /// axis; `lock` pins x / y when the move would break a symmetry (a point on an axis, or a
    /// point dragged together with its own mirror image), so it slides only along the axis.
    Points { items: Vec<((u32, usize), [f64; 2], [f64; 2])>, ctrls: Vec<(u32, usize, [f64; 2], [f64; 2])>, lock: [bool; 2] },
    /// Rubber-band selection of points (Alt-drag).
    BoxPoints { start: egui::Pos2, add: bool },
    /// Rotate the selected sheet pieces about `centre` (print space).
    Rotate { centre: [f64; 2], start_angle: f64, originals: Vec<(u32, toile_core::print::PrintItem)> },
    /// Drag one corner (`Some`) of a hole, or the whole hole (`None`), from its outline at the start.
    Hole { pid: u32, k: usize, corner: Option<usize>, orig: toile_core::pattern::Hole, start: [f64; 2] },
}

#[derive(Clone, Copy)]
pub enum StageDrag {
    Orbit,
    Pan,
    Grab { point: [f32; 3], normal: [f32; 3] },
}

pub const SPACINGS: [(&str, f64); 3] = [("Draft", 3.2), ("Standard", 2.5), ("Fine", 1.9)];

pub struct ToileApp {
    pub pat: Pattern,
    pub m: Measurements,
    pub body: Body,
    pub size: Option<&'static str>,
    /// Wardrobe (start screen) or studio.
    pub screen: Screen,
    /// The "Add garments" pop-up is open, and what's picked in it.
    pub add_open: bool,
    pub add_pick: Vec<Garment>,
    /// How many pieces each garment drafts to (shown on the wardrobe tiles).
    pub piece_counts: Vec<(Garment, usize)>,
    /// The wardrobe's custom-measurements window.
    pub measure_win: bool,
    pub garment: Garment,
    pub params: DraftParams,
    pub fabrics: Vec<Fabric>,
    pub fabric_idx: Option<usize>,
    pub fabric: Fabric,
    pub spacing: f64,
    pub view: View,
    pub show_form: bool,
    pub running: bool,
    pub tab: Tab,
    pub tool: Tool,
    pub sel: Selection,
    /// All selected pieces (box selection / shift-click); includes `sel.piece`.
    pub picked: Vec<u32>,
    pub history: History<(Pattern, Measurements)>,
    /// Re-drape automatically after every edit.
    pub auto_drape: bool,
    /// The pattern changed since the last drape (auto-drape off).
    pub stale: bool,
    /// Show the print sheet layout on the table instead of the drafting layout.
    pub sheets: bool,
    pub sheet_view: TableView,
    pub sheet_fitted: bool,
    pub pdf_path: String,
    /// Display units (metric cm or imperial inches).
    pub units: Units,
    /// Screen point and table point where the current table drag started.
    pub drag_anchor: Option<(egui::Pos2, [f64; 2])>,
    /// Copied pieces (Ctrl+C) and how many times they have been pasted.
    pub clipboard: Option<toile_core::pattern::Clip>,
    pub paste_count: u32,
    /// Construction line being drawn: where it starts.
    pub construct_from: Option<(Anchor, [f64; 2])>,
    /// Snapped point under the pointer for Construct / Measure / Dimension.
    pub snap_hover: Option<(Anchor, [f64; 2])>,
    /// Measure tool: first point and (once placed) second point, table space.
    pub measure: Option<([f64; 2], Option<[f64; 2]>)>,
    /// The edge or line the Measure tool measured (and the one under the pointer).
    pub measure_seg: Option<(u32, usize)>,
    pub measure_hover: Option<(u32, usize)>,
    /// Selected points (piece corners), across any pieces.
    pub sel_pts: Vec<(u32, usize)>,
    /// Top-left of the table canvas last frame (to keep the view still when the header resizes).
    pub canvas_min: Option<egui::Pos2>,
    /// Show this piece's landing spot on the body in the Fitting view (set while its placement
    /// sliders are touched).
    pub place_preview: Option<(u32, Instant)>,
    /// Pieces a variable just changed: outlined on the body in the fitting view for a moment.
    pub shape_preview: Option<(Vec<u32>, Instant)>,
    /// Last seen shape of each paired piece, to tell which side of a pair was just edited.
    pub twin_hashes: std::collections::HashMap<u32, u64>,
    /// Selected construction line.
    pub sel_line: Option<u32>,
    /// Dimension value entry box.
    pub dim_entry: Option<DimEntry>,
    /// First point picked with the Dimension tool (distance between two points).
    pub dim_first_point: Option<(u32, usize)>,
    /// Dimension tool: a line or edge picked first (then a point gives point-to-line distance,
    /// a click elsewhere its length).
    pub dim_first_seg: Option<(u32, usize)>,
    /// Dimension tool: two points picked; moving the mouse chooses horizontal / vertical /
    /// aligned, a click places it.
    pub dim_place: Option<((u32, usize), (u32, usize))>,
    /// What the Dimension tool would pick under the pointer.
    pub dim_hover: Option<DimPick>,
    /// The pointer on the table (table space), while a tool needs it.
    pub mouse_table: Option<[f64; 2]>,
    /// Catwalk workspace.
    pub catwalk: bool,
    pub cw: crate::catwalk_ui::CatwalkState,
    /// Open project file and the pattern fingerprint when it was last saved.
    pub project_path: Option<std::path::PathBuf>,
    pub saved_fp: u64,
    pub title_shown: String,
    /// Asking whether to save before starting a new project.
    pub ask_new: bool,
    /// The table's constraints panel is unfolded.
    pub cons_open: bool,
    /// Renaming a piece on the table: (piece, text, focus it, where).
    pub piece_rename: Option<(u32, String, bool, egui::Pos2)>,
    /// With `piece_rename`: the edge of that piece being renamed (else the piece itself).
    pub rename_edge: Option<usize>,
    /// While dragging points: how far off the constraints were at the start, and the last
    /// move they allowed.
    pub drag_r0: f64,
    pub drag_ok: [f64; 2],
    /// Renaming a variable: (old name, text being typed, focus it).
    pub var_rename: Option<(String, String, bool)>,
    /// The reference picture on the table.
    pub refimg: crate::refimg_ui::ImgUi,
    /// Where the table canvas is on screen.
    pub canvas_rect: Option<egui::Rect>,
    /// First edge picked with a constraint tool.
    pub constrain_first: Option<(u32, usize)>,
    /// Selected constraint (by id), for deleting.
    pub sel_constraint: Option<u32>,
    pub sew_first: Option<(u32, usize)>,
    pub draw_mode: DrawMode,
    pub draw_fold: bool,
    pub sketch: Option<Sketch>,
    /// Table point where a pen press started (a drag from here curves the incoming edge).
    pub pen_press: Option<[f64; 2]>,
    pub rect_start: Option<[f64; 2]>,
    /// Draw tool: what's drawn is cut out of the piece under it, as a hole.
    pub draw_hole: bool,
    /// Draw makes construction lines (the Draw row's *Construction* toggle).
    pub draw_construct: bool,
    /// x of the centre fold for the construction chain being drawn (Fold on).
    pub construct_fold: Option<f64>,
    /// The pointer on the table (screen), this frame.
    pub hover_scr: Option<egui::Pos2>,
    /// The selected hole: (piece, hole index).
    pub sel_hole: Option<(u32, usize)>,
    pub draw_hover: Option<[f64; 2]>,
    pub hover_edge: Option<(u32, usize)>,
    /// What was under the pointer when the table's context menu opened.
    pub ctx_hit: Option<toile_core::table::Hit>,
    pub table: TableView,
    pub table_fitted: bool,
    pub tdrag: Option<TableDrag>,
    pub foot: String,
    pub cam: Camera,
    pub sdrag: Option<StageDrag>,
    pub sim: SimRunner,
    pub snap: Option<Arc<Snapshot>>,
    rebuild_at: Option<Instant>,
    pub scene: SceneCache,
    pub renderer: Renderer,
    pub tex: Option<egui::TextureHandle>,
    pub render_key: Option<(u64, [u32; 6], usize, usize, usize)>,
    pub render_ms: f32,
    pub scene_key: Option<(u64, [u32; 6], usize, usize)>,
    pub last_change: Instant,
    pub theme: Theme,
    pub toast: Option<(String, Instant)>,
    pub io_path: String,
    pub obj_path: String,
    pub awaiting_obj: bool,
}

impl ToileApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style::apply(&cc.egui_ctx);
        // the body garments were last drafted for
        let (m, size) = load_body();
        let body = Body::new(m);
        let piece_counts = draft::GARMENTS
            .iter()
            .map(|&g| {
                let mut p = Pattern::default();
                draft::apply_draft(&mut p, g, &body, g.defaults(), false);
                (g, p.pieces.len())
            })
            .collect();
        let fabrics = fabric::presets();
        let fabric = fabrics[0].clone();
        let mut app = ToileApp {
            pat: Pattern::default(),
            m,
            body,
            size,
            screen: Screen::Wardrobe,
            add_open: false,
            add_pick: Vec::new(),
            piece_counts,
            measure_win: false,
            garment: Garment::Tshirt,
            params: Garment::Tshirt.defaults(),
            fabrics,
            fabric_idx: Some(0),
            fabric,
            spacing: 2.5,
            view: View::Fabric,
            show_form: true,
            running: true,
            tab: Tab::Pattern,
            tool: Tool::Edit,
            sel: Selection::default(),
            units: if settings::load("units").as_deref() == Some("in") { Units::Imperial } else { Units::Metric },
            constrain_first: None,
            construct_from: None,
            snap_hover: None,
            measure: None,
            measure_seg: None,
            measure_hover: None,
            sel_line: None,
            sel_pts: Vec::new(),
            canvas_min: None,
            place_preview: None,
            shape_preview: None,
            twin_hashes: std::collections::HashMap::new(),
            dim_entry: None,
            dim_first_point: None,
            dim_first_seg: None,
            dim_place: None,
            dim_hover: None,
            mouse_table: None,
            catwalk: false,
            cw: Default::default(),
            project_path: None,
            saved_fp: 0,
            title_shown: String::new(),
            ask_new: false,
            var_rename: None,
            refimg: Default::default(),
            canvas_rect: None,
            drag_r0: 0.0,
            drag_ok: [0.0, 0.0],
            piece_rename: None,
            rename_edge: None,
            cons_open: settings::load("cons_open").map_or(true, |v| v != "0"),
            ctx_hit: None,
            drag_anchor: None,
            clipboard: None,
            paste_count: 0,
            sel_constraint: None,
            picked: Vec::new(),
            history: History::default(),
            auto_drape: true,
            stale: false,
            sheets: false,
            sheet_view: TableView::default(),
            sheet_fitted: false,
            pdf_path: settings::load("pdf_dir")
                .map(|d| std::path::Path::new(&d).join("pattern.pdf").to_string_lossy().into_owned())
                .unwrap_or_else(|| "pattern.pdf".into()),
            sew_first: None,
            draw_mode: DrawMode::Pen,
            draw_fold: false,
            sketch: None,
            pen_press: None,
            rect_start: None,
            draw_hole: false,
            draw_construct: false,
            construct_fold: None,
            hover_scr: None,
            sel_hole: None,
            draw_hover: None,
            hover_edge: None,
            table: TableView::default(),
            table_fitted: false,
            tdrag: None,
            foot: String::new(),
            cam: Camera::default(),
            sdrag: None,
            sim: SimRunner::spawn(),
            snap: None,
            rebuild_at: None,
            scene: SceneCache::default(),
            renderer: Renderer::new(),
            tex: None,
            render_key: None,
            render_ms: 0.0,
            scene_key: None,
            last_change: Instant::now(),
            theme: Theme::default(),
            toast: None,
            io_path: "pattern.toile.json".into(),
            obj_path: "garment.obj".into(),
            awaiting_obj: false,
        };
        app.frame_body();
        app.history = History::default();
        app.saved_fp = app.project_fp();
        app
    }

    /// Leave the wardrobe for the studio with a fresh project: a drafted garment, or (None) a
    /// blank table.
    pub fn start_with(&mut self, g: Option<Garment>) {
        self.reset_project();
        self.remember_body();
        if let Some(g) = g {
            self.garment = g;
            self.params = g.defaults();
            self.draft(false);
            self.history = History::default();
            self.toast(format!("{}: drafted for {}. Change its length, width and sleeves under Variables in the Pattern tab, or add more garments (Add garment).", g.label(), self.size.map_or("your measurements".to_string(), |s| format!("size {s}"))));
        } else {
            self.tab = Tab::Pattern;
            crate::table_ui::set_tool(self, Tool::Draw);
            self.toast("Blank table: draw a piece (D), or add garments from the wardrobe (Add garment).");
        }
        self.saved_fp = self.project_fp();
        self.screen = Screen::Studio;
        self.table_fitted = false;
        self.force_resim();
    }

    /// Add garments to the current project, each drafted to the current body, below what's on
    /// the table (one undo step).
    pub fn add_garments(&mut self, gs: &[Garment]) {
        if gs.is_empty() {
            return;
        }
        self.checkpoint();
        let mut first = None;
        for &g in gs {
            self.garment = g;
            self.params = g.defaults();
            let append = !self.pat.pieces.is_empty();
            let id = draft::apply_draft(&mut self.pat, g, &self.body, self.params, append);
            first.get_or_insert(id);
        }
        self.apply_vars();
        self.select_only(first);
        self.table_fitted = false;
        self.sheet_fitted = false;
        let names: Vec<&str> = gs.iter().map(|g| g.label()).collect();
        self.toast(format!("Added {} to the table.", names.join(", ")));
        self.resim_now();
    }

    /// Save the current body for next time (the wardrobe drafts for it).
    pub fn remember_body(&self) {
        let m = &self.m;
        settings::save("body", &format!("{},{},{},{},{}", m.height, m.bust, m.waist, m.hip, m.shoulder));
        settings::save("size", self.size.unwrap_or("custom"));
    }

    // ------------------------------------------------------------ actions

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn frame_body(&mut self) {
        self.cam.target = [0.0, (self.body.h * 0.57) as f32, 0.0];
        self.cam.dist = (self.body.h * 2.2) as f32;
    }

    /// Record the current state for undo, before a change.
    pub fn checkpoint(&mut self) {
        self.history.push((self.pat.clone(), self.m));
    }

    fn restore(&mut self, state: (Pattern, Measurements)) {
        self.sel_pts.clear();
        self.pat = state.0;
        if state.1 != self.m {
            self.m = state.1;
            self.body = Body::new(self.m);
            self.size = None;
        }
        self.picked.retain(|id| self.pat.piece(*id).is_some());
        if self.sel.piece.map_or(false, |id| self.pat.piece(id).is_none()) {
            self.sel = Selection::default();
        }
        self.sel.corner = None;
        self.sel.edge = None;
        self.sel.seam = None;
        self.sketch = None;
        self.sew_first = None;
        self.constrain_first = None;
        self.sel_constraint = None;
        self.sel_line = None;
        self.sel_pts.clear();
        self.construct_from = None;
        self.construct_fold = None;
        self.dim_entry = None;
        self.dim_first_point = None;
        self.dim_first_seg = None;
        self.dim_place = None;
        self.resim_now();
    }

    pub fn undo(&mut self) {
        match self.history.undo((self.pat.clone(), self.m)) {
            Some(st) => {
                self.restore(st);
                self.toast("Undone. Ctrl+Shift+Z redoes.");
            }
            None => self.toast("Nothing to undo."),
        }
    }

    pub fn redo(&mut self) {
        match self.history.redo((self.pat.clone(), self.m)) {
            Some(st) => {
                self.restore(st);
                self.toast("Redone.");
            }
            None => self.toast("Nothing to redo."),
        }
    }

    pub fn select_only(&mut self, id: Option<u32>) {
        self.sel_hole = None;
        self.sel = Selection { piece: id, ..Default::default() };
        self.picked = id.into_iter().collect();
    }

    /// Delete whatever is selected: a seam first, then a point, then the selected pieces.
    /// On the Sheets view, Delete only leaves the selected pieces off the printout.
    pub fn delete_selection(&mut self) {
        if self.sheets {
            crate::sheets_ui::hide_picked(self);
            return;
        }
        if let Some(lid) = self.sel_line.take() {
            if self.pat.is_line(lid) {
                self.checkpoint();
                self.pat.delete_line(lid);
                self.toast("Removed the construction line.");
                return;
            }
        }
        if let Some(cid) = self.sel_constraint.take() {
            if self.pat.constraints.iter().any(|c| c.id == cid) {
                self.delete_constraint(cid);
                return;
            }
        }
        if let Some(sid) = self.sel.seam {
            if let Some(k) = self.pat.seams.iter().position(|s| s.id == sid) {
                self.checkpoint();
                self.pat.seams.remove(k);
                self.sel.seam = None;
                self.toast(format!("Unpicked seam {}.", k + 1));
                self.resim_now();
                return;
            }
            self.sel.seam = None;
        }
        if !self.sel_pts.is_empty() {
            self.checkpoint();
            // remember the points by position: deleting one (and its twin's match) renumbers others
            let pts: Vec<(u32, [f64; 2])> = self.sel_pts.iter().filter_map(|&(pid, c)| self.pat.piece(pid).filter(|p| c < p.n()).map(|p| (pid, p.corners[c]))).collect();
            let (mut gone, mut kept) = (0, 0);
            for (pid, q) in pts {
                let Some(c) = self.pat.piece(pid).and_then(|p| p.corners.iter().position(|x| (x[0] - q[0]).abs() < 1e-9 && (x[1] - q[1]).abs() < 1e-9)) else { continue };
                if self.pat.delete_corner_linked(pid, c, false) {
                    gone += 1;
                } else {
                    kept += 1;
                }
            }
            self.sel_pts.clear();
            self.sel.corner = None;
            self.toast(if kept > 0 { format!("Deleted {gone} points; {kept} kept because a piece needs at least three.") } else { format!("Deleted {gone} points.") });
            self.resim_now();
            return;
        }
        if let (Some(pid), Some(c)) = (self.sel.piece, self.sel.corner) {
            let before = (self.pat.clone(), self.m);
            if self.pat.delete_corner_linked(pid, c, true) {
                self.history.push(before);
                self.sel.corner = None;
                self.toast("Deleted the point.");
                self.resim_now();
            } else {
                self.toast("A piece needs at least three points.");
            }
            return;
        }
        let ids: Vec<u32> = if self.picked.is_empty() { self.sel.piece.into_iter().collect() } else { self.picked.clone() };
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in &ids {
            self.pat.delete_piece(*id);
        }
        self.select_only(None);
        self.toast(format!("Deleted {} piece{}.", ids.len(), if ids.len() == 1 { "" } else { "s" }));
        self.resim_now();
    }

    pub fn export_pdf(&mut self) {
        if self.pat.pieces.is_empty() {
            self.toast("There are no pieces to print.");
            return;
        }
        let pat = self.pat.clone();
        self.pat.print.sync(&pat);
        let title = self.pat.pieces.iter().map(|p| p.garment.clone()).filter(|g| !g.is_empty()).fold(Vec::<String>::new(), |mut v, g| {
            if !v.contains(&g) {
                v.push(g);
            }
            v
        });
        let title = if title.is_empty() { "Toile pattern".to_string() } else { format!("Toile pattern · {}", title.join(" + ")) };
        let bytes = print::export_pdf(&self.pat, &self.pat.print, &title, self.units);
        let path = self.pdf_path.trim().to_string();
        let sheets = self.pat.print.used_sheets(&self.pat).len();
        match std::fs::write(&path, bytes) {
            Ok(()) => self.toast(format!("Wrote {path}: {sheets} sheets plus a cover page with the assembly map.")),
            Err(e) => self.toast(format!("Couldn't write {path}: {e}")),
        }
    }

    /// Ask where to save the PDF (system file dialog), remember the folder, then export.
    pub fn export_pdf_dialog(&mut self) {
        if self.pat.pieces.is_empty() {
            self.toast("There are no pieces to print.");
            return;
        }
        let cur = std::path::PathBuf::from(self.pdf_path.trim());
        let name = cur.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "pattern.pdf".into());
        let dir = cur
            .parent()
            .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
            .map(|d| d.to_path_buf())
            .or_else(|| settings::load("pdf_dir").map(std::path::PathBuf::from).filter(|d| d.is_dir()))
            .or_else(|| std::env::current_dir().ok());
        let mut dlg = rfd::FileDialog::new().set_title("Save pattern as PDF").add_filter("PDF document", &["pdf"]).set_file_name(name);
        if let Some(d) = dir {
            dlg = dlg.set_directory(d);
        }
        let Some(mut path) = dlg.save_file() else { return };
        if path.extension().map_or(true, |e| !e.eq_ignore_ascii_case("pdf")) {
            path.set_extension("pdf");
        }
        if let Some(d) = path.parent() {
            settings::save("pdf_dir", &d.to_string_lossy());
        }
        self.pdf_path = path.to_string_lossy().into_owned();
        self.export_pdf();
    }

    /// Restart the simulation after a structural change (respects the auto-drape setting).
    pub fn resim_now(&mut self) {
        if !self.auto_drape {
            self.rebuild_at = None;
            self.stale = true;
            return;
        }
        self.force_resim();
    }

    /// Restart the simulation now, regardless of auto-drape.
    pub fn force_resim(&mut self) {
        self.stale = false;
        self.rebuild_at = None;
        self.sim.send(Command::Rebuild { pattern: Box::new(self.pat.clone()), body: Box::new(self.body.clone()), fabric: self.fabric.clone(), spacing: self.spacing });
        if !self.running {
            self.running = true;
            self.sim.send(Command::Run(true));
        }
    }

    /// Restart the simulation after edits settle (slider drags, point drags).
    pub fn resim_soon(&mut self) {
        if !self.auto_drape {
            self.stale = true;
            return;
        }
        self.rebuild_at = Some(Instant::now() + Duration::from_millis(260));
    }

    /// Body or pose changed: always re-drape (shortly, so slider drags don't restart it every frame).
    pub fn body_changed(&mut self) {
        self.body = Body::new(self.m);
        // formulas may use body measurements
        self.apply_vars();
        self.rebuild_at = Some(Instant::now() + Duration::from_millis(260));
    }

    /// Re-evaluate formulas and move the dimensions they drive; say so if one doesn't work out.
    pub fn apply_vars(&mut self) {
        let errs = self.pat.apply_vars(&toile_core::pattern::body_names(&self.m));
        if let Some((_, e)) = errs.first() {
            self.toast(format!("A dimension's formula doesn't work out: {e}."));
        }
    }

    /// A variable's slider moved.
    pub fn vars_changed(&mut self) {
        self.apply_vars();
        self.resim_soon();
    }

    pub fn set_units(&mut self, u: Units) {
        self.units = u;
        settings::save("units", u.label());
    }

    /// Re-satisfy constraints after an edit, keeping `locked` corners where the user put them.
    pub fn solve(&mut self, locked: &[(u32, usize)]) {
        if self.pat.constraints.is_empty() {
            return;
        }
        let r = self.pat.solve_constraints(locked);
        if r > 0.05 {
            self.toast(format!("Some constraints can't all be met (off by {}). Delete one in the Constraints list.", self.units.len(r)));
        }
    }

    pub fn add_constraint(&mut self, kind: ConstraintKind, a: (u32, usize), b: (u32, usize)) {
        let before = (self.pat.clone(), self.m);
        match self.pat.add_constraint(kind, a, b) {
            Ok(id) => {
                self.history.push(before);
                self.sel_constraint = Some(id);
                // one-shot: back to Edit; click the constraint again for another
                crate::table_ui::set_tool(self, Tool::Edit);
                let n = self.pat.constraints.len();
                self.toast(match kind {
                    ConstraintKind::Equal => format!("Constraint {n}: the second edge now matches the first ({}). They stay equal as you edit.", self.units.len(self.pat.piece(a.0).map_or(0.0, |p| p.edge_len(a.1)))),
                    ConstraintKind::Perpendicular => format!("Constraint {n}: the second edge now meets the first at 90°."),
                    ConstraintKind::Parallel => format!("Constraint {n}: the second edge now runs parallel to the first."),
                    ConstraintKind::Length | ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY | ConstraintKind::PointLine => format!("Constraint {n} added."),
                    ConstraintKind::Horizontal => format!("Constraint {n}: that edge is now level."),
                    ConstraintKind::Vertical => format!("Constraint {n}: that edge is now upright."),
                    ConstraintKind::Midpoint => format!("Constraint {n}: the point now stays at the middle of the line."),
                    ConstraintKind::Angle => format!("Constraint {n}: the angle is held."),
                });
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    /// Something that changes when the project changes (for the unsaved-changes marker).
    pub fn project_fp(&self) -> u64 {
        let mut h = self.pat.fingerprint();
        let m = self.m;
        for v in [m.height, m.bust, m.waist, m.hip, m.shoulder, m.arm_angle, m.elbow_bend, m.leg_spread, m.stride, self.fabric.weight, self.fabric.stretch, self.fabric.bend, self.fabric.friction, self.spacing] {
            h = (h ^ v.to_bits()).wrapping_mul(0x100000001b3);
        }
        h = (h ^ self.refimg.fingerprint()).wrapping_mul(0x100000001b3);
        h ^ ((self.fabric.color[0] as u64) << 3 ^ (self.fabric.color[1] as u64) << 11 ^ (self.fabric.color[2] as u64) << 19 ^ self.fabric.print as u64)
    }

    pub fn dirty(&self) -> bool {
        self.project_fp() != self.saved_fp
    }

    pub(crate) fn project_name(&self) -> String {
        self.project_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into())
    }

    /// Window title: "Toile · name.toile •" (dot = unsaved changes).
    pub fn title(&self) -> String {
        format!("Toile · {}{}", self.project_name(), if self.dirty() { " •" } else { "" })
    }

    pub fn new_project(&mut self) {
        if self.dirty() {
            // the pop-up asks: save, don't save, or cancel
            self.ask_new = true;
            return;
        }
        self.discard_and_new();
    }

    /// Start a new project without saving the current one.
    pub fn discard_and_new(&mut self) {
        self.ask_new = false;
        self.reset_project();
        // back to the wardrobe to pick what to make next
        self.screen = Screen::Wardrobe;
        self.saved_fp = self.project_fp();
        self.force_resim();
    }

    /// An empty, untitled project.
    fn reset_project(&mut self) {
        self.pat = Pattern::default();
        self.refimg.clear();
        self.history = History::default();
        self.select_only(None);
        self.sel_line = None;
        self.project_path = None;
        self.table_fitted = false;
        self.sheet_fitted = false;
        self.add_open = false;
        self.catwalk = false;
        self.sheets = false;
    }

    pub fn open_project_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Open a Toile project").add_filter("Toile project", &["toile"]).add_filter("Pattern JSON or SVG", &["json", "svg"]);
        if let Some(d) = settings::load("project_dir").map(std::path::PathBuf::from).filter(|d| d.is_dir()) {
            dlg = dlg.set_directory(d);
        }
        let Some(path) = dlg.pick_file() else { return };
        self.open_project_path(&path);
    }

    pub fn open_project_path(&mut self, path: &std::path::Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => return self.toast(format!("Couldn't open {}: {e}", path.display())),
        };
        let name = path.display().to_string();
        let is_project = path.extension().map_or(false, |e| e.eq_ignore_ascii_case("toile"));
        if !is_project && !text.trim_start().starts_with('{') {
            // an SVG pattern: import into the current project
            self.import_text(&name, &text);
            return;
        }
        match io::project_from_json(&text) {
            Ok(p) => {
                self.pat = p.pattern;
                if let Some(b) = p.body {
                    self.m = b;
                    self.size = None;
                    self.body = Body::new(b);
                    self.frame_body();
                }
                if let Some(f) = p.fabric {
                    self.fabric = f;
                    self.fabric_idx = self.fabrics.iter().position(|q| q.label == self.fabric.label && q.weight == self.fabric.weight);
                }
                if let Some(sp) = p.spacing {
                    self.spacing = sp;
                }
                if let Some(u) = p.units {
                    self.set_units(u);
                }
                self.refimg.set(p.references);
                self.history = History::default();
                self.select_only(None);
                self.sel_line = None;
                self.table_fitted = false;
                self.sheet_fitted = false;
                if let Some(d) = path.parent() {
                    settings::save("project_dir", &d.to_string_lossy());
                }
                self.screen = Screen::Studio;
                if is_project {
                    crate::wardrobe::remember(path);
                    self.project_path = Some(path.to_path_buf());
                    self.saved_fp = self.project_fp();
                } else {
                    self.project_path = None;
                    self.saved_fp = 0;
                }
                self.render_key = None;
                self.toast(format!("Opened {} ({} pieces).", self.project_name(), self.pat.pieces.len()));
                self.force_resim();
            }
            Err(e) => self.toast(format!("Couldn't read {name}: {e}")),
        }
    }

    pub fn save_project(&mut self) {
        match self.project_path.clone() {
            Some(p) => self.write_project(&p),
            None => self.save_project_as(),
        }
    }

    pub fn save_project_as(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Save the Toile project").add_filter("Toile project", &["toile"]).set_file_name(self.project_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "pattern.toile".into()));
        if let Some(d) = self.project_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).or_else(|| settings::load("project_dir").map(std::path::PathBuf::from)).filter(|d| d.is_dir()) {
            dlg = dlg.set_directory(d);
        }
        let Some(mut path) = dlg.save_file() else { return };
        if path.extension().map_or(true, |e| !e.eq_ignore_ascii_case("toile")) {
            path.set_extension("toile");
        }
        self.write_project(&path);
    }

    fn write_project(&mut self, path: &std::path::Path) {
        let text = io::project_to_json(&self.pat, &self.m, &self.fabric, self.spacing, self.units, &self.refimg.images());
        match std::fs::write(path, text) {
            Ok(()) => {
                crate::wardrobe::remember(path);
                self.project_path = Some(path.to_path_buf());
                self.saved_fp = self.project_fp();
                if let Some(d) = path.parent() {
                    settings::save("project_dir", &d.to_string_lossy());
                }
                self.toast(format!("Saved {}.", self.project_name()));
            }
            Err(e) => self.toast(format!("Couldn't save {}: {e}", path.display())),
        }
    }

    /// Apply the value typed into the dimension box.
    pub fn apply_dim_entry(&mut self) {
        let Some(d) = self.dim_entry.take() else { return };
        // an angle: plain degrees (a sum like `90 - 12` works too), no units or variables
        let kind = d.editing.and_then(|id| self.pat.constraints.iter().find(|c| c.id == id).map(|c| c.kind)).unwrap_or(d.kind);
        if kind == ConstraintKind::Angle {
            let t = d.text.trim().trim_end_matches('°').trim_end_matches("deg").trim();
            let Some(v) = t.parse::<f64>().ok().or_else(|| toile_core::expr::eval(t, &|_| None).ok()) else {
                self.toast(format!("Couldn't read \"{}\" as an angle in degrees.", d.text));
                self.dim_entry = Some(d);
                return;
            };
            let before = (self.pat.clone(), self.m);
            let res = match d.editing {
                Some(id) => self.pat.set_constraint_value(id, v).map(|_| id),
                None => self.pat.add_constraint_value(kind, d.a, d.b, Some(v)),
            };
            match res {
                Ok(id) => {
                    self.history.push(before);
                    self.sel_constraint = Some(id);
                    self.pat.exprs.retain(|e| e.id != id);
                    let r = self.pat.solve_constraints(&[]);
                    self.toast(if r > 0.05 { format!("Set to {v:.1}°, but other constraints pull against it.") } else { format!("Set to {v:.1}°. Double-click its label to change it.") });
                    crate::table_ui::set_tool(self, Tool::Edit);
                    self.resim_now();
                }
                Err(e) => {
                    self.pat = before.0;
                    self.toast(e);
                }
            }
            return;
        }
        let body = toile_core::pattern::body_names(&self.m);
        // a formula (it names a variable: `length + 2`), or a plain length
        let formula = if toile_core::expr::is_formula(&d.text) || (self.units.parse(&d.text).is_none() && toile_core::expr::eval(&d.text, &|_| None).is_err()) {
            match toile_core::expr::normalize(&d.text, self.units.is_imperial()) {
                Ok(f) => Some(f),
                Err(e) => {
                    self.toast(format!("Couldn't read \"{}\": {e}.", d.text));
                    self.dim_entry = Some(d);
                    return;
                }
            }
        } else {
            None
        };
        let v = match &formula {
            Some(f) => match toile_core::expr::eval(f, &|n| self.pat.lookup(n, &body)) {
                Ok(v) => v,
                Err(e) => {
                    self.toast(format!("Couldn't use \"{}\": {e}. Variables are listed in the Pattern tab.", d.text));
                    self.dim_entry = Some(d);
                    return;
                }
            },
            None => match self.units.parse(&d.text).or_else(|| toile_core::expr::eval(&d.text, &|_| None).ok()) {
                Some(v) => v,
                None => {
                    self.toast(format!("Couldn't read \"{}\" as a length.", d.text));
                    self.dim_entry = Some(d);
                    return;
                }
            },
        };
        let before = (self.pat.clone(), self.m);
        // a garment's own dimension keeps stretching its piece, whatever drives it now
        if let Some(id) = d.editing.filter(|id| self.pat.expr_of(*id).map_or(false, |e| e.stretch)) {
            if !(v > 0.05) {
                self.toast("Enter a value greater than zero.");
                self.dim_entry = Some(d);
                return;
            }
            let expr = formula.clone().unwrap_or_else(|| format!("{}", (v * 1000.0).round() / 1000.0));
            if let Some(e) = self.pat.exprs.iter_mut().find(|e| e.id == id) {
                e.expr = expr;
            }
            self.history.push(before);
            self.sel_constraint = Some(id);
            self.pat.apply_vars(&body);
            self.toast(format!("Set to {}.", match &formula {
                Some(f) => format!("{} = {}", toile_core::expr::display(f, self.units.is_imperial()), self.units.len(v)),
                None => self.units.len(v),
            }));
            crate::table_ui::set_tool(self, Tool::Edit);
            self.resim_now();
            return;
        }
        let res = match d.editing {
            Some(id) => self.pat.set_constraint_value(id, v).map(|_| id),
            None => self.pat.add_constraint_value(d.kind, d.a, d.b, Some(v)),
        };
        match res {
            Ok(id) => {
                self.history.push(before);
                self.sel_constraint = Some(id);
                // keep (or drop) the formula behind it; a garment dimension keeps stretching
                let stretch = self.pat.expr_of(id).map_or(false, |e| e.stretch);
                self.pat.exprs.retain(|e| e.id != id);
                if let Some(f) = &formula {
                    self.pat.exprs.push(toile_core::pattern::DimExpr { id, expr: f.clone(), stretch });
                }
                let r = self.pat.solve_constraints(&[]);
                let shown = match &formula {
                    Some(f) => format!("{} = {}", toile_core::expr::display(f, self.units.is_imperial()), self.units.len(v)),
                    None => self.units.len(v),
                };
                self.toast(if r > 0.05 {
                    format!("Set to {shown}, but other constraints pull against it (off by {}).", self.units.len(r))
                } else {
                    format!("Set to {shown}. Double-click the red label to change it.")
                });
                crate::table_ui::set_tool(self, Tool::Edit);
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn delete_constraint(&mut self, id: u32) {
        if let Some(k) = self.pat.constraints.iter().position(|c| c.id == id) {
            self.checkpoint();
            self.pat.constraints.remove(k);
            self.sel_constraint = None;
            self.toast(format!("Removed constraint {}.", k + 1));
        }
    }

    /// Mirror one half of a piece onto the other.
    /// Mirrored pairs share their shape: whichever side was edited since last frame (corner
    /// drags, resizing, constraints, symmetry...) is copied onto the other, mirrored.
    pub fn sync_twins(&mut self) {
        let pairs: Vec<(u32, u32)> = self.pat.pieces.iter().filter_map(|p| p.twin.filter(|t| p.id < t.0).map(|t| (p.id, t.0))).collect();
        let mut changed = false;
        let mut seen = std::collections::HashMap::new();
        for (a, b) in pairs {
            let (Some(ha), Some(hb)) = (self.pat.shape_hash(a), self.pat.shape_hash(b)) else { continue };
            let (ca, cb) = (self.twin_hashes.get(&a).copied(), self.twin_hashes.get(&b).copied());
            let src = match (ca == Some(ha), cb == Some(hb)) {
                (false, true) => Some(a),
                (true, false) => Some(b),
                _ => None,
            };
            if let Some(s) = src {
                changed |= self.pat.sync_twin_from(s);
            }
            for id in [a, b] {
                if let Some(h) = self.pat.shape_hash(id) {
                    seen.insert(id, h);
                }
            }
        }
        self.twin_hashes = seen;
        if changed && self.tdrag.is_none() {
            self.resim_soon();
        }
    }

    /// Duplicate a piece as its mirrored, paired left or right twin.
    pub fn duplicate_mirrored(&mut self, pid: u32, as_left: bool) {
        let before = (self.pat.clone(), self.m);
        if let Some(id) = self.pat.duplicate_mirrored(pid, as_left) {
            self.history.push(before);
            let (a, b) = (self.pat.piece(pid).map(|q| q.name.clone()).unwrap_or_default(), self.pat.piece(id).map(|q| q.name.clone()).unwrap_or_default());
            self.select_only(Some(id));
            self.toast(format!("Added {b}, mirrored and paired with {a}: edit either one and the other follows. Sew it like {a}."));
            self.resim_now();
        }
    }

    pub fn unpair(&mut self, pid: u32) {
        self.checkpoint();
        let other = self.pat.piece(pid).and_then(|p| p.twin).and_then(|t| self.pat.piece(t.0)).map(|q| q.name.clone()).unwrap_or_default();
        self.pat.unpair(pid);
        self.toast(format!("Unpaired from {other}: the two can now be edited separately."));
    }

    pub fn make_symmetric(&mut self, pid: u32, keep_right: bool) {
        self.make_symmetric_any(pid, false, keep_right);
    }

    /// Mirror one half of a piece onto the other: left/right (`across` false, `keep` = keep the
    /// right half) or top/bottom (`across` true, `keep` = keep the top half). The piece then
    /// keeps that symmetry while edited, until it's broken.
    pub fn make_symmetric_any(&mut self, pid: u32, across: bool, keep: bool) {
        let before = (self.pat.clone(), self.m);
        let half = match (across, keep) {
            (false, true) => "right",
            (false, false) => "left",
            (true, true) => "top",
            (true, false) => "bottom",
        };
        match self.pat.make_symmetric_any(pid, across, keep) {
            Ok(dropped) => {
                self.history.push(before);
                self.sel = Selection { piece: Some(pid), ..Default::default() };
                self.toast(if dropped > 0 {
                    format!("Mirrored the {half} half. {dropped} seam(s)/constraint(s) on the replaced half were removed; sew those edges again.")
                } else {
                    format!("Mirrored the {half} half onto the other side. It stays symmetric as you edit it, until you break the symmetry.")
                });
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    /// Stop keeping a piece's left–right (`axis` 0) or top–bottom (1) symmetry.
    pub fn break_symmetry(&mut self, pid: u32, axis: usize) {
        self.checkpoint();
        if let Some(p) = self.pat.piece_mut(pid) {
            p.sym[axis] = false;
        }
        self.toast(format!("Symmetry {} broken: each side can now be edited on its own.", if axis == 0 { "left–right" } else { "top–bottom" }));
    }

    /// Curve a straight edge or straighten a curved one.
    pub fn toggle_curve(&mut self, pid: u32, e: usize) {
        if self.pat.piece(pid).map_or(true, |p| e >= p.n()) {
            return;
        }
        self.checkpoint();
        self.pat.toggle_curve(pid, e);
        let next = self.pat.piece(pid).map_or(0, |p| p.next(e));
        self.solve(&[(pid, e), (pid, next)]);
        let curved = self.pat.piece(pid).map_or(false, |p| p.ctrls[e].is_some());
        self.toast(if curved { "Curved the edge: drag its round handle to shape it (Alt-drag any edge to bend it directly)." } else { "Straightened the edge." });
        self.resim_now();
    }

    pub fn draft(&mut self, append: bool) {
        self.checkpoint();
        let first = draft::apply_draft(&mut self.pat, self.garment, &self.body, self.params, append);
        self.apply_vars();
        self.select_only(Some(first));
        self.table_fitted = false;
        self.sheet_fitted = false;
        self.resim_now();
    }

    pub fn fabric_changed(&mut self) {
        self.sim.send(Command::SetFabric(self.fabric.clone()));
        self.render_key = None;
    }

    pub fn import_text(&mut self, name: &str, text: &str) {
        self.checkpoint();
        let is_json = name.to_lowercase().ends_with(".json") || text.trim_start().starts_with('{');
        if is_json {
            match io::pattern_from_json(text) {
                Ok((pat, body)) => {
                    let n = pat.pieces.len();
                    self.pat = pat;
                    if let Some(b) = body {
                        self.m = b;
                        self.size = None;
                        self.body = Body::new(b);
                        self.frame_body();
                    }
                    self.sel = Selection { piece: self.pat.pieces.first().map(|p| p.id), ..Default::default() };
                    self.table_fitted = false;
                    self.resim_now();
                    self.toast(format!("Opened {n} piece{} from {name}.", if n == 1 { "" } else { "s" }));
                }
                Err(e) => self.toast(e),
            }
        } else {
            match io::import_svg(text, &mut self.pat, &self.body) {
                Ok(mut pieces) => {
                    io::place_imported(&self.pat, &mut pieces);
                    let n = pieces.len();
                    self.sel = Selection { piece: pieces.first().map(|p| p.id), ..Default::default() };
                    self.pat.pieces.extend(pieces);
                    self.table_fitted = false;
                    self.tool = Tool::Sew;
                    self.resim_now();
                    self.toast(format!("Imported {n} piece{} from {name}. Sew the edges: click an edge, then the edge it joins.", if n == 1 { "" } else { "s" }));
                }
                Err(e) => self.toast(e),
            }
        }
    }

    pub fn import_path(&mut self) {
        let path = self.io_path.trim().to_string();
        match std::fs::read_to_string(&path) {
            Ok(text) => self.import_text(&path, &text),
            Err(e) => self.toast(format!("Couldn't open {path}: {e}")),
        }
    }

    pub fn save_json(&mut self) {
        let path = self.io_path.trim().to_string();
        let path = if path.to_lowercase().ends_with(".svg") { path.trim_end_matches(".svg").to_string() + ".toile.json" } else { path };
        match std::fs::write(&path, io::pattern_to_json(&self.pat, &self.m)) {
            Ok(()) => self.toast(format!("Saved the pattern to {path}.")),
            Err(e) => self.toast(format!("Couldn't save {path}: {e}")),
        }
    }

    /// Close the sketch in progress and add it as a new piece. On an invalid outline the sketch
    /// is kept so the last points can be undone.
    pub fn finish_sketch(&mut self, close_drag: Option<[f64; 2]>) {
        let Some(mut sk) = self.sketch.take() else { return };
        let before = (self.pat.clone(), self.m);
        if let (true, Some(f), Some(l)) = (sk.fold_mode, sk.fold, sk.last()) {
            if (l[0] - f).abs() > 1e-6 && sk.pts.len() >= 2 {
                sk.add([f, l[1]], None);
            }
        }
        let center = sk.fold;
        if self.draw_hole && !self.draw_construct {
            match sk.outline(close_drag) {
                Ok((c, k)) => {
                    let _ = &before;
                    if !self.add_hole(toile_core::pattern::Hole { corners: c, ctrls: k }) {
                        self.sketch = Some(sk);
                    }
                }
                Err(e) => {
                    self.toast(e);
                    self.sketch = Some(sk);
                }
            }
            return;
        }
        match sk.outline(close_drag).and_then(|(c, k)| sketch::into_piece(&mut self.pat, &self.body, c, k, center)) {
            Ok(id) if self.draw_construct => {
                self.history.push(before);
                self.make_construction(id);
                self.select_only(Some(id));
                self.toast("Added a construction shape: it moves and takes constraints as one part, and is never cut, printed or sewn.");
            }
            Ok(id) => {
                self.history.push(before);
                let name = self.pat.piece(id).map(|p| p.name.clone()).unwrap_or_default();
                self.select_only(Some(id));
                self.toast(format!("Added {name}. Set its side and placement on the Pattern tab, then sew it with the Sew tool."));
                self.resim_now();
            }
            Err(e) => {
                self.toast(e);
                self.sketch = Some(sk);
            }
        }
    }

    /// Turn a just-drawn piece into a construction shape (a guide that moves as one part).
    fn make_construction(&mut self, id: u32) {
        let k = self.pat.pieces.iter().filter(|p| p.construction).count() + 1;
        if let Some(p) = self.pat.piece_mut(id) {
            p.construction = true;
            p.name = format!("Guide {k}");
            p.garment.clear();
        }
        self.pat.print.items.remove(&id);
    }

    /// Cut a hole (table coordinates) out of the piece it's drawn on. Returns whether it worked.
    pub fn add_hole(&mut self, hole: toile_core::pattern::Hole) -> bool {
        let before = (self.pat.clone(), self.m);
        match self.pat.add_hole(hole) {
            Ok((pid, k)) => {
                self.history.push(before);
                self.select_only(Some(pid));
                self.sel_hole = Some((pid, k));
                let name = self.pat.piece(pid).map(|p| p.name.clone()).unwrap_or_default();
                self.toast(format!("Cut a hole in {name}. Drag its points to reshape it, drag inside it to move it; Delete removes it."));
                self.resim_now();
                true
            }
            Err(e) => {
                self.toast(e);
                false
            }
        }
    }

    /// A circle (centre, radius; table coordinates): a round piece, or a round hole.
    pub fn add_circle(&mut self, c: [f64; 2], r: f64) {
        let h = toile_core::pattern::Hole::circle(c, r);
        if self.draw_construct {
            // one solid guide shape: its arcs move together, like a piece
            self.checkpoint();
            match sketch::into_piece(&mut self.pat, &self.body, h.corners, h.ctrls, None) {
                Ok(id) => {
                    self.make_construction(id);
                    self.select_only(Some(id));
                    self.toast(format!("Added a construction circle {} across.", self.units.len(2.0 * r)));
                }
                Err(e) => self.toast(e),
            }
            return;
        }
        if self.draw_hole {
            self.add_hole(h);
            return;
        }
        self.checkpoint();
        match sketch::into_piece(&mut self.pat, &self.body, h.corners, h.ctrls, None) {
            Ok(id) => {
                self.select_only(Some(id));
                self.toast(format!("Added a circle {} across. Set its side and placement on the Pattern tab.", self.units.len(2.0 * r)));
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn add_rectangle(&mut self, a: [f64; 2], b: [f64; 2]) {
        if self.draw_construct {
            self.checkpoint();
            match sketch::into_piece(&mut self.pat, &self.body, sketch::rectangle(a, b), vec![None; 4], None) {
                Ok(id) => {
                    self.make_construction(id);
                    self.select_only(Some(id));
                    self.toast(format!("Added a construction rectangle, {} × {}.", self.units.num((a[0] - b[0]).abs()), self.units.len((a[1] - b[1]).abs())));
                }
                Err(e) => self.toast(e),
            }
            return;
        }
        if self.draw_hole {
            let corners = sketch::rectangle(a, b);
            let n = corners.len();
            self.add_hole(toile_core::pattern::Hole { corners, ctrls: vec![None; n] });
            return;
        }
        self.checkpoint();
        let corners = sketch::rectangle(a, b);
        match sketch::into_piece(&mut self.pat, &self.body, corners, vec![None; 4], None) {
            Ok(id) => {
                let (w, h) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
                self.select_only(Some(id));
                self.toast(format!("Added a {w:.1} × {h:.1} cm rectangle. Set its side and placement on the Pattern tab."));
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn add_seam(&mut self, a: (u32, usize), b: (u32, usize)) {
        let before = (self.pat.clone(), self.m);
        match self.pat.add_seam(a, b) {
            Ok(id) => {
                self.history.push(before);
                self.sel.seam = Some(id);
                let n = self.pat.seams.len();
                let (la, lb) = self.pat.seam_lengths(&self.pat.seams[n - 1]).unwrap_or((0.0, 0.0));
                let names = (
                    self.pat.piece(a.0).map(|p| p.edge_names[a.1].clone()).unwrap_or_default(),
                    self.pat.piece(b.0).map(|p| p.edge_names[b.1].clone()).unwrap_or_default(),
                );
                let d = (la - lb).abs();
                self.toast(if d > 0.3 { format!("Seam {n}: {} to {} · lengths differ by {d:.1} cm", names.0, names.1) } else { format!("Seam {n}: {} to {}", names.0, names.1) });
                self.resim_now();
            }
            Err(e) => self.toast(e),
        }
    }

    // ------------------------------------------------------------ frame

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(t) = self.rebuild_at {
            if Instant::now() >= t {
                self.force_resim();
            }
        }
        if let Some(s) = self.sim.latest() {
            if self.snap.as_ref().map_or(true, |o| o.frame != s.frame || !Arc::ptr_eq(o, &s)) {
                if let Some(obj) = &s.obj {
                    if self.awaiting_obj {
                        self.awaiting_obj = false;
                        let path = self.obj_path.trim().to_string();
                        match std::fs::write(&path, obj.as_bytes()) {
                            Ok(()) => self.toast(format!("Wrote the draped garment to {path}.")),
                            Err(e) => self.toast(format!("Couldn't write {path}: {e}")),
                        }
                    }
                }
                self.snap = Some(s);
            }
        } else if self.pat.pieces.is_empty() {
            self.snap = None;
        }
        // files dropped onto the window
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let name = f.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| f.name.clone());
            let text = if let Some(bytes) = &f.bytes {
                String::from_utf8_lossy(bytes).to_string()
            } else if let Some(p) = &f.path {
                std::fs::read_to_string(p).unwrap_or_default()
            } else {
                String::new()
            };
            if text.is_empty() {
                self.toast(format!("Couldn't read {name}."));
            } else if let Some(p) = f.path.as_ref().filter(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("toile"))) {
                self.open_project_path(&p.clone());
            } else {
                self.import_text(&name, &text);
                self.screen = Screen::Studio;
            }
        }
    }

    /// Keyboard shortcuts that work anywhere in the window (except while typing in a text field).
    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        use egui::Key;
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if cmd && pressed(Key::Z) {
            if shift { self.redo() } else { self.undo() }
            return;
        }
        if cmd && pressed(Key::Y) {
            self.redo();
            return;
        }
        if cmd && pressed(Key::R) {
            self.force_resim();
            return;
        }
        // copy / paste pieces (egui may report these as Copy/Paste events instead of key presses)
        let (copy_ev, paste_ev) = ctx.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
            )
        });
        if copy_ev || (cmd && pressed(Key::C)) {
            self.copy_selection(ctx);
            return;
        }
        if paste_ev || (cmd && pressed(Key::V)) {
            self.paste();
            return;
        }
        if cmd && pressed(Key::S) {
            if shift { self.save_project_as() } else { self.save_project() }
            return;
        }
        if cmd && pressed(Key::O) {
            self.open_project_dialog();
            return;
        }
        if cmd && pressed(Key::N) {
            self.new_project();
            return;
        }
        if cmd && pressed(Key::A) && !self.sheets {
            self.picked = self.pat.pieces.iter().map(|p| p.id).collect();
            self.sel.piece = self.picked.first().copied();
            return;
        }
        if cmd {
            return;
        }
        let draw = self.tool == Tool::Draw && !self.sheets;
        if pressed(Key::Escape) {
            self.construct_from = None;
            self.construct_fold = None;
            self.measure = None;
            self.measure_seg = None;
            self.dim_entry = None;
            self.dim_first_point = None;
            self.dim_first_seg = None;
            self.dim_place = None;
            self.constrain_first = None;
            self.sew_first = None;
            self.sel_pts.clear();
            self.sketch = None;
            self.pen_press = None;
            self.rect_start = None;
        }
        if draw && pressed(Key::Enter) {
            self.finish_sketch(None);
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            if draw && self.sketch.as_ref().map_or(false, |s| !s.is_empty()) {
                if let Some(sk) = self.sketch.as_mut() {
                    sk.undo();
                }
            } else if let Some((pid, k)) = self.sel_hole.take() {
                if self.pat.piece(pid).map_or(false, |p| k < p.holes.len()) {
                    self.checkpoint();
                    self.pat.piece_mut(pid).unwrap().holes.remove(k);
                    self.toast("Removed the hole.");
                    self.resim_now();
                }
            } else if self.refimg.mode == crate::refimg_ui::Mode::Adjust && self.refimg.remove_selected() {
                self.toast("Removed the reference image.");
            } else {
                self.delete_selection();
            }
        }
        if self.sheets && pressed(Key::R) {
            self.rotate_picked();
        }
        // F2 renames the selected edge (or piece)
        if !self.sheets && !self.catwalk && pressed(Key::F2) {
            if let Some(pid) = self.sel.piece {
                let at = self.canvas_rect.map_or(egui::pos2(300.0, 200.0), |r| r.center());
                if let Some(p) = self.pat.piece(pid) {
                    match self.sel.edge.filter(|e| *e < p.n()) {
                        Some(e) => {
                            self.piece_rename = Some((pid, p.edge_names[e].clone(), true, at));
                            self.rename_edge = Some(e);
                        }
                        None => {
                            self.piece_rename = Some((pid, p.name.clone(), true, at));
                            self.rename_edge = None;
                        }
                    }
                }
            }
        }
        if !self.sheets && pressed(Key::C) {
            match (self.sel.piece, self.sel.edge) {
                (Some(pid), Some(e)) => self.toggle_curve(pid, e),
                _ => self.toast("Click an edge first, then press C to curve or straighten it."),
            }
        }
        for (k, t) in [(Key::V, Tool::Edit), (Key::S, Tool::Sew), (Key::D, Tool::Draw), (Key::E, Tool::Constrain(ConstraintKind::Equal)), (Key::L, Tool::Constrain(ConstraintKind::Perpendicular)), (Key::P, Tool::Constrain(ConstraintKind::Parallel)), (Key::K, Tool::Constrain(ConstraintKind::Length)), (Key::H, Tool::Constrain(ConstraintKind::Horizontal)), (Key::I, Tool::Constrain(ConstraintKind::Vertical)), (Key::J, Tool::Constrain(ConstraintKind::Midpoint)), (Key::A, Tool::Constrain(ConstraintKind::Angle)), (Key::G, Tool::Construct), (Key::M, Tool::Measure)] {
            if pressed(k) && !self.sheets && !self.catwalk {
                // G: Draw with the Construction toggle on; D: Draw as it was left
                let t = match t {
                    Tool::Construct => {
                        self.draw_construct = true;
                        crate::table_ui::draw_tool(self)
                    }
                    Tool::Draw => crate::table_ui::draw_tool(self),
                    _ => t,
                };
                crate::table_ui::set_tool(self, t);
            }
        }
    }

    pub fn copy_selection(&mut self, ctx: &egui::Context) {
        let ids: Vec<u32> = if self.picked.is_empty() { self.sel.piece.into_iter().collect() } else { self.picked.clone() };
        if ids.is_empty() {
            self.toast("Select pieces to copy (click, Shift-click or box-select).");
            return;
        }
        let clip = self.pat.copy_pieces(&ids);
        // also put the pieces on the system clipboard as Toile JSON (paste into another Toile window)
        let mut tmp = toile_core::Pattern::default();
        tmp.pieces = clip.pieces.clone();
        tmp.seams = clip.seams.clone();
        tmp.constraints = clip.constraints.clone();
        let json = toile_core::io::pattern_to_json(&tmp, &self.m);
        ctx.output_mut(|o| o.copied_text = json);
        let (np, ns) = (clip.pieces.len(), clip.seams.len());
        self.clipboard = Some(clip);
        self.paste_count = 0;
        self.toast(format!(
            "Copied {np} piece{}{}. Ctrl+V pastes.",
            if np == 1 { "" } else { "s" },
            if ns > 0 { format!(" with {ns} seam{} between them", if ns == 1 { "" } else { "s" }) } else { String::new() }
        ));
    }

    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            self.toast("Nothing copied yet: select pieces and press Ctrl+C.");
            return;
        };
        self.checkpoint();
        self.paste_count += 1;
        let k = self.paste_count as f64 * 6.0;
        let ids = self.pat.paste(&clip, [k, -k]);
        self.picked = ids.clone();
        self.sel = Selection { piece: ids.last().copied(), ..Default::default() };
        if self.sheets {
            crate::sheets_ui::ensure_synced(self);
        }
        self.toast(format!("Pasted {} piece{}.", ids.len(), if ids.len() == 1 { "" } else { "s" }));
        self.resim_now();
    }

    pub fn rotate_picked(&mut self) {
        let ids: Vec<u32> = if self.picked.is_empty() { self.sel.piece.into_iter().collect() } else { self.picked.clone() };
        if ids.is_empty() {
            self.toast("Select a piece on the sheets to rotate it.");
            return;
        }
        self.checkpoint();
        let pat = self.pat.clone();
        self.pat.print.sync(&pat);
        for id in ids {
            if let Some(p) = pat.piece(id) {
                if !self.pat.print.is_hidden(id) {
                    self.pat.print.rotate(p);
                }
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            crate::icons::paint_mark(ui.painter(), r, false);
            ui.label(egui::RichText::new("Toile").italics().size(26.0).color(style::INK));
            ui.label(egui::RichText::new("PATTERN & DRAPE STUDIO").monospace().size(11.0).color(style::MUTED));
            ui.add_space(14.0);
            use crate::icons::{Icon, IconButton};
            if ui.add(IconButton::new(Icon::New).label("New")).on_hover_text("New project (Ctrl+N)").clicked() {
                self.new_project();
            }
            if ui.add(IconButton::new(Icon::Open).label("Open")).on_hover_text("Open a .toile project, or a pattern JSON/SVG (Ctrl+O)").clicked() {
                self.open_project_dialog();
            }
            if ui.add(IconButton::new(Icon::Save).label("Save").selected(self.dirty())).on_hover_text("Save the project (Ctrl+S); Ctrl+Shift+S saves as").clicked() {
                self.save_project();
            }
            if ui.add(IconButton::new(Icon::SaveAs).label("Save as")).on_hover_text("Save the project under a new name (Ctrl+Shift+S)").clicked() {
                self.save_project_as();
            }
            if ui.add(IconButton::new(Icon::AddGarment).label("Add garment")).on_hover_text("Add garments from the wardrobe to this project").clicked() {
                self.add_open = true;
                self.add_pick.clear();
            }
            ui.label(egui::RichText::new(format!("{}{}", self.project_name(), if self.dirty() { " •" } else { "" })).monospace().size(12.0).color(style::MUTED));
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Units").size(13.0).color(style::MUTED));
            for (u, label, tip) in [(Units::Metric, "cm", "Metric: centimetres"), (Units::Imperial, "in", "Imperial: inches, to the nearest 1/16\"")] {
                if ui.selectable_label(self.units == u, egui::RichText::new(label).strong()).on_hover_text(tip).clicked() && self.units != u {
                    self.set_units(u);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (n, ms) = self.snap.as_ref().map_or((0, 0.0), |s| (s.pos.len(), s.step_ms));
                let stat = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.label(egui::RichText::new(v).monospace().size(12.0).color(style::INK));
                    ui.label(egui::RichText::new(k).monospace().size(12.0).color(style::MUTED));
                };
                stat(ui, "render ms", format!("{:.0}", self.render_ms));
                stat(ui, "solver ms", format!("{ms:.1}"));
                stat(ui, "seams", self.pat.seams.len().to_string());
                stat(ui, "particles", n.to_string());
            });
        });
    }
}

impl eframe::App for ToileApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_twins();
        self.poll(ctx);
        self.keys(ctx);
        let title = self.title();
        if title != self.title_shown {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title_shown = title;
        }
        if self.screen == Screen::Wardrobe {
            crate::wardrobe::screen(self, ctx);
        } else {
            self.studio(ctx);
        }
        self.toast_ui(ctx);
    }
}

impl ToileApp {
    fn studio(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::none().fill(style::PANEL).inner_margin(egui::Margin::symmetric(16.0, 8.0)))
            .show(ctx, |ui| self.top_bar(ui));
        egui::SidePanel::left("controls").resizable(false).exact_width(318.0).frame(style::panel_frame()).show(ctx, |ui| {
            // lay the controls out in a fixed rectangle: a row that's too wide is clipped
            // instead of widening the panel (which left an unpainted gap beside it)
            let rect = ui.available_rect_before_wrap();
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
            // a little slack either side so frames and strokes on the edge aren't shaved off
            inner.set_clip_rect(rect.expand2(egui::vec2(10.0, 0.0)).intersect(ui.clip_rect()));
            crate::panels::controls(self, &mut inner);
            ui.allocate_rect(rect, egui::Sense::hover());
        });
        // the fitting view starts at about a quarter of the window
        let stage_w = (ctx.screen_rect().width() * 0.25).max(320.0);
        egui::SidePanel::right("fitting").resizable(true).default_width(stage_w).width_range(320.0..=1400.0).frame(egui::Frame::none().fill(style::PANEL)).show(ctx, |ui| {
            crate::stage_ui::stage(self, ui);
        });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(style::PANEL)).show(ctx, |ui| {
            crate::table_ui::table(self, ui);
        });
        crate::wardrobe::add_dialog(self, ctx);
        crate::wardrobe::save_prompt(self, ctx);
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        if self.toast.as_ref().map_or(false, |(_, at)| at.elapsed() >= Duration::from_millis(3600)) {
            self.toast = None;
        }
        if let Some((msg, _)) = self.toast.clone() {
            egui::Area::new(egui::Id::new("toast")).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -22.0)).interactable(false).show(ctx, |ui| {
                egui::Frame::none().fill(style::INK).rounding(8.0).inner_margin(egui::Margin::symmetric(16.0, 10.0)).show(ui, |ui| {
                    // as wide as the message needs (up to most of the window), so it reads on one
                    // or two lines rather than a narrow column
                    let max = (ctx.screen_rect().width() - 120.0).clamp(240.0, 760.0);
                    let natural = ui.painter().layout_no_wrap(msg.clone(), egui::FontId::proportional(13.5), style::PANEL).size().x;
                    ui.set_width(natural.min(max).ceil() + 1.0);
                    ui.add(egui::Label::new(egui::RichText::new(msg).color(style::PANEL).size(13.5)).wrap());
                });
            });
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        // repaint continuously only while something is moving; idle otherwise
        let moving = self.snap.as_ref().map_or(false, |s| matches!(s.phase, toile_core::runner::Phase::Sewing | toile_core::runner::Phase::Draping | toile_core::runner::Phase::Pulling));
        if (self.running && moving) || self.rebuild_at.is_some() || self.sdrag.is_some() || self.tdrag.is_some() || (self.catwalk && self.cw.playing) {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

/// The body from the settings file (last used), else size M.
fn load_body() -> (Measurements, Option<&'static str>) {
    let size = settings::load("size");
    let preset = toile_core::body::SIZE_NAMES.iter().copied().find(|s| Some(*s) == size.as_deref());
    let mut m = toile_core::body::size_preset(preset.unwrap_or("M"));
    if let Some(v) = settings::load("body") {
        let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() == 5 && n.iter().all(|x| x.is_finite() && *x > 10.0 && *x < 260.0) {
            m.height = n[0];
            m.bust = n[1];
            m.waist = n[2];
            m.hip = n[3];
            m.shoulder = n[4];
        }
    }
    if size.is_none() {
        return (m, Some("M"));
    }
    (m, preset)
}

/// Tiny key=value settings file (remembers folders between runs).
/// Windows: %APPDATA%\Toile\settings.txt · macOS: ~/Library/Application Support/Toile · Linux: ~/.config/toile
pub mod settings {
    use std::path::PathBuf;

    fn file() -> Option<PathBuf> {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Toile"))
        } else if cfg!(target_os = "macos") {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Toile"))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .map(|p| p.join("toile"))
        }?;
        Some(base.join("settings.txt"))
    }

    pub fn load(key: &str) -> Option<String> {
        let text = std::fs::read_to_string(file()?).ok()?;
        text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string())).filter(|v| !v.is_empty())
    }

    pub fn save(key: &str, value: &str) {
        let Some(f) = file() else { return };
        let mut lines: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| l.split_once('=').map_or(true, |(k, _)| k.trim() != key)).map(String::from).collect();
        lines.push(format!("{key}={value}"));
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&f, lines.join("\n") + "\n");
    }
}

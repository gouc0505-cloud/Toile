//! Print layout: pattern pieces arranged on a grid of paper sheets (like Pepakura's 2D view),
//! and export to a tiled, multi-page PDF at 1:1 scale.
//!
//! Print space is in centimetres. Sheet (col, row) covers the printable area
//! x ∈ [col·w, (col+1)·w], y ∈ [−(row+1)·h, −row·h]; sheets run right and down from the origin.

use crate::geom::*;
use crate::pattern::{Pattern, Piece};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    Letter,
    Legal,
    Tabloid,
    A4,
    A3,
}
pub const PAPERS: [Paper; 5] = [Paper::Letter, Paper::Legal, Paper::Tabloid, Paper::A4, Paper::A3];

impl Paper {
    pub fn label(self) -> &'static str {
        match self {
            Paper::Letter => "Letter",
            Paper::Legal => "Legal",
            Paper::Tabloid => "Tabloid",
            Paper::A4 => "A4",
            Paper::A3 => "A3",
        }
    }
    /// Portrait size in millimetres.
    pub fn size_mm(self) -> (f64, f64) {
        match self {
            Paper::Letter => (215.9, 279.4),
            Paper::Legal => (215.9, 355.6),
            Paper::Tabloid => (279.4, 431.8),
            Paper::A4 => (210.0, 297.0),
            Paper::A3 => (297.0, 420.0),
        }
    }
    pub fn from_label(s: &str) -> Paper {
        PAPERS.iter().copied().find(|p| p.label().eq_ignore_ascii_case(s)).unwrap_or(Paper::Letter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSpec {
    pub paper: Paper,
    pub landscape: bool,
    pub margin_mm: f64,
}

impl Default for PageSpec {
    fn default() -> Self {
        PageSpec { paper: Paper::Letter, landscape: false, margin_mm: 10.0 }
    }
}

impl PageSpec {
    /// Sheet size in cm (respecting orientation).
    pub fn sheet_cm(&self) -> (f64, f64) {
        let (w, h) = self.paper.size_mm();
        let (w, h) = if self.landscape { (h, w) } else { (w, h) };
        (w / 10.0, h / 10.0)
    }
    /// Printable area per sheet in cm.
    pub fn printable_cm(&self) -> (f64, f64) {
        let (w, h) = self.sheet_cm();
        (w - 2.0 * self.margin_mm / 10.0, h - 2.0 * self.margin_mm / 10.0)
    }
}

/// Where a piece sits in print space: rotated by `rot` degrees (counter-clockwise), then moved by `pos`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintItem {
    pub pos: V2,
    pub rot: f64,
}

/// A piece left off the sheets that has the same outline as a printed one (or its mirror image),
/// so it is cut from the printed pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct Twin {
    /// The printed piece.
    pub shown: u32,
    /// True when the hidden piece is the mirror image: flip the paper pattern over to cut it.
    pub mirrored: bool,
    /// For each edge of the hidden piece, the matching edge of the printed piece.
    pub edge_map: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintLayout {
    pub page: PageSpec,
    /// Seam allowance drawn as the cutting line, cm.
    pub allowance_cm: f64,
    pub items: BTreeMap<u32, PrintItem>,
    /// Pieces left off the printout (e.g. the mirror twin of a printed piece).
    pub hidden: std::collections::BTreeSet<u32>,
}

impl Default for PrintLayout {
    fn default() -> Self {
        PrintLayout { page: PageSpec::default(), allowance_cm: 1.0, items: BTreeMap::new(), hidden: Default::default() }
    }
}

/// Normalise an angle to [0, 360).
pub fn norm_deg(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if (r - 360.0).abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

fn rot_pt(p: V2, deg: f64) -> V2 {
    let d = norm_deg(deg);
    let q = d / 90.0;
    if (q - q.round()).abs() < 1e-9 {
        // exact quarter turns
        return match q.round() as i64 % 4 {
            0 => p,
            1 => [-p[1], p[0]],
            2 => [-p[0], -p[1]],
            _ => [p[1], -p[0]],
        };
    }
    let (s, c) = d.to_radians().sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// Rotate point `p` about `c` by `deg` degrees.
pub fn rotate_about(p: V2, c: V2, deg: f64) -> V2 {
    let r = rot_pt([p[0] - c[0], p[1] - c[1]], deg);
    [r[0] + c[0], r[1] + c[1]]
}

/// Do two pieces share an outline (allowing a shift, and optionally a left-right mirror)?
pub fn match_shape(a: &Piece, b: &Piece) -> Option<(bool, Vec<usize>)> {
    let n = a.n();
    if n != b.n() || n < 3 {
        return None;
    }
    let ca = bbox(&a.outline(8));
    let cb = bbox(&b.outline(8));
    let (oa, ob) = ([(ca[0] + ca[2]) / 2.0, (ca[1] + ca[3]) / 2.0], [(cb[0] + cb[2]) / 2.0, (cb[1] + cb[3]) / 2.0]);
    let pa = |q: V2| [q[0] - oa[0], q[1] - oa[1]];
    let pb = |q: V2, m: bool| {
        let r = [q[0] - ob[0], q[1] - ob[1]];
        if m {
            [-r[0], r[1]]
        } else {
            r
        }
    };
    let close = |x: V2, y: V2| (x[0] - y[0]).abs() < 0.2 && (x[1] - y[1]).abs() < 0.2;
    for mirrored in [false, true] {
        for k in 0..n {
            // corner j of b -> corner map(j) of a
            let map = |j: usize| if mirrored { (k + n - j % n) % n } else { (j + k) % n };
            if !(0..n).all(|j| close(pb(b.corners[j], mirrored), pa(a.corners[map(j)]))) {
                continue;
            }
            // edge j of b runs corner j -> j+1; find the a edge joining the mapped corners
            let edge_map: Vec<usize> = (0..n).map(|j| if mirrored { (map(j) + n - 1) % n } else { map(j) }).collect();
            let ctrl_ok = (0..n).all(|j| match (b.ctrls[j], a.ctrls[edge_map[j]]) {
                (None, None) => true,
                (Some(x), Some(y)) => close(pb(x, mirrored), pa(y)),
                _ => false,
            });
            if ctrl_ok {
                return Some((mirrored, edge_map));
            }
        }
    }
    None
}

/// Offset a closed outline outward by `d` (cm), keeping the same distance everywhere.
///
/// Every segment is pushed out by exactly `d` and neighbouring segments are joined where their
/// offset lines meet (a mitre). Very sharp convex points would spike far out, so beyond a mitre
/// length of 2·d they are squared off (bevelled) instead, which is how a seam allowance is cut.
pub fn offset_outline(ol: &[V2], d: f64) -> Vec<V2> {
    // drop repeated points (curve samples can coincide with corners)
    let mut pts: Vec<V2> = Vec::with_capacity(ol.len());
    for &p in ol {
        if pts.last().map_or(true, |q: &V2| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-6) {
            pts.push(p);
        }
    }
    while pts.len() > 1 && {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6
    } {
        pts.pop();
    }
    let n = pts.len();
    if n < 3 || d.abs() < 1e-9 {
        return pts;
    }
    let ccw = if poly_area(&pts) > 0.0 { 1.0 } else { -1.0 };
    // outward unit normal of segment i (pts[i] -> pts[i+1])
    let normals: Vec<V2> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-12);
            [dy / l * ccw, -dx / l * ccw]
        })
        .collect();
    const MITER_LIMIT: f64 = 2.0;
    let mut out = Vec::with_capacity(n + 8);
    for i in 0..n {
        let p = pts[i];
        let (n0, n1) = (normals[(i + n - 1) % n], normals[i]);
        let (sx, sy) = (n0[0] + n1[0], n0[1] + n1[1]);
        let sl = sx.hypot(sy);
        let cos_half = sl / 2.0; // cos of half the angle between the two normals
        // turn direction: positive cross = convex corner for this winding
        let cross = (n0[0] * n1[1] - n0[1] * n1[0]) * ccw;
        if sl < 1e-9 {
            // a 180° spike: square it off
            out.push([p[0] + n0[0] * d, p[1] + n0[1] * d]);
            out.push([p[0] + n1[0] * d, p[1] + n1[1] * d]);
            continue;
        }
        let miter = 1.0 / cos_half.max(1e-9);
        if cross > 1e-9 && miter > MITER_LIMIT {
            // sharp convex point: bevel at exactly d from both edges
            out.push([p[0] + n0[0] * d, p[1] + n0[1] * d]);
            out.push([p[0] + n1[0] * d, p[1] + n1[1] * d]);
        } else {
            // mitre: intersection of the two offset lines
            let m = miter.min(50.0) * d;
            out.push([p[0] + sx / sl * m, p[1] + sy / sl * m]);
        }
    }
    remove_loops(out)
}

fn seg_cross(a: V2, b: V2, c: V2, d: V2) -> Option<V2> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / den;
    let u = ((c[0] - a[0]) * r[1] - (c[1] - a[1]) * r[0]) / den;
    (t > 1e-9 && t < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9).then(|| [a[0] + r[0] * t, a[1] + r[1] * t])
}

/// Cut out the little loops an offset makes where the outline curves tighter than the
/// offset distance (a tight armhole or notch), keeping the outer envelope.
fn remove_loops(mut pts: Vec<V2>) -> Vec<V2> {
    for _ in 0..200 {
        let n = pts.len();
        if n < 4 {
            break;
        }
        let mut cut = None;
        'outer: for i in 0..n {
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                if let Some(x) = seg_cross(pts[i], pts[(i + 1) % n], pts[j], pts[(j + 1) % n]) {
                    cut = Some((i, j, x));
                    break 'outer;
                }
            }
        }
        let Some((i, j, x)) = cut else { break };
        let mut a: Vec<V2> = pts[..=i].to_vec();
        a.push(x);
        a.extend_from_slice(&pts[j + 1..]);
        let mut b: Vec<V2> = vec![x];
        b.extend_from_slice(&pts[i + 1..=j]);
        pts = if poly_area(&a).abs() >= poly_area(&b).abs() { a } else { b };
    }
    pts
}

impl PrintItem {
    pub fn apply(&self, local: V2) -> V2 {
        let r = rot_pt(local, self.rot);
        [r[0] + self.pos[0], r[1] + self.pos[1]]
    }
}

impl PrintLayout {
    pub fn is_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id)
    }

    /// Placement of a printed piece (None for hidden pieces).
    pub fn item(&self, id: u32) -> Option<&PrintItem> {
        if self.hidden.contains(&id) {
            None
        } else {
            self.items.get(&id)
        }
    }

    /// The printed piece a hidden piece is cut from, if their outlines match.
    pub fn twin_of(&self, pat: &Pattern, hidden: u32) -> Option<Twin> {
        let h = pat.piece(hidden)?;
        pat.pieces
            .iter()
            .filter(|p| p.id != hidden && !self.is_hidden(p.id))
            .find_map(|p| match_shape(p, h).map(|(mirrored, edge_map)| Twin { shown: p.id, mirrored, edge_map }))
    }

    /// Hidden pieces cut from the printed piece `shown`.
    pub fn twins_for(&self, pat: &Pattern, shown: u32) -> Vec<(u32, Twin)> {
        self.hidden.iter().filter_map(|&h| self.twin_of(pat, h).filter(|t| t.shown == shown).map(|t| (h, t))).collect()
    }

    /// Seam numbers (1-based) shown on each edge of a printed piece, including the seams of
    /// hidden twins cut from it.
    pub fn edge_seam_numbers(&self, pat: &Pattern, p: &Piece) -> Vec<Vec<usize>> {
        let num = |pid: u32, e: usize| pat.seams.iter().position(|s| s.a == (pid, e) || s.b == (pid, e)).map(|i| i + 1);
        let mut out: Vec<Vec<usize>> = (0..p.n()).map(|e| num(p.id, e).into_iter().collect()).collect();
        for (h, t) in self.twins_for(pat, p.id) {
            for (j, &e) in t.edge_map.iter().enumerate() {
                if let Some(k) = num(h, j) {
                    if !out[e].contains(&k) {
                        out[e].push(k);
                    }
                }
            }
        }
        out
    }

    /// Seam line of a piece in print space.
    pub fn seam_line(&self, p: &Piece, n: usize) -> Option<Vec<V2>> {
        let it = self.item(p.id)?;
        Some(p.outline(n).into_iter().map(|c| it.apply(c)).collect())
    }
    /// Cutting line (seam allowance) in print space.
    pub fn cut_line(&self, p: &Piece, n: usize) -> Option<Vec<V2>> {
        let it = self.item(p.id)?;
        let ol = offset_outline(&p.outline(n), self.allowance_cm);
        Some(ol.into_iter().map(|c| it.apply(c)).collect())
    }
    pub fn piece_bbox(&self, p: &Piece) -> Option<[f64; 4]> {
        self.cut_line(p, 12).map(|c| bbox(&c))
    }

    /// Sheet grid (cols, rows) needed to cover every placed piece.
    pub fn grid(&self, pat: &Pattern) -> (usize, usize) {
        let (pw, ph) = self.page.printable_cm();
        let mut maxx: f64 = 0.0;
        let mut miny: f64 = 0.0;
        for p in &pat.pieces {
            if let Some(b) = self.piece_bbox(p) {
                maxx = maxx.max(b[2]);
                miny = miny.min(b[1]);
            }
        }
        (((maxx / pw).ceil() as usize).max(1), ((-miny / ph).ceil() as usize).max(1))
    }

    /// Topmost piece under a print-space point.
    pub fn hit(&self, pat: &Pattern, q: V2) -> Option<u32> {
        pat.pieces.iter().rev().find(|p| self.cut_line(p, 12).map_or(false, |c| point_in_poly(q, &c))).map(|p| p.id)
    }

    /// Pieces touched by a print-space rectangle.
    pub fn in_rect(&self, pat: &Pattern, a: V2, b: V2) -> Vec<u32> {
        let (x0, x1, y0, y1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
        pat.pieces
            .iter()
            .filter(|p| {
                self.cut_line(p, 12).map_or(false, |c| {
                    c.iter().any(|q| q[0] >= x0 && q[0] <= x1 && q[1] >= y0 && q[1] <= y1) || point_in_poly([(x0 + x1) / 2.0, (y0 + y1) / 2.0], &c)
                })
            })
            .map(|p| p.id)
            .collect()
    }

    /// Rotate a piece a quarter turn about the centre of its footprint.
    pub fn rotate(&mut self, p: &Piece) {
        let Some(b) = self.piece_bbox(p) else { return };
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        if let Some(it) = self.items.get_mut(&p.id) {
            // snap to the next quarter turn
            it.rot = norm_deg(((it.rot + 1e-6) / 90.0).floor() * 90.0 + 90.0);
        }
        if let Some(nb) = self.piece_bbox(p) {
            let nc = [(nb[0] + nb[2]) / 2.0, (nb[1] + nb[3]) / 2.0];
            if let Some(it) = self.items.get_mut(&p.id) {
                it.pos = [it.pos[0] + c[0] - nc[0], it.pos[1] + c[1] - nc[1]];
            }
        }
    }

    /// Rotate a set of pieces together by `deg` about `centre` (print space), starting from
    /// their `originals` placements.
    pub fn rotate_group(&mut self, originals: &[(u32, PrintItem)], centre: V2, deg: f64) {
        for (id, o) in originals {
            if let Some(it) = self.items.get_mut(id) {
                it.rot = norm_deg(o.rot + deg);
                it.pos = rotate_about(o.pos, centre, deg);
            }
        }
    }

    /// Does the layout need `sync` (new, deleted or un-placed pieces)?
    pub fn needs_sync(&self, pat: &Pattern) -> bool {
        pat.pieces.iter().any(|p| !p.construction && !self.items.contains_key(&p.id) && !self.hidden.contains(&p.id))
            || self.items.keys().any(|id| pat.piece(*id).is_none())
            || self.hidden.iter().any(|id| pat.piece(*id).is_none())
    }

    /// Drop items for deleted pieces and place any new pieces after the existing ones.
    pub fn sync(&mut self, pat: &Pattern) {
        self.items.retain(|id, _| pat.piece(*id).is_some());
        self.hidden.retain(|id| pat.piece(*id).is_some());
        let missing: Vec<u32> = pat.pieces.iter().filter(|p| !p.construction && !self.items.contains_key(&p.id) && !self.hidden.contains(&p.id)).map(|p| p.id).collect();
        if !missing.is_empty() {
            if !self.items.keys().any(|id| !self.hidden.contains(id)) {
                self.arrange(pat);
            } else {
                let (_, rows) = self.grid(pat);
                let (_, ph) = self.page.printable_cm();
                self.pack(pat, &missing, -(rows as f64) * ph);
            }
        }
    }

    /// Arrange every piece on sheets, searching strip widths and rotations for the fewest
    /// printed sheets. Pieces that fit on one sheet never straddle a sheet edge.
    pub fn arrange(&mut self, pat: &Pattern) {
        let ids: Vec<u32> = pat.pieces.iter().filter(|p| !p.construction && !self.hidden.contains(&p.id)).map(|p| p.id).collect();
        // fewest printed sheets, with a mild preference for square-ish grids (easier to tape up)
        let mut best: Option<(f64, usize, BTreeMap<u32, PrintItem>)> = None;
        for policy in 0..3u8 {
            for cols in 1..=10usize {
                let mut trial = PrintLayout { items: BTreeMap::new(), ..self.clone() };
                trial.pack_with(pat, &ids, 0.0, Some(cols), policy);
                let used = trial.used_sheets(pat).len();
                let (c, r) = trial.grid(pat);
                let score = used as f64 + 0.3 * (c as f64 - r as f64).abs();
                if best.as_ref().map_or(true, |b| score < b.0 - 1e-9 || ((score - b.0).abs() < 1e-9 && c * r < b.1)) {
                    best = Some((score, c * r, trial.items));
                }
            }
        }
        let kept: Vec<(u32, PrintItem)> = self.items.iter().filter(|(id, _)| self.hidden.contains(id)).map(|(k, v)| (*k, *v)).collect();
        self.items = best.map(|b| b.2).unwrap_or_default();
        self.items.extend(kept);
    }

    /// Sheets (col, row) that some piece's cutting line actually touches.
    pub fn used_sheets(&self, pat: &Pattern) -> Vec<(usize, usize)> {
        let (pw, ph) = self.page.printable_cm();
        let (cols, rows) = self.grid(pat);
        let outlines: Vec<Vec<V2>> = pat.pieces.iter().filter_map(|p| self.cut_line(p, 24)).collect();
        let mut out = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let (x0, x1, y1, y0) = (c as f64 * pw, (c + 1) as f64 * pw, -(r as f64) * ph, -((r + 1) as f64) * ph);
                let inside = |q: &V2| q[0] >= x0 && q[0] <= x1 && q[1] >= y0 && q[1] <= y1;
                let hit = outlines.iter().any(|ol| {
                    ol.iter().any(inside)
                        || [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].iter().any(|&k| point_in_poly(k, ol))
                        || ol.windows(2).any(|w| {
                            // segment crossing the sheet: sample its midpoint and quarter points
                            [0.25, 0.5, 0.75].iter().any(|&t| inside(&[w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]))
                        })
                });
                if hit {
                    out.push((c, r));
                }
            }
        }
        out
    }

    fn pack(&mut self, pat: &Pattern, ids: &[u32], top: f64) {
        self.pack_with(pat, ids, top, None, 0);
    }

    /// Shelf packing. `cols` fixes the strip width in sheets; `policy` picks orientations:
    /// 0 = whatever fits one sheet (else fewest sheets), 1 = keep as drafted, 2 = always quarter-turned.
    fn pack_with(&mut self, pat: &Pattern, ids: &[u32], top: f64, cols_fixed: Option<usize>, policy: u8) {
        let (pw, ph) = self.page.printable_cm();
        let gap = 1.0;
        // footprint of each piece in its best orientation
        let mut items: Vec<(u32, f64, f64, f64)> = ids
            .iter()
            .filter_map(|&id| pat.piece(id))
            .map(|p| {
                let size = |rot: f64| {
                    let ol = offset_outline(&p.outline(12), self.allowance_cm);
                    let b = bbox(&ol.into_iter().map(|c| rot_pt(c, rot)).collect::<Vec<_>>());
                    (b[2] - b[0], b[3] - b[1])
                };
                let (w0, h0) = size(0.0);
                let (w1, h1) = size(90.0);
                let fits0 = w0 <= pw && h0 <= ph;
                let fits1 = w1 <= pw && h1 <= ph;
                let rot = match policy {
                    1 => 0.0,
                    2 => 90.0,
                    _ => {
                        if fits0 {
                            0.0
                        } else if fits1 {
                            90.0
                        } else if (w1 / pw).ceil() * (h1 / ph).ceil() < (w0 / pw).ceil() * (h0 / ph).ceil() {
                            90.0
                        } else {
                            0.0
                        }
                    }
                };
                let (w, h) = if rot == 0.0 { (w0, h0) } else { (w1, h1) };
                (p.id, rot, w, h)
            })
            .collect();
        items.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap());
        let total: f64 = items.iter().map(|i| (i.2 + gap) * (i.3 + gap)).sum();
        let widest = items.iter().map(|i| i.2).fold(0.0, f64::max);
        let cols = match cols_fixed {
            Some(c) => (c as f64).max((widest / pw).ceil()),
            None => ((widest / pw).ceil().max((total / (pw * ph)).sqrt().ceil())).max(1.0),
        };
        let strip = cols * pw;
        let (mut x, mut y, mut shelf_h) = (0.0f64, top, 0.0f64);
        for (id, rot, w, h) in items {
            if x > 0.0 && x + w > strip {
                x = 0.0;
                y -= shelf_h + gap;
                shelf_h = 0.0;
            }
            // don't straddle a sheet edge if the piece fits on one sheet
            if w <= pw {
                let c0 = (x / pw).floor();
                if x + w > (c0 + 1.0) * pw + 1e-9 {
                    x = (c0 + 1.0) * pw;
                    if x + w > strip && x > 0.0 {
                        x = 0.0;
                        y -= shelf_h + gap;
                        shelf_h = 0.0;
                    }
                }
            }
            if h <= ph {
                let r0 = (-y / ph).floor();
                if -(y - h) > (r0 + 1.0) * ph + 1e-9 {
                    y = -(r0 + 1.0) * ph;
                }
            }
            let p = pat.piece(id).unwrap();
            let ol: Vec<V2> = offset_outline(&p.outline(12), self.allowance_cm).into_iter().map(|c| rot_pt(c, rot)).collect();
            let b = bbox(&ol);
            let inset = 0.2;
            self.items.insert(id, PrintItem { pos: [x - b[0] + inset, y - b[3] - inset], rot });
            x += w + gap;
            shelf_h = shelf_h.max(h);
        }
    }

    pub fn page_name(col: usize, row: usize) -> String {
        let mut c = String::new();
        let mut k = col;
        loop {
            c.insert(0, (b'A' + (k % 26) as u8) as char);
            if k < 26 {
                break;
            }
            k = k / 26 - 1;
        }
        format!("{c}{}", row + 1)
    }
}

// ---------------------------------------------------------------- PDF writer

const PT_PER_CM: f64 = 72.0 / 2.54;

/// WinAnsi bytes for the standard Helvetica font.
fn win_ansi(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in s.chars() {
        match ch {
            '(' | ')' | '\\' => {
                out.push(b'\\');
                out.push(ch as u8);
            }
            c if (c as u32) < 0x80 => out.push(c as u8),
            '·' => out.push(0xB7),
            '×' => out.push(0xD7),
            '°' => out.push(0xB0),
            '²' => out.push(0xB2),
            '—' => out.push(0x97),
            '–' => out.push(0x96),
            'é' => out.push(0xE9),
            'è' => out.push(0xE8),
            '↔' => out.extend_from_slice(b"<->"),
            '→' => out.extend_from_slice(b"->"),
            '←' => out.extend_from_slice(b"<-"),
            '↑' => out.push(b'^'),
            '↓' => out.push(b'v'),
            'Δ' => out.push(b'd'),
            '…' => out.extend_from_slice(b"..."),
            _ => out.push(b'?'),
        }
    }
    out
}

/// Approximate Helvetica text width in points.
fn text_w(s: &str, size: f64) -> f64 {
    s.chars().map(|c| if c.is_ascii_uppercase() || c == 'm' || c == 'w' { 0.68 } else if c == ' ' || c == 'i' || c == 'l' || c == '.' { 0.28 } else { 0.55 }).sum::<f64>() * size
}

struct Page {
    w: f64,
    h: f64,
    ops: Vec<u8>,
}
impl Page {
    fn op(&mut self, s: &str) {
        self.ops.extend_from_slice(s.as_bytes());
        self.ops.push(b'\n');
    }
    fn path(&mut self, pts: &[[f64; 2]], close: bool) {
        for (i, p) in pts.iter().enumerate() {
            self.op(&format!("{:.2} {:.2} {}", p[0], p[1], if i == 0 { "m" } else { "l" }));
        }
        if close {
            self.op("h");
        }
    }
    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        self.op(&format!("BT /{} {size:.1} Tf {x:.2} {y:.2} Td (", if bold { "F2" } else { "F1" }));
        let b = win_ansi(s);
        self.ops.extend_from_slice(&b);
        self.op(") Tj ET");
    }
    fn text_c(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        self.text(x - text_w(s, size) / 2.0, y, size, bold, s);
    }
    fn gray(&mut self, g: f64) {
        self.op(&format!("{g:.2} g {g:.2} G"));
    }
    fn rgb(&mut self, c: [f64; 3]) {
        self.op(&format!("{:.3} {:.3} {:.3} rg {:.3} {:.3} {:.3} RG", c[0], c[1], c[2], c[0], c[1], c[2]));
    }
}

fn write_pdf(pages: &[Page], title: &str) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets: Vec<usize> = Vec::new();
    let n_pages = pages.len();
    // object numbering: 1 catalog, 2 pages, 3 F1, 4 F2, 5 info, then (page, content) pairs
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        let n = offsets.len();
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n_pages).map(|i| format!("{} 0 R", 6 + 2 * i)).collect();
    obj(&mut out, &mut offsets, format!("<< /Type /Pages /Count {n_pages} /Kids [{}] >>", kids.join(" ")).as_bytes());
    obj(&mut out, &mut offsets, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    obj(&mut out, &mut offsets, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>");
    let mut info = b"<< /Producer (Toile) /Title (".to_vec();
    info.extend_from_slice(&win_ansi(title));
    info.extend_from_slice(b") >>");
    obj(&mut out, &mut offsets, &info);
    for (i, p) in pages.iter().enumerate() {
        obj(
            &mut out,
            &mut offsets,
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", p.w, p.h, 7 + 2 * i).as_bytes(),
        );
        let mut c = format!("<< /Length {} >>\nstream\n", p.ops.len()).into_bytes();
        c.extend_from_slice(&p.ops);
        c.extend_from_slice(b"\nendstream");
        obj(&mut out, &mut offsets, &c);
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes());
    out
}

const SEAM_RGB: [[f64; 3]; 8] = [
    [0.18, 0.50, 0.76],
    [0.84, 0.54, 0.05],
    [0.51, 0.31, 0.82],
    [0.10, 0.61, 0.55],
    [0.83, 0.28, 0.35],
    [0.37, 0.56, 0.14],
    [0.77, 0.38, 0.10],
    [0.24, 0.35, 0.83],
];

/// Export the print layout as a tiled PDF: a cover sheet (assembly map, seam list, scale check)
/// followed by one page per sheet in the grid.
pub fn export_pdf(pat: &Pattern, layout: &PrintLayout, title: &str, units: crate::units::Units) -> Vec<u8> {
    let imperial = units.is_imperial();
    let mut layout = layout.clone();
    layout.sync(pat);
    let (sw, sh) = layout.page.sheet_cm();
    let (pw, ph) = layout.page.printable_cm();
    let m = layout.page.margin_mm / 10.0;
    let (wpt, hpt) = (sw * PT_PER_CM, sh * PT_PER_CM);
    let (cols, rows) = layout.grid(pat);
    let used = layout.used_sheets(pat);
    let mut pages = Vec::new();

    // ------------- cover sheet
    let mut cover = Page { w: wpt, h: hpt, ops: vec![] };
    let k = PT_PER_CM;
    let left = m * k;
    let mut y = hpt - m * k - 18.0;
    cover.gray(0.0);
    cover.text(left, y, 20.0, true, title);
    y -= 18.0;
    cover.text(
        left,
        y,
        10.0,
        false,
        &format!("{} pieces · {} seams · {} sheets of {} {} (grid {} × {}; blank sheets are skipped)", pat.pieces.iter().filter(|p| !p.construction).count(), pat.seams.len(), used.len(), layout.page.paper.label(), if layout.page.landscape { "landscape" } else { "portrait" }, cols, rows),
    );
    let sq_label = if imperial { "2\"" } else { "5 cm" };
    y -= 14.0;
    cover.text(left, y, 9.0, false, &format!("Print at 100% (actual size, no scaling). Check the {sq_label} square, then trim each sheet on its dashed frame and tape sheets edge to edge."));
    y -= 12.0;
    cover.text(left, y, 9.0, false, &format!("Solid line = cutting line ({} seam allowance included). Dashed line = stitching line. Matching numbers on edges are sewn together.", units.len(layout.allowance_cm)));
    // pieces cut from another piece's pattern, or left off entirely
    for &h in &layout.hidden {
        let Some(hp) = pat.piece(h) else { continue };
        y -= 12.0;
        let line = match layout.twin_of(pat, h).and_then(|t| pat.piece(t.shown).map(|s| (t, s))) {
            Some((t, sp)) if t.mirrored => format!("{} is not printed: cut it from {} with the paper pattern flipped over (mirror image).", hp.name, sp.name),
            Some((_, sp)) => format!("{} is not printed: cut it from the {} pattern (same side up).", hp.name, sp.name),
            None => format!("{} is not printed (removed from the sheets).", hp.name),
        };
        cover.text(left, y, 9.0, true, &line);
    }
    // scale square
    y -= 18.0;
    let sq = if imperial { 2.0 * crate::units::CM_PER_IN * k } else { 5.0 * k };
    cover.op("0.8 w");
    cover.path(&[[left, y - sq], [left + sq, y - sq], [left + sq, y], [left, y]], true);
    cover.op("S");
    cover.text_c(left + sq / 2.0, y - sq / 2.0 - 3.0, 9.0, true, sq_label);
    // assembly map
    let map_x = left + sq + 1.5 * k;
    let map_w = wpt - map_x - m * k;
    let map_h = (y - m * k - 160.0).max(120.0).min(hpt * 0.45);
    let s = (map_w / (cols as f64 * pw)).min(map_h / (rows as f64 * ph));
    let mx = |x: f64| map_x + x * s;
    let my = |yy: f64| y + yy * s;
    cover.op("0.5 w");
    for r in 0..rows {
        for c in 0..cols {
            let (x0, y0) = (c as f64 * pw, -(r as f64) * ph);
            let on = used.contains(&(c, r));
            cover.gray(if on { 0.55 } else { 0.85 });
            cover.path(&[[mx(x0), my(y0)], [mx(x0 + pw), my(y0)], [mx(x0 + pw), my(y0 - ph)], [mx(x0), my(y0 - ph)]], true);
            cover.op("S");
            if on {
                cover.text_c(mx(x0 + pw / 2.0), my(y0 - ph / 2.0) - 4.0, 12.0, true, &PrintLayout::page_name(c, r));
            }
        }
    }
    cover.op("0.6 w");
    for p in &pat.pieces {
        if let Some(cl) = layout.cut_line(p, 8) {
            let pts: Vec<[f64; 2]> = cl.iter().map(|q| [mx(q[0]), my(q[1])]).collect();
            cover.gray(0.15);
            cover.path(&pts, true);
            cover.op("S");
        }
    }
    // seam list
    let mut ly = (y - rows as f64 * ph * s).min(y - map_h) - 26.0;
    cover.gray(0.0);
    cover.text(left, ly, 12.0, true, "Seams");
    ly -= 15.0;
    for (i, sm) in pat.seams.iter().enumerate() {
        if ly < m * k + 10.0 {
            cover.text(left, ly, 9.0, false, "…");
            break;
        }
        let (Some(a), Some(b)) = (pat.piece(sm.a.0), pat.piece(sm.b.0)) else { continue };
        let (la, lb) = (a.edge_len(sm.a.1), b.edge_len(sm.b.1));
        cover.rgb(SEAM_RGB[i % SEAM_RGB.len()]);
        cover.text(left, ly, 9.5, true, &format!("{}", i + 1));
        cover.gray(0.0);
        let mut line = format!("{} · {}  ↔  {} · {}    {} / {}", a.name, a.edge_names[sm.a.1], b.name, b.edge_names[sm.b.1], units.num(la), units.len(lb));
        if (la - lb).abs() > 0.3 {
            line += &format!("   (Δ{}: ease the longer edge)", units.len((la - lb).abs()));
        }
        cover.text(left + 18.0, ly, 9.0, false, &line);
        ly -= 12.0;
    }
    pages.push(cover);

    // ------------- sheets
    let n_used = used.len();
    for (sheet_i, &(c, r)) in used.iter().enumerate() {
        {
            let mut pg = Page { w: wpt, h: hpt, ops: vec![] };
            let (x0, ytop) = (c as f64 * pw, -(r as f64) * ph);
            // print-space cm -> page points
            let tx = |q: V2| [(q[0] - x0 + m) * k, (q[1] - (ytop - ph) + m) * k];
            // page frame (trim line) and corner crosses
            pg.gray(0.55);
            pg.op("0.4 w [3 3] 0 d");
            let (fx0, fy0, fx1, fy1) = (m * k, m * k, (m + pw) * k, (m + ph) * k);
            pg.path(&[[fx0, fy0], [fx1, fy0], [fx1, fy1], [fx0, fy1]], true);
            pg.op("S [] 0 d");
            for (cx, cy) in [(fx0, fy0), (fx1, fy0), (fx1, fy1), (fx0, fy1)] {
                pg.path(&[[cx - 8.0, cy], [cx + 8.0, cy]], false);
                pg.path(&[[cx, cy - 8.0], [cx, cy + 8.0]], false);
                pg.op("S");
            }
            // sheet labels and neighbours for taping
            pg.gray(0.25);
            let name = PrintLayout::page_name(c, r);
            pg.text(fx0, fy1 + 6.0, 10.0, true, &format!("{name}   ·   sheet {} of {}   ·   {}", sheet_i + 1, n_used, title));
            if c > 0 && used.contains(&(c - 1, r)) {
                pg.text(fx0 + 4.0, (fy0 + fy1) / 2.0, 8.0, false, &format!("← {}", PrintLayout::page_name(c - 1, r)));
            }
            if c + 1 < cols && used.contains(&(c + 1, r)) {
                let t = format!("{} →", PrintLayout::page_name(c + 1, r));
                pg.text(fx1 - 4.0 - text_w(&t, 8.0), (fy0 + fy1) / 2.0, 8.0, false, &t);
            }
            if r > 0 && used.contains(&(c, r - 1)) {
                pg.text_c((fx0 + fx1) / 2.0, fy1 - 10.0, 8.0, false, &format!("↑ {}", PrintLayout::page_name(c, r - 1)));
            }
            if r + 1 < rows && used.contains(&(c, r + 1)) {
                pg.text_c((fx0 + fx1) / 2.0, fy0 + 4.0, 8.0, false, &format!("↓ {}", PrintLayout::page_name(c, r + 1)));
            }
            // clip everything else to the printable area
            pg.op("q");
            pg.op(&format!("{:.2} {:.2} {:.2} {:.2} re W n", fx0, fy0, fx1 - fx0, fy1 - fy0));
            for (pi, p) in pat.pieces.iter().enumerate() {
                let Some(it) = layout.item(p.id).copied() else { continue };
                let Some(bb) = layout.piece_bbox(p) else { continue };
                if bb[2] < x0 || bb[0] > x0 + pw || bb[3] < ytop - ph || bb[1] > ytop {
                    continue;
                }
                let seam: Vec<[f64; 2]> = layout.seam_line(p, 24).unwrap().into_iter().map(tx).collect();
                let cut: Vec<[f64; 2]> = layout.cut_line(p, 24).unwrap().into_iter().map(tx).collect();
                // the holes, on paper: their stitching lines, and the cutting lines inside them
                // (the allowance turns in). A hole may run off the edge: then the piece's lines
                // stop where it starts, and the hole's lines only show on the piece.
                let holes: Vec<(Vec<[f64; 2]>, Vec<[f64; 2]>)> = p
                    .holes
                    .iter()
                    .map(|hole| {
                        let ol = hole.outline(24);
                        let seam_h: Vec<[f64; 2]> = ol.iter().map(|&c| tx(it.apply(c))).collect();
                        let inset = offset_outline(&ol, -layout.allowance_cm);
                        let ok = poly_area(&inset).abs() > 0.2 && poly_area(&inset).signum() == poly_area(&ol).signum();
                        let cut_h = if ok { inset.iter().map(|&c| tx(it.apply(c))).collect() } else { seam_h.clone() };
                        (seam_h, cut_h)
                    })
                    .collect();
                let draw = |pg: &mut Page, runs: Vec<Vec<[f64; 2]>>| {
                    for r in runs {
                        pg.path(&r, false);
                    }
                };
                // cutting lines
                pg.gray(0.0);
                pg.op("1.0 w");
                draw(&mut pg, crate::geom::ring_runs(&cut, |q| !holes.iter().any(|h| point_in_poly(q, &h.1))));
                for (_, cut_h) in &holes {
                    draw(&mut pg, crate::geom::ring_runs(cut_h, |q| point_in_poly(q, &cut)));
                }
                pg.op("S");
                // stitching lines
                pg.gray(0.45);
                pg.op("0.5 w [4 2.5] 0 d");
                draw(&mut pg, crate::geom::ring_runs(&seam, |q| !holes.iter().any(|h| point_in_poly(q, &h.0))));
                for (seam_h, cut_h) in &holes {
                    if seam_h != cut_h {
                        draw(&mut pg, crate::geom::ring_runs(seam_h, |q| point_in_poly(q, &seam)));
                    }
                }
                pg.op("S [] 0 d");
                // grainline (vertical in pattern space)
                let lb = bbox(&p.outline(16));
                let (cx, cy, gh) = ((lb[0] + lb[2]) / 2.0, (lb[1] + lb[3]) / 2.0, (lb[3] - lb[1]) * 0.28);
                let cx = if point_in_poly([cx, cy], &p.outline(16)) { cx } else { p.outline(16).iter().map(|q| q[0]).sum::<f64>() / p.outline(16).len() as f64 };
                let g0 = tx(it.apply([cx, cy + gh]));
                let g1 = tx(it.apply([cx, cy - gh]));
                pg.gray(0.3);
                pg.op("0.6 w");
                pg.path(&[g0, g1], false);
                let (dx, dy) = (g1[0] - g0[0], g1[1] - g0[1]);
                let l = dx.hypot(dy).max(1e-6);
                let (ux, uy) = (dx / l, dy / l);
                for (tip, sgn) in [(g0, -1.0), (g1, 1.0)] {
                    let back = [tip[0] - ux * 8.0 * sgn, tip[1] - uy * 8.0 * sgn];
                    pg.path(&[[back[0] - uy * 4.0, back[1] + ux * 4.0], tip, [back[0] + uy * 4.0, back[1] - ux * 4.0]], false);
                }
                pg.op("S");
                // label
                let lc = tx(it.apply([cx, cy]));
                pg.gray(0.0);
                pg.text(lc[0] + 8.0, lc[1] + 4.0, 11.0, true, &format!("#{} {}", pi + 1, p.name));
                let twins = layout.twins_for(pat, p.id);
                pg.text(lc[0] + 8.0, lc[1] - 9.0, 8.0, false, &format!("{} · CUT {} · grain line runs along the arrow", p.side.label().to_uppercase(), 1 + twins.len()));
                for (ti, (h, t)) in twins.iter().enumerate() {
                    let hn = pat.piece(*h).map(|q| q.name.clone()).unwrap_or_default();
                    let how = if t.mirrored { "flip the pattern over" } else { "same side up" };
                    pg.text(lc[0] + 8.0, lc[1] - 20.0 - 10.0 * ti as f64, 8.0, true, &format!("also cut {hn} ({how})"));
                }
                let nums = layout.edge_seam_numbers(pat, p);
                // seam numbers and notches on every sewn edge
                let ccw = if poly_area(&p.outline(8)) > 0.0 { 1.0 } else { -1.0 };
                for e in 0..p.n() {
                    let Some(&first) = nums[e].first() else { continue };
                    let si = first - 1;
                    let label = nums[e].iter().map(|n| n.to_string()).collect::<Vec<_>>().join("/");
                    let ep = p.edge_points(e, 20);
                    let (a, b) = (ep[0], ep[ep.len() - 1]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l = dx.hypot(dy).max(1e-9);
                    let (nx, ny) = (dy / l * ccw, -dx / l * ccw); // outward normal
                    pg.rgb(SEAM_RGB[si % SEAM_RGB.len()]);
                    pg.op("1.6 w");
                    let ptsx: Vec<[f64; 2]> = ep.iter().map(|&q| tx(it.apply(q))).collect();
                    pg.path(&ptsx, false);
                    pg.op("S");
                    // notch through the seam allowance at the edge midpoint
                    let mid = p.edge_at(e, 0.5);
                    let inner = tx(it.apply([mid[0] - nx * 0.25, mid[1] - ny * 0.25]));
                    let outer = tx(it.apply([mid[0] + nx * layout.allowance_cm, mid[1] + ny * layout.allowance_cm]));
                    pg.op("1.0 w");
                    pg.path(&[inner, outer], false);
                    pg.op("S");
                    // numbered disc just inside the stitching line
                    let lp = tx(it.apply([mid[0] - nx * 1.3, mid[1] - ny * 1.3]));
                    let r6 = 6.5;
                    let half = (text_w(&label, 8.5) / 2.0 - 3.5).max(0.0);
                    // a disc, stretched into a pill when several seam numbers share the edge
                    let circle: Vec<[f64; 2]> = (0..24)
                        .map(|kk| {
                            let a = kk as f64 / 24.0 * std::f64::consts::TAU;
                            let dx = if a.cos() >= 0.0 { half } else { -half };
                            [lp[0] + dx + r6 * a.cos(), lp[1] + r6 * a.sin()]
                        })
                        .collect();
                    pg.path(&circle, true);
                    pg.op("f");
                    pg.gray(1.0);
                    pg.text_c(lp[0], lp[1] - 3.0, 8.5, true, &label);
                }
            }
            pg.op("Q");
            pages.push(pg);
        }
    }
    write_pdf(&pages, title)
}

#[cfg(test)]
mod tests {

    fn seg_dist(p: V2, a: V2, b: V2) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-18);
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
    }
    fn poly_dist(p: V2, ol: &[V2]) -> f64 {
        (0..ol.len()).map(|i| seg_dist(p, ol[i], ol[(i + 1) % ol.len()])).fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn allowance_is_uniform() {
        // square: exact 1 cm frame
        let sq = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let o = offset_outline(&sq, 1.0);
        let b = bbox(&o);
        assert!((b[0] + 1.0).abs() < 1e-9 && (b[2] - 11.0).abs() < 1e-9 && (b[3] - 11.0).abs() < 1e-9, "{b:?}");
        // drafted pieces (curves, concave underarms, sharp points): the cutting line never comes
        // closer than the allowance anywhere along it, and never strays further than the mitre limit
        let body = crate::Body::new(crate::Measurements::default());
        let mut pats = Vec::new();
        for g in crate::draft::GARMENTS {
            let mut pat = Pattern::default();
            crate::draft::apply_draft(&mut pat, g, &body, g.defaults(), false);
            pats.push((g.label(), pat));
        }
        let mut svg = Pattern::default();
        let pieces = crate::io::import_svg(crate::io::SAMPLE_SVG, &mut svg, &body).unwrap();
        svg.pieces = pieces;
        pats.push(("sample SVG", svg));
        for (label, pat) in &pats {
            for p in &pat.pieces {
                let ol = p.outline(24);
                let cut = offset_outline(&ol, 1.0);
                for k in 0..cut.len() {
                    let (a, c) = (cut[k], cut[(k + 1) % cut.len()]);
                    for t in [0.0, 0.25, 0.5, 0.75] {
                        let q = [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t];
                        let dist = poly_dist(q, &ol);
                        assert!(dist > 0.97, "{label} {}: allowance only {dist:.3} cm at {q:?}", p.name);
                        assert!(dist < 2.05, "{label} {}: allowance {dist:.3} cm", p.name);
                    }
                }
            }
        }
    }

    use super::*;
    use crate::body::{Body, Measurements};
    use crate::draft::{apply_draft, Garment};

    fn sample() -> Pattern {
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        apply_draft(&mut pat, Garment::Tee, &body, Garment::Tee.defaults(), false);
        apply_draft(&mut pat, Garment::Skirt, &body, Garment::Skirt.defaults(), true);
        pat
    }

    #[test]
    fn arrange_keeps_small_pieces_on_one_sheet() {
        let pat = sample();
        let mut lay = PrintLayout::default();
        lay.arrange(&pat);
        assert_eq!(lay.items.len(), 4);
        let (pw, ph) = lay.page.printable_cm();
        for p in &pat.pieces {
            let b = lay.piece_bbox(p).unwrap();
            assert!(b[0] >= -1e-6 && b[3] <= 1e-6, "inside the sheet grid");
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            if w <= pw && h <= ph {
                assert_eq!((b[0] / pw).floor(), ((b[2] - 1e-6) / pw).floor(), "no vertical sheet edge through {}", p.name);
            }
        }
        // no overlaps between pieces
        for (i, a) in pat.pieces.iter().enumerate() {
            for b in &pat.pieces[i + 1..] {
                let (ba, bb) = (lay.piece_bbox(a).unwrap(), lay.piece_bbox(b).unwrap());
                assert!(ba[2] <= bb[0] + 1e-6 || bb[2] <= ba[0] + 1e-6 || ba[3] <= bb[1] + 1e-6 || bb[3] <= ba[1] + 1e-6, "{} overlaps {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn rotate_keeps_centre() {
        let pat = sample();
        let mut lay = PrintLayout::default();
        lay.arrange(&pat);
        let p = &pat.pieces[0];
        let b0 = lay.piece_bbox(p).unwrap();
        lay.rotate(p);
        let b1 = lay.piece_bbox(p).unwrap();
        assert!(((b0[0] + b0[2]) - (b1[0] + b1[2])).abs() < 1e-6);
        assert!(((b0[2] - b0[0]) - (b1[3] - b1[1])).abs() < 1e-6, "width becomes height");
    }

    #[test]
    fn pdf_is_well_formed() {
        let pat = sample();
        let mut lay = PrintLayout::default();
        lay.arrange(&pat);
        let (c, r) = lay.grid(&pat);
        let pdf = export_pdf(&pat, &lay, "Test pattern", crate::units::Units::Metric);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.4"));
        assert_eq!(s.matches("/Type /Page ").count(), lay.used_sheets(&pat).len() + 1);
        assert!(lay.used_sheets(&pat).len() <= c * r);
        assert!(s.contains("startxref") && s.trim_end().ends_with("%%EOF"));
        assert_eq!(PrintLayout::page_name(27, 0), "AB1");
    }

    /// An asymmetric panel and its mirror image, sewn to each other on different edges.
    fn twin_panels() -> (Pattern, u32, u32) {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        let corners = vec![[0.0, 0.0], [14.0, 0.0], [18.0, 22.0], [2.0, 30.0]];
        let mut ctrls = vec![None; 4];
        ctrls[2] = Some([12.0, 29.0]);
        pat.pieces.push(Piece::new(a, "Panel L", "test", crate::Side::Front, corners.clone(), ctrls.clone()));
        let b = pat.new_id();
        // mirror image, listed from a different start corner and in the opposite order
        let mc: Vec<V2> = corners.iter().map(|c| [-c[0] + 40.0, c[1]]).collect();
        let order = [1usize, 0, 3, 2];
        let corners_b: Vec<V2> = order.iter().map(|&i| mc[i]).collect();
        // edge j of b runs order[j] -> order[j+1]; in a that is the edge between those corners
        let ctrls_b: Vec<Option<V2>> = (0..4)
            .map(|j| {
                let (i0, i1) = (order[j], order[(j + 1) % 4]);
                let ea = if (i0 + 1) % 4 == i1 { i0 } else { i1 };
                ctrls[ea].map(|c| [-c[0] + 40.0, c[1]])
            })
            .collect();
        pat.pieces.push(Piece::new(b, "Panel R", "test", crate::Side::Front, corners_b, ctrls_b));
        pat.add_seam((a, 0), (b, 1)).unwrap();
        pat.add_seam((a, 3), (b, 3)).unwrap();
        (pat, a, b)
    }

    #[test]
    fn hidden_mirror_twin_is_cut_from_the_printed_piece() {
        let (pat, a, b) = twin_panels();
        let mut lay = PrintLayout::default();
        lay.arrange(&pat);
        lay.hidden.insert(b);
        let t = lay.twin_of(&pat, b).expect("twin found");
        assert_eq!(t.shown, a);
        assert!(t.mirrored);
        let (pa, pb) = (pat.piece(a).unwrap(), pat.piece(b).unwrap());
        for (j, &e) in t.edge_map.iter().enumerate() {
            assert!((pb.edge_len(j) - pa.edge_len(e)).abs() < 1e-6, "edge {j} of R maps to edge {e} of L");
        }
        // the printed piece carries both pieces' seam numbers
        let nums = lay.edge_seam_numbers(&pat, pa);
        assert!(nums.iter().flatten().count() >= 3, "{nums:?}");
        assert!(lay.cut_line(pb, 8).is_none(), "hidden piece is not drawn");
        let pdf = export_pdf(&pat, &lay, "Twins", crate::units::Units::Imperial);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.contains("also cut Panel R \\(flip the pattern over\\)"), "twin label");
        assert!(s.contains("2\" square"));
        // restoring brings it back where it was
        lay.hidden.clear();
        assert!(lay.cut_line(pb, 8).is_some());
    }

    #[test]
    fn free_rotation_of_a_group() {
        let pat = sample();
        let mut lay = PrintLayout::default();
        lay.arrange(&pat);
        let ids: Vec<u32> = pat.pieces.iter().map(|p| p.id).collect();
        let orig: Vec<(u32, PrintItem)> = ids.iter().map(|id| (*id, lay.items[id])).collect();
        let c = [10.0, -10.0];
        let before = [lay.items[&ids[0]].apply([0.0, 0.0]), lay.items[&ids[1]].apply([0.0, 0.0])];
        lay.rotate_group(&orig, c, 37.0);
        let after = [lay.items[&ids[0]].apply([0.0, 0.0]), lay.items[&ids[1]].apply([0.0, 0.0])];
        let d = |p: [V2; 2]| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]);
        assert!((d(before) - d(after)).abs() < 1e-9, "group keeps its shape");
        assert!((lay.items[&ids[0]].rot - norm_deg(orig[0].1.rot + 37.0)).abs() < 1e-9);
        lay.rotate_group(&orig, c, 0.0);
        assert_eq!(lay.items[&ids[0]], orig[0].1);
    }
}

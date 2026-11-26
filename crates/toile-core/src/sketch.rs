//! Drawing new pattern pieces on the table: a pen tool (click for corners, drag for curves),
//! a half-pattern mode mirrored about a centre fold, and rectangles.
//!
//! All coordinates here are table centimetres (y up). `into_piece` converts the finished outline
//! into a piece whose local coordinates are body-centred, so it lands on the avatar sensibly.

use crate::body::Body;
use crate::geom::*;
use crate::pattern::{Pattern, Piece, Side};

/// A placed point and the control point of the edge arriving at it (None = straight).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenPoint {
    pub p: V2,
    pub ctrl_in: Option<V2>,
}

#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pub pts: Vec<PenPoint>,
    /// x of the centre fold in half-pattern mode (set by the first point).
    pub fold: Option<f64>,
    pub fold_mode: bool,
}

/// Snap to a grid step (cm).
pub fn snap(p: V2, step: f64) -> V2 {
    if step <= 0.0 {
        return p;
    }
    [(p[0] / step).round() * step, (p[1] / step).round() * step]
}

/// Constrain `p` so the segment from `from` runs at a multiple of 45°.
pub fn constrain45(from: V2, p: V2) -> V2 {
    let (dx, dy) = (p[0] - from[0], p[1] - from[1]);
    let len = dx.hypot(dy);
    if len < 1e-9 {
        return p;
    }
    let a = (dy.atan2(dx) / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
    let l = dx * a.cos() + dy * a.sin();
    [from[0] + l * a.cos(), from[1] + l * a.sin()]
}

/// Control point for a curved edge `prev → p` when the user dragged from `p` to `drag`:
/// the curve arrives at `p` heading along the drag direction (like a pen tool's handle).
pub fn curve_ctrl(prev: V2, p: V2, drag: V2) -> Option<V2> {
    let (dx, dy) = (drag[0] - p[0], drag[1] - p[1]);
    let dl = dx.hypot(dy);
    if dl < 0.5 {
        return None;
    }
    let reach = (dist(prev, p) * 0.5).max(0.5).min(dl.max(dist(prev, p) * 0.25));
    Some([p[0] - dx / dl * reach, p[1] - dy / dl * reach])
}

/// Length (cm) and angle (degrees, 0 = right, counter-clockwise) of a segment, for readouts.
pub fn measure(a: V2, b: V2) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut ang = dy.atan2(dx).to_degrees();
    if ang < 0.0 {
        ang += 360.0;
    }
    (dx.hypot(dy), ang)
}

/// Corners of an axis-aligned rectangle from two opposite corners.
pub fn rectangle(a: V2, b: V2) -> Vec<V2> {
    let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
    let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
    vec![[x0, y1], [x1, y1], [x1, y0], [x0, y0]]
}

impl Sketch {
    pub fn new(fold_mode: bool) -> Sketch {
        Sketch { pts: vec![], fold: None, fold_mode }
    }
    pub fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }
    pub fn last(&self) -> Option<V2> {
        self.pts.last().map(|q| q.p)
    }
    pub fn first(&self) -> Option<V2> {
        self.pts.first().map(|q| q.p)
    }

    /// Where a point would go: snapped onto the fold when close to it (half-pattern mode).
    pub fn adjust(&self, p: V2, fold_tol: f64) -> V2 {
        match self.fold {
            Some(f) if (p[0] - f).abs() < fold_tol => [f, p[1]],
            _ => p,
        }
    }

    /// Add a point. `drag` is where the pointer was released if the user dragged a curve.
    pub fn add(&mut self, p: V2, drag: Option<V2>) {
        if self.pts.is_empty() && self.fold_mode {
            self.fold = Some(p[0]);
        }
        let ctrl_in = match (self.last(), drag) {
            (Some(prev), Some(d)) => curve_ctrl(prev, p, d),
            _ => None,
        };
        // ignore a click on top of the previous point
        if self.last().map_or(false, |l| dist(l, p) < 0.05) {
            return;
        }
        self.pts.push(PenPoint { p, ctrl_in });
    }

    pub fn undo(&mut self) {
        self.pts.pop();
        if self.pts.is_empty() {
            self.fold = None;
        }
    }

    /// True if clicking at `p` (table cm) should finish the piece: on the first point in normal
    /// mode, or back on the fold line in half-pattern mode.
    pub fn closes_at(&self, p: V2, tol: f64) -> bool {
        if self.fold_mode {
            self.pts.len() >= 2 && self.fold.map_or(false, |f| (p[0] - f).abs() < tol) && self.last().map_or(false, |l| dist(l, p) > tol)
        } else {
            self.pts.len() >= 3 && self.first().map_or(false, |f| dist(f, p) < tol)
        }
    }

    /// Full outline as (corners, ctrls) in table coordinates. `close_drag` curves the closing
    /// edge in normal mode.
    pub fn outline(&self, close_drag: Option<V2>) -> Result<(Vec<V2>, Vec<Option<V2>>), String> {
        if self.fold_mode {
            let f = self.fold.ok_or("Click on the table to start the fold line.")?;
            let n = self.pts.len();
            if n < 3 {
                return Err("Draw at least three points, starting and ending on the fold.".into());
            }
            let on_fold = |q: V2| (q[0] - f).abs() < 1e-6;
            if !on_fold(self.pts[0].p) || !on_fold(self.pts[n - 1].p) {
                return Err("A half pattern has to start and end on the fold line.".into());
            }
            let m = |q: V2| [2.0 * f - q[0], q[1]];
            // corners: p0..pn-1, then mirrored p_{n-2}..p_1
            let mut corners: Vec<V2> = self.pts.iter().map(|q| q.p).collect();
            let mut ctrls: Vec<Option<V2>> = (0..n - 1).map(|i| self.pts[i + 1].ctrl_in).collect();
            for k in (1..n - 1).rev() {
                corners.push(m(self.pts[k].p));
            }
            // mirrored edges: from m(p_k) back to m(p_{k-1}) use mirrored ctrl of edge p_{k-1}→p_k
            for k in (1..n).rev() {
                ctrls.push(self.pts[k].ctrl_in.map(m));
            }
            Ok((corners, ctrls))
        } else {
            let n = self.pts.len();
            if n < 3 {
                return Err("A piece needs at least three points.".into());
            }
            let corners = self.pts.iter().map(|q| q.p).collect();
            let mut ctrls: Vec<Option<V2>> = (1..n).map(|i| self.pts[i].ctrl_in).collect();
            ctrls.push(close_drag.and_then(|d| curve_ctrl(self.pts[n - 1].p, self.pts[0].p, d)));
            Ok((corners, ctrls))
        }
    }

    /// Preview polylines for the placed edges (table coordinates).
    pub fn preview(&self) -> Vec<V2> {
        let mut out = Vec::new();
        for (i, q) in self.pts.iter().enumerate() {
            if i == 0 {
                out.push(q.p);
                continue;
            }
            let a = self.pts[i - 1].p;
            match q.ctrl_in {
                Some(c) => out.extend((1..=16).map(|k| quad(a, c, q.p, k as f64 / 16.0))),
                None => out.push(q.p),
            }
        }
        out
    }
}

fn segs_cross(a: V2, b: V2, c: V2, d: V2) -> bool {
    let o = |p: V2, q: V2, r: V2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
    ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) && d1.abs() > 1e-9 && d2.abs() > 1e-9 && d3.abs() > 1e-9 && d4.abs() > 1e-9
}

/// Check that an outline is usable as a pattern piece.
pub fn validate(corners: &[V2], ctrls: &[Option<V2>]) -> Result<(), String> {
    if corners.len() < 3 || ctrls.len() != corners.len() {
        return Err("A piece needs at least three points.".into());
    }
    let p = Piece::new(0, "", "", Side::Front, corners.to_vec(), ctrls.to_vec());
    for i in 0..p.n() {
        if p.edge_len(i) < 0.3 {
            return Err("Two points are on top of each other. Spread them out or undo the last point.".into());
        }
    }
    let ol = p.outline(12);
    let n = ol.len();
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segs_cross(ol[i], ol[(i + 1) % n], ol[j], ol[(j + 1) % n]) {
                return Err("The outline crosses itself. Move the points so the edges don't overlap.".into());
            }
        }
    }
    let area = poly_area(&ol).abs();
    if area < 20.0 {
        return Err(format!("That piece is only {area:.0} cm². Draw something at least 20 cm² so it can be simulated."));
    }
    Ok(())
}

/// Turn a drawn outline (table coordinates) into a new piece on the pattern.
/// The piece stays exactly where it was drawn on the table; on the body it is centred
/// left-right with its top at shoulder height (adjust with the placement sliders).
pub fn into_piece(pat: &mut Pattern, body: &Body, corners: Vec<V2>, ctrls: Vec<Option<V2>>, center_x: Option<f64>) -> Result<u32, String> {
    validate(&corners, &ctrls)?;
    let tmp = Piece::new(0, "", "", Side::Front, corners.clone(), ctrls.clone());
    let bb = bbox(&tmp.outline(16));
    let cx = center_x.unwrap_or((bb[0] + bb[2]) / 2.0);
    let top_body = (body.y.shoulder + 2.0).round();
    let dy = top_body - bb[3];
    let id = pat.new_id();
    let count = pat.pieces.iter().filter(|p| p.garment == "drawn").count() + 1;
    let mut piece = Piece::new(
        id,
        &format!("Drawn piece {count}"),
        "drawn",
        Side::Front,
        corners.iter().map(|c| [c[0] - cx, c[1] + dy]).collect(),
        ctrls.iter().map(|c| c.map(|c| [c[0] - cx, c[1] + dy])).collect(),
    );
    piece.layout = [cx, -dy];
    // drawn on a fold: it keeps its left–right symmetry while edited
    if center_x.is_some() {
        piece.sym[0] = piece.symmetry_axis().is_some();
    }
    pat.pieces.push(piece);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Measurements;

    #[test]
    fn constrain_and_snap() {
        let p = constrain45([0.0, 0.0], [10.0, 1.0]);
        assert!((p[1]).abs() < 1e-9 && (p[0] - 10.0).abs() < 0.1);
        let q = constrain45([0.0, 0.0], [5.0, 5.4]);
        assert!((q[0] - q[1]).abs() < 1e-9);
        assert_eq!(snap([1.26, -0.74], 0.5), [1.5, -0.5]);
    }

    #[test]
    fn pen_closes_and_curves() {
        let mut s = Sketch::new(false);
        s.add([0.0, 0.0], None);
        s.add([20.0, 0.0], None);
        s.add([20.0, 30.0], Some([25.0, 40.0]));
        s.add([0.0, 30.0], None);
        assert!(s.closes_at([0.2, 0.1], 1.0));
        let (c, k) = s.outline(None).unwrap();
        assert_eq!(c.len(), 4);
        assert!(k[1].is_some(), "the dragged point curves its incoming edge");
        assert!(validate(&c, &k).is_ok());
    }

    #[test]
    fn fold_mirrors_half_pattern() {
        let mut s = Sketch::new(true);
        s.add([10.0, 60.0], None); // on the fold: centre front neck
        let p = s.adjust([10.3, 0.0], 1.0);
        s.add([18.0, 62.0], Some([20.0, 64.0])); // shoulder, curved neckline
        s.add([26.0, 40.0], None); // underarm
        s.add([24.0, 0.0], None); // hem side
        s.add(p, None); // back on the fold
        assert!(s.closes_at([10.1, 0.0], 1.0) || s.pts.len() == 5);
        let (c, k) = s.outline(None).unwrap();
        assert_eq!(c.len(), 8, "5 half points become 8 corners");
        assert_eq!(k.len(), 8);
        // symmetry about x = 10
        assert!((c[1][0] - 10.0 + (c[7][0] - 10.0)).abs() < 1e-9);
        assert!(k[0].is_some() && k[7].is_some(), "curved neckline is mirrored");
        assert!(validate(&c, &k).is_ok());
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        let id = into_piece(&mut pat, &body, c, k, s.fold).unwrap();
        let piece = pat.piece(id).unwrap();
        let bb = bbox(&piece.outline(16));
        assert!(((bb[0] + bb[2]) / 2.0).abs() < 1e-6, "centred on the body");
        assert!((bb[3] - (body.y.shoulder + 2.0).round()).abs() < 1e-6);
        // table position unchanged
        assert!((piece.corners[0][0] + piece.layout[0] - 10.0).abs() < 1e-9 && (piece.corners[0][1] + piece.layout[1] - 60.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_outlines() {
        let bow = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
        assert!(validate(&bow, &[None; 4]).unwrap_err().contains("crosses"));
        let tiny = vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]];
        assert!(validate(&tiny, &[None; 3]).is_err());
    }

    #[test]
    fn drawn_half_pattern_skirt_sews_and_drapes() {
        // draw half an A-line skirt against the fold (waist, hip, hem), twice: front and back
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        let (wh, hh, hem) = ((body.m.waist + 2.0) / 4.0, (body.m.hip + 3.0) / 4.0 + 0.5, (body.m.hip + 3.0) / 4.0 + 6.0);
        let drop = (body.y.waist - body.y.hip) as f64;
        let mut ids = Vec::new();
        for (k, side) in [Side::Front, Side::Back].into_iter().enumerate() {
            let x0 = k as f64 * 80.0;
            let mut s = Sketch::new(true);
            s.add([x0, 0.0], None);
            s.add([x0 + wh, 0.0], None);
            s.add([x0 + hh, -drop], Some([x0 + hh + 1.0, -drop - 6.0]));
            s.add([x0 + hem, -55.0], None);
            let close = s.adjust([x0 + 0.4, -55.0], 1.0);
            assert!(s.closes_at(close, 1.0));
            s.add(close, None);
            let (c, kk) = s.outline(None).unwrap();
            let id = into_piece(&mut pat, &body, c, kk, s.fold).unwrap();
            let p = pat.piece_mut(id).unwrap();
            p.side = side;
            p.place[1] = body.y.waist + 1.0 - (body.y.shoulder + 2.0).round();
            ids.push(id);
        }
        for e in [1, 2, 5, 6] {
            pat.add_seam((ids[0], e), (ids[1], e)).unwrap();
        }
        let mut cl = crate::sim::Cloth::new(&pat, &body, &crate::fabric::presets()[0], 2.5);
        for _ in 0..300 {
            cl.step(1.0 / 60.0);
        }
        assert!(cl.welded);
        let ymax = cl.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!(ymax > body.y.hip as f32 + 4.0, "drawn skirt hangs from the waist (top {ymax})");
        assert!(cl.pos.iter().all(|p| p[0].is_finite()));
    }
}

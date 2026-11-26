//! Pattern pieces, seams and editing operations.
//!
//! A piece is a closed outline of corners joined by edges. Edge `i` runs from corner `i`
//! to corner `i + 1` and is straight, or a quadratic curve when `ctrls[i]` is set.
//! Coordinates are centimetres with y up. `place` positions the piece on the body
//! (body frame), `layout` positions it on the 2D pattern table only.

use crate::geom::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}
impl Side {
    pub fn label(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
        }
    }
    pub fn flip(self) -> Side {
        match self {
            Side::Front => Side::Back,
            Side::Back => Side::Front,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub id: u32,
    pub name: String,
    pub garment: String,
    pub side: Side,
    pub corners: Vec<V2>,
    pub ctrls: Vec<Option<V2>>,
    pub edge_names: Vec<String>,
    pub layout: V2,
    pub place: V2,
    /// Surface override for this piece (None = use the garment fabric).
    pub look: Option<crate::fabric::Look>,
    /// What the piece starts wrapped around before draping: the torso, or an arm (sleeves).
    pub wrap: Wrap,
    /// A mirrored twin (left/right pair): its id, and the corner offset `r` such that twin
    /// corner `k` mirrors this piece's corner `(r - k) mod n` (the same `r` both ways). The two
    /// share their shape; each keeps its own name, position, surface and placement.
    pub twin: Option<(u32, usize)>,
    /// Symmetries the piece keeps while it is edited: [left–right, top–bottom]. Set when a piece
    /// is drafted or made symmetric; kept until the user breaks it.
    pub sym: [bool; 2],
    /// How far (cm) the piece starts outside the others it overlaps, before draping: a layer on
    /// top (a wrap dress's over-panel, a lapel, a hood lying on the back).
    pub lift: f64,
    /// Openings cut out of the piece (piece coordinates).
    pub holes: Vec<Hole>,
    /// A construction shape (a guide rectangle, circle or folded outline): it moves and takes
    /// constraints like a piece, but is never cut, printed, sewn or simulated.
    pub construction: bool,
}

/// An opening cut out of a piece: a closed outline of corners with optional curve handles,
/// like a piece's own.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Hole {
    pub corners: Vec<V2>,
    pub ctrls: Vec<Option<V2>>,
}

impl Hole {
    pub fn n(&self) -> usize {
        self.corners.len()
    }
    pub fn edge_points(&self, i: usize, n: usize) -> Vec<V2> {
        let (a, b) = (self.corners[i], self.corners[(i + 1) % self.n()]);
        (0..=n)
            .map(|k| {
                let t = k as f64 / n as f64;
                match self.ctrls[i] {
                    None => lerp2(a, b, t),
                    Some(c) => quad(a, c, b, t),
                }
            })
            .collect()
    }
    /// Its outline, `n` samples per curved edge.
    pub fn outline(&self, n: usize) -> Vec<V2> {
        let mut out = Vec::new();
        for i in 0..self.n() {
            let e = if self.ctrls[i].is_some() { self.edge_points(i, n) } else { self.edge_points(i, 1) };
            out.extend_from_slice(&e[..e.len() - 1]);
        }
        out
    }
    pub fn contains(&self, q: V2) -> bool {
        point_in_poly(q, &self.outline(12))
    }
    /// A round hole: eight arcs, each a quadratic curve (within 0.1% of a true circle).
    pub fn circle(c: V2, r: f64) -> Hole {
        let k = 8;
        let step = std::f64::consts::TAU / k as f64;
        let rc = r / (step / 2.0).cos();
        // clockwise, like pieces
        let corners = (0..k).map(|i| {
            let a = -(i as f64) * step;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        });
        let ctrls = (0..k).map(|i| {
            let a = -(i as f64 + 0.5) * step;
            Some([c[0] + rc * a.cos(), c[1] + rc * a.sin()])
        });
        Hole { corners: corners.collect(), ctrls: ctrls.collect() }
    }
    pub fn mirrored(&self) -> Hole {
        let n = self.n();
        let m = |q: V2| [-q[0], q[1]];
        Hole { corners: (0..n).map(|k| m(self.corners[(n - k) % n])).collect(), ctrls: (0..n).map(|k| self.ctrls[(2 * n - k - 1) % n].map(m)).collect() }
    }
    pub fn translated(&self, d: V2) -> Hole {
        let t = |q: V2| [q[0] + d[0], q[1] + d[1]];
        Hole { corners: self.corners.iter().map(|&q| t(q)).collect(), ctrls: self.ctrls.iter().map(|c| c.map(t)).collect() }
    }
}

/// The corner offset `r` that lines up `b` as the mirror image of `a` (twin corner `k` ↔
/// `a`'s corner `(r - k) mod n`), if `b` really is one (compared up to a shift of origin).
pub fn twin_offset(a: &Piece, b: &Piece) -> Option<usize> {
    let n = a.n();
    if b.n() != n || n == 0 {
        return None;
    }
    let mut best: Option<(f64, usize)> = None;
    for r in 0..n {
        // b's corner 0 is the mirror of a's corner r: that fixes the shift between them
        let q0 = a.corners[r];
        let o = [b.corners[0][0] + q0[0], b.corners[0][1] - q0[1]];
        let mut d = 0.0;
        for k in 0..n {
            let q = a.corners[(r + n - k) % n];
            d += (b.corners[k][0] - (o[0] - q[0])).abs() + (b.corners[k][1] - (o[1] + q[1])).abs();
        }
        if best.map_or(true, |x| d < x.0) {
            best = Some((d, r));
        }
    }
    best.filter(|x| x.0 < 0.05 * n as f64).map(|x| x.1)
}

/// Where on edge `i` (parameter) coordinate `k` (0 = x, 1 = y) equals `v`, nearest to `t0`.
fn param_where(p: &Piece, i: usize, k: usize, v: f64, t0: f64) -> Option<f64> {
    let n = 400;
    let mut best: Option<(f64, f64)> = None;
    let mut prev: Option<(f64, f64)> = None;
    for s in 0..=n {
        let t = s as f64 / n as f64;
        let f = p.edge_at(i, t)[k] - v;
        if let Some((pt, pf)) = prev {
            if pf == 0.0 || pf * f < 0.0 {
                // refine by bisection
                let (mut lo, mut hi, mut flo) = (pt, t, pf);
                for _ in 0..40 {
                    let mid = (lo + hi) / 2.0;
                    let fm = p.edge_at(i, mid)[k] - v;
                    if (fm < 0.0) == (flo < 0.0) {
                        lo = mid;
                        flo = fm;
                    } else {
                        hi = mid;
                    }
                }
                let r = (lo + hi) / 2.0;
                if best.map_or(true, |b| (r - t0).abs() < b.1) {
                    best = Some((r, (r - t0).abs()));
                }
            }
        }
        prev = Some((t, f));
    }
    best.map(|b| b.0)
}

/// The edge and parameter where point `q` lies on the piece's outline (if it does).
fn locate_on_edge(p: &Piece, q: V2) -> Option<(usize, f64)> {
    let mut best: Option<(f64, usize, f64)> = None;
    for e in 0..p.n() {
        let n = 200;
        let mut bt = 0.0;
        let mut bd = f64::INFINITY;
        for s in 0..=n {
            let t = s as f64 / n as f64;
            let c = p.edge_at(e, t);
            let d = (c[0] - q[0]).hypot(c[1] - q[1]);
            if d < bd {
                bd = d;
                bt = t;
            }
        }
        // refine around the best sample
        let (mut lo, mut hi) = ((bt - 1.0 / n as f64).max(0.0), (bt + 1.0 / n as f64).min(1.0));
        for _ in 0..60 {
            let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            let d = |t: f64| {
                let c = p.edge_at(e, t);
                (c[0] - q[0]).hypot(c[1] - q[1])
            };
            if d(m1) < d(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let t = (lo + hi) / 2.0;
        let c = p.edge_at(e, t);
        let d = (c[0] - q[0]).hypot(c[1] - q[1]);
        if best.map_or(true, |b| d < b.0) {
            best = Some((d, e, t));
        }
    }
    best.filter(|b| b.0 < 0.05).map(|b| (b.1, b.2))
}

/// How a symmetric piece's corners and curve handles mirror each other (see `solve_constraints`).
struct SymPlan {
    pid: u32,
    ax: [Option<f64>; 2],
    /// Groups of mirror-image corners (index, reflection signs from the first), and whether the
    /// first sits on the left–right / top–bottom axis.
    corners: Vec<(Vec<(usize, [f64; 2])>, [bool; 2])>,
    /// The same for curve handles, by edge; the flags say the edge is its own image across that
    /// axis (its handle stays on the axis).
    ctrls: Vec<(Vec<(usize, [f64; 2])>, [bool; 2])>,
}

/// A name without a trailing " left"/" right" (any case).
fn strip_side(name: &str) -> String {
    let t = name.trim_end();
    for s in [" left", " right", " Left", " Right"] {
        if let Some(b) = t.strip_suffix(s) {
            return b.to_string();
        }
    }
    t.to_string()
}

/// Where a piece starts before draping. Sleeves start as a tube around an arm: the piece's
/// centre line (x = 0) runs along the top of the arm and its top (highest point) sits at the
/// shoulder. Pieces are laid outside-up, so left and right sleeves are mirror images: on the
/// left arm x > 0 wraps toward the front, on the right arm toward the back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Wrap {
    #[default]
    Torso,
    /// The arm on the left of the front view (body x < 0).
    ArmL,
    /// The arm on the right of the front view (body x > 0).
    ArmR,
    /// Around the head (hoods): the piece's x = 0 edge is the face opening, |x| runs back round
    /// the head (x > 0 on the right side, x < 0 on the left), y runs up from the neck.
    Head,
    /// Trouser legs: above the crotch the piece wraps the torso like any other; below it, it
    /// wraps around the leg on the left (body x < 0) or right of the front view, front pieces
    /// over the front of the leg, back pieces over the back.
    LegL,
    LegR,
    /// A hat's crown (gores, bands): the bottom edge goes round the head at `place[1]` cm above
    /// the head's middle, y runs up over the top, x round the head (`place[0]` turns it).
    Crown,
    /// A hat's brim: part of a flat ring round the piece's origin (front half below it), its
    /// inner edge round the head at `place[1]`.
    Brim,
    /// A little ear standing up off a hat: its base (the x = 0 edge) runs up the head from
    /// `place[1]` like a crown piece's middle, the rest stands straight out from the head.
    Ear,
}
impl Wrap {
    pub const ALL: [Wrap; 9] = [Wrap::Torso, Wrap::ArmL, Wrap::ArmR, Wrap::LegL, Wrap::LegR, Wrap::Head, Wrap::Crown, Wrap::Brim, Wrap::Ear];
    pub fn is_arm(self) -> bool {
        matches!(self, Wrap::ArmL | Wrap::ArmR)
    }
    pub fn is_leg(self) -> bool {
        matches!(self, Wrap::LegL | Wrap::LegR)
    }
    /// The same limb on the other side.
    pub fn other_side(self) -> Wrap {
        match self {
            Wrap::ArmL => Wrap::ArmR,
            Wrap::ArmR => Wrap::ArmL,
            Wrap::LegL => Wrap::LegR,
            Wrap::LegR => Wrap::LegL,
            Wrap::Torso => Wrap::Torso,
            Wrap::Head => Wrap::Head,
            Wrap::Crown => Wrap::Crown,
            Wrap::Brim => Wrap::Brim,
            Wrap::Ear => Wrap::Ear,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Wrap::Torso => "Torso",
            Wrap::ArmL => "Left arm",
            Wrap::ArmR => "Right arm",
            Wrap::LegL => "Left leg",
            Wrap::LegR => "Right leg",
            Wrap::Head => "Head",
            Wrap::Crown => "Hat crown",
            Wrap::Brim => "Hat brim",
            Wrap::Ear => "Hat ear",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Wrap::Torso => "torso",
            Wrap::ArmL => "armL",
            Wrap::ArmR => "armR",
            Wrap::LegL => "legL",
            Wrap::LegR => "legR",
            Wrap::Head => "head",
            Wrap::Crown => "crown",
            Wrap::Brim => "brim",
            Wrap::Ear => "ear",
        }
    }
    pub fn from_key(s: &str) -> Wrap {
        match s {
            "armL" => Wrap::ArmL,
            "armR" => Wrap::ArmR,
            "legL" => Wrap::LegL,
            "legR" => Wrap::LegR,
            "head" => Wrap::Head,
            "crown" => Wrap::Crown,
            "brim" => Wrap::Brim,
            "ear" => Wrap::Ear,
            _ => Wrap::Torso,
        }
    }
}

/// A seam joins edge `a.1` of piece `a.0` to edge `b.1` of piece `b.0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Seam {
    pub id: u32,
    pub a: (u32, usize),
    pub b: (u32, usize),
}

impl Piece {
    pub fn new(id: u32, name: &str, garment: &str, side: Side, corners: Vec<V2>, ctrls: Vec<Option<V2>>) -> Piece {
        let edge_names = (0..corners.len()).map(|i| format!("Edge {}", i + 1)).collect();
        Piece { id, name: name.into(), garment: garment.into(), side, corners, ctrls, edge_names, layout: [0.0, 0.0], place: [0.0, 0.0], look: None, wrap: Wrap::Torso, twin: None, sym: [false, false], lift: 0.0, holes: Vec::new(), construction: false }
    }
    pub fn n(&self) -> usize {
        self.corners.len()
    }
    pub fn next(&self, i: usize) -> usize {
        (i + 1) % self.corners.len()
    }
    /// Sampled points along edge i (local coordinates).
    pub fn edge_points(&self, i: usize, n: usize) -> Vec<V2> {
        let a = self.corners[i];
        let b = self.corners[self.next(i)];
        match self.ctrls[i] {
            None => vec![a, b],
            Some(c) => (0..=n).map(|k| quad(a, c, b, k as f64 / n as f64)).collect(),
        }
    }
    pub fn edge_len(&self, i: usize) -> f64 {
        poly_len(&self.edge_points(i, 64))
    }
    /// Closed outline (no repeated first point).
    pub fn outline(&self, n: usize) -> Vec<V2> {
        let mut out = Vec::new();
        for i in 0..self.n() {
            let e = self.edge_points(i, n);
            out.extend_from_slice(&e[..e.len() - 1]);
        }
        out
    }
    pub fn area(&self) -> f64 {
        {
            let ol = self.outline(16);
            poly_area(&ol).abs() - self.holes.iter().map(|h| crate::geom::overlap_area(&h.outline(16), &ol)).sum::<f64>()
        }
    }
    /// Point on edge i at parameter t (0..1).
    pub fn edge_at(&self, i: usize, t: f64) -> V2 {
        let a = self.corners[i];
        let b = self.corners[self.next(i)];
        match self.ctrls[i] {
            None => lerp2(a, b, t),
            Some(c) => quad(a, c, b, t),
        }
    }
    /// The mirror axes the piece keeps: local x of the left–right axis and local y of the
    /// top–bottom axis (the middle of the piece's extent, which a symmetric piece keeps).
    pub fn axes(&self) -> [Option<f64>; 2] {
        if !self.sym[0] && !self.sym[1] {
            return [None, None];
        }
        let bb = bbox(&self.outline(16));
        [self.sym[0].then(|| (bb[0] + bb[2]) / 2.0), self.sym[1].then(|| (bb[1] + bb[3]) / 2.0)]
    }
    /// The reflections available with the given axes, as signs per axis (−1 = reflected).
    fn reflections(ax: [Option<f64>; 2]) -> Vec<[f64; 2]> {
        let mut v = Vec::new();
        if ax[0].is_some() {
            v.push([-1.0, 1.0]);
        }
        if ax[1].is_some() {
            v.push([1.0, -1.0]);
        }
        if ax[0].is_some() && ax[1].is_some() {
            v.push([-1.0, -1.0]);
        }
        v
    }
    /// `q` reflected by signs `s` across the axes.
    pub fn reflect(q: V2, s: [f64; 2], ax: [Option<f64>; 2]) -> V2 {
        [if s[0] < 0.0 { 2.0 * ax[0].unwrap_or(0.0) - q[0] } else { q[0] }, if s[1] < 0.0 { 2.0 * ax[1].unwrap_or(0.0) - q[1] } else { q[1] }]
    }
    /// Whether corner `i` sits on the left–right / top–bottom axis.
    pub fn on_axes(&self, i: usize) -> [bool; 2] {
        let ax = self.axes();
        let q = self.corners[i];
        [ax[0].map_or(false, |a| (q[0] - a).abs() < 0.05), ax[1].map_or(false, |a| (q[1] - a).abs() < 0.05)]
    }
    /// The corners mirroring corner `i` (with the reflection signs), not counting itself.
    pub fn corner_images(&self, i: usize) -> Vec<(usize, [f64; 2])> {
        let ax = self.axes();
        let q = self.corners[i];
        let close = |a: V2, b: V2| (a[0] - b[0]).abs() < 0.15 && (a[1] - b[1]).abs() < 0.15;
        let mut out: Vec<(usize, [f64; 2])> = Vec::new();
        for s in Self::reflections(ax) {
            let r = Self::reflect(q, s, ax);
            if close(r, q) {
                continue;
            }
            if let Some(j) = (0..self.n()).find(|&j| j != i && close(self.corners[j], r)) {
                if !out.iter().any(|x| x.0 == j) {
                    out.push((j, s));
                }
            }
        }
        out
    }
    /// The edges mirroring edge `i`, with the reflection signs; an edge across an axis is its
    /// own image (then its curve handle has to stay on that axis).
    pub fn edge_images(&self, i: usize) -> Vec<(usize, [f64; 2])> {
        let ax = self.axes();
        let (a, b) = (self.corners[i], self.corners[self.next(i)]);
        let close = |p: V2, q: V2| (p[0] - q[0]).abs() < 0.15 && (p[1] - q[1]).abs() < 0.15;
        let mut out = Vec::new();
        for s in Self::reflections(ax) {
            let (ra, rb) = (Self::reflect(a, s, ax), Self::reflect(b, s, ax));
            // one reflection reverses the edge's direction, two (a half turn) keep it
            let flip = s[0] * s[1] < 0.0;
            let j = (0..self.n()).find(|&j| {
                let (c, d) = (self.corners[j], self.corners[self.next(j)]);
                if flip {
                    close(c, rb) && close(d, ra)
                } else {
                    close(c, ra) && close(d, rb)
                }
            });
            if let Some(j) = j {
                out.push((j, s));
            }
        }
        out
    }
    /// Index of the corner mirrored left–right, if any (for symmetric editing).
    pub fn mirror_corner(&self, i: usize) -> Option<usize> {
        self.corner_images(i).into_iter().find(|x| x.1 == [-1.0, 1.0]).map(|x| x.0)
    }
    /// The edge that mirrors edge `i` left–right (it runs the other way); `Some(i)` for an edge
    /// that crosses the axis. None when the piece doesn't keep a left–right symmetry.
    pub fn mirror_edge(&self, i: usize) -> Option<usize> {
        self.edge_images(i).into_iter().find(|x| x.1 == [-1.0, 1.0]).map(|x| x.0)
    }
    /// Turn on the symmetries the piece's shape actually has.
    pub fn detect_symmetry(&mut self) {
        self.sym = [self.symmetry_axis().is_some(), self.symmetry_axis_y().is_some()];
    }
    /// y (local) of a horizontal mirror axis if the piece is top–bottom symmetric about it.
    pub fn symmetry_axis_y(&self) -> Option<f64> {
        // a quarter turn makes the top–bottom question a left–right one
        let mut r = self.clone();
        let rot = |q: V2| [-q[1], q[0]];
        r.corners = self.corners.iter().map(|&q| rot(q)).collect();
        r.ctrls = self.ctrls.iter().map(|c| c.map(rot)).collect();
        r.symmetry_axis().map(|x| -x)
    }
    /// x (local) of a vertical mirror axis if the piece is left-right symmetric about it.
    pub fn symmetry_axis(&self) -> Option<f64> {
        let n = self.n();
        if n < 3 {
            return None;
        }
        let bb = bbox(&self.outline(16));
        let ax = (bb[0] + bb[2]) / 2.0;
        let tol = 0.05f64.max((bb[2] - bb[0]).max(bb[3] - bb[1]) * 0.002);
        let m = |q: V2| [2.0 * ax - q[0], q[1]];
        let close = |a: V2, b: V2| (a[0] - b[0]).abs() < tol && (a[1] - b[1]).abs() < tol;
        // every edge must have a mirror partner edge (same ends swapped, same curve mirrored)
        (0..n).all(|i| {
            let (a, b) = (self.corners[i], self.corners[self.next(i)]);
            (0..n).any(|j| {
                let (c, d) = (self.corners[j], self.corners[self.next(j)]);
                close(m(a), d)
                    && close(m(b), c)
                    && match (self.ctrls[i], self.ctrls[j]) {
                        (None, None) => true,
                        (Some(x), Some(y)) => close(m(x), y),
                        _ => false,
                    }
            })
        })
        .then_some(ax)
    }

}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintKind {
    /// Two edges (any pieces) keep the same length.
    Equal,
    /// Two edges of one piece stay at 90°.
    Perpendicular,
    /// Two straight edges (any pieces) stay parallel.
    Parallel,
    /// An edge or construction line has a set length (`value`).
    Length,
    /// Two points are a set distance apart (`value`).
    Distance,
    /// An edge or construction line lies level (left-right on the table).
    Horizontal,
    /// An edge or construction line stands upright (up-down on the table).
    Vertical,
    /// Two points are a set distance apart across the table (horizontally, `value`).
    DistanceX,
    /// Two points are a set distance apart up the table (vertically, `value`).
    DistanceY,
    /// A point (`a`) is a set distance from the straight line through a segment (`b`),
    /// measured square to it.
    PointLine,
    /// A point (`a`) sits at the middle of a segment (`b`), like Fusion 360's Midpoint.
    Midpoint,
    /// Two edges or lines keep a set angle (`value`, degrees): measured inside the corner they
    /// share, or (when they don't meet) as the acute angle between them.
    Angle,
}

/// What a constraint's `a` / `b` name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    /// A point: a piece corner `(piece, corner)`, a line end `(line, 0|1)`, or the midpoint of
    /// a segment `(owner, MID + segment index)`.
    Point,
    /// A segment: a piece edge `(piece, edge)` or a construction line `(line, 0)`.
    Seg,
}

/// Point references at or above this index name the midpoint of segment `index - MID`.
pub const MID: usize = 1 << 20;
/// The midpoint of segment `s`, as a point reference.
pub fn mid_ref(s: (u32, usize)) -> (u32, usize) {
    (s.0, MID + s.1)
}
/// Whether a point reference is a segment midpoint.
pub fn is_mid(r: (u32, usize)) -> bool {
    r.1 >= MID
}
impl ConstraintKind {
    pub fn label(self) -> &'static str {
        match self {
            ConstraintKind::Equal => "Equal",
            ConstraintKind::Perpendicular => "Perpendicular",
            ConstraintKind::Parallel => "Parallel",
            ConstraintKind::Length => "Length",
            ConstraintKind::Distance => "Distance",
            ConstraintKind::Horizontal => "Horizontal",
            ConstraintKind::Vertical => "Vertical",
            ConstraintKind::DistanceX => "Horizontal distance",
            ConstraintKind::DistanceY => "Vertical distance",
            ConstraintKind::PointLine => "Distance to line",
            ConstraintKind::Midpoint => "Midpoint",
            ConstraintKind::Angle => "Angle",
        }
    }
    pub fn from_label(s: &str) -> Option<ConstraintKind> {
        [
            ConstraintKind::Equal,
            ConstraintKind::Perpendicular,
            ConstraintKind::Parallel,
            ConstraintKind::Length,
            ConstraintKind::Distance,
            ConstraintKind::Horizontal,
            ConstraintKind::Vertical,
            ConstraintKind::DistanceX,
            ConstraintKind::DistanceY,
            ConstraintKind::PointLine,
            ConstraintKind::Midpoint,
            ConstraintKind::Angle,
        ]
        .into_iter()
        .find(|k| k.label() == s)
    }
    /// Does this kind name two points (the distances) rather than segments?
    pub fn on_points(self) -> bool {
        matches!(self, ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY)
    }
    /// What `a` and `b` name.
    pub fn refs(self) -> [RefKind; 2] {
        match self {
            k if k.on_points() => [RefKind::Point, RefKind::Point],
            ConstraintKind::PointLine | ConstraintKind::Midpoint => [RefKind::Point, RefKind::Seg],
            _ => [RefKind::Seg, RefKind::Seg],
        }
    }
    /// A dimension (it carries a typed value).
    pub fn is_dimension(self) -> bool {
        matches!(self, ConstraintKind::Length | ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY | ConstraintKind::PointLine | ConstraintKind::Angle)
    }
    /// Does this kind act on a single segment (`b` = `a`)?
    pub fn single(self) -> bool {
        matches!(self, ConstraintKind::Length | ConstraintKind::Horizontal | ConstraintKind::Vertical)
    }
}

/// A persistent geometric constraint. `a`, `b` are segments (piece edge or construction line),
/// or points for `Distance`; `value` is the target length/distance in cm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub id: u32,
    pub kind: ConstraintKind,
    pub a: (u32, usize),
    pub b: (u32, usize),
    pub value: Option<f64>,
}

/// A named length that dimensions can use in formulas, changed with a slider. Garments come
/// with their own (grouped under the garment, named `jeans.length`, …); people add their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    /// The name used in formulas (`length`, `tshirt.width`).
    pub name: String,
    /// Shown next to the slider ("Length").
    pub label: String,
    /// The garment it belongs to ("T-shirt", "Jeans 2"); None for the person's own.
    pub group: Option<String>,
    /// cm
    pub value: f64,
    pub min: f64,
    pub max: f64,
}

/// A dimension driven by a formula. `stretch`: changing it lengthens or shortens the piece
/// beyond its far end (garment variables), rather than letting the solver decide what moves.
#[derive(Clone, Debug, PartialEq)]
pub struct DimExpr {
    pub id: u32,
    pub expr: String,
    pub stretch: bool,
}

/// Body measurements formulas can use (cm): `hip * 0.25`.
pub fn body_names(m: &crate::body::Measurements) -> [(&'static str, f64); 5] {
    [("height", m.height), ("bust", m.bust), ("waist", m.waist), ("hip", m.hip), ("shoulder", m.shoulder)]
}

/// Where a construction line ends: a free table point, or glued to a piece corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Free(V2),
    Vertex(u32, usize),
}

/// A drafting guide on the table (never printed or simulated): straight, or a quadratic curve. Its id shares the
/// pattern's id space, so constraints can name it like a piece edge: `(line id, 0)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConstructionLine {
    pub id: u32,
    pub ends: [Anchor; 2],
    /// A curved line's control point, relative to its chord: `mid + chord·u + chord⊥·v` for
    /// `[u, v]`, so the curve keeps its shape as its ends move.
    pub bend: Option<V2>,
}

/// Pieces on the copy/paste clipboard, with the seams and constraints between them.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub pieces: Vec<Piece>,
    pub seams: Vec<Seam>,
    pub constraints: Vec<Constraint>,
}

#[derive(Clone, Debug, Default)]
pub struct Pattern {
    pub pieces: Vec<Piece>,
    pub seams: Vec<Seam>,
    pub constraints: Vec<Constraint>,
    /// Construction lines (drafting guides).
    pub lines: Vec<ConstructionLine>,
    pub next_id: u32,
    /// Arrangement of the pieces on paper sheets for PDF export.
    pub print: crate::print::PrintLayout,
    /// Variables for formulas, and the dimensions that use them.
    pub vars: Vec<Variable>,
    pub exprs: Vec<DimExpr>,
}

impl Pattern {
    pub fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
    pub fn bump_ids(&mut self) {
        let m = self.pieces.iter().map(|p| p.id).chain(self.seams.iter().map(|s| s.id)).chain(self.constraints.iter().map(|c| c.id)).chain(self.lines.iter().map(|l| l.id)).max().unwrap_or(0);
        self.next_id = self.next_id.max(m);
    }
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.pieces.iter().position(|p| p.id == id)
    }
    pub fn piece(&self, id: u32) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.id == id)
    }
    pub fn piece_mut(&mut self, id: u32) -> Option<&mut Piece> {
        self.pieces.iter_mut().find(|p| p.id == id)
    }
    /// Seam number (1-based) that uses the given edge, if any.
    pub fn seam_on(&self, pid: u32, e: usize) -> Option<usize> {
        self.seams.iter().position(|s| s.a == (pid, e) || s.b == (pid, e))
    }
    pub fn seam_lengths(&self, s: &Seam) -> Option<(f64, f64)> {
        Some((self.piece(s.a.0)?.edge_len(s.a.1), self.piece(s.b.0)?.edge_len(s.b.1)))
    }

    /// Split edge i of a piece at parameter t. Returns (new corner index, seams unpicked).
    pub fn insert_corner(&mut self, pid: u32, i: usize, t: f64) -> Option<(usize, usize)> {
        let p = self.piece_mut(pid)?;
        let a = p.corners[i];
        let b = p.corners[p.next(i)];
        let (m, c1, c2) = match p.ctrls[i] {
            Some(c) => {
                let q0 = lerp2(a, c, t);
                let q1 = lerp2(c, b, t);
                (lerp2(q0, q1, t), Some(q0), Some(q1))
            }
            None => (lerp2(a, b, t), None, None),
        };
        p.corners.insert(i + 1, m);
        p.ctrls[i] = c1;
        p.ctrls.insert(i + 1, c2);
        let nm = p.edge_names[i].clone();
        p.edge_names[i] = format!("{nm} a");
        p.edge_names.insert(i + 1, format!("{nm} b"));
        let before = self.seams.len();
        self.seams.retain(|s| s.a != (pid, i) && s.b != (pid, i));
        let lost = before - self.seams.len();
        for s in &mut self.seams {
            for e in [&mut s.a, &mut s.b] {
                if e.0 == pid && e.1 > i {
                    e.1 += 1;
                }
            }
        }
        // segment constraints (and midpoints) on the split edge go; indices above it shift up
        self.constraints.retain(|c| {
            c.kind.refs().iter().zip([c.a, c.b]).all(|(k, e)| {
                e.0 != pid
                    || match k {
                        RefKind::Seg => e.1 != i,
                        RefKind::Point => e.1 != MID + i,
                    }
            })
        });
        for c in &mut self.constraints {
            for e in [&mut c.a, &mut c.b] {
                if e.0 == pid && ((e.1 >= MID && e.1 - MID > i) || (e.1 < MID && e.1 > i)) {
                    e.1 += 1;
                }
            }
        }
        self.shift_anchors(pid, i, true);
        Some((i + 1, lost))
    }

    /// Add a point on edge `i` at `t`, and keep a symmetric piece symmetric: the mirror edge gets
    /// the matching point too (an edge across the axis gets a matching pair, or one point on the
    /// axis when `t` is near the middle). Returns the clicked point's new index and how many
    /// seams were unpicked.
    pub fn insert_corner_mirrored(&mut self, pid: u32, i: usize, t: f64) -> Option<(usize, usize)> {
        let p = self.piece(pid)?.clone();
        let ax = p.axes();
        if ax == [None, None] {
            return self.insert_corner(pid, i, t);
        }
        let mut q = p.edge_at(i, t);
        // a click close to an axis lands exactly on it (one point instead of a tight pair)
        for (k, a) in ax.iter().enumerate() {
            if let Some(a) = a {
                if (q[k] - a).abs() < 0.6 {
                    if let Some(tt) = param_where(&p, i, k, *a, t) {
                        q = p.edge_at(i, tt);
                    }
                }
            }
        }
        let mut targets = vec![q];
        for s in Piece::reflections(ax) {
            let r = Piece::reflect(q, s, ax);
            if !targets.iter().any(|x| (x[0] - r[0]).abs() < 1e-3 && (x[1] - r[1]).abs() < 1e-3) {
                targets.push(r);
            }
        }
        // where each lands (edge, parameter); skip any that falls on an existing corner
        let mut locs: Vec<(usize, f64)> = targets.iter().filter_map(|r| locate_on_edge(&p, *r)).filter(|(_, tt)| *tt > 1e-3 && *tt < 1.0 - 1e-3).collect();
        locs.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.partial_cmp(&a.1).unwrap()));
        let mut lost = 0;
        let mut prev: Option<(usize, f64)> = None;
        for (e, tt) in locs {
            // after splitting edge e at a later point, the remaining first part maps 0..prev
            let t_adj = match prev {
                Some((pe, pt)) if pe == e => tt / pt,
                _ => tt,
            };
            let (_, l) = self.insert_corner(pid, e, t_adj)?;
            lost += l;
            prev = Some((e, tt));
        }
        let p = self.piece(pid)?;
        let k = (0..p.n()).min_by(|&a, &b| {
            let d = |c: V2| (c[0] - q[0]).hypot(c[1] - q[1]);
            d(p.corners[a]).partial_cmp(&d(p.corners[b])).unwrap()
        })?;
        Some((k, lost))
    }

    /// Remove corner k and, on a symmetric piece, its mirror images too.
    pub fn delete_corner_mirrored(&mut self, pid: u32, k: usize) -> bool {
        let Some(p) = self.piece(pid) else { return false };
        let mut ks: Vec<usize> = vec![k];
        ks.extend(p.corner_images(k).into_iter().map(|x| x.0));
        ks.sort_unstable();
        ks.dedup();
        if p.n() < ks.len() + 3 {
            return false;
        }
        for &c in ks.iter().rev() {
            if !self.delete_corner(pid, c) {
                return false;
            }
        }
        true
    }

    /// Remove corner k, merging its two edges. Fails if the piece would have < 3 corners.
    pub fn delete_corner(&mut self, pid: u32, k: usize) -> bool {
        if self.piece(pid).map_or(true, |p| p.n() <= 3) {
            return false;
        }
        self.unglue(pid, Some(k));
        let Some(p) = self.piece_mut(pid) else { return false };
        let n = p.n();
        let pe = (k + n - 1) % n;
        let prev = p.corners[pe];
        let next = p.corners[p.next(k)];
        let cur = p.corners[k];
        let curved = p.ctrls[pe].is_some() || p.ctrls[k].is_some();
        let nc = curved.then(|| [2.0 * cur[0] - (prev[0] + next[0]) / 2.0, 2.0 * cur[1] - (prev[1] + next[1]) / 2.0]);
        p.ctrls[pe] = nc;
        p.corners.remove(k);
        p.ctrls.remove(k);
        p.edge_names.remove(k);
        self.seams.retain(|s| ![s.a, s.b].iter().any(|e| e.0 == pid && (e.1 == k || e.1 == pe)));
        for s in &mut self.seams {
            for e in [&mut s.a, &mut s.b] {
                if e.0 == pid && e.1 > k {
                    e.1 -= 1;
                }
            }
        }
        self.constraints.retain(|c| {
            c.kind.refs().iter().zip([c.a, c.b]).all(|(kind, e)| {
                e.0 != pid
                    || match kind {
                        RefKind::Seg => e.1 != k && e.1 != pe,
                        RefKind::Point if e.1 >= MID => e.1 != MID + k && e.1 != MID + pe,
                        RefKind::Point => e.1 != k,
                    }
            })
        });
        for c in &mut self.constraints {
            for e in [&mut c.a, &mut c.b] {
                if e.0 == pid && ((e.1 >= MID && e.1 - MID > k) || (e.1 < MID && e.1 > k)) {
                    e.1 -= 1;
                }
            }
        }
        self.shift_anchors(pid, k, false);
        true
    }

    pub fn toggle_curve(&mut self, pid: u32, i: usize) {
        if let Some(p) = self.piece_mut(pid) {
            if p.ctrls[i].is_some() {
                p.ctrls[i] = None;
            } else {
                let a = p.corners[i];
                let b = p.corners[p.next(i)];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                p.ctrls[i] = Some([(a[0] + b[0]) / 2.0 - dy * 0.15, (a[1] + b[1]) / 2.0 + dx * 0.15]);
            }
        }
    }

    pub fn delete_piece(&mut self, pid: u32) {
        self.unpair(pid);
        self.unglue(pid, None);
        self.pieces.retain(|p| p.id != pid);
        self.seams.retain(|s| s.a.0 != pid && s.b.0 != pid);
        self.constraints.retain(|c| c.a.0 != pid && c.b.0 != pid);
    }

    /// Copy of the given pieces with the seams and constraints that join them to each other.
    pub fn copy_pieces(&self, ids: &[u32]) -> Clip {
        let inside = |e: (u32, usize)| ids.contains(&e.0);
        Clip {
            pieces: self.pieces.iter().filter(|p| ids.contains(&p.id)).cloned().collect(),
            seams: self.seams.iter().filter(|s| inside(s.a) && inside(s.b)).cloned().collect(),
            constraints: self.constraints.iter().filter(|c| inside(c.a) && inside(c.b)).cloned().collect(),
        }
    }

    /// Paste a clip as new pieces moved by `offset` on the table. Returns the new piece ids.
    /// Pairs copied together stay paired with each other.
    pub fn paste(&mut self, clip: &Clip, offset: V2) -> Vec<u32> {
        let mut map = std::collections::HashMap::new();
        for p in &clip.pieces {
            let id = self.new_id();
            map.insert(p.id, id);
        }
        let mut out = Vec::new();
        for p in &clip.pieces {
            let id = map[&p.id];
            let mut q = p.clone();
            q.id = id;
            q.twin = p.twin.and_then(|(t, r)| map.get(&t).map(|&nt| (nt, r)));
            q.layout = [p.layout[0] + offset[0], p.layout[1] + offset[1]];
            let base = p.name.trim_end_matches(" (copy)").to_string();
            q.name = format!("{base} (copy)");
            self.pieces.push(q);
            out.push(id);
        }
        self.paste_joins(clip, &map);
        out
    }

    fn paste_joins(&mut self, clip: &Clip, map: &std::collections::HashMap<u32, u32>) {
        for s in &clip.seams {
            let id = self.new_id();
            self.seams.push(Seam { id, a: (map[&s.a.0], s.a.1), b: (map[&s.b.0], s.b.1) });
        }
        for c in &clip.constraints {
            let id = self.new_id();
            self.constraints.push(Constraint { id, kind: c.kind, a: (map[&c.a.0], c.a.1), b: (map[&c.b.0], c.b.1), value: c.value });
            // a pasted dimension keeps its formula
            if let Some(e) = self.expr_of(c.id).cloned() {
                self.exprs.push(DimExpr { id, ..e });
            }
        }
    }

    // ------------------------------------------------------------ mirrored pairs

    /// Pair two pieces as mirrored twins (`b` must already be the mirror image of `a`).
    pub fn pair(&mut self, a: u32, b: u32) -> bool {
        if a == b {
            return false;
        }
        self.unpair(a);
        self.unpair(b);
        let (Some(pa), Some(pb)) = (self.piece(a), self.piece(b)) else { return false };
        let Some(r) = twin_offset(pa, pb) else { return false };
        self.piece_mut(a).unwrap().twin = Some((b, r));
        self.piece_mut(b).unwrap().twin = Some((a, r));
        true
    }

    /// Drop pairings that don't hold up (missing or one-sided twin, shapes no longer mirrored).
    pub fn check_twins(&mut self) {
        let ids: Vec<u32> = self.pieces.iter().filter(|p| p.twin.is_some()).map(|p| p.id).collect();
        for id in ids {
            let Some((t, _)) = self.piece(id).and_then(|p| p.twin) else { continue };
            let ok = self.piece(t).map_or(false, |q| q.twin.map(|x| x.0) == Some(id));
            if ok {
                self.refresh_twin(id);
            } else if let Some(p) = self.piece_mut(id) {
                p.twin = None;
            }
        }
    }

    /// Break a piece's pair (both sides).
    pub fn unpair(&mut self, id: u32) {
        let Some((t, _)) = self.piece(id).and_then(|p| p.twin) else { return };
        if let Some(p) = self.piece_mut(id) {
            p.twin = None;
        }
        if let Some(q) = self.piece_mut(t) {
            if q.twin.map(|x| x.0) == Some(id) {
                q.twin = None;
            }
        }
    }

    /// Hash of a piece's shape (corners and curves), to notice which side of a pair was edited.
    pub fn shape_hash(&self, id: u32) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let p = self.piece(id)?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        p.n().hash(&mut h);
        for c in &p.corners {
            c[0].to_bits().hash(&mut h);
            c[1].to_bits().hash(&mut h);
        }
        for c in &p.ctrls {
            c.map(|c| (c[0].to_bits(), c[1].to_bits())).hash(&mut h);
        }
        (p.place[0].to_bits(), p.place[1].to_bits(), p.sym).hash(&mut h);
        for hole in &p.holes {
            for c in &hole.corners {
                (c[0].to_bits(), c[1].to_bits()).hash(&mut h);
            }
            for c in &hole.ctrls {
                c.map(|c| (c[0].to_bits(), c[1].to_bits())).hash(&mut h);
            }
        }
        Some(h.finish())
    }

    /// Copy piece `src`'s shape onto its twin, mirrored (corners, curves and edge names).
    pub fn sync_twin_from(&mut self, src: u32) -> bool {
        let Some(a) = self.piece(src).cloned() else { return false };
        let Some((tid, r)) = a.twin else { return false };
        let Some(b) = self.piece_mut(tid) else { return false };
        let n = a.n();
        if b.n() != n {
            return false;
        }
        let m = |q: V2| [-q[0], q[1]];
        for k in 0..n {
            b.corners[k] = m(a.corners[(r + n - k) % n]);
            let e = (r + 2 * n - k - 1) % n;
            b.ctrls[k] = a.ctrls[e].map(m);
            b.edge_names[k] = a.edge_names[e].clone();
        }
        // placement on the body mirrors too (and the symmetries go together), and the holes
        b.place = [-a.place[0], a.place[1]];
        b.sym = a.sym;
        b.holes = a.holes.iter().map(|h| h.mirrored()).collect();
        true
    }

    /// Recompute a pair's corner offset after both sides changed their corners together.
    fn refresh_twin(&mut self, id: u32) {
        let Some((t, _)) = self.piece(id).and_then(|p| p.twin) else { return };
        let r = match (self.piece(id), self.piece(t)) {
            (Some(a), Some(b)) => twin_offset(a, b),
            _ => None,
        };
        match r {
            Some(r) => {
                self.piece_mut(id).unwrap().twin = Some((t, r));
                self.piece_mut(t).unwrap().twin = Some((id, r));
            }
            None => self.unpair(id),
        }
    }

    /// Duplicate a piece as its mirrored twin, paired with it, placed beside it. With `as_left`
    /// the copy is the left one (placed to the left; it takes the left arm if the piece wraps an
    /// arm) and the original becomes the right one; names get "left"/"right".
    pub fn duplicate_mirrored(&mut self, pid: u32, as_left: bool) -> Option<u32> {
        let p = self.piece(pid)?.clone();
        let id = self.new_id();
        let n = p.n();
        let m = |q: V2| [-q[0], q[1]];
        let mut q = p.clone();
        q.id = id;
        q.look = p.look;
        for k in 0..n {
            q.corners[k] = m(p.corners[(n - k) % n]);
            let e = (2 * n - k - 1) % n;
            q.ctrls[k] = p.ctrls[e].map(m);
            q.edge_names[k] = p.edge_names[e].clone();
        }
        let bb = bbox(&p.outline(12));
        let w = bb[2] - bb[0];
        let (cx_p, cx_q) = (p.layout[0] + (bb[0] + bb[2]) / 2.0, p.layout[0] + (bb[0] + bb[2]) / 2.0 + if as_left { -(w + 6.0) } else { w + 6.0 });
        // the copy's local centre is the mirror of the original's
        q.layout = [cx_q + (bb[0] + bb[2]) / 2.0, p.layout[1]];
        let _ = cx_p;
        let (mine, other) = if as_left { ("right", "left") } else { ("left", "right") };
        let base = strip_side(&p.name);
        q.name = format!("{base} {other}");
        if p.wrap.is_arm() {
            q.wrap = if as_left { Wrap::ArmL } else { Wrap::ArmR };
        } else if p.wrap.is_leg() {
            q.wrap = if as_left { Wrap::LegL } else { Wrap::LegR };
        }
        q.twin = None;
        q.holes = p.holes.iter().map(|h| h.mirrored()).collect();
        self.pieces.push(q);
        if let Some(o) = self.piece_mut(pid) {
            o.name = format!("{base} {mine}");
            if o.wrap.is_arm() {
                o.wrap = if as_left { Wrap::ArmR } else { Wrap::ArmL };
            } else if o.wrap.is_leg() {
                o.wrap = if as_left { Wrap::LegR } else { Wrap::LegL };
            }
        }
        self.pair(pid, id);
        Some(id)
    }

    /// Add a point on edge `i` at `t` (mirrored across the piece's own axis when `sym`), and the
    /// matching point on its twin. Returns the clicked point's index and unpicked seams.
    pub fn insert_corner_linked(&mut self, pid: u32, i: usize, t: f64, sym: bool) -> Option<(usize, usize)> {
        let twin = self.piece(pid)?.twin;
        let n = self.piece(pid)?.n();
        let res = if sym { self.insert_corner_mirrored(pid, i, t)? } else { self.insert_corner(pid, i, t)? };
        if let Some((tid, r)) = twin {
            let j = (r + 2 * n - i - 1) % n;
            let lost = if sym { self.insert_corner_mirrored(tid, j, 1.0 - t) } else { self.insert_corner(tid, j, 1.0 - t) };
            self.refresh_twin(pid);
            return Some((res.0, res.1 + lost.map_or(0, |x| x.1)));
        }
        Some(res)
    }

    /// Delete a corner (and its mirror partner when `sym`), and the matching corner on the twin.
    pub fn delete_corner_linked(&mut self, pid: u32, k: usize, sym: bool) -> bool {
        let Some(p) = self.piece(pid) else { return false };
        let twin = p.twin;
        let n = p.n();
        let ok = if sym { self.delete_corner_mirrored(pid, k) } else { self.delete_corner(pid, k) };
        if ok {
            if let Some((tid, r)) = twin {
                let kk = (r + n - k) % n;
                if sym {
                    self.delete_corner_mirrored(tid, kk);
                } else {
                    self.delete_corner(tid, kk);
                }
                self.refresh_twin(pid);
            }
        }
        ok
    }

    /// Make a piece top–bottom symmetric: rebuild the other half as the mirror image of the top
    /// (`keep_top`) or bottom half. The kept half stays where it is on the table and the body.
    pub fn make_symmetric_ud(&mut self, pid: u32, keep_top: bool) -> Result<usize, String> {
        let orig = self.piece(pid).ok_or("No such piece.")?.clone();
        // a quarter turn turns top/bottom into left/right (the top goes to the left)
        let rot = |q: V2| [-q[1], q[0]];
        let unrot = |q: V2| [q[1], -q[0]];
        {
            let p = self.piece_mut(pid).unwrap();
            p.corners = orig.corners.iter().map(|&q| rot(q)).collect();
            p.ctrls = orig.ctrls.iter().map(|c| c.map(rot)).collect();
        }
        let res = self.make_symmetric(pid, !keep_top);
        let p = self.piece_mut(pid).unwrap();
        match res {
            Err(e) => {
                *p = orig;
                Err(e.replace("middle line", "middle line (across)"))
            }
            Ok(dropped) => {
                p.corners = p.corners.iter().map(|&q| unrot(q)).collect();
                p.ctrls = p.ctrls.iter().map(|c| c.map(unrot)).collect();
                p.layout = orig.layout;
                p.place = orig.place;
                p.sym = [orig.sym[0], true];
                // line the kept half up with where it was (its outermost corner)
                let pick = |cs: &[V2]| {
                    cs.iter().copied().fold(None::<V2>, |best, c| match best {
                        None => Some(c),
                        Some(b) => {
                            let better = if keep_top { c[1] > b[1] + 1e-9 || ((c[1] - b[1]).abs() <= 1e-9 && c[0] < b[0]) } else { c[1] < b[1] - 1e-9 || ((c[1] - b[1]).abs() <= 1e-9 && c[0] < b[0]) };
                            Some(if better { c } else { b })
                        }
                    })
                };
                if let (Some(a), Some(b)) = (pick(&orig.corners), pick(&p.corners)) {
                    let d = [b[0] - a[0], b[1] - a[1]];
                    p.layout = [p.layout[0] - d[0], p.layout[1] - d[1]];
                    p.place = [p.place[0] - d[0], p.place[1] - d[1]];
                }
                Ok(dropped)
            }
        }
    }

    /// Make a piece symmetric (`across`: top–bottom, else left–right), and its twin the matching
    /// way.
    pub fn make_symmetric_any(&mut self, pid: u32, across: bool, keep: bool) -> Result<usize, String> {
        let twin = self.piece(pid).and_then(|p| p.twin);
        let res = if across { self.make_symmetric_ud(pid, keep)? } else { self.make_symmetric(pid, keep)? };
        if let Some((tid, _)) = twin {
            // the twin is a left–right mirror image: its matching half is on the other side for
            // left–right, the same side for top–bottom
            let _ = if across { self.make_symmetric_ud(tid, keep) } else { self.make_symmetric(tid, !keep) };
            self.refresh_twin(pid);
            self.sync_twin_from(pid);
        }
        Ok(res)
    }

    /// Make a piece symmetric, and its twin the matching way.
    pub fn make_symmetric_linked(&mut self, pid: u32, keep_right: bool) -> Result<usize, String> {
        let twin = self.piece(pid).and_then(|p| p.twin);
        let res = self.make_symmetric(pid, keep_right)?;
        if let Some((tid, _)) = twin {
            // the twin is a mirror image: its matching half is on the other side
            let _ = self.make_symmetric(tid, !keep_right);
            self.refresh_twin(pid);
            self.sync_twin_from(pid);
        }
        Ok(res)
    }

    /// Constraint number (index) on an edge, for display.
    pub fn constraints_on(&self, pid: u32, e: usize) -> Vec<usize> {
        self.constraints.iter().enumerate().filter(|(_, c)| c.a == (pid, e) || c.b == (pid, e)).map(|(i, _)| i).collect()
    }

    /// Add a constraint and solve it, keeping edge `a` fixed (b changes to match a).
    // ------------------------------------------------------------ segments and points
    //
    // Constraints act on SEGMENTS and POINTS. A segment is `(owner, index)`: edge `index` of a
    // piece, or construction line `owner` (index 0). A point is `(owner, index)`: corner `index`
    // of a piece, or end 0/1 of a construction line. A line end glued to a piece corner IS that
    // corner. Geometry is compared in table space (piece corner + layout); constraints only
    // care about lengths and directions, which table space preserves.

    pub fn line(&self, id: u32) -> Option<&ConstructionLine> {
        self.lines.iter().find(|l| l.id == id)
    }
    pub fn is_line(&self, id: u32) -> bool {
        self.lines.iter().any(|l| l.id == id)
    }

    /// The point a reference really names (a glued line end becomes its piece corner).
    pub fn canonical(&self, r: (u32, usize)) -> (u32, usize) {
        if is_mid(r) {
            return r;
        }
        match self.line(r.0) {
            Some(l) => match l.ends[r.1.min(1)] {
                Anchor::Vertex(pid, c) if self.piece(pid).map_or(false, |p| c < p.n()) => (pid, c),
                _ => r,
            },
            None => r,
        }
    }

    /// Table-space position of a point.
    pub fn point_pos(&self, r: (u32, usize)) -> Option<V2> {
        if is_mid(r) {
            let s = (r.0, r.1 - MID);
            if let Some(p) = self.piece(s.0) {
                return (s.1 < p.n()).then(|| {
                    let q = p.edge_at(s.1, 0.5);
                    [q[0] + p.layout[0], q[1] + p.layout[1]]
                });
            }
            let [a, b] = self.seg_pts(s)?;
            return Some(match self.line_ctrl(s.0) {
                Some(c) => quad(a, c, b, 0.5),
                None => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            });
        }
        let (o, i) = self.canonical(r);
        if let Some(p) = self.piece(o) {
            let c = p.corners.get(i)?;
            return Some([c[0] + p.layout[0], c[1] + p.layout[1]]);
        }
        match self.line(o)?.ends.get(i)? {
            Anchor::Free(q) => Some(*q),
            Anchor::Vertex(..) => None,
        }
    }

    /// Move a point (table space). Moving a glued line end moves the piece corner.
    pub fn set_point(&mut self, r: (u32, usize), q: V2) {
        if is_mid(r) {
            // a midpoint moves by sliding its whole segment
            let Some(c) = self.point_pos(r) else { return };
            let d = [q[0] - c[0], q[1] - c[1]];
            self.map_seg((r.0, r.1 - MID), |p| [p[0] + d[0], p[1] + d[1]]);
            return;
        }
        let (o, i) = self.canonical(r);
        if let Some(p) = self.piece_mut(o) {
            if i < p.n() {
                p.corners[i] = [q[0] - p.layout[0], q[1] - p.layout[1]];
            }
            return;
        }
        if let Some(l) = self.lines.iter_mut().find(|l| l.id == o) {
            if let Some(Anchor::Free(p)) = l.ends.get_mut(i) {
                *p = q;
            }
        }
    }

    /// The two end points of a segment.
    pub fn seg_ends(&self, s: (u32, usize)) -> Option<[(u32, usize); 2]> {
        if let Some(p) = self.piece(s.0) {
            return (s.1 < p.n()).then(|| [(s.0, s.1), (s.0, p.next(s.1))]);
        }
        self.line(s.0).map(|_| [(s.0, 0), (s.0, 1)])
    }
    /// A segment's two end positions (table space).
    pub fn seg_pts_pub(&self, s: (u32, usize)) -> Option<[V2; 2]> {
        self.seg_pts(s)
    }
    fn seg_pts(&self, s: (u32, usize)) -> Option<[V2; 2]> {
        let e = self.seg_ends(s)?;
        Some([self.point_pos(e[0])?, self.point_pos(e[1])?])
    }
    /// Arc length of a segment (curved piece edges measure along the curve).
    pub fn seg_len(&self, s: (u32, usize)) -> Option<f64> {
        if let Some(p) = self.piece(s.0) {
            return (s.1 < p.n()).then(|| p.edge_len(s.1));
        }
        Some(poly_len(&self.seg_points(s, 48)?))
    }
    pub fn seg_curved(&self, s: (u32, usize)) -> bool {
        self.piece(s.0).map_or(false, |p| s.1 < p.n() && p.ctrls[s.1].is_some()) || self.line(s.0).map_or(false, |l| l.bend.is_some())
    }
    fn seg_chord(&self, s: (u32, usize)) -> Option<V2> {
        let [a, b] = self.seg_pts(s)?;
        Some([b[0] - a[0], b[1] - a[1]])
    }
    /// Move a segment's ends (and curve handle) through `f` (table space).
    fn map_seg(&mut self, s: (u32, usize), f: impl Fn(V2) -> V2) {
        let Some(e) = self.seg_ends(s) else { return };
        let Some([a, b]) = self.seg_pts(s) else { return };
        if self.canonical(e[0]) == self.canonical(e[1]) {
            return;
        }
        self.set_point(e[0], f(a));
        self.set_point(e[1], f(b));
        if let Some(p) = self.piece_mut(s.0) {
            let lay = p.layout;
            if let Some(c) = p.ctrls[s.1] {
                let q = f([c[0] + lay[0], c[1] + lay[1]]);
                p.ctrls[s.1] = Some([q[0] - lay[0], q[1] - lay[1]]);
            }
        }
    }

    /// What moves rigidly with a segment: the pieces it belongs to (a piece edge's piece, or the
    /// pieces a construction line is glued to) and the line's free ends.
    pub fn seg_group(&self, s: (u32, usize)) -> (Vec<u32>, Vec<(u32, usize)>) {
        if self.piece(s.0).is_some() {
            return (vec![s.0], vec![]);
        }
        let Some(l) = self.line(s.0) else { return (vec![], vec![]) };
        let (mut ps, mut free) = (Vec::new(), Vec::new());
        for k in 0..2 {
            match l.ends[k] {
                Anchor::Vertex(pid, c) if self.piece(pid).map_or(false, |p| c < p.n()) => {
                    if !ps.contains(&pid) {
                        ps.push(pid);
                    }
                }
                _ => free.push((l.id, k)),
            }
        }
        (ps, free)
    }

    /// Whether anything in a group (see `seg_group`) is held still.
    fn group_locked(&self, g: &(Vec<u32>, Vec<(u32, usize)>), locked: &[(u32, usize)]) -> bool {
        g.1.iter().any(|r| locked.contains(r)) || locked.iter().any(|r| g.0.contains(&r.0) && self.piece(r.0).is_some())
    }

    /// Move a group (see `seg_group`) by `d`: its pieces whole, its free line ends with them.
    fn translate_group(&mut self, g: &(Vec<u32>, Vec<(u32, usize)>), d: V2) {
        for &pid in &g.0 {
            if let Some(p) = self.piece_mut(pid) {
                p.layout = [p.layout[0] + d[0], p.layout[1] + d[1]];
            }
        }
        for &r in &g.1 {
            if let Some(q) = self.point_pos(r) {
                self.set_point(r, [q[0] + d[0], q[1] + d[1]]);
            }
        }
    }

    pub fn add_constraint(&mut self, kind: ConstraintKind, a: (u32, usize), b: (u32, usize)) -> Result<u32, &'static str> {
        self.add_constraint_value(kind, a, b, None)
    }

    /// Add a constraint (with a target value for Length / Distance, in cm) and solve it,
    /// keeping the first segment or point where it is.
    pub fn add_constraint_value(&mut self, kind: ConstraintKind, a: (u32, usize), b: (u32, usize), value: Option<f64>) -> Result<u32, &'static str> {
        match kind {
            ConstraintKind::Length => {
                if self.seg_ends(a).is_none() {
                    return Err("That edge no longer exists.");
                }
                if value.map_or(true, |v| !(v > 0.05)) {
                    return Err("Enter a length greater than zero.");
                }
                if self.constraints.iter().any(|c| c.kind == ConstraintKind::Length && c.a == a) {
                    return Err("That edge already has a length. Double-click its label to change it.");
                }
            }
            ConstraintKind::Horizontal | ConstraintKind::Vertical => {
                if self.seg_ends(a).is_none() {
                    return Err("That edge no longer exists.");
                }
                if self.constraints.iter().any(|c| matches!(c.kind, ConstraintKind::Horizontal | ConstraintKind::Vertical) && c.a == a) {
                    return Err("That edge is already horizontal or vertical. Delete that constraint first.");
                }
            }
            ConstraintKind::PointLine => {
                if self.point_pos(a).is_none() || self.seg_ends(b).is_none() {
                    return Err("That point or line no longer exists.");
                }
                if self.seg_ends(b).unwrap().iter().any(|e| self.canonical(*e) == self.canonical(a)) || a == mid_ref(b) {
                    return Err("That point is on the line itself: pick a point off it.");
                }
                if value.map_or(true, |v| !(v > 0.05)) {
                    return Err("Enter a distance greater than zero.");
                }
            }
            ConstraintKind::Midpoint => {
                if self.point_pos(a).is_none() || self.seg_ends(b).is_none() {
                    return Err("That point or line no longer exists.");
                }
                if self.seg_ends(b).unwrap().iter().any(|e| self.canonical(*e) == self.canonical(a)) || a == mid_ref(b) {
                    return Err("That point is an end of the line: pick another point.");
                }
                if is_mid(a) && (a.0, a.1 - MID) == b {
                    return Err("Pick two different lines.");
                }
                if self.constraints.iter().any(|c| c.kind == ConstraintKind::Midpoint && self.canonical(c.a) == self.canonical(a)) {
                    return Err("That point is already the middle of a line.");
                }
            }
            ConstraintKind::Angle => {
                if a == b {
                    return Err("Pick two different edges or lines.");
                }
                let Some((_, corner)) = self.seg_angle(a, b) else { return Err("That edge no longer exists.") };
                let max = if corner.is_some() { 179.5 } else { 90.0 };
                match value {
                    Some(v) if v > 0.05 && v <= max => {}
                    _ if corner.is_some() => return Err("Enter an angle between 0° and 180°."),
                    _ => return Err("Lines that don't meet take an angle up to 90°."),
                }
            }
            ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY => {
                if self.point_pos(a).is_none() || self.point_pos(b).is_none() {
                    return Err("That point no longer exists.");
                }
                if self.canonical(a) == self.canonical(b) {
                    return Err("Pick two different points.");
                }
                if value.map_or(true, |v| !(v > 0.05)) {
                    return Err("Enter a distance greater than zero.");
                }
            }
            _ => {
                if a == b {
                    return Err("Pick a different edge.");
                }
                if self.seg_ends(a).is_none() || self.seg_ends(b).is_none() {
                    return Err("That edge no longer exists.");
                }
                let shares = {
                    let (ea, eb) = (self.seg_ends(a).unwrap(), self.seg_ends(b).unwrap());
                    ea.iter().any(|x| eb.iter().any(|y| self.canonical(*x) == self.canonical(*y)))
                };
                if kind == ConstraintKind::Parallel {
                    if self.seg_curved(a) || self.seg_curved(b) {
                        return Err("Parallel works on straight edges. Straighten the curved edge first (C).");
                    }
                    if shares {
                        return Err("Neighbouring edges can't be parallel: they share a corner.");
                    }
                }
            }
        }
        if self.constraints.iter().any(|c| c.kind == kind && kind != ConstraintKind::Length && ((c.a == a && c.b == b) || (c.a == b && c.b == a))) {
            return Err("Those already have that constraint.");
        }
        let id = self.new_id();
        let b = if kind.single() { a } else { b };
        self.constraints.push(Constraint { id, kind, a, b, value });
        // keep the first pick where it is
        let locked: Vec<(u32, usize)> = match kind {
            ConstraintKind::Length | ConstraintKind::Horizontal | ConstraintKind::Vertical => vec![self.seg_ends(a).map_or(a, |e| e[0])],
            ConstraintKind::Distance | ConstraintKind::DistanceX | ConstraintKind::DistanceY => vec![a],
            // keep the line where it is; the point moves
            ConstraintKind::PointLine | ConstraintKind::Midpoint => self.seg_ends(b).map(|e| e.to_vec()).unwrap_or_default(),
            _ => self.seg_ends(a).map(|e| e.to_vec()).unwrap_or_default(),
        };
        self.solve_constraints(&locked);
        Ok(id)
    }

    /// Change a Length / Distance constraint's target value and re-solve.
    pub fn set_constraint_value(&mut self, id: u32, v: f64) -> Result<(), &'static str> {
        if !(v > 0.05) {
            return Err("Enter a value greater than zero.");
        }
        let Some(c) = self.constraints.iter_mut().find(|c| c.id == id) else { return Err("That constraint no longer exists.") };
        c.value = Some(v);
        let lock = match c.kind {
            ConstraintKind::Distance => c.a,
            _ => c.a,
        };
        let locked = match c.kind {
            ConstraintKind::Length => self.seg_ends(lock).map(|e| vec![e[0]]).unwrap_or_default(),
            ConstraintKind::Angle => self.seg_ends(lock).map(|e| e.to_vec()).unwrap_or_default(),
            _ => vec![lock],
        };
        self.solve_constraints(&locked);
        Ok(())
    }

    // ------------------------------------------------------------ variables and formulas

    /// The formula driving constraint `id`, if any.
    pub fn expr_of(&self, id: u32) -> Option<&DimExpr> {
        self.exprs.iter().find(|e| e.id == id)
    }

    /// A variable's value by name, or a body measurement.
    pub fn lookup(&self, name: &str, body: &[(&'static str, f64)]) -> Option<f64> {
        self.vars.iter().find(|v| v.name == name).map(|v| v.value).or_else(|| body.iter().find(|b| b.0 == name).map(|b| b.1))
    }

    /// Drive dimension `id` with a formula (or a plain value when `expr` is None), then
    /// re-solve. Returns an error message if the formula doesn't work out.
    pub fn set_constraint_expr(&mut self, id: u32, expr: Option<String>, body: &[(&'static str, f64)]) -> Result<(), String> {
        self.exprs.retain(|e| e.id != id);
        let Some(src) = expr else { return Ok(()) };
        let v = crate::expr::eval(&src, &|n| self.lookup(n, body))?;
        if !(v > 0.05) {
            return Err(format!("“{src}” comes to {v:.1} cm: a dimension must be greater than zero."));
        }
        self.exprs.push(DimExpr { id, expr: src, stretch: false });
        self.set_constraint_value(id, v).map_err(|e| e.to_string())
    }

    /// Re-evaluate every formula after a variable (or the body) changed and update the
    /// dimensions they drive: garment dimensions stretch their piece, the rest re-solve.
    /// Returns the formulas that failed, as (constraint id, message).
    pub fn apply_vars(&mut self, body: &[(&'static str, f64)]) -> Vec<(u32, String)> {
        self.prune_vars();
        let mut errs = Vec::new();
        let mut moved = Vec::new();
        let mut changed = false;
        for e in self.exprs.clone() {
            let v = match crate::expr::eval(&e.expr, &|n| self.lookup(n, body)) {
                Ok(v) if v > 0.05 => v,
                Ok(v) => {
                    errs.push((e.id, format!("“{}” comes to {v:.1} cm", e.expr)));
                    continue;
                }
                Err(m) => {
                    errs.push((e.id, m));
                    continue;
                }
            };
            let Some(k) = self.constraints.iter().position(|c| c.id == e.id) else { continue };
            if self.constraints[k].value.map_or(false, |old| (old - v).abs() < 1e-9) && self.constraint_measure(&self.constraints[k].clone()).map_or(true, |m| (m - v).abs() < 1e-6) {
                continue;
            }
            changed = true;
            if e.stretch {
                moved.extend(self.stretch_dim(k, v));
            }
            self.constraints[k].value = Some(v);
        }
        if changed {
            self.solve_constraints(&moved);
        }
        errs
    }

    /// Forget formulas of deleted dimensions, and a garment's variables once nothing uses them
    /// any more (its pieces were deleted). The person's own variables always stay.
    pub fn prune_vars(&mut self) {
        if self.exprs.is_empty() && self.vars.iter().all(|v| v.group.is_none()) {
            return;
        }
        let ids: Vec<u32> = self.constraints.iter().map(|c| c.id).collect();
        self.exprs.retain(|e| ids.contains(&e.id));
        let used: Vec<String> = self.exprs.iter().flat_map(|e| crate::expr::names(&e.expr)).collect();
        self.vars.retain(|v| v.group.is_none() || used.contains(&v.name));
    }

    /// Stretch the piece of a two-point dimension (on one piece) so it measures `v`: everything
    /// at or beyond its far end moves (a symmetric piece measured across its axis grows on both
    /// sides). Curves between moved and unmoved corners follow halfway. Returns the moved corners.
    fn stretch_dim(&mut self, k: usize, v: f64) -> Vec<(u32, usize)> {
        let c = self.constraints[k];
        if c.a.0 != c.b.0 || is_mid(c.a) || is_mid(c.b) || !matches!(c.kind, ConstraintKind::DistanceX | ConstraintKind::DistanceY | ConstraintKind::Distance) {
            return Vec::new();
        }
        let Some(pi) = self.index_of(c.a.0) else { return Vec::new() };
        let p = &self.pieces[pi];
        let n = p.n();
        if c.a.1 >= n || c.b.1 >= n {
            return Vec::new();
        }
        let (pa, pb) = (p.corners[c.a.1], p.corners[c.b.1]);
        let u = match c.kind {
            ConstraintKind::DistanceX => [if pb[0] < pa[0] { -1.0 } else { 1.0 }, 0.0],
            ConstraintKind::DistanceY => [0.0, if pb[1] < pa[1] { -1.0 } else { 1.0 }],
            _ => {
                let d = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
                if d < 1e-9 {
                    return Vec::new();
                }
                [(pb[0] - pa[0]) / d, (pb[1] - pa[1]) / d]
            }
        };
        let cur = (pb[0] - pa[0]) * u[0] + (pb[1] - pa[1]) * u[1];
        let delta = v - cur;
        if delta.abs() < 1e-9 {
            return Vec::new();
        }
        let ax = p.axes();
        let k_ax = if u[1].abs() < 1e-9 { Some(0) } else if u[0].abs() < 1e-9 { Some(1) } else { None };
        let split = k_ax.and_then(|k| ax[k].map(|m| (pa[k] - m) * (pb[k] - m) < 0.0)).unwrap_or(false);
        const TOL: f64 = 1.0;
        let along = |q: V2, o: V2| (q[0] - o[0]) * u[0] + (q[1] - o[1]) * u[1];
        let mut disp = vec![[0.0f64; 2]; n];
        for (j, q) in p.corners.iter().enumerate() {
            let f = if split { delta / 2.0 } else { delta };
            if along(*q, pb) >= -TOL {
                disp[j] = [u[0] * f, u[1] * f];
            } else if split && along(*q, pa) <= TOL {
                disp[j] = [-u[0] * f, -u[1] * f];
            }
        }
        let p = &mut self.pieces[pi];
        let mut out = Vec::new();
        for e in 0..n {
            let (d0, d1) = (disp[e], disp[(e + 1) % n]);
            if let Some(cc) = p.ctrls[e].as_mut() {
                cc[0] += (d0[0] + d1[0]) / 2.0;
                cc[1] += (d0[1] + d1[1]) / 2.0;
            }
        }
        for j in 0..n {
            if disp[j] != [0.0, 0.0] {
                p.corners[j][0] += disp[j][0];
                p.corners[j][1] += disp[j][1];
                out.push((p.id, j));
            }
        }
        out
    }

    /// A free variable name based on `base` (`length`, `length2`, …).
    pub fn free_var_name(&self, base: &str) -> String {
        let taken = |n: &str| self.vars.iter().any(|v| v.name == n) || ["height", "bust", "waist", "hip", "shoulder"].contains(&n);
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).unwrap()
    }

    /// Rename a variable and every formula that uses it.
    pub fn rename_var(&mut self, old: &str, new: &str) -> Result<(), String> {
        if old == new {
            return Ok(());
        }
        if !crate::expr::valid_name(new) {
            return Err(format!("“{new}” can't be a name: use letters, digits and _ (starting with a letter)"));
        }
        if self.vars.iter().any(|v| v.name == new) || ["height", "bust", "waist", "hip", "shoulder"].contains(&new) {
            return Err(format!("There's already a variable called “{new}”"));
        }
        for e in &mut self.exprs {
            e.expr = crate::expr::rename(&e.expr, old, new);
        }
        if let Some(v) = self.vars.iter_mut().find(|v| v.name == old) {
            v.name = new.to_string();
        }
        Ok(())
    }

    /// Delete a variable: dimensions that used it keep their current value as a plain number.
    pub fn delete_var(&mut self, name: &str) {
        self.vars.retain(|v| v.name != name);
        self.exprs.retain(|e| !crate::expr::names(&e.expr).iter().any(|n| n == name));
    }

    /// Current measured value of a constraint (length, distance), for labels.
    pub fn constraint_measure(&self, c: &Constraint) -> Option<f64> {
        match c.kind {
            ConstraintKind::Length => self.seg_len(c.a),
            ConstraintKind::Distance => {
                let (p, q) = (self.point_pos(c.a)?, self.point_pos(c.b)?);
                Some((q[0] - p[0]).hypot(q[1] - p[1]))
            }
            ConstraintKind::DistanceX => Some((self.point_pos(c.b)?[0] - self.point_pos(c.a)?[0]).abs()),
            ConstraintKind::DistanceY => Some((self.point_pos(c.b)?[1] - self.point_pos(c.a)?[1]).abs()),
            ConstraintKind::PointLine => self.point_line_offset(c.a, c.b).map(|(d, _)| d.abs()),
            ConstraintKind::Angle => self.seg_angle(c.a, c.b).map(|(a, _)| a.abs().to_degrees()),
            _ => None,
        }
    }

    /// How far the constraints are from being met right now (cm), without moving anything.
    pub fn residual(&self) -> f64 {
        if self.constraints.is_empty() {
            return 0.0;
        }
        let mut all: Vec<(u32, usize)> = self.pieces.iter().flat_map(|p| (0..p.n()).map(move |k| (p.id, k))).collect();
        all.extend(self.lines.iter().flat_map(|l| [(l.id, 0), (l.id, 1)]));
        self.clone().solve_constraints(&all)
    }

    /// Re-satisfy all constraints, moving only points not listed in `locked` (piece corners
    /// `(piece, corner)` or line ends `(line, 0|1)`). Returns the largest remaining error in cm.
    pub fn solve_constraints(&mut self, locked: &[(u32, usize)]) -> f64 {
        if self.constraints.is_empty() {
            return 0.0;
        }
        let locked: Vec<(u32, usize)> = locked.iter().map(|r| self.canonical(*r)).collect();
        // pieces that keep a symmetry are re-mirrored after every pass, so no constraint can
        // pull one half out of step with the other
        let plans = self.symmetry_plans();
        let mut residual = 0.0;
        for _iter in 0..40 {
            residual = 0.0f64;
            let cons = self.constraints.clone();
            for c in &cons {
                let held = |me: &Self, s: (u32, usize)| -> Option<[bool; 2]> {
                    let e = me.seg_ends(s)?;
                    Some([locked.contains(&me.canonical(e[0])), locked.contains(&me.canonical(e[1]))])
                };
                match c.kind {
                    ConstraintKind::Equal => {
                        let (Some(la), Some(lb), Some(fa), Some(fb)) = (self.seg_len(c.a), self.seg_len(c.b), held(self, c.a), held(self, c.b)) else { continue };
                        residual = residual.max((la - lb).abs());
                        if (la - lb).abs() < 1e-4 {
                            continue;
                        }
                        // the segment touching a locked (dragged) point drives; otherwise meet halfway
                        let (a_drives, b_drives) = (fa[0] || fa[1], fb[0] || fb[1]);
                        let t = match (a_drives, b_drives) {
                            (true, false) => la,
                            (false, true) => lb,
                            _ => (la + lb) / 2.0,
                        };
                        if fa != [true, true] {
                            self.scale_seg(c.a, t, fa);
                        }
                        if fb != [true, true] {
                            self.scale_seg(c.b, t, fb);
                        }
                    }
                    ConstraintKind::Length => {
                        let (Some(l), Some(h), Some(v)) = (self.seg_len(c.a), held(self, c.a), c.value) else { continue };
                        residual = residual.max((l - v).abs());
                        if (l - v).abs() > 1e-4 && h != [true, true] {
                            self.scale_seg(c.a, v, h);
                        }
                    }
                    ConstraintKind::Distance => {
                        let (Some(p), Some(q), Some(v)) = (self.point_pos(c.a), self.point_pos(c.b), c.value) else { continue };
                        let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                        residual = residual.max((d - v).abs());
                        if (d - v).abs() < 1e-4 || d < 1e-9 {
                            continue;
                        }
                        let u = [(q[0] - p[0]) / d, (q[1] - p[1]) / d];
                        let (lp, lq) = (locked.contains(&self.canonical(c.a)), locked.contains(&self.canonical(c.b)));
                        match (lp, lq) {
                            (_, false) if lp || !lq => {
                                if lp {
                                    self.set_point(c.b, [p[0] + u[0] * v, p[1] + u[1] * v]);
                                } else {
                                    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                                    self.set_point(c.a, [m[0] - u[0] * v / 2.0, m[1] - u[1] * v / 2.0]);
                                    self.set_point(c.b, [m[0] + u[0] * v / 2.0, m[1] + u[1] * v / 2.0]);
                                }
                            }
                            (false, true) => self.set_point(c.a, [q[0] - u[0] * v, q[1] - u[1] * v]),
                            _ => {}
                        }
                    }
                    ConstraintKind::DistanceX | ConstraintKind::DistanceY => {
                        let k = if c.kind == ConstraintKind::DistanceX { 0 } else { 1 };
                        let (Some(p), Some(q), Some(v)) = (self.point_pos(c.a), self.point_pos(c.b), c.value) else { continue };
                        let d = q[k] - p[k];
                        let sg = if d < 0.0 { -1.0 } else { 1.0 };
                        let err = d - sg * v;
                        residual = residual.max(err.abs());
                        if err.abs() < 1e-4 {
                            continue;
                        }
                        let (lp, lq) = (locked.contains(&self.canonical(c.a)), locked.contains(&self.canonical(c.b)));
                        let (mut np, mut nq) = (p, q);
                        match (lp, lq) {
                            (true, false) => nq[k] -= err,
                            (false, true) => np[k] += err,
                            (false, false) => {
                                np[k] += err / 2.0;
                                nq[k] -= err / 2.0;
                            }
                            _ => continue,
                        }
                        if !lp {
                            self.set_point(c.a, np);
                        }
                        if !lq {
                            self.set_point(c.b, nq);
                        }
                    }
                    ConstraintKind::PointLine => {
                        let (Some((d, nrm)), Some(v), Some(h)) = (self.point_line_offset(c.a, c.b), c.value, held(self, c.b)) else { continue };
                        let sg = if d < 0.0 { -1.0 } else { 1.0 };
                        let err = d - sg * v;
                        residual = residual.max(err.abs());
                        if err.abs() < 1e-4 {
                            continue;
                        }
                        if !locked.contains(&self.canonical(c.a)) {
                            let Some(p) = self.point_pos(c.a) else { continue };
                            self.set_point(c.a, [p[0] - nrm[0] * err, p[1] - nrm[1] * err]);
                        } else if h == [false, false] {
                            self.map_seg(c.b, |q| [q[0] + nrm[0] * err, q[1] + nrm[1] * err]);
                        }
                    }
                    ConstraintKind::Midpoint => {
                        let (Some(p), Some(m), Some(h)) = (self.point_pos(c.a), self.point_pos(mid_ref(c.b)), held(self, c.b)) else { continue };
                        let err = [p[0] - m[0], p[1] - m[1]];
                        let e = err[0].hypot(err[1]);
                        residual = residual.max(e);
                        if e < 1e-4 {
                            continue;
                        }
                        // Lines and pieces move whole, so what's glued to them keeps its shape:
                        // the first pick's line (with the pieces it's glued to) slides so its
                        // middle lands on the second line's; failing that the second one slides.
                        let gb = self.seg_group(c.b);
                        let ga = is_mid(c.a).then(|| self.seg_group((c.a.0, c.a.1 - MID)));
                        let apart = |g: &(Vec<u32>, Vec<(u32, usize)>)| !g.0.iter().any(|x| gb.0.contains(x)) && !g.1.iter().any(|x| gb.1.contains(x));
                        let owner_in_b = !is_mid(c.a) && gb.0.contains(&self.canonical(c.a).0);
                        if let Some(ga) = ga.as_ref().filter(|g| apart(g) && !self.group_locked(g, &locked)) {
                            self.translate_group(ga, [-err[0], -err[1]]);
                        } else if ga.is_none() && !locked.contains(&self.canonical(c.a)) {
                            // a single point goes to the middle
                            self.set_point(c.a, m);
                        } else if ga.as_ref().map_or(!owner_in_b, apart) && !self.group_locked(&gb, &locked) {
                            self.translate_group(&gb, err);
                        } else if ga.is_some() && !self.group_locked(ga.as_ref().unwrap(), &locked) {
                            // both on one piece: slide the first line by itself
                            self.set_point(c.a, m);
                        } else if h != [true, true] {
                            // one end held: the other end swings so the middle lands on the point
                            let ends = self.seg_ends(c.b).unwrap();
                            let free = if h[0] { ends[1] } else { ends[0] };
                            if let Some(q) = self.point_pos(free) {
                                self.set_point(free, [q[0] + 2.0 * err[0], q[1] + 2.0 * err[1]]);
                            }
                        }
                    }
                    ConstraintKind::Angle => {
                        let (Some((ang, corner)), Some(v), Some(ha), Some(hb), Some(la), Some(lb)) = (self.seg_angle(c.a, c.b), c.value, held(self, c.a), held(self, c.b), self.seg_len(c.a), self.seg_len(c.b)) else { continue };
                        let tgt = v.to_radians() * if ang < 0.0 { -1.0 } else { 1.0 };
                        let err = ang - tgt;
                        residual = residual.max(err.abs() * la.min(lb));
                        if err.abs() < 1e-6 {
                            continue;
                        }
                        // turn the second (or, if it's held, the first) about a held end, the
                        // corner they share, or its middle
                        let pivot = |me: &Self, s: (u32, usize), h: [bool; 2]| -> Option<V2> {
                            let [a, b] = me.seg_pts(s)?;
                            Some(if h[0] {
                                a
                            } else if h[1] {
                                b
                            } else if let Some(q) = corner {
                                q
                            } else {
                                [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
                            })
                        };
                        if hb != [true, true] {
                            if let Some(p) = pivot(self, c.b, hb) {
                                self.rotate_seg(c.b, p, -err);
                            }
                        } else if ha != [true, true] {
                            if let Some(p) = pivot(self, c.a, ha) {
                                self.rotate_seg(c.a, p, err);
                            }
                        }
                    }
                    ConstraintKind::Horizontal | ConstraintKind::Vertical => {
                        let (Some(v), Some(h)) = (self.seg_chord(c.a), held(self, c.a)) else { continue };
                        let lv = v[0].hypot(v[1]);
                        if lv < 1e-9 {
                            continue;
                        }
                        let dir = if c.kind == ConstraintKind::Horizontal { [1.0, 0.0] } else { [0.0, 1.0] };
                        let err = (dir[0] * v[1] - dir[1] * v[0]) / lv;
                        residual = residual.max(err.abs() * lv);
                        if err.abs() > 1e-6 && h != [true, true] {
                            self.turn_seg(c.a, c.a, dir, false, h);
                        }
                    }
                    ConstraintKind::Parallel | ConstraintKind::Perpendicular => {
                        let perp = c.kind == ConstraintKind::Perpendicular;
                        let (Some(u), Some(v), Some(ha), Some(hb)) = (self.seg_chord(c.a), self.seg_chord(c.b), held(self, c.a), held(self, c.b)) else { continue };
                        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
                        if lu < 1e-9 || lv < 1e-9 {
                            continue;
                        }
                        let err = if perp { (u[0] * v[0] + u[1] * v[1]) / (lu * lv) } else { (u[0] * v[1] - u[1] * v[0]) / (lu * lv) };
                        residual = residual.max(err.abs() * lu.min(lv));
                        if err.abs() < 1e-6 {
                            continue;
                        }
                        // turn the second segment (or the first, if the second is held)
                        if hb != [true, true] {
                            self.turn_seg(c.b, c.a, u, perp, hb);
                        } else if ha != [true, true] {
                            self.turn_seg(c.a, c.b, v, perp, ha);
                        }
                    }
                }
            }
            self.apply_symmetry(&plans, &locked);
            if residual < 1e-3 {
                break;
            }
        }
        residual
    }

    /// For each piece that keeps a symmetry (and has constraints on it), which corners and curve
    /// handles mirror each other, worked out before anything moves.
    fn symmetry_plans(&self) -> Vec<SymPlan> {
        let mut out = Vec::new();
        for p in &self.pieces {
            if !(p.sym[0] || p.sym[1]) {
                continue;
            }
            let touched = self.constraints.iter().any(|c| c.a.0 == p.id || c.b.0 == p.id || [c.a, c.b].iter().any(|r| self.canonical(*r).0 == p.id));
            if !touched {
                continue;
            }
            let ax = p.axes();
            let n = p.n();
            let mut seen = vec![false; n];
            let mut corners = Vec::new();
            for i in 0..n {
                if seen[i] {
                    continue;
                }
                let mut orbit = vec![(i, [1.0, 1.0])];
                for (j, sg) in p.corner_images(i) {
                    if !seen[j] && j != i {
                        orbit.push((j, sg));
                    }
                }
                for (j, _) in &orbit {
                    seen[*j] = true;
                }
                corners.push((orbit, p.on_axes(i)));
            }
            let mut seen = vec![false; n];
            let mut ctrls = Vec::new();
            for e in 0..n {
                if seen[e] || p.ctrls[e].is_none() {
                    continue;
                }
                let mut orbit = vec![(e, [1.0, 1.0])];
                let mut on = [false, false];
                for (j, sg) in p.edge_images(e) {
                    if j == e {
                        on[0] |= sg[0] < 0.0;
                        on[1] |= sg[1] < 0.0;
                    } else if !seen[j] {
                        orbit.push((j, sg));
                    }
                }
                for (j, _) in &orbit {
                    seen[*j] = true;
                }
                ctrls.push((orbit, on));
            }
            out.push(SymPlan { pid: p.id, ax, corners, ctrls });
        }
        out
    }

    /// Re-mirror symmetric pieces: each group of mirror-image corners (and curve handles) is set
    /// to the average of its members (or follows a locked/dragged member), points on an axis
    /// stay on it.
    fn apply_symmetry(&mut self, plans: &[SymPlan], locked: &[(u32, usize)]) {
        for plan in plans {
            let Some(p) = self.piece_mut(plan.pid) else { continue };
            let ax = plan.ax;
            let n = p.n();
            let fix = |mut q: V2, on: [bool; 2]| {
                if on[0] {
                    q[0] = ax[0].unwrap_or(q[0]);
                }
                if on[1] {
                    q[1] = ax[1].unwrap_or(q[1]);
                }
                q
            };
            for (orbit, on) in &plan.corners {
                if orbit.iter().any(|(j, _)| *j >= n) {
                    continue;
                }
                let held = orbit.iter().find(|(j, _)| locked.contains(&(plan.pid, *j)));
                let rep = match held {
                    Some((j, sg)) => Piece::reflect(p.corners[*j], *sg, ax),
                    None => {
                        let mut m = [0.0, 0.0];
                        for (j, sg) in orbit {
                            let r = Piece::reflect(p.corners[*j], *sg, ax);
                            m[0] += r[0];
                            m[1] += r[1];
                        }
                        [m[0] / orbit.len() as f64, m[1] / orbit.len() as f64]
                    }
                };
                let rep = if held.is_some() && orbit.len() == 1 { rep } else { fix(rep, *on) };
                for (j, sg) in orbit {
                    p.corners[*j] = Piece::reflect(rep, *sg, ax);
                }
            }
            for (orbit, on) in &plan.ctrls {
                if orbit.iter().any(|(j, _)| *j >= n || p.ctrls[*j].is_none()) {
                    continue;
                }
                let mut m = [0.0, 0.0];
                for (j, sg) in orbit {
                    let r = Piece::reflect(p.ctrls[*j].unwrap(), *sg, ax);
                    m[0] += r[0];
                    m[1] += r[1];
                }
                let rep = fix([m[0] / orbit.len() as f64, m[1] / orbit.len() as f64], *on);
                for (j, sg) in orbit {
                    p.ctrls[*j] = Some(Piece::reflect(rep, *sg, ax));
                }
            }
        }
    }

    /// Signed distance of point `p` from the straight line through segment `s` (square to it),
    /// and the line's unit normal (positive side).
    pub fn point_line_offset(&self, p: (u32, usize), s: (u32, usize)) -> Option<(f64, V2)> {
        let q = self.point_pos(p)?;
        let [a, b] = self.seg_pts(s)?;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        if l < 1e-9 {
            return None;
        }
        let n = [-dy / l, dx / l];
        Some(((q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1], n))
    }

    /// Scale segment `s` (about a held end, else its middle) to arc length `target`.
    fn scale_seg(&mut self, s: (u32, usize), target: f64, held: [bool; 2]) {
        let (Some(l), Some([a, b])) = (self.seg_len(s), self.seg_pts(s)) else { return };
        if l < 1e-9 || target < 0.05 {
            return;
        }
        let f = target / l;
        let o = match held {
            [true, false] => a,
            [false, true] => b,
            _ => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        };
        self.map_seg(s, |q| [o[0] + (q[0] - o[0]) * f, o[1] + (q[1] - o[1]) * f]);
    }

    /// The angle from segment `a` to segment `b` (radians, counter-clockwise positive): measured
    /// from the corner they share, pointing away from it (so up to ±180°), with that corner; or,
    /// when they don't meet, the acute angle between their chords (up to ±90°).
    pub fn seg_angle(&self, a: (u32, usize), b: (u32, usize)) -> Option<(f64, Option<V2>)> {
        let (ea, eb) = (self.seg_ends(a)?, self.seg_ends(b)?);
        let (pa, pb) = (self.seg_pts(a)?, self.seg_pts(b)?);
        let shared = (0..2).flat_map(|i| (0..2).map(move |j| (i, j))).find(|&(i, j)| self.canonical(ea[i]) == self.canonical(eb[j]));
        let (ua, mut ub, corner) = match shared {
            Some((i, j)) => {
                let p = pa[i];
                ([pa[1 - i][0] - p[0], pa[1 - i][1] - p[1]], [pb[1 - j][0] - p[0], pb[1 - j][1] - p[1]], Some(p))
            }
            None => ([pa[1][0] - pa[0][0], pa[1][1] - pa[0][1]], [pb[1][0] - pb[0][0], pb[1][1] - pb[0][1]], None),
        };
        if corner.is_none() && ua[0] * ub[0] + ua[1] * ub[1] < 0.0 {
            ub = [-ub[0], -ub[1]];
        }
        if ua[0].hypot(ua[1]) < 1e-9 || ub[0].hypot(ub[1]) < 1e-9 {
            return None;
        }
        Some(((ua[0] * ub[1] - ua[1] * ub[0]).atan2(ua[0] * ub[0] + ua[1] * ub[1]), corner))
    }

    /// Turn segment `s` by `ang` (radians, counter-clockwise) about `pivot`.
    fn rotate_seg(&mut self, s: (u32, usize), pivot: V2, ang: f64) {
        let (sn, cs) = ang.sin_cos();
        self.map_seg(s, |q| {
            let d = [q[0] - pivot[0], q[1] - pivot[1]];
            [pivot[0] + d[0] * cs - d[1] * sn, pivot[1] + d[0] * sn + d[1] * cs]
        });
    }

    /// Rotate segment `s` so its chord runs along `dir` (or across it with `perp`), keeping its
    /// length. Pivot: a point shared with segment `other`, else a held end, else the middle.
    fn turn_seg(&mut self, s: (u32, usize), other: (u32, usize), dir: V2, perp: bool, held: [bool; 2]) {
        let (Some(e), Some([a, b]), Some(oe)) = (self.seg_ends(s), self.seg_pts(s), self.seg_ends(other)) else { return };
        let shared = |r: (u32, usize)| oe.iter().any(|x| self.canonical(*x) == self.canonical(r));
        let pivot = if shared(e[0]) || held[0] {
            a
        } else if shared(e[1]) || held[1] {
            b
        } else {
            [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
        };
        let v = [b[0] - a[0], b[1] - a[1]];
        let d = if perp { [-dir[1], dir[0]] } else { dir };
        let sg = if d[0] * v[0] + d[1] * v[1] >= 0.0 { 1.0 } else { -1.0 };
        let ang = (d[1] * sg).atan2(d[0] * sg) - v[1].atan2(v[0]);
        let (sn, cs) = ang.sin_cos();
        self.map_seg(s, |q| {
            let d = [q[0] - pivot[0], q[1] - pivot[1]];
            [pivot[0] + d[0] * cs - d[1] * sn, pivot[1] + d[0] * sn + d[1] * cs]
        });
    }

    // ------------------------------------------------------------ construction lines

    /// Add a construction line. Ends given as anchors (glued to a corner, or free).
    pub fn add_line(&mut self, a: Anchor, b: Anchor) -> u32 {
        let id = self.new_id();
        self.lines.push(ConstructionLine { id, ends: [a, b], bend: None });
        id
    }

    /// Add a curved construction line through `ctrl` (a quadratic control point, table space).
    pub fn add_curved_line(&mut self, a: Anchor, b: Anchor, ctrl: V2) -> u32 {
        let id = self.add_line(a, b);
        if let Some([pa, pb]) = self.seg_pts((id, 0)) {
            let d = [pb[0] - pa[0], pb[1] - pa[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            if l2 > 1e-12 {
                let r = [ctrl[0] - (pa[0] + pb[0]) / 2.0, ctrl[1] - (pa[1] + pb[1]) / 2.0];
                let u = (r[0] * d[0] + r[1] * d[1]) / l2;
                let v = (r[0] * -d[1] + r[1] * d[0]) / l2;
                if let Some(l) = self.lines.iter_mut().find(|l| l.id == id) {
                    l.bend = Some([u, v]);
                }
            }
        }
        id
    }

    /// A curved construction line's control point (table space).
    pub fn line_ctrl(&self, id: u32) -> Option<V2> {
        let bd = self.line(id)?.bend?;
        let [a, b] = self.seg_pts((id, 0))?;
        let d = [b[0] - a[0], b[1] - a[1]];
        Some([(a[0] + b[0]) / 2.0 + d[0] * bd[0] - d[1] * bd[1], (a[1] + b[1]) / 2.0 + d[1] * bd[0] + d[0] * bd[1]])
    }

    /// Points along a segment (table space): a piece edge (curves sampled) or a line.
    pub fn seg_points(&self, s: (u32, usize), n: usize) -> Option<Vec<V2>> {
        if let Some(p) = self.piece(s.0) {
            return (s.1 < p.n()).then(|| p.edge_points(s.1, n).into_iter().map(|q| [q[0] + p.layout[0], q[1] + p.layout[1]]).collect());
        }
        let [a, b] = self.seg_pts(s)?;
        Some(match self.line_ctrl(s.0) {
            Some(c) => (0..=n.max(1)).map(|k| quad(a, c, b, k as f64 / n.max(1) as f64)).collect(),
            None => vec![a, b],
        })
    }

    /// Remove a construction line and every constraint on it.
    pub fn delete_line(&mut self, id: u32) {
        self.lines.retain(|l| l.id != id);
        self.constraints.retain(|c| c.a.0 != id && c.b.0 != id);
    }

    /// Unglue line ends from a corner that is going away, leaving them where the corner was.
    fn unglue(&mut self, pid: u32, corner: Option<usize>) {
        let pos: Vec<(usize, usize, V2)> = self
            .lines
            .iter()
            .enumerate()
            .flat_map(|(li, l)| l.ends.iter().enumerate().map(move |(k, a)| (li, k, *a)))
            .filter_map(|(li, k, a)| match a {
                Anchor::Vertex(p, c) if p == pid && corner.map_or(true, |cc| cc == c) => self.point_pos((p, c)).map(|q| (li, k, q)),
                _ => None,
            })
            .collect();
        for (li, k, q) in pos {
            self.lines[li].ends[k] = Anchor::Free(q);
        }
    }

    /// Renumber glued line ends after a corner was inserted (`+1` above `at`) or removed.
    fn shift_anchors(&mut self, pid: u32, at: usize, insert: bool) {
        for l in &mut self.lines {
            for a in &mut l.ends {
                if let Anchor::Vertex(p, c) = a {
                    if *p == pid && *c > at {
                        *c = if insert { *c + 1 } else { *c - 1 };
                    }
                }
            }
        }
    }

    /// Rebuild a piece as a mirror-symmetric shape from one half (`keep_right`: the +x half on
    /// the table). The mirror line is the vertical line through the middle of the piece.
    /// Seams and constraints on edges of the kept half survive; returns how many were dropped.
    pub fn make_symmetric(&mut self, pid: u32, keep_right: bool) -> Result<usize, String> {
        let p = self.piece(pid).ok_or("No such piece.")?.clone();
        let bb = bbox(&p.outline(24));
        let x0 = (bb[0] + bb[2]) / 2.0;
        let sgn = if keep_right { 1.0 } else { -1.0 };
        // work in coordinates where the mirror line is x = 0 and the kept half is x >= 0
        let fwd = |q: V2| [(q[0] - x0) * sgn, q[1]];
        // split every edge where it crosses the mirror line: (corner, ctrl of edge from it, original edge, whole?)
        let mut pts: Vec<(V2, Option<V2>, usize, bool)> = Vec::new();
        let eps = 1e-6;
        for i in 0..p.n() {
            let a = fwd(p.corners[i]);
            let b = fwd(p.corners[p.next(i)]);
            match p.ctrls[i].map(fwd) {
                None => {
                    if (a[0] > eps && b[0] < -eps) || (a[0] < -eps && b[0] > eps) {
                        let t = a[0] / (a[0] - b[0]);
                        pts.push((a, None, i, false));
                        pts.push((lerp2(a, b, t), None, i, false));
                    } else {
                        pts.push((a, None, i, true));
                    }
                }
                Some(c) => {
                    // x(t) = (1-t)^2 a + 2t(1-t) c + t^2 b = 0
                    let (qa, qb, qc) = (a[0] - 2.0 * c[0] + b[0], 2.0 * (c[0] - a[0]), a[0]);
                    let mut ts: Vec<f64> = if qa.abs() < 1e-12 {
                        if qb.abs() < 1e-12 {
                            vec![]
                        } else {
                            vec![-qc / qb]
                        }
                    } else {
                        let disc = qb * qb - 4.0 * qa * qc;
                        if disc < 0.0 {
                            vec![]
                        } else {
                            let r = disc.sqrt();
                            vec![(-qb - r) / (2.0 * qa), (-qb + r) / (2.0 * qa)]
                        }
                    };
                    ts.retain(|t| *t > 1e-4 && *t < 1.0 - 1e-4);
                    ts.sort_by(|x, y| x.partial_cmp(y).unwrap());
                    if ts.is_empty() {
                        pts.push((a, Some(c), i, true));
                    } else {
                        // split the quadratic at each crossing (de Casteljau on the remaining part)
                        let (mut sa, mut sc, sb) = (a, c, b);
                        let mut done = 0.0;
                        for t in ts {
                            let tl = (t - done) / (1.0 - done);
                            let q0 = lerp2(sa, sc, tl);
                            let q1 = lerp2(sc, sb, tl);
                            let m = lerp2(q0, q1, tl);
                            pts.push((sa, Some(q0), i, false));
                            sa = [0.0, m[1]];
                            sc = q1;
                            done = t;
                        }
                        pts.push((sa, Some(sc), i, false));
                    }
                }
            }
        }
        let n = pts.len();
        let on_axis = |q: V2| q[0].abs() < 1e-3;
        // corners on the axis where the outline enters the kept half
        let starts: Vec<usize> = (0..n).filter(|&k| on_axis(pts[k].0) && {
            let nx = pts[(k + 1) % n].0;
            let mid = match pts[k].1 { Some(c) => quad(pts[k].0, c, nx, 0.5), None => lerp2(pts[k].0, nx, 0.5) };
            mid[0] > 1e-3
        }).collect();
        if starts.len() != 1 {
            return Err(if starts.is_empty() {
                "That half of the piece is empty: the outline never crosses the middle line.".into()
            } else {
                "The outline crosses its middle line more than twice, so it can't be mirrored cleanly.".into()
            });
        }
        let s = starts[0];
        let mut chain: Vec<(V2, Option<V2>, usize, bool)> = vec![pts[s]];
        let mut k = (s + 1) % n;
        while !on_axis(pts[k].0) {
            chain.push(pts[k]);
            k = (k + 1) % n;
            if k == s {
                return Err("Couldn't find where the outline returns to the middle line.".into());
            }
        }
        let end = [0.0, pts[k].0[1]];
        let m = chain.len();
        if m < 2 {
            return Err("The kept half is too small to mirror.".into());
        }
        let back = |q: V2| [q[0] * sgn, q[1]]; // piece coordinates, centred on the mirror line
        let mir = |q: V2| [-q[0], q[1]];
        let mut corners: Vec<V2> = Vec::new();
        let mut ctrls: Vec<Option<V2>> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut origin: Vec<Option<usize>> = Vec::new();
        let swap_lr = |s: &str| {
            if let Some(b) = s.strip_suffix(" R") {
                format!("{b} L")
            } else if let Some(b) = s.strip_suffix(" L") {
                format!("{b} R")
            } else {
                s.to_string()
            }
        };
        for (j, (q, c, orig, whole)) in chain.iter().enumerate() {
            corners.push(back(*q));
            ctrls.push(c.map(back));
            names.push(p.edge_names[*orig].clone());
            origin.push(whole.then_some(*orig));
            let _ = j;
        }
        // from the far axis point back along the mirror image of the chain
        corners.push(back(end));
        let last_c = chain[m - 1].1;
        ctrls.push(last_c.map(|c| back(mir(c))));
        names.push(swap_lr(&p.edge_names[chain[m - 1].2]));
        origin.push(None);
        for j in (1..m).rev() {
            corners.push(back(mir(chain[j].0)));
            ctrls.push(chain[j - 1].1.map(|c| back(mir(c))));
            names.push(swap_lr(&p.edge_names[chain[j - 1].2]));
            origin.push(None);
        }
        // the first chain point is on the axis; drop a repeated axis corner if the chain closes on itself
        let mut cleaned_c = Vec::new();
        let mut cleaned_k = Vec::new();
        let mut cleaned_n = Vec::new();
        let mut cleaned_o = Vec::new();
        let cn = corners.len();
        for i in 0..cn {
            let nx = corners[(i + 1) % cn];
            if (corners[i][0] - nx[0]).hypot(corners[i][1] - nx[1]) < 1e-6 {
                continue;
            }
            cleaned_c.push(corners[i]);
            cleaned_k.push(ctrls[i]);
            cleaned_n.push(names[i].clone());
            cleaned_o.push(origin[i]);
        }
        if cleaned_c.len() < 3 {
            return Err("The kept half is too small to mirror.".into());
        }
        // keep the result in the same place on the body and table
        let new_p = Piece { corners: cleaned_c, ctrls: cleaned_k, edge_names: cleaned_n, layout: [p.layout[0] + x0, p.layout[1]], place: [p.place[0] + x0, p.place[1]], sym: [true, p.sym[1]], ..p.clone() };
        let remap = |e: usize| cleaned_o.iter().position(|o| *o == Some(e));
        let before = self.seams.len() + self.constraints.len();
        let mut seams = std::mem::take(&mut self.seams);
        seams.retain_mut(|s| {
            for e in [&mut s.a, &mut s.b] {
                if e.0 == pid {
                    match remap(e.1) {
                        Some(k) => e.1 = k,
                        None => return false,
                    }
                }
            }
            true
        });
        self.seams = seams;
        self.unglue(pid, None);
        let mut cons = std::mem::take(&mut self.constraints);
        // point references on a rebuilt piece don't survive (its corners are renumbered)
        cons.retain(|c| !c.kind.refs().iter().zip([c.a, c.b]).any(|(k, e)| *k == RefKind::Point && e.0 == pid));
        cons.retain_mut(|c| {
            for e in [&mut c.a, &mut c.b] {
                if e.0 == pid {
                    match remap(e.1) {
                        Some(k) => e.1 = k,
                        None => return false,
                    }
                }
            }
            true
        });
        self.constraints = cons;
        let dropped = before - self.seams.len() - self.constraints.len();
        if let Some(q) = self.piece_mut(pid) {
            *q = new_p;
        }
        Ok(dropped)
    }

    /// Mirror a piece left to right in place (about its own x = 0), keeping everything attached
    /// to it: seams, constraints and construction lines follow its renumbered edges and corners,
    /// and its placement on the body mirrors too. A back piece seen from inside becomes the
    /// same piece seen from outside.
    pub fn mirror_in_place(&mut self, pid: u32) {
        let Some(p) = self.piece(pid).cloned() else { return };
        let n = p.n();
        if n == 0 {
            return;
        }
        let m = |q: V2| [-q[0], q[1]];
        let mut q = p.clone();
        for k in 0..n {
            q.corners[k] = m(p.corners[(n - k) % n]);
            let e = (2 * n - k - 1) % n;
            q.ctrls[k] = p.ctrls[e].map(m);
            q.edge_names[k] = p.edge_names[e].clone();
        }
        q.place = [-p.place[0], p.place[1]];
        q.holes = p.holes.iter().map(|h| h.mirrored()).collect();
        // keep it where it was on the table
        let (b0, b1) = (bbox(&p.outline(12)), bbox(&q.outline(12)));
        q.layout = [p.layout[0] + (b0[0] + b0[2]) / 2.0 - (b1[0] + b1[2]) / 2.0, p.layout[1]];
        *self.piece_mut(pid).unwrap() = q;
        let edge = |e: usize| (2 * n - e - 1) % n;
        let corner = |c: usize| (n - c) % n;
        for s in &mut self.seams {
            for r in [&mut s.a, &mut s.b] {
                if r.0 == pid && r.1 < n {
                    r.1 = edge(r.1);
                }
            }
        }
        for c in &mut self.constraints {
            let kinds = c.kind.refs();
            for (r, k) in [(&mut c.a, kinds[0]), (&mut c.b, kinds[1])] {
                if r.0 != pid {
                    continue;
                }
                if is_mid(*r) {
                    r.1 = MID + edge(r.1 - MID);
                } else if r.1 < n {
                    r.1 = if k == RefKind::Seg { edge(r.1) } else { corner(r.1) };
                }
            }
        }
        for l in &mut self.lines {
            for a in &mut l.ends {
                if let Anchor::Vertex(p2, c) = a {
                    if *p2 == pid && *c < n {
                        *c = corner(*c);
                    }
                }
            }
        }
    }

    /// Back pieces drawn the old way (seen from the front, through the body) turned to how they
    /// lie on the table now: seen from outside, the mirror image. Pairs are re-checked after.
    pub fn backs_to_outside_view(&mut self) {
        let ids: Vec<u32> = self.pieces.iter().filter(|p| p.side == Side::Back && matches!(p.wrap, Wrap::Torso | Wrap::LegL | Wrap::LegR)).map(|p| p.id).collect();
        for id in ids {
            self.mirror_in_place(id);
        }
        self.check_twins();
    }

    /// Copy a piece as the opposite side (front ↔ back), placed to its right on the table. Seen
    /// from outside, as pieces lie on the table, the other side is the mirror image: the copy is
    /// mirrored and paired with the original, so they keep sharing their shape.
    pub fn duplicate_opposite(&mut self, pid: u32) -> Option<u32> {
        let src = self.piece(pid)?.clone();
        let id = self.new_id();
        let mut q = src.clone();
        q.id = id;
        q.twin = None;
        q.side = src.side.flip();
        let lower = src.name.to_lowercase();
        q.name = if lower.contains("front") {
            replace_ci(&src.name, "front", "back")
        } else if lower.contains("back") {
            replace_ci(&src.name, "back", "front")
        } else {
            format!("{} ({})", src.name, q.side.label())
        };
        let bb = bbox(&src.outline(12));
        q.layout = [src.layout[0] + (bb[2] - bb[0]) + 8.0, src.layout[1]];
        self.pieces.push(q);
        self.mirror_in_place(id);
        // a piece already in a pair (a left sleeve, say) keeps that pair; otherwise pair them
        if src.twin.is_none() {
            self.pair(pid, id);
        }
        Some(id)
    }

    pub fn add_seam(&mut self, a: (u32, usize), b: (u32, usize)) -> Result<u32, &'static str> {
        if a == b {
            return Err("Pick a different edge to sew to.");
        }
        if [a, b].iter().any(|e| self.piece(e.0).map_or(false, |p| p.construction)) {
            return Err("Construction shapes are guides: they can't be sewn.");
        }
        if self.seams.iter().any(|s| (s.a == a && s.b == b) || (s.a == b && s.b == a)) {
            return Err("Those edges are already sewn.");
        }
        let id = self.new_id();
        self.seams.push(Seam { id, a, b });
        Ok(id)
    }

    /// Total flat-pattern width crossing height y (body frame), summed across pieces.
    pub fn girth_at(&self, y: f64) -> Option<f64> {
        let mut total = 0.0;
        let mut hits = 0;
        for p in &self.pieces {
            let poly: Vec<V2> = p.outline(24).iter().map(|c| [c[0] + p.place[0], c[1] + p.place[1]]).collect();
            let mut xs = Vec::new();
            let n = poly.len();
            let mut j = n - 1;
            for i in 0..n {
                let (a, b) = (poly[i], poly[j]);
                if (a[1] > y) != (b[1] > y) {
                    xs.push(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
                }
                j = i;
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for w in xs.chunks(2) {
                if w.len() == 2 {
                    total += w[1] - w[0];
                    hits += 1;
                }
            }
        }
        (hits > 0).then_some(total)
    }

    /// Cheap fingerprint of everything that affects drawing and simulation (change detection).
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut eat = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x100000001b3);
        };
        for p in &self.pieces {
            eat(p.id as u64);
            eat(p.side as u64);
            eat(p.wrap as u64 + 7);
            eat(p.sym[0] as u64 * 2 + p.sym[1] as u64 + 11);
            eat(p.lift.to_bits());
            eat(p.construction as u64 + 0x77);
            eat(p.twin.map_or(0, |t| t.0 as u64 * 31 + t.1 as u64 + 1));
            for c in &p.corners {
                eat(c[0].to_bits());
                eat(c[1].to_bits());
            }
            for c in &p.ctrls {
                match c {
                    Some(c) => {
                        eat(c[0].to_bits());
                        eat(c[1].to_bits());
                    }
                    None => eat(7),
                }
            }
            for v in [p.layout[0], p.layout[1], p.place[0], p.place[1]] {
                eat(v.to_bits());
            }
            for hole in &p.holes {
                eat(hole.n() as u64 + 101);
                for c in hole.corners.iter().chain(hole.ctrls.iter().flatten()) {
                    eat(c[0].to_bits());
                    eat(c[1].to_bits());
                }
            }
        }
        for c in &self.constraints {
            eat(c.id as u64 ^ ((c.a.1 as u64) << 20) ^ ((c.b.1 as u64) << 40));
            eat(c.value.map_or(3, |v| v.to_bits()));
        }
        for l in &self.lines {
            eat(l.id as u64);
            if let Some(bd) = l.bend {
                eat(bd[0].to_bits() ^ 0x5151);
                eat(bd[1].to_bits());
            }
            for e in &l.ends {
                match e {
                    Anchor::Free(q) => {
                        eat(q[0].to_bits());
                        eat(q[1].to_bits());
                    }
                    Anchor::Vertex(p, c) => eat(((*p as u64) << 16) ^ *c as u64 ^ 0xABCD),
                }
            }
        }
        for p in &self.pieces {
            if let Some(l) = p.look {
                eat(((l.color[0] as u64) << 16) | ((l.color[1] as u64) << 8) | l.color[2] as u64);
                eat(l.sheen.to_bits() as u64 ^ l.print as u64);
            }
        }
        eat(self.print.hidden.len() as u64);
        for (id, it) in &self.print.items {
            eat(*id as u64 ^ it.pos[0].to_bits() ^ it.pos[1].to_bits().rotate_left(7) ^ it.rot.to_bits().rotate_left(13));
        }
        for s in &self.seams {
            eat(s.id as u64);
            eat(((s.a.0 as u64) << 32) | s.a.1 as u64);
            eat(((s.b.0 as u64) << 32) | s.b.1 as u64);
        }
        h
    }

    /// Table-space bounding box of the given pieces.
    pub fn bbox_of(&self, ids: &[u32]) -> Option<[f64; 4]> {
        let pts: Vec<V2> = self
            .pieces
            .iter()
            .filter(|p| ids.contains(&p.id))
            .flat_map(|p| p.outline(12).into_iter().map(move |c| [c[0] + p.layout[0], c[1] + p.layout[1]]))
            .collect();
        (!pts.is_empty()).then(|| bbox(&pts))
    }

    /// Pieces touched by a table-space rectangle (box selection).
    pub fn pieces_in_rect(&self, a: V2, b: V2) -> Vec<u32> {
        let (x0, x1, y0, y1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
        let inside = |q: V2| q[0] >= x0 && q[0] <= x1 && q[1] >= y0 && q[1] <= y1;
        self.pieces
            .iter()
            .filter(|p| {
                let ol: Vec<V2> = p.outline(12).into_iter().map(|c| [c[0] + p.layout[0], c[1] + p.layout[1]]).collect();
                ol.iter().any(|&q| inside(q)) || point_in_poly([(x0 + x1) / 2.0, (y0 + y1) / 2.0], &ol)
            })
            .map(|p| p.id)
            .collect()
    }

    /// Resize pieces about a table-space anchor, starting from their `originals`.
    /// Each piece scales about its own top-centre in body coordinates, so it stays put on the
    /// body; on the table the whole selection scales about `anchor`.
    pub fn scale_pieces(&mut self, originals: &[Piece], anchor: V2, sx: f64, sy: f64) {
        for o in originals {
            let bb = bbox(&o.outline(16));
            let lc = [(bb[0] + bb[2]) / 2.0, bb[3]];
            let f = |c: V2| [lc[0] + (c[0] - lc[0]) * sx, lc[1] + (c[1] - lc[1]) * sy];
            if let Some(p) = self.piece_mut(o.id) {
                p.corners = o.corners.iter().map(|&c| f(c)).collect();
                p.ctrls = o.ctrls.iter().map(|c| c.map(f)).collect();
                p.holes = o.holes.iter().map(|h| Hole { corners: h.corners.iter().map(|&c| f(c)).collect(), ctrls: h.ctrls.iter().map(|c| c.map(f)).collect() }).collect();
                p.layout = [anchor[0] + (o.layout[0] - anchor[0]) * sx - lc[0] * (1.0 - sx), anchor[1] + (o.layout[1] - anchor[1]) * sy - lc[1] * (1.0 - sy)];
            }
        }
    }

    /// Whether a hole (piece coordinates) can sit in piece `pid`: it has to cover some of the
    /// piece (it may run off its edges, making a notch, but not lie wholly outside it), leave
    /// most of the piece, and not overlap the piece's other holes (`skip`: the hole being moved).
    pub fn hole_ok(&self, pid: u32, hole: &Hole, skip: Option<usize>) -> Result<(), &'static str> {
        let p = self.piece(pid).ok_or("That piece no longer exists.")?;
        let lo = hole.outline(12);
        if hole.n() < 3 || poly_area(&lo).abs() < 0.3 {
            return Err("A hole needs at least three points and some area.");
        }
        let po = p.outline(16);
        let over = crate::geom::overlap_area(&lo, &po);
        if over < 0.3 {
            return Err("A hole has to cover part of its piece: it can run off an edge, but not lie all outside.");
        }
        if over > 0.75 * poly_area(&po).abs() {
            return Err("That hole would cut away most of the piece.");
        }
        if p.holes.iter().enumerate().any(|(j, h)| Some(j) != skip && (lo.iter().any(|q| h.contains(*q)) || h.outline(12).iter().any(|q| hole.contains(*q)))) {
            return Err("That overlaps another hole in the piece.");
        }
        Ok(())
    }

    /// Cut a hole (outline in table coordinates) out of the piece it covers most of. It may run
    /// over the piece's edge (a notch), but must cover some of it and miss its other holes.
    pub fn add_hole(&mut self, hole: Hole) -> Result<(u32, usize), &'static str> {
        if hole.n() < 3 || poly_area(&hole.outline(12)).abs() < 0.5 {
            return Err("A hole needs at least three points and some area.");
        }
        let ol = hole.outline(12);
        // the piece it covers most of (the topmost on a tie)
        let best = self
            .pieces
            .iter()
            .rev()
            .map(|p| {
                let po: Vec<V2> = p.outline(16).iter().map(|c| [c[0] + p.layout[0], c[1] + p.layout[1]]).collect();
                (p.id, crate::geom::overlap_area(&ol, &po))
            })
            .fold(None::<(u32, f64)>, |acc, x| match acc {
                Some(a) if a.1 >= x.1 => Some(a),
                _ => Some(x),
            });
        let pid = match best {
            Some((id, a)) if a >= 0.3 => id,
            _ => return Err("Draw the hole on a piece (it can run off an edge, but not lie all outside)."),
        };
        let p = self.piece(pid).unwrap();
        let local = hole.translated([-p.layout[0], -p.layout[1]]);
        self.hole_ok(pid, &local, None)?;
        let p = self.piece_mut(pid).unwrap();
        p.holes.push(local);
        Ok((pid, p.holes.len() - 1))
    }

    /// Table-space bounding box of all pieces.
    pub fn table_bbox(&self) -> Option<[f64; 4]> {
        let pts: Vec<V2> = self.pieces.iter().flat_map(|p| p.outline(12).into_iter().map(move |c| [c[0] + p.layout[0], c[1] + p.layout[1]])).collect();
        (!pts.is_empty()).then(|| bbox(&pts))
    }
}

fn replace_ci(s: &str, from: &str, to: &str) -> String {
    let lower = s.to_lowercase();
    if let Some(i) = lower.find(from) {
        let orig = &s[i..i + from.len()];
        let rep = if orig.chars().next().map_or(false, |c| c.is_uppercase()) {
            let mut c = to.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        } else {
            to.to_string()
        };
        format!("{}{}{}", &s[..i], rep, &s[i + from.len()..])
    } else {
        s.to_string()
    }
}

/// Straight vector from the start to the end of edge `e`.
#[cfg(test)]
fn chord(p: &Piece, e: usize) -> V2 {
    let (a, b) = (p.corners[e], p.corners[p.next(e)]);
    [b[0] - a[0], b[1] - a[1]]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn square(id: u32) -> Piece {
        Piece::new(id, "Test front", "x", Side::Front, vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], vec![None; 4])
    }
    #[test]
    fn insert_and_delete_keep_seams_consistent() {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        let b = pat.new_id();
        pat.pieces.push(square(a));
        pat.pieces.push(square(b));
        pat.add_seam((a, 2), (b, 2)).unwrap();
        pat.add_seam((a, 0), (b, 0)).unwrap();
        let (k, lost) = pat.insert_corner(a, 1, 0.5).unwrap();
        assert_eq!((k, lost), (2, 0));
        assert_eq!(pat.seams[0].a, (a, 3));
        assert!(pat.delete_corner(a, 2));
        assert_eq!(pat.seams.len(), 2);
        assert_eq!(pat.seams[0].a, (a, 2));
        assert_eq!(pat.piece(a).unwrap().n(), 4);
    }
    #[test]
    fn scaling_keeps_table_anchor_and_body_top() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        let mut p = square(id);
        p.layout = [30.0, 5.0];
        pat.pieces.push(p.clone());
        let anchor = [30.0, 5.0]; // table position of local (0, 0)
        pat.scale_pieces(&[p.clone()], anchor, 2.0, 1.5);
        let q = pat.piece(id).unwrap();
        let t = |q: &Piece, c: V2| [c[0] + q.layout[0], c[1] + q.layout[1]];
        // the anchor corner stays fixed on the table, the opposite corner moves by the scale
        assert!(dist(t(q, q.corners[0]), anchor) < 1e-9);
        assert!(dist(t(q, q.corners[2]), [30.0 + 20.0, 5.0 + 15.0]) < 1e-9);
        // body-space top edge is unchanged
        assert!((bbox(&q.outline(4))[3] - 10.0).abs() < 1e-9);
        assert!((q.area() - 300.0).abs() < 1e-6);
    }
    #[test]
    fn box_select_and_fingerprint() {
        let mut pat = Pattern::default();
        let (a, b) = (pat.new_id(), pat.new_id());
        let mut pa = square(a);
        let mut pb = square(b);
        pa.layout = [0.0, 0.0];
        pb.layout = [50.0, 0.0];
        pat.pieces.push(pa);
        pat.pieces.push(pb);
        assert_eq!(pat.pieces_in_rect([-5.0, -5.0], [15.0, 5.0]), vec![a]);
        assert_eq!(pat.pieces_in_rect([2.0, 2.0], [3.0, 3.0]), vec![a], "a box inside a piece selects it");
        assert_eq!(pat.pieces_in_rect([-5.0, -5.0], [80.0, 30.0]).len(), 2);
        let f0 = pat.fingerprint();
        pat.pieces[1].corners[2][0] += 0.1;
        assert_ne!(f0, pat.fingerprint());
    }
    #[test]
    fn duplicate_names() {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        pat.pieces.push(square(a));
        let b = pat.duplicate_opposite(a).unwrap();
        assert_eq!(pat.piece(b).unwrap().name, "Test back");
        assert_eq!(pat.piece(b).unwrap().side, Side::Back);
    }

    fn tee() -> Pattern {
        let body = crate::Body::new(crate::Measurements::default());
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::Garment::Tee, &body, crate::Garment::Tee.defaults(), false);
        // these tests are about constraints added by hand
        pat.constraints.clear();
        pat.exprs.clear();
        pat.vars.clear();
        pat
    }

    #[test]
    fn equal_constraint_follows_the_dragged_edge() {
        let mut pat = tee();
        let (f, b) = (pat.pieces[0].id, pat.pieces[1].id);
        // make the front hem equal to the back side seam
        let id = pat.add_constraint(ConstraintKind::Equal, (b, 0), (f, 1)).unwrap();
        assert!(id > 0);
        let la = pat.piece(b).unwrap().edge_len(0);
        assert!((pat.piece(f).unwrap().edge_len(1) - la).abs() < 1e-3, "b matched a on creation");
        // drag a corner of the front edge: the back edge follows
        let p = pat.piece_mut(f).unwrap();
        let k = p.next(1);
        p.corners[k][1] += 3.0;
        let res = pat.solve_constraints(&[(f, k)]);
        assert!(res < 1e-2, "residual {res}");
        let (lf, lb) = (pat.piece(f).unwrap().edge_len(1), pat.piece(b).unwrap().edge_len(0));
        assert!((lf - lb).abs() < 1e-2);
        assert!(pat.piece(f).unwrap().corners[k][1] - pat.piece(f).unwrap().corners[k][1] == 0.0);
        // constraints follow edge renumbering and vanish with their edges
        pat.insert_corner(f, 0, 0.5).unwrap();
        assert_eq!(pat.constraints[0].b, (f, 2));
        pat.delete_piece(b);
        assert!(pat.constraints.is_empty());
    }

    #[test]
    fn perpendicular_constraint_squares_a_corner() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        pat.pieces.push(Piece::new(id, "Quad", "t", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [24.0, 15.0], [-3.0, 18.0]], vec![None; 4]));
        pat.add_constraint(ConstraintKind::Perpendicular, (id, 0), (id, 1)).unwrap();
        let p = pat.piece(id).unwrap();
        let (u, v) = (chord(p, 0), chord(p, 1));
        assert!((u[0] * v[0] + u[1] * v[1]).abs() < 1e-3, "edges 0 and 1 meet at 90°");
        assert_eq!(p.corners[0], [0.0, 0.0], "edge a stays put");
        assert!(pat.add_constraint(ConstraintKind::Perpendicular, (id, 0), (id, 1)).is_err());
    }

    #[test]
    fn mirrored_pairs_follow_each_other() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        // an asymmetric sleeve-ish piece
        pat.pieces.push(Piece::new(id, "Sleeve", "G", Side::Front, vec![[0.0, 12.0], [18.0, 0.0], [15.0, -10.0], [-14.0, -10.0], [-17.0, 1.0]], vec![Some([9.0, 13.0]), None, None, None, Some([-10.0, 11.0])]));
        pat.piece_mut(id).unwrap().wrap = Wrap::ArmL;
        let tw = pat.duplicate_mirrored(id, false).unwrap();
        let (a, b) = (pat.piece(id).unwrap().clone(), pat.piece(tw).unwrap().clone());
        assert_eq!(b.wrap, Wrap::ArmR);
        assert_eq!(a.name, "Sleeve left");
        assert_eq!(b.name, "Sleeve right");
        assert!(a.twin.is_some() && b.twin.map(|t| t.0) == Some(id));
        // edit one: the other follows, mirrored
        pat.piece_mut(id).unwrap().corners[1] = [20.0, 1.0];
        assert!(pat.sync_twin_from(id));
        let b = pat.piece(tw).unwrap();
        assert!(b.corners.iter().any(|c| (c[0] + 20.0).abs() < 1e-9 && (c[1] - 1.0).abs() < 1e-9));
        assert!(twin_offset(pat.piece(id).unwrap(), b).is_some());
        // placement on the body follows too, mirrored around the arm
        pat.piece_mut(id).unwrap().place = [3.0, -2.0];
        pat.sync_twin_from(id);
        assert_eq!(pat.piece(tw).unwrap().place, [-3.0, -2.0]);
        // add a point on one: the twin gets the matching point
        pat.insert_corner_linked(id, 2, 0.3, false).unwrap();
        assert_eq!(pat.piece(tw).unwrap().n(), 6);
        assert!(pat.piece(id).unwrap().twin.is_some(), "still paired");
        assert!(pat.sync_twin_from(tw));
        assert!(twin_offset(pat.piece(id).unwrap(), pat.piece(tw).unwrap()).is_some());
        // delete a point on the twin: the original loses its match
        assert!(pat.delete_corner_linked(tw, 0, false));
        assert_eq!(pat.piece(id).unwrap().n(), 5);
        assert!(pat.piece(tw).unwrap().twin.is_some());
        // unpair and delete
        pat.unpair(id);
        assert!(pat.piece(tw).unwrap().twin.is_none());
        pat.pair(id, tw);
        assert!(pat.piece(tw).unwrap().twin.is_some());
        pat.delete_piece(id);
        assert!(pat.piece(tw).unwrap().twin.is_none());
    }

    #[test]
    fn midpoint_constraint() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        pat.pieces.push(Piece::new(id, "P", "G", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [22.0, 15.0], [3.0, 12.0]], vec![None; 4]));
        // a free line whose start goes to the middle of the bottom edge
        let l = pat.add_line(Anchor::Free([4.0, 6.0]), Anchor::Free([10.0, 30.0]));
        pat.add_constraint(ConstraintKind::Midpoint, (l, 0), (id, 0)).unwrap();
        let q = pat.point_pos((l, 0)).unwrap();
        assert!((q[0] - 10.0).abs() < 1e-3 && q[1].abs() < 1e-3, "{q:?}");
        // the edge's corner moves: the point follows
        let mut p = pat.piece(id).unwrap().corners.clone();
        p[1] = [30.0, 0.0];
        pat.piece_mut(id).unwrap().corners = p;
        pat.solve_constraints(&[(id, 0), (id, 1)]);
        let q = pat.point_pos((l, 0)).unwrap();
        assert!((q[0] - 15.0).abs() < 1e-3, "{q:?}");
        // drag the point instead: the edge's free end swings to keep it in the middle
        pat.set_point((l, 0), [16.0, 0.0]);
        pat.solve_constraints(&[(l, 0), (id, 0)]);
        let m = pat.point_pos(mid_ref((id, 0))).unwrap();
        assert!((m[0] - 16.0).abs() < 1e-2 && m[1].abs() < 1e-2, "{m:?}");
        // an end of the line can't be its middle
        assert!(pat.add_constraint(ConstraintKind::Midpoint, (id, 1), (id, 0)).is_err());
    }

    #[test]
    fn midpoint_moves_lines_and_their_pieces_whole() {
        // a big circle with a vertical line glued top to bottom, a small one with a horizontal
        // line glued side to side (the user's case)
        let mut pat = Pattern::default();
        let big = pat.new_id();
        let mut p = Piece::new(big, "Big", "G", Side::Front, vec![], vec![]);
        let h = Hole::circle([0.0, 0.0], 10.0);
        p.corners = h.corners.clone();
        p.ctrls = h.ctrls.clone();
        p.edge_names = (0..p.corners.len()).map(|i| format!("e{i}")).collect();
        pat.pieces.push(p.clone());
        let small = pat.new_id();
        let mut q = p.clone();
        q.id = small;
        q.corners = q.corners.iter().map(|c| [c[0] * 0.4, c[1] * 0.4]).collect();
        q.ctrls = q.ctrls.iter().map(|c| c.map(|c| [c[0] * 0.4, c[1] * 0.4])).collect();
        q.layout = [3.0, -25.0];
        pat.pieces.push(q);
        // which corners are top/bottom and left/right
        let pick = |pat: &Pattern, id: u32, f: &dyn Fn(V2) -> f64| {
            let p = pat.piece(id).unwrap();
            (0..p.n()).max_by(|&i, &j| f(p.corners[i]).partial_cmp(&f(p.corners[j])).unwrap()).unwrap()
        };
        let (top, bot) = (pick(&pat, big, &|c| c[1]), pick(&pat, big, &|c| -c[1]));
        let (lft, rgt) = (pick(&pat, small, &|c| -c[0]), pick(&pat, small, &|c| c[0]));
        let v = pat.add_line(Anchor::Vertex(big, top), Anchor::Vertex(big, bot));
        let hz = pat.add_line(Anchor::Vertex(small, lft), Anchor::Vertex(small, rgt));
        let shape = |pat: &Pattern, id: u32| pat.piece(id).unwrap().corners.clone();
        let small0 = shape(&pat, small);
        // centre the horizontal line on the vertical one: the small circle moves whole
        pat.add_constraint(ConstraintKind::Midpoint, mid_ref((hz, 0)), (v, 0)).unwrap();
        assert_eq!(shape(&pat, small), small0, "the small circle keeps its shape");
        let (a, b) = (pat.point_pos(mid_ref((hz, 0))).unwrap(), pat.point_pos(mid_ref((v, 0))).unwrap());
        assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3, "{a:?} {b:?}");
        // move the big circle: the small one follows
        pat.piece_mut(big).unwrap().layout = [20.0, 5.0];
        let n = pat.piece(big).unwrap().n();
        let locked: Vec<(u32, usize)> = (0..n).map(|k| (big, k)).collect();
        pat.solve_constraints(&locked);
        let (a, b) = (pat.point_pos(mid_ref((hz, 0))).unwrap(), pat.point_pos(mid_ref((v, 0))).unwrap());
        assert!((a[0] - 20.0).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3, "{a:?} {b:?}");
        assert_eq!(shape(&pat, small), small0);
        assert_eq!(pat.piece(big).unwrap().layout, [20.0, 5.0]);
    }

    #[test]
    fn angle_constraint_and_curved_lines() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        pat.pieces.push(Piece::new(id, "P", "G", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [22.0, 15.0], [3.0, 12.0]], vec![None; 4]));
        // edges 0 and 1 meet at corner 1: set the angle inside it to 120°
        pat.add_constraint_value(ConstraintKind::Angle, (id, 0), (id, 1), Some(120.0)).unwrap();
        let c = *pat.constraints.last().unwrap();
        assert!((pat.constraint_measure(&c).unwrap() - 120.0).abs() < 1e-3, "{:?}", pat.constraint_measure(&c));
        // the first edge stayed put
        assert_eq!(pat.piece(id).unwrap().corners[0], [0.0, 0.0]);
        assert!((pat.piece(id).unwrap().corners[1][0] - 20.0).abs() < 1e-9);
        // change it
        pat.set_constraint_value(c.id, 70.0).unwrap();
        assert!((pat.constraint_measure(&c).unwrap() - 70.0).abs() < 1e-3);
        // two lines that don't meet: an acute angle, at most 90°
        let l1 = pat.add_line(Anchor::Free([0.0, 40.0]), Anchor::Free([10.0, 40.0]));
        let l2 = pat.add_line(Anchor::Free([0.0, 50.0]), Anchor::Free([10.0, 52.0]));
        assert!(pat.add_constraint_value(ConstraintKind::Angle, (l1, 0), (l2, 0), Some(120.0)).is_err());
        pat.add_constraint_value(ConstraintKind::Angle, (l1, 0), (l2, 0), Some(30.0)).unwrap();
        let (a, _) = pat.seg_angle((l1, 0), (l2, 0)).unwrap();
        assert!((a.abs().to_degrees() - 30.0).abs() < 1e-3);
        // a curved construction line keeps its bend as its ends move, and measures along the curve
        let cl = pat.add_curved_line(Anchor::Free([0.0, 0.0]), Anchor::Free([10.0, 0.0]), [5.0, 5.0]);
        let l0 = pat.seg_len((cl, 0)).unwrap();
        assert!(l0 > 10.5 && l0 < 13.0, "{l0}");
        let m = pat.point_pos(mid_ref((cl, 0))).unwrap();
        assert!((m[0] - 5.0).abs() < 1e-9 && (m[1] - 2.5).abs() < 1e-9);
        pat.set_point((cl, 1), [20.0, 0.0]);
        assert!((pat.line_ctrl(cl).unwrap()[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn horizontal_vertical_and_point_line_dimensions() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        pat.pieces.push(Piece::new(id, "P", "G", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [22.0, 15.0], [3.0, 12.0]], vec![None; 4]));
        // horizontal distance between corners 0 and 2
        pat.add_constraint_value(ConstraintKind::DistanceX, (id, 0), (id, 2), Some(25.0)).unwrap();
        let p = pat.piece(id).unwrap();
        assert!(((p.corners[2][0] - p.corners[0][0]) - 25.0).abs() < 1e-3);
        // vertical distance from corner 3 to the midpoint of edge 0 (the bottom edge)
        pat.add_constraint_value(ConstraintKind::DistanceY, mid_ref((id, 0)), (id, 3), Some(10.0)).unwrap();
        let m = pat.point_pos(mid_ref((id, 0))).unwrap();
        let c3 = pat.point_pos((id, 3)).unwrap();
        assert!(((c3[1] - m[1]) - 10.0).abs() < 1e-3, "{c3:?} {m:?}");
        // corner 2 sits 18 from the line through edge 0
        pat.add_constraint_value(ConstraintKind::PointLine, (id, 2), (id, 0), Some(18.0)).unwrap();
        let r = pat.solve_constraints(&[]);
        assert!(r < 1e-2, "residual {r}");
        let (d, _) = pat.point_line_offset((id, 2), (id, 0)).unwrap();
        assert!((d.abs() - 18.0).abs() < 1e-2, "{d}");
        // a point can't be measured to a line it's on
        assert!(pat.add_constraint_value(ConstraintKind::PointLine, (id, 1), (id, 0), Some(5.0)).is_err());
        // adding a point on edge 1 keeps the midpoint of edge 0 and renumbers corner refs
        pat.insert_corner(id, 1, 0.5).unwrap();
        assert!(pat.constraints.iter().any(|c| c.kind == ConstraintKind::DistanceX && c.b == (id, 3)));
        assert!(pat.constraints.iter().any(|c| c.kind == ConstraintKind::DistanceY && c.a == mid_ref((id, 0))));
        // deleting corner 0 drops what referred to it (or to the midpoint of an edge it ends)
        assert!(pat.delete_corner(id, 0));
        assert!(!pat.constraints.iter().any(|c| c.kind == ConstraintKind::DistanceX));
        assert!(!pat.constraints.iter().any(|c| c.kind == ConstraintKind::DistanceY));
        let json = crate::io::pattern_to_json(&pat, &crate::body::Measurements::default());
        let (p2, _) = crate::io::pattern_from_json(&json).unwrap();
        assert_eq!(p2.constraints.len(), pat.constraints.len());
    }

    #[test]
    fn constraints_keep_symmetry() {
        let body = crate::body::Body::new(crate::body::Measurements::default());
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::draft::Garment::Tshirt, &body, crate::draft::Garment::Tshirt.defaults(), false);
        let f = pat.pieces[0].id;
        assert!(pat.piece(f).unwrap().sym[0]);
        // a constraint that only touches one side: the right shoulder made horizontal, and the
        // right side seam made vertical
        pat.add_constraint(ConstraintKind::Horizontal, (f, 1), (f, 1)).unwrap();
        pat.add_constraint(ConstraintKind::Vertical, (f, 3), (f, 3)).unwrap();
        pat.solve_constraints(&[]);
        let p = pat.piece(f).unwrap();
        assert!(p.symmetry_axis().is_some(), "still symmetric after solving");
        let chord = |e: usize| {
            let (a, b) = (p.corners[e], p.corners[p.next(e)]);
            [b[0] - a[0], b[1] - a[1]]
        };
        assert!(chord(1)[1].abs() < 0.05, "shoulder levelled: {:?}", chord(1));
        assert!(chord(7)[1].abs() < 0.05, "the other shoulder follows: {:?}", chord(7));
        assert!(chord(3)[0].abs() < 0.05, "side seam upright: {:?}", chord(3));
    }

    #[test]
    fn top_bottom_symmetry() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        // lopsided: the bottom bulges
        pat.pieces.push(Piece::new(id, "P", "G", Side::Front, vec![[0.0, 10.0], [20.0, 10.0], [24.0, -3.0], [20.0, -12.0], [0.0, -9.0]], vec![None; 5]));
        pat.piece_mut(id).unwrap().layout = [100.0, 50.0];
        let top_before = [20.0 + 100.0, 10.0 + 50.0];
        pat.make_symmetric_ud(id, true).unwrap();
        let p = pat.piece(id).unwrap();
        assert!(p.sym[1] && !p.sym[0]);
        assert!(p.symmetry_axis_y().is_some(), "really symmetric top–bottom");
        // the kept top edge stays put on the table
        assert!(p.corners.iter().any(|c| (c[0] + p.layout[0] - top_before[0]).abs() < 1e-6 && (c[1] + p.layout[1] - top_before[1]).abs() < 1e-6));
        // adding a point on the right side (crossing the across-axis): mirrored pair or one on the axis
        let n0 = p.n();
        let right = (0..n0).find(|&e| {
            let (a, b) = (p.corners[e], p.corners[p.next(e)]);
            a[0] > 15.0 && b[0] > 15.0 && (a[1] - b[1]).abs() > 5.0
        });
        if let Some(e) = right {
            pat.insert_corner_mirrored(id, e, 0.2).unwrap();
            assert!(pat.piece(id).unwrap().symmetry_axis_y().is_some(), "still symmetric after adding");
        }
        // a top corner's image is the matching bottom corner
        let p = pat.piece(id).unwrap();
        let k = (0..p.n()).find(|&c| !p.corner_images(c).is_empty()).unwrap();
        assert!(pat.delete_corner_mirrored(id, k));
        assert!(pat.piece(id).unwrap().symmetry_axis_y().is_some(), "still symmetric after deleting");
    }

    #[test]
    fn adding_a_point_keeps_symmetry() {
        // a symmetric pentagon, off the x = 0 axis, with one curved side pair
        let mut pat = Pattern::default();
        let corners = vec![[10.0, 0.0], [30.0, 0.0], [34.0, 20.0], [20.0, 30.0], [6.0, 20.0]];
        let ctrls = vec![None, Some([36.0, 8.0]), None, None, Some([4.0, 8.0])];
        let id = pat.new_id();
        pat.pieces.push(Piece::new(id, "P", "G", Side::Front, corners, ctrls));
        assert!(pat.piece(id).unwrap().symmetry_axis().is_some());
        pat.piece_mut(id).unwrap().detect_symmetry();
        assert_eq!(pat.piece(id).unwrap().sym, [true, false]);
        // a side edge: its mirror gets the twin point
        let (k, _) = pat.insert_corner_mirrored(id, 1, 0.3).unwrap();
        let p = pat.piece(id).unwrap();
        assert_eq!(p.n(), 7);
        assert!(p.symmetry_axis().is_some(), "still symmetric after adding on a side");
        assert!((p.corners[k][0] - 30.0).abs() < 5.0, "clicked point index is right");
        // the bottom edge crosses the axis: a mirrored pair
        pat.insert_corner_mirrored(id, 0, 0.2).unwrap();
        assert_eq!(pat.piece(id).unwrap().n(), 9);
        assert!(pat.piece(id).unwrap().symmetry_axis().is_some(), "pair across the axis");
        // the middle of it: one point on the axis
        let p = pat.piece(id).unwrap().clone();
        let mid = (0..p.n()).find(|&e| {
            let (a, b) = (p.corners[e], p.corners[p.next(e)]);
            a[1].abs() < 1e-9 && b[1].abs() < 1e-9 && (a[0] - 20.0) * (b[0] - 20.0) < 0.0
        }).unwrap();
        pat.insert_corner_mirrored(id, mid, 0.52).unwrap();
        assert_eq!(pat.piece(id).unwrap().n(), 10);
        assert!(pat.piece(id).unwrap().symmetry_axis().is_some(), "single point on the axis");
        // deleting a side point takes its twin with it
        let k = (0..10).find(|&c| pat.piece(id).unwrap().mirror_corner(c).is_some()).unwrap();
        assert!(pat.delete_corner_mirrored(id, k));
        assert_eq!(pat.piece(id).unwrap().n(), 8);
        assert!(pat.piece(id).unwrap().symmetry_axis().is_some(), "still symmetric after deleting");
    }

    #[test]
    fn make_symmetric_mirrors_one_half() {
        let mut pat = tee();
        let f = pat.pieces[0].id;
        let b = pat.pieces[1].id;
        // break the symmetry: drag a right-hand point
        let k = (0..pat.piece(f).unwrap().n()).find(|&i| pat.piece(f).unwrap().corners[i][0] > 5.0).unwrap();
        pat.piece_mut(f).unwrap().corners[k][0] += 4.0;
        let seams_before = pat.seams.len();
        let dropped = pat.make_symmetric(f, false).unwrap();
        let p = pat.piece(f).unwrap();
        // every corner has a mirror partner
        for c in &p.corners {
            assert!(c[0].abs() < 1e-6 || p.corners.iter().any(|d| (d[0] + c[0]).abs() < 1e-6 && (d[1] - c[1]).abs() < 1e-6), "{c:?} has no mirror");
        }
        let bb = bbox(&p.outline(24));
        assert!((bb[0] + bb[2]).abs() < 1e-6, "centred on the mirror line");
        assert!(dropped <= seams_before);
        // seams that survive still point at real edges of the right length pair
        for s in &pat.seams {
            assert!(s.a.1 < pat.piece(s.a.0).unwrap().n() && s.b.1 < pat.piece(s.b.0).unwrap().n());
        }
        let _ = b;
        // mirroring a symmetric piece again changes nothing of substance
        let area = pat.piece(f).unwrap().area();
        pat.make_symmetric(f, true).unwrap();
        assert!((pat.piece(f).unwrap().area() - area).abs() < 1e-6);
    }

    #[test]
    fn parallel_constraint_turns_the_second_edge() {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        pat.pieces.push(Piece::new(a, "Quad", "t", Side::Front, vec![[0.0, 0.0], [20.0, 2.0], [23.0, 15.0], [-3.0, 18.0]], vec![None; 4]));
        let b = pat.new_id();
        pat.pieces.push(Piece::new(b, "Band", "t", Side::Front, vec![[40.0, 0.0], [60.0, 5.0], [60.0, 10.0], [40.0, 8.0]], vec![None; 4]));
        // neighbours refused, curves refused
        assert!(pat.add_constraint(ConstraintKind::Parallel, (a, 0), (a, 1)).is_err());
        pat.toggle_curve(b, 2);
        assert!(pat.add_constraint(ConstraintKind::Parallel, (a, 0), (b, 2)).is_err());
        pat.toggle_curve(b, 2);
        let l0 = pat.piece(b).unwrap().edge_len(0);
        pat.add_constraint(ConstraintKind::Parallel, (a, 0), (b, 0)).unwrap();
        let (u, v) = (chord(pat.piece(a).unwrap(), 0), chord(pat.piece(b).unwrap(), 0));
        assert!((u[0] * v[1] - u[1] * v[0]).abs() < 1e-3, "parallel");
        assert!((pat.piece(b).unwrap().edge_len(0) - l0).abs() < 1e-6, "length kept");
        // opposite sides of one piece
        pat.add_constraint(ConstraintKind::Parallel, (a, 0), (a, 2)).unwrap();
        let p = pat.piece(a).unwrap();
        let (u, w) = (chord(p, 0), chord(p, 2));
        assert!((u[0] * w[1] - u[1] * w[0]).abs() < 1e-3);
    }

    #[test]
    fn copy_paste_keeps_internal_seams_and_constraints() {
        let mut pat = tee();
        let (f, b) = (pat.pieces[0].id, pat.pieces[1].id);
        pat.add_constraint(ConstraintKind::Equal, (f, 0), (b, 0)).unwrap();
        // copying one piece takes no seams (they all join it to the other piece)
        let one = pat.copy_pieces(&[f]);
        assert_eq!(one.pieces.len(), 1);
        assert!(one.seams.is_empty() && one.constraints.is_empty());
        let both = pat.copy_pieces(&[f, b]);
        let n_seams = pat.seams.len();
        let ids = pat.paste(&both, [5.0, -5.0]);
        assert_eq!(ids.len(), 2);
        assert_eq!(pat.pieces.len(), 4);
        assert_eq!(pat.seams.len(), 2 * n_seams);
        assert_eq!(pat.constraints.len(), 2);
        let q = pat.piece(ids[0]).unwrap();
        assert_eq!(q.name, "Tee front (copy)");
        assert_eq!(q.layout, [pat.piece(f).unwrap().layout[0] + 5.0, pat.piece(f).unwrap().layout[1] - 5.0]);
        assert!(pat.seams[n_seams..].iter().all(|s| ids.contains(&s.a.0) && ids.contains(&s.b.0)));
        // pasting the copy again does not stack "(copy) (copy)"
        let again = pat.copy_pieces(&[ids[0]]);
        let id2 = pat.paste(&again, [5.0, -5.0]);
        assert_eq!(pat.piece(id2[0]).unwrap().name, "Tee front (copy)");
    }

    #[test]
    fn lines_glue_to_corners_and_take_constraints() {
        let mut pat = tee();
        let f = pat.pieces[0].id;
        let c0 = pat.point_pos((f, 0)).unwrap();
        // a construction line from a corner of the tee to a free point
        let l = pat.add_line(Anchor::Vertex(f, 0), Anchor::Free([c0[0] + 10.0, c0[1] + 3.0]));
        assert_eq!(pat.point_pos((l, 0)), Some(c0));
        // fix its length, then make it perpendicular to the tee's edge 1
        pat.add_constraint_value(ConstraintKind::Length, (l, 0), (l, 0), Some(12.5)).unwrap();
        assert!((pat.seg_len((l, 0)).unwrap() - 12.5).abs() < 1e-3);
        pat.add_constraint(ConstraintKind::Perpendicular, (f, 1), (l, 0)).unwrap();
        let (u, v) = (pat.seg_chord((f, 1)).unwrap(), pat.seg_chord((l, 0)).unwrap());
        assert!((u[0] * v[0] + u[1] * v[1]).abs() < 1e-2, "perpendicular");
        assert!((pat.seg_len((l, 0)).unwrap() - 12.5).abs() < 1e-2, "length kept");
        // the glued end follows the corner when the corner moves
        pat.piece_mut(f).unwrap().corners[0][1] += 2.0;
        assert_eq!(pat.point_pos((l, 0)), pat.point_pos((f, 0)));
        // moving the glued end moves the corner
        let q = pat.point_pos((l, 0)).unwrap();
        pat.set_point((l, 0), [q[0] + 1.0, q[1]]);
        assert_eq!(pat.point_pos((f, 0)), Some([q[0] + 1.0, q[1]]));
        // corners renumbered: the glue follows; corner deleted: the end stays put, unglued
        pat.insert_corner(f, pat.piece(f).unwrap().n() - 1, 0.5);
        assert_eq!(pat.point_pos((l, 0)), pat.point_pos((f, 0)));
        let before = pat.point_pos((l, 0)).unwrap();
        pat.delete_corner(f, 0);
        assert!(matches!(pat.lines[0].ends[0], Anchor::Free(_)));
        assert_eq!(pat.point_pos((l, 0)), Some(before));
        pat.delete_line(l);
        assert!(pat.constraints.iter().all(|c| c.a.0 != l && c.b.0 != l));
    }

    #[test]
    fn distance_and_length_constraints() {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        pat.pieces.push(Piece::new(a, "Quad", "t", Side::Front, vec![[0.0, 0.0], [20.0, 2.0], [23.0, 15.0], [-3.0, 18.0]], vec![None; 4]));
        pat.add_constraint_value(ConstraintKind::Distance, (a, 0), (a, 2), Some(30.0)).unwrap();
        let (p, q) = (pat.point_pos((a, 0)).unwrap(), pat.point_pos((a, 2)).unwrap());
        assert!(((q[0] - p[0]).hypot(q[1] - p[1]) - 30.0).abs() < 1e-3);
        assert_eq!(p, [0.0, 0.0], "first point stays");
        let id = pat.add_constraint_value(ConstraintKind::Length, (a, 3), (a, 3), Some(10.0)).unwrap();
        assert!((pat.seg_len((a, 3)).unwrap() - 10.0).abs() < 1e-2);
        pat.set_constraint_value(id, 14.0).unwrap();
        assert!((pat.seg_len((a, 3)).unwrap() - 14.0).abs() < 1e-2);
        assert!(pat.add_constraint_value(ConstraintKind::Length, (a, 1), (a, 1), Some(0.0)).is_err());
        // a curved edge keeps its arc length under a Length constraint
        pat.toggle_curve(a, 1);
        pat.add_constraint_value(ConstraintKind::Length, (a, 1), (a, 1), Some(16.0)).unwrap();
        assert!((pat.piece(a).unwrap().edge_len(1) - 16.0).abs() < 1e-2);
    }

    #[test]
    fn symmetry_is_detected() {
        let mut pat = tee();
        let f = pat.pieces[0].id;
        assert!(pat.piece(f).unwrap().symmetry_axis().is_some(), "drafted tee front is symmetric");
        pat.piece_mut(f).unwrap().corners[1][0] += 3.0;
        assert!(pat.piece(f).unwrap().symmetry_axis().is_none(), "dragging one side breaks it");
        pat.make_symmetric(f, false).unwrap();
        assert!(pat.piece(f).unwrap().symmetry_axis().is_some(), "mirroring restores it");
    }

    #[test]
    fn horizontal_and_vertical() {
        let mut pat = Pattern::default();
        let a = pat.new_id();
        pat.pieces.push(Piece::new(a, "Quad", "t", Side::Front, vec![[0.0, 0.0], [20.0, 3.0], [23.0, 15.0], [-3.0, 18.0]], vec![None; 4]));
        let l0 = pat.seg_len((a, 0)).unwrap();
        pat.add_constraint_value(ConstraintKind::Horizontal, (a, 0), (a, 0), None).unwrap();
        pat.add_constraint_value(ConstraintKind::Vertical, (a, 1), (a, 1), None).unwrap();
        let p = pat.piece(a).unwrap();
        assert!((p.corners[1][1] - p.corners[0][1]).abs() < 1e-3, "edge 0 level");
        assert!((p.corners[2][0] - p.corners[1][0]).abs() < 1e-3, "edge 1 upright");
        assert!((pat.seg_len((a, 0)).unwrap() - l0).abs() < 1e-6, "length kept");
        assert!(pat.add_constraint_value(ConstraintKind::Vertical, (a, 0), (a, 0), None).is_err(), "one direction per edge");
        // a construction line too
        let l = pat.add_line(Anchor::Free([0.0, 30.0]), Anchor::Free([10.0, 41.0]));
        pat.add_constraint_value(ConstraintKind::Vertical, (l, 0), (l, 0), None).unwrap();
        let (q0, q1) = (pat.point_pos((l, 0)).unwrap(), pat.point_pos((l, 1)).unwrap());
        assert!((q0[0] - q1[0]).abs() < 1e-3);
    }
}

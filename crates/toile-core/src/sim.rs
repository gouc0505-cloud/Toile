//! Cloth solver: small-step XPBD with stretch and bending constraints, body collision,
//! self-collision, and seams that are sewn closed and then *welded* into shared vertices.
//!
//! Welding is what keeps seams smooth: once the gap closes, the two rows of particles along a
//! seam become one row, triangles from both pieces share those vertices, and bending
//! constraints span the seam exactly like they span the inside of a piece.

use crate::body::Body;
use crate::fabric::{Fabric, FabricParams};
use crate::geom::*;
use crate::mesh::{mesh_piece, PieceMesh};
use crate::pattern::{Pattern, Piece, Side};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Con {
    pub i: u32,
    pub j: u32,
    pub rest: f32,
}

/// Rendering view of one pattern piece: its own UVs and triangles, indexing into particles.
#[derive(Clone, Debug)]
pub struct RenderPiece {
    pub piece_id: u32,
    pub side: Side,
    /// Local vertex -> particle index.
    pub map: Vec<u32>,
    /// Pattern coordinates (cm) per local vertex, used as texture coordinates.
    pub uv: Vec<[f32; 2]>,
    /// Triangles in local vertex indices.
    pub tris: Vec<[u32; 3]>,
}

#[derive(Clone, Debug)]
pub struct Topology {
    pub version: u64,
    pub n: usize,
    pub pieces: Vec<RenderPiece>,
    /// All triangles in particle indices (welded mesh).
    pub tris: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StrainStats {
    pub p95: f32,
    pub peak: f32,
    pub tight: f32,
}

static TOPO_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
fn next_version() -> u64 {
    TOPO_VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub struct Cloth {
    pub body: Body,
    pub fabric: Fabric,
    fp: FabricParams,
    pub pos: Vec<V3>,
    prev: Vec<V3>,
    vel: Vec<V3>,
    mass: Vec<f32>,
    w: Vec<f32>,
    pid: Vec<u16>,
    no_self: Vec<bool>,
    contact: Vec<bool>,
    stretch: Vec<Con>,
    bend: Vec<Con>,
    sew: Vec<Con>,
    /// "Stuffing": struts from a hat's ears to the hat around them, so the ears stand up
    /// rather than flopping at their seam.
    struts: Vec<Con>,
    pub t: f32,
    pub sew_t: f32,
    pub welded: bool,
    pub topo: Arc<Topology>,
    pub grab: Option<(usize, V3)>,
    pub substeps: usize,
    pub iterations: usize,
    pub speed: f32,
    pub max_gap: f32,
    pub seam_count: usize,
    /// Dressing: sleeves go on with the arms raised, then the arms ease down into this pose.
    pub dress_to: Option<crate::body::Measurements>,
    /// The limbs before the latest `set_body`: the next step sweeps them to the new pose
    /// substep by substep, so a moving leg pushes the cloth along instead of jumping into it.
    caps_from: Option<Vec<crate::body::Capsule>>,
    meshes: Vec<PieceMesh>,
    // spatial hash buffers (preallocated, no per-step allocation)
    h_start: Vec<u32>,
    h_ent: Vec<u32>,
    h_key: Vec<u32>,
    self_r: f32,
}

const THICK: f32 = 0.55;

impl Cloth {
    pub fn new(pat: &Pattern, body: &Body, fabric: &Fabric, spacing: f64) -> Cloth {
        let fp = fabric.params();
        let mut meshes = Vec::new();
        let mut pieces_render = Vec::new();
        let (mut pos, mut mass, mut pid, mut uvs_global) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut all_tris = Vec::new();
        let mut base_of = HashMap::new();
        // sleeves are put on with the arms raised (like getting dressed), then the arms lower
        // into the chosen pose once the seams are sewn
        let dress = (pat.pieces.iter().any(|p| p.wrap.is_arm()) && body.m.arm_angle < DRESS_ANGLE - 1.0) || (LEGS_APART && pat.pieces.iter().any(|p| p.wrap.is_leg()) && body.m.leg_spread < DRESS_SPREAD - 0.5);
        let start = if dress { Body::new(Self::dress_pose(&body.m, 0.0)) } else { body.clone() };
        let mut cloth = Cloth::empty(start, fabric.clone(), fp);
        if dress {
            cloth.dress_to = Some(body.m);
        }
        for (pi, p) in pat.pieces.iter().enumerate() {
            // construction shapes are guides, not cloth
            if p.construction {
                continue;
            }
            // hats are small and close-fitting: they need a finer mesh than a coat does
            let h = if matches!(p.wrap, crate::pattern::Wrap::Crown | crate::pattern::Wrap::Brim | crate::pattern::Wrap::Ear) { spacing.min(2.0) } else { spacing };
            let mut m = mesh_piece(p, h);
            if flip_winding(p) {
                // back pieces are seen from behind: flip winding so every face points away from the body
                for t in &mut m.tris {
                    t.swap(1, 2);
                }
            }
            if m.tris.is_empty() {
                continue;
            }
            let base = pos.len() as u32;
            base_of.insert(p.id, (meshes.len(), base));
            let pm = (m.area as f32 * fp.mass / m.pts.len() as f32).max(1e-4);
            let top = p.corners.iter().fold(f64::NEG_INFINITY, |t, c| t.max(c[1]));
            for q in &m.pts {
                pos.push(place_point_top(&cloth.body, p, *q, top));
                mass.push(pm);
                pid.push(pi as u16);
                uvs_global.push([q[0] as f32, q[1] as f32]);
            }
            let map: Vec<u32> = (0..m.pts.len() as u32).map(|k| base + k).collect();
            for t in &m.tris {
                all_tris.push([base + t[0], base + t[1], base + t[2]]);
            }
            pieces_render.push(RenderPiece {
                piece_id: p.id,
                side: p.side,
                map,
                uv: m.pts.iter().map(|q| [q[0] as f32, q[1] as f32]).collect(),
                tris: m.tris.clone(),
            });
            meshes.push(m);
        }
        let n = pos.len();
        cloth.pos = pos.clone();
        cloth.prev = pos;
        cloth.vel = vec![[0.0; 3]; n];
        cloth.w = mass.iter().map(|m| 1.0 / m).collect();
        cloth.mass = mass;
        cloth.pid = pid;
        cloth.no_self = vec![false; n];
        cloth.contact = vec![false; n];
        cloth.topo = Arc::new(Topology { version: next_version(), n, pieces: pieces_render, tris: all_tris });
        cloth.meshes = meshes;
        cloth.rebuild_constraints();
        // seams: pair particles along both edges by arc-length parameter
        let mut seam_count = 0;
        for s in &pat.seams {
            let (Some(&(ma, ba)), Some(&(mb, bb))) = (base_of.get(&s.a.0), base_of.get(&s.b.0)) else { continue };
            let (Some(la), Some(lb)) = (cloth.meshes[ma].edge_local.get(s.a.1), cloth.meshes[mb].edge_local.get(s.b.1)) else { continue };
            // an edge a hole has eaten away has nothing left to sew
            if la.len() < 2 || lb.len() < 2 {
                continue;
            }
            let ga: Vec<u32> = la.iter().map(|k| k + ba).collect();
            let mut gb: Vec<u32> = lb.iter().map(|k| k + bb).collect();
            let d = |i: u32, j: u32| len3(sub3(cloth.pos[i as usize], cloth.pos[j as usize]));
            let same = d(ga[0], gb[0]) + d(*ga.last().unwrap(), *gb.last().unwrap());
            let rev = d(ga[0], *gb.last().unwrap()) + d(*ga.last().unwrap(), gb[0]);
            if rev < same {
                gb.reverse();
            }
            let (short, long) = if ga.len() <= gb.len() { (&ga, &gb) } else { (&gb, &ga) };
            let pair = |k: usize, from: &Vec<u32>, to: &Vec<u32>| {
                let u = if from.len() > 1 { k as f64 / (from.len() - 1) as f64 } else { 0.0 };
                to[(u * (to.len() - 1) as f64).round() as usize]
            };
            for k in 0..short.len() {
                let j = pair(k, short, long);
                cloth.sew.push(Con { i: short[k], j, rest: d(short[k], j) });
            }
            if short.len() != long.len() {
                for k in 0..long.len() {
                    let j = pair(k, long, short);
                    cloth.sew.push(Con { i: long[k], j, rest: d(long[k], j) });
                }
            }
            seam_count += 1;
        }
        cloth.seam_count = seam_count;
        // hat ears: each ear particle tied to the nearest few particles of the hat around it
        let ear: Vec<bool> = cloth.pid.iter().map(|&k| pat.pieces.get(k as usize).map_or(false, |p| p.wrap == crate::pattern::Wrap::Ear)).collect();
        if ear.iter().any(|&e| e) {
            for i in 0..cloth.pos.len() {
                if !ear[i] {
                    continue;
                }
                let mut near: Vec<(f32, usize)> = (0..cloth.pos.len()).filter(|&j| !ear[j]).map(|j| (len3(sub3(cloth.pos[i], cloth.pos[j])), j)).filter(|(d, _)| *d < 7.0).collect();
                near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                for &(d, j) in near.iter().take(3) {
                    cloth.struts.push(Con { i: i as u32, j: j as u32, rest: d });
                }
            }
        }
        // until the seams are welded, particles being sewn together don't push each other
        // apart (where many seams meet, like the top of a hat, that fight would blow up)
        for c in &cloth.sew {
            cloth.no_self[c.i as usize] = true;
            cloth.no_self[c.j as usize] = true;
        }
        let tsize = (2 * n.max(16)).next_power_of_two();
        cloth.h_start = vec![0; tsize + 1];
        cloth.h_ent = vec![0; n];
        cloth.h_key = vec![0; n];
        cloth.self_r = (0.42 * spacing) as f32;
        for _ in 0..4 {
            cloth.collide();
        }
        cloth.prev = cloth.pos.clone();
        if cloth.sew.is_empty() {
            cloth.welded = true;
        }
        cloth
    }

    fn empty(body: Body, fabric: Fabric, fp: FabricParams) -> Cloth {
        Cloth {
            body,
            fabric,
            fp,
            pos: vec![],
            prev: vec![],
            vel: vec![],
            mass: vec![],
            w: vec![],
            pid: vec![],
            no_self: vec![],
            contact: vec![],
            stretch: vec![],
            bend: vec![],
            sew: vec![],
            struts: vec![],
            t: 0.0,
            sew_t: 1.4,
            welded: false,
            topo: Arc::new(Topology { version: 0, n: 0, pieces: vec![], tris: vec![] }),
            grab: None,
            substeps: 14,
            iterations: 2,
            speed: 0.0,
            max_gap: 0.0,
            seam_count: 0,
            dress_to: None,
            caps_from: None,
            meshes: vec![],
            h_start: vec![],
            h_ent: vec![],
            h_key: vec![],
            self_r: 1.0,
        }
    }

    pub fn n(&self) -> usize {
        self.pos.len()
    }

    pub fn set_fabric(&mut self, f: &Fabric) {
        let old = self.fp.mass;
        self.fabric = f.clone();
        self.fp = f.params();
        let k = self.fp.mass / old.max(1e-9);
        for (m, w) in self.mass.iter_mut().zip(self.w.iter_mut()) {
            *m *= k;
            if *w > 0.0 {
                *w = 1.0 / *m;
            }
        }
    }

}

/// Arm angle sleeves are put on at (the A-pose).
const DRESS_ANGLE: f64 = 52.0;
/// Leg spread trousers are put on at (degrees), so the legs start apart.
const DRESS_SPREAD: f64 = 10.0;
/// Whether trousers start with the legs apart (off: the legs meet at the thighs, and closing
/// them pinches the inside-leg fabric).
const LEGS_APART: bool = false;

/// Whether a piece's triangles are flipped so their faces point away from the body.
fn flip_winding(p: &Piece) -> bool {
    match p.wrap {
        // every piece lies on the table outside up (a back piece as seen from behind)
        crate::pattern::Wrap::Torso | crate::pattern::Wrap::LegL | crate::pattern::Wrap::LegR => false,
        crate::pattern::Wrap::Head | crate::pattern::Wrap::Crown | crate::pattern::Wrap::Brim | crate::pattern::Wrap::Ear => false,
        // laid flat outside-up: the left sleeve's x > 0 half wraps to the front, the right
        // sleeve (its mirror image) wraps its x > 0 half to the back
        crate::pattern::Wrap::ArmR | crate::pattern::Wrap::ArmL => false,
    }
}

/// Where point `q` (piece coordinates) of piece `p` starts before draping, wherever the piece
/// wraps (torso or an arm), including its placement offsets.
pub fn place_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let top = p.corners.iter().fold(f64::NEG_INFINITY, |t, c| t.max(c[1]));
    place_point_top(b, p, q, top)
}

fn place_point_top(b: &Body, p: &Piece, q: V2, top: f64) -> V3 {
    let mut v = place_point_raw(b, p, q, top);
    if p.lift != 0.0 {
        // a layer on top starts a little further out (front pieces forward, back pieces back)
        let zs = if p.side == Side::Back { -1.0 } else { 1.0 };
        v[2] += (zs * p.lift) as f32;
    }
    v
}

fn place_point_raw(b: &Body, p: &Piece, q: V2, top: f64) -> V3 {
    use crate::pattern::Wrap;
    let s = match p.wrap {
        // a back piece is seen from behind: its x runs the other way across the body
        Wrap::Torso => return wrap_point(b, back_x(p) * (q[0] + p.place[0]), q[1] + p.place[1], p.side),
        Wrap::LegL | Wrap::LegR => return leg_point(b, p, q),
        Wrap::Head => return head_point(b, p, q),
        Wrap::Crown => return crown_point(b, p, q),
        Wrap::Brim => return brim_point(b, p, q),
        Wrap::Ear => return ear_point(b, p, q),
        Wrap::ArmL => -1.0,
        Wrap::ArmR => 1.0,
    };
    // the arm's axis from the shoulder joint, pointing down and out; `n` points up and out
    // (the top of the arm), `f` to the front
    let th = b.theta;
    let j = [s * (b.s2 - 4.5), b.y.shoulder - 4.6, 0.0];
    let d = [s * th.sin(), -th.cos(), 0.0];
    let n = [s * th.cos(), th.sin(), 0.0];
    let f = [0.0, 0.0, 1.0];
    // the tube's girth is the piece's own width (its widest row), so it closes on itself
    let width = {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in p.outline(8) {
            lo = lo.min(c[0]);
            hi = hi.max(c[0]);
        }
        (hi - lo).max(8.0)
    };
    let r = width / std::f64::consts::TAU + 0.6;
    // the top of the piece (the cap) sits just past the shoulder joint, at the shoulder point;
    // the rest runs down the arm
    let cap = 11.0;
    let along = (top - q[1]) + 1.5 - p.place[1];
    // left arm: x > 0 toward the front; right arm (a mirror-image piece): x > 0 toward the back
    let phi = -s * (q[0] + p.place[0]) / r;
    // the cap's narrower rows lift toward the shoulder rather than tucking into it
    let lift = ((cap - (top - q[1])).max(0.0) * 0.25).min(2.5);
    let rr = r + lift;
    let mut out = [0.0f32; 3];
    for k in 0..3 {
        out[k] = (j[k] + d[k] * along + rr * (phi.cos() * n[k] + phi.sin() * f[k])) as f32;
    }
    out
}

/// A hood piece around the head: the x = 0 edge is the face opening, |x| runs back round to the
/// centre back, y from the neck up over the crown (a dome, so the top closes in).
fn head_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let (x, y) = (q[0] + p.place[0], q[1] + p.place[1]);
    let head = b.caps.iter().find(|c| matches!(c.part, crate::body::Part::Head));
    let (c, ra) = match head {
        Some(h) => ([(h.a[0] + h.b[0]) as f64 / 2.0, (h.a[1] + h.b[1]) as f64 / 2.0, (h.a[2] + h.b[2]) as f64 / 2.0], h.ra as f64),
        None => ([0.0, b.y.head, 0.0], 0.057 * b.h),
    };
    let (mut lo, mut hi, mut w) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    let mut cx = 0.0;
    for k in &p.corners {
        lo = lo.min(k[1] + p.place[1]);
        hi = hi.max(k[1] + p.place[1]);
        w = w.max((k[0] + p.place[0]).abs());
        cx += k[0];
    }
    let s = if cx < 0.0 { -1.0 } else { 1.0 };
    let r = ra + 2.5;
    // the back edge meets the other half at the centre back
    let th0 = (std::f64::consts::PI - w / r).max(0.25);
    let th = th0 + x.abs() / r;
    // the neck edge starts at the base of the neck (where it's sewn on), the top just over
    // the crown
    let h = (hi - lo).max(1.0);
    let base = b.y.shoulder + 1.0;
    let y3 = base + (y - lo) * ((c[1] + ra + 2.5 - base) / h);
    let k = ((y3 - c[1]) / (r + 1.5)).clamp(-1.0, 1.0);
    let rr = if y3 > c[1] { r * (1.0 - k * k).sqrt().max(0.3) } else { r };
    [(c[0] + s * rr * th.sin()) as f32, y3 as f32, (c[2] + rr * th.cos()) as f32]
}

/// The head capsule's middle and radius.
fn head_cap(b: &Body) -> ([f64; 3], f64) {
    match b.caps.iter().find(|c| matches!(c.part, crate::body::Part::Head)) {
        Some(h) => ([(h.a[0] + h.b[0]) as f64 / 2.0, (h.a[1] + h.b[1]) as f64 / 2.0, (h.a[2] + h.b[2]) as f64 / 2.0], h.ra as f64),
        None => ([0.0, b.y.head, 0.6], 0.057 * b.h),
    }
}

/// A hat's crown piece (a gore or a band): its bottom edge sits round the head at height
/// `place[1]` (cm above the head's middle), y runs up the head's curve to the top and x runs
/// round it; `place[0]` turns it round the head (arc length at the brim, 0 = front).
fn crown_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let (c, ra) = head_cap(b);
    let prof = crate::hats::head_profile(ra + 1.2);
    let lo = p.corners.iter().map(|k| k[1]).fold(f64::INFINITY, f64::min);
    let (x0, x1) = p.corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, k| (a.0.min(k[0]), a.1.max(k[0])));
    let cx = (x0 + x1) / 2.0;
    let s0 = crate::hats::arc_at_height(&prof, p.place[1]);
    let (rho0, _) = crate::hats::at_arc(&prof, s0);
    let (rho, h) = crate::hats::at_arc(&prof, s0 + (q[1] - lo));
    let mean = |r: f64| r * (crate::body::HEAD_SCALE[0] + crate::body::HEAD_SCALE[2]) as f64 / 2.0;
    let th = p.place[0] / mean(rho0).max(1.0) + (q[0] - cx) / mean(rho).max(0.8);
    let sc = crate::body::HEAD_SCALE;
    [(c[0] + sc[0] as f64 * rho * th.sin()) as f32, (c[1] + sc[1] as f64 * h) as f32, (c[2] + sc[2] as f64 * rho * th.cos()) as f32]
}

/// A hat's ear: its base (x = 0) runs up the head like the middle of a crown piece placed the
/// same way; the rest stands straight out from the head (a front and a back half a few mm apart,
/// so they sew together into a little upright ear).
fn ear_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let (c, ra) = head_cap(b);
    let prof = crate::hats::head_profile(ra + 1.2);
    let lo = p.corners.iter().map(|k| k[1]).fold(f64::INFINITY, f64::min);
    let s0 = crate::hats::arc_at_height(&prof, p.place[1]);
    let (rho0, _) = crate::hats::at_arc(&prof, s0);
    let (rho, h) = crate::hats::at_arc(&prof, s0 + (q[1] - lo));
    let ms = (crate::body::HEAD_SCALE[0] + crate::body::HEAD_SCALE[2]) as f64 / 2.0;
    let th = p.place[0] / (rho0 * ms).max(1.0);
    let sc = crate::body::HEAD_SCALE;
    let base = [c[0] + sc[0] as f64 * rho * th.sin(), c[1] + sc[1] as f64 * h, c[2] + sc[2] as f64 * rho * th.cos()];
    // out from the head: the surface normal of the scaled head
    let nrm = {
        let v = [(base[0] - c[0]) / (sc[0] as f64 * sc[0] as f64), (base[1] - c[1]) / (sc[1] as f64 * sc[1] as f64), (base[2] - c[2]) / (sc[2] as f64 * sc[2] as f64)];
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let side = [th.cos(), 0.0, -th.sin()];
    let (out, sgn) = (q[0].abs(), if q[0] < 0.0 { -1.0 } else { 1.0 });
    let w = 0.35 * sgn;
    [(base[0] + nrm[0] * out + side[0] * w) as f32, (base[1] + nrm[1] * out) as f32, (base[2] + nrm[2] * out + side[2] * w) as f32]
}

/// A hat's brim: drawn as part of a flat ring round the piece's origin (the front half below
/// it, the back half — a back piece — the same way); its inner edge goes round the head at
/// height `place[1]` and it slopes down and out from there.
fn brim_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let (c, ra) = head_cap(b);
    let prof = crate::hats::head_profile(ra + 1.2);
    let s0 = crate::hats::arc_at_height(&prof, p.place[1]);
    let (rho0, h0) = crate::hats::at_arc(&prof, s0);
    let ri = p.corners.iter().map(|k| k[0].hypot(k[1])).fold(f64::INFINITY, f64::min);
    let d = (q[0].hypot(q[1]) - ri).max(0.0);
    let mut th = q[0].atan2(-q[1]);
    if p.side == Side::Back {
        th += std::f64::consts::PI;
    }
    let sc = crate::body::HEAD_SCALE;
    let r = rho0 + d / ((sc[0] + sc[2]) as f64 / 2.0) * 0.94;
    [(c[0] + sc[0] as f64 * r * th.sin()) as f32, (c[1] + sc[1] as f64 * h0 - 0.35 * d) as f32, (c[2] + sc[2] as f64 * r * th.cos()) as f32]
}

/// A trouser piece: around the leg below the crotch, around the torso above it, blended across
/// the crotch. The piece's "crease line" (the middle of its leg part) runs down the front (or
/// back) of the leg, and arc length across the piece is kept.
/// −1 for a back piece (it lies on the table as seen from behind, so its x runs from the body's
/// right to its left), else 1.
fn back_x(p: &Piece) -> f64 {
    if p.side == Side::Back { -1.0 } else { 1.0 }
}

fn leg_point(b: &Body, p: &Piece, q: V2) -> V3 {
    let sx = back_x(p);
    let (x, y) = (sx * (q[0] + p.place[0]), q[1] + p.place[1]);
    let torso = wrap_point(b, x, y, p.side);
    let yc = b.y.crotch;
    let t = (((yc + 6.0) - y) / 9.0).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    if t <= 0.0 {
        return torso;
    }
    let right = p.wrap == crate::pattern::Wrap::LegR;
    // the leg's axis: hip joint → knee → ankle (thigh and shin capsules)
    let legs: Vec<&crate::body::Capsule> = b.caps.iter().filter(|c| matches!(c.part, crate::body::Part::Leg)).collect();
    let (th, sh) = if legs.len() >= 4 {
        if right {
            (legs[2], legs[3])
        } else {
            (legs[0], legs[1])
        }
    } else {
        return torso;
    };
    let f = |v: [f32; 3]| [v[0] as f64, v[1] as f64, v[2] as f64];
    let pts = [f(th.a), f(th.b), f(sh.b)];
    let radii = [th.ra as f64, th.rb as f64, sh.rb as f64];
    let (axis, r) = if y >= pts[0][1] {
        (pts[0], radii[0])
    } else if y >= pts[1][1] {
        let u = (pts[0][1] - y) / (pts[0][1] - pts[1][1]).max(1e-6);
        ([pts[0][0] + (pts[1][0] - pts[0][0]) * u, y, pts[0][2] + (pts[1][2] - pts[0][2]) * u], radii[0] + (radii[1] - radii[0]) * u)
    } else if y >= pts[2][1] {
        let u = (pts[1][1] - y) / (pts[1][1] - pts[2][1]).max(1e-6);
        ([pts[1][0] + (pts[2][0] - pts[1][0]) * u, y, pts[1][2] + (pts[2][2] - pts[1][2]) * u], radii[1] + (radii[2] - radii[1]) * u)
    } else {
        ([pts[2][0], y, pts[2][2]], radii[2])
    };
    // the crease: the middle of the piece's leg part
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in &p.corners {
        if c[1] + p.place[1] < yc {
            lo = lo.min(sx * (c[0] + p.place[0]));
            hi = hi.max(sx * (c[0] + p.place[0]));
        }
    }
    let crease = if lo.is_finite() { (lo + hi) / 2.0 } else { axis[0] };
    let rr = r + 2.2;
    let phi = ((x - crease) / rr).clamp(-2.6, 2.6);
    let zs = if p.side == Side::Back { -1.0 } else { 1.0 };
    let mut lx = axis[0] + rr * phi.sin();
    // stay on this leg's side of the body, so the two legs don't start tangled
    lx = if right { lx.max(0.8) } else { lx.min(-0.8) };
    let leg = [lx, y + 1.0, axis[2] + zs * rr * phi.cos()];
    let tor = [torso[0] as f64, torso[1] as f64, torso[2] as f64];
    [(tor[0] + (leg[0] - tor[0]) * t) as f32, (tor[1] + (leg[1] - tor[1]) * t) as f32, (tor[2] + (leg[2] - tor[2]) * t) as f32]
}

/// Where a flat pattern point (body-frame x, y in cm) starts before draping: wrapped around an
/// ellipse in front of / behind the body (arc-length preserving). Also used to preview new pieces.
pub fn wrap_point(b: &Body, x: f64, y: f64, side: Side) -> V3 {
    {
        let s = if side == Side::Back { -1.0 } else { 1.0 };
        let yy = y.clamp(b.y0 + 2.0, b.y.bust);
        let (rx, rz, cz) = b.torso_at(if y < b.y0 { b.y.hip as f32 } else { yy as f32 });
        let (rx, rz, cz) = (rx as f64, rz as f64, cz as f64);
        let wx = if y < b.y.crotch { b.hip_e[0] } else { rx.max(b.bust_e[0] * 0.9) } + 7.0;
        let dz = rz + 7.0;
        let ax = x.abs();
        let (phi_max, steps) = (1.0f64, 48);
        let (mut acc, mut px, mut pz, mut done) = (0.0, 0.0, dz, false);
        for k in 1..=steps {
            let ph = phi_max * k as f64 / steps as f64;
            let (nx, nz) = (wx * ph.sin(), dz * ph.cos());
            let dl = (nx - px).hypot(nz - pz);
            if acc + dl >= ax {
                let t = (ax - acc) / dl;
                px = lerp(px, nx, t);
                pz = lerp(pz, nz, t);
                done = true;
                break;
            }
            acc += dl;
            px = nx;
            pz = nz;
        }
        if !done {
            px += ax - acc;
        }
        [(x.signum() * px) as f32, (y + 1.5) as f32, (cz + s * pz) as f32]
    }
}

impl Cloth {
    /// Stretch + bending constraints from the current topology (handles welded meshes).
    fn rebuild_constraints(&mut self) {
        // per-triangle 2D rest geometry comes from each piece's pattern coordinates
        let mut edges: HashMap<(u32, u32), (f32, u32, Vec<(u32, [f32; 2], [f32; 2], [f32; 2])>)> = HashMap::new();
        for rp in &self.topo.pieces {
            for t in &rp.tris {
                let g = [rp.map[t[0] as usize], rp.map[t[1] as usize], rp.map[t[2] as usize]];
                if g[0] == g[1] || g[1] == g[2] || g[0] == g[2] {
                    continue;
                }
                let uv = [rp.uv[t[0] as usize], rp.uv[t[1] as usize], rp.uv[t[2] as usize]];
                for e in 0..3 {
                    let (a, b, o) = (e, (e + 1) % 3, (e + 2) % 3);
                    let (ga, gb) = (g[a], g[b]);
                    let key = if ga < gb { (ga, gb) } else { (gb, ga) };
                    let (ua, ub) = if ga < gb { (uv[a], uv[b]) } else { (uv[b], uv[a]) };
                    let l = ((ua[0] - ub[0]).powi(2) + (ua[1] - ub[1]).powi(2)).sqrt();
                    let ent = edges.entry(key).or_insert((0.0, 0, Vec::new()));
                    ent.0 += l;
                    ent.1 += 1;
                    ent.2.push((g[o], ua, ub, uv[o]));
                }
            }
        }
        self.stretch.clear();
        self.bend.clear();
        let mut keys: Vec<_> = edges.keys().copied().collect();
        keys.sort_unstable();
        for key in keys {
            let (sum, cnt, opp) = &edges[&key];
            self.stretch.push(Con { i: key.0, j: key.1, rest: sum / *cnt as f32 });
            if opp.len() == 2 && opp[0].0 != opp[1].0 {
                // unfold both triangles flat across the shared edge
                let place = |ua: [f32; 2], ub: [f32; 2], uo: [f32; 2]| -> (f32, f32) {
                    let ex = [ub[0] - ua[0], ub[1] - ua[1]];
                    let el = (ex[0] * ex[0] + ex[1] * ex[1]).sqrt().max(1e-6);
                    let d = [uo[0] - ua[0], uo[1] - ua[1]];
                    ((d[0] * ex[0] + d[1] * ex[1]) / el, ((d[0] * ex[1] - d[1] * ex[0]) / el).abs())
                };
                let (x1, y1) = place(opp[0].1, opp[0].2, opp[0].3);
                let (x2, y2) = place(opp[1].1, opp[1].2, opp[1].3);
                let rest = ((x1 - x2).powi(2) + (y1 + y2).powi(2)).sqrt();
                self.bend.push(Con { i: opp[0].0, j: opp[1].0, rest });
            }
        }
    }

    /// Merge sewn particle pairs into single particles and rebuild constraints across seams.
    pub fn weld(&mut self) {
        if self.welded {
            return;
        }
        let n = self.n();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(p: &mut [u32], mut x: u32) -> u32 {
            while p[x as usize] != x {
                p[x as usize] = p[p[x as usize] as usize];
                x = p[x as usize];
            }
            x
        }
        for c in &self.sew {
            let (a, b) = (find(&mut parent, c.i), find(&mut parent, c.j));
            if a != b {
                parent[a.max(b) as usize] = a.min(b);
            }
        }
        let mut new_index = vec![u32::MAX; n];
        let mut roots = Vec::new();
        for i in 0..n as u32 {
            let r = find(&mut parent, i);
            if new_index[r as usize] == u32::MAX {
                new_index[r as usize] = roots.len() as u32;
                roots.push(r);
            }
            new_index[i as usize] = new_index[r as usize];
        }
        let m = roots.len();
        let mut pos = vec![[0.0f32; 3]; m];
        let mut vel = vec![[0.0f32; 3]; m];
        let mut mass = vec![0.0f32; m];
        let mut cnt = vec![0u32; m];
        let mut pid = vec![0u16; m];
        for i in 0..n {
            let k = new_index[i] as usize;
            pos[k] = add3(pos[k], self.pos[i]);
            vel[k] = add3(vel[k], self.vel[i]);
            mass[k] += self.mass[i];
            if cnt[k] == 0 {
                pid[k] = self.pid[i];
            }
            cnt[k] += 1;
        }
        let mut merged = vec![false; m];
        for k in 0..m {
            let c = cnt[k] as f32;
            pos[k] = scale3(pos[k], 1.0 / c);
            vel[k] = scale3(vel[k], 1.0 / c);
            merged[k] = cnt[k] > 1;
        }
        let old = self.topo.clone();
        let pieces: Vec<RenderPiece> = old
            .pieces
            .iter()
            .map(|rp| RenderPiece { map: rp.map.iter().map(|&g| new_index[g as usize]).collect(), ..rp.clone() })
            .collect();
        let tris: Vec<[u32; 3]> = old
            .tris
            .iter()
            .map(|t| [new_index[t[0] as usize], new_index[t[1] as usize], new_index[t[2] as usize]])
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .collect();
        // particles on or next to a seam skip self-collision with the other piece
        let mut no_self = merged.clone();
        for t in &tris {
            if t.iter().any(|&v| merged[v as usize]) {
                for &v in t {
                    no_self[v as usize] = true;
                }
            }
        }
        self.pos = pos;
        self.prev = self.pos.clone();
        self.vel = vel;
        self.w = mass.iter().map(|m| 1.0 / m).collect();
        self.mass = mass;
        self.pid = pid;
        self.no_self = no_self;
        self.contact = vec![false; m];
        self.topo = Arc::new(Topology { version: next_version(), n: m, pieces, tris });
        self.sew.clear();
        self.struts = self.struts.iter().map(|c| Con { i: new_index[c.i as usize], j: new_index[c.j as usize], rest: c.rest }).filter(|c| c.i != c.j).collect();
        self.rebuild_constraints();
        let tsize = (2 * m.max(16)).next_power_of_two();
        self.h_start = vec![0; tsize + 1];
        self.h_ent = vec![0; m];
        self.h_key = vec![0; m];
        if let Some((g, p)) = self.grab {
            self.grab = Some((new_index.get(g).copied().unwrap_or(0) as usize, p));
        }
        self.welded = true;
    }

    fn solve(pos: &mut [V3], w: &[f32], cons: &[Con], alpha: f32, rest_scale: f32) {
        for c in cons {
            let (i, j) = (c.i as usize, c.j as usize);
            let (wi, wj) = (w[i], w[j]);
            let ws = wi + wj;
            if ws == 0.0 {
                continue;
            }
            let d = sub3(pos[j], pos[i]);
            let l = len3(d);
            if l < 1e-7 {
                continue;
            }
            let s = (l - c.rest * rest_scale) / (l * (ws + alpha));
            pos[i] = add3(pos[i], scale3(d, wi * s));
            pos[j] = sub3(pos[j], scale3(d, wj * s));
        }
    }

    fn collide(&mut self) {
        let b = &self.body;
        let (ymin, ymax) = (b.y0 as f32, b.y1 as f32);
        for i in 0..self.pos.len() {
            let [mut x, mut y, mut z] = self.pos[i];
            let mut hit = false;
            if y > ymin && y < ymax {
                let r = b.torso_r(x, y, z, THICK);
                if r < 1.0 && r > 1e-5 {
                    let (rx, rz, cz) = b.torso_at(y);
                    let (ax, az) = (rx + THICK, rz + THICK);
                    let gx = x / (ax * ax * r);
                    let gz = (z - cz) / (az * az * r);
                    let gy = (b.torso_r(x, y + 0.4, z, THICK) - b.torso_r(x, y - 0.4, z, THICK)) / 0.8;
                    let g2 = gx * gx + gy * gy + gz * gz;
                    if g2 > 1e-12 {
                        let s = (1.0 - r) / g2;
                        x += gx * s;
                        y += gy * s;
                        z += gz * s;
                        let r2 = b.torso_r(x, y, z, THICK);
                        if r2 < 1.0 && r2 > 1e-5 {
                            let (_, _, cz2) = b.torso_at(y);
                            x /= r2;
                            z = cz2 + (z - cz2) / r2;
                        }
                        hit = true;
                    }
                }
            }
            for c in &b.caps {
                if matches!(c.part, crate::body::Part::Head) {
                    // the head is an ellipsoid-ish capsule: collide in its unscaled space
                    let sc = crate::body::HEAD_SCALE;
                    let mid = scale3(add3(c.a, c.b), 0.5);
                    let u = [mid[0] + (x - mid[0]) / sc[0], mid[1] + (y - mid[1]) / sc[1], mid[2] + (z - mid[2]) / sc[2]];
                    let ab = sub3(c.b, c.a);
                    let l2 = dot3(ab, ab);
                    let tt = if l2 > 0.0 { (dot3(sub3(u, c.a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    let q = add3(c.a, scale3(ab, tt));
                    // the skin gap measured along the squashed axes: divide by the smallest scale
                    let r = c.ra + (c.rb - c.ra) * tt + THICK / sc[0];
                    let d = sub3(u, q);
                    let d2 = dot3(d, d);
                    if d2 < r * r {
                        let dl = d2.sqrt().max(1e-5);
                        let p = add3(q, scale3(d, r / dl));
                        x = mid[0] + (p[0] - mid[0]) * sc[0];
                        y = mid[1] + (p[1] - mid[1]) * sc[1];
                        z = mid[2] + (p[2] - mid[2]) * sc[2];
                        hit = true;
                    }
                    continue;
                }
                if x < c.lo[0] || x > c.hi[0] || y < c.lo[1] || y > c.hi[1] || z < c.lo[2] || z > c.hi[2] {
                    continue;
                }
                let ab = sub3(c.b, c.a);
                let l2 = dot3(ab, ab);
                let tt = if l2 > 0.0 { (dot3(sub3([x, y, z], c.a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let q = add3(c.a, scale3(ab, tt));
                let r = c.ra + (c.rb - c.ra) * tt + THICK;
                let d = sub3([x, y, z], q);
                let d2 = dot3(d, d);
                if d2 < r * r {
                    let dl = d2.sqrt().max(1e-5);
                    let p = add3(q, scale3(d, r / dl));
                    x = p[0];
                    y = p[1];
                    z = p[2];
                    hit = true;
                }
            }
            if y < 0.4 {
                y = 0.4;
                hit = true;
            }
            self.pos[i] = [x, y, z];
            self.contact[i] = hit;
        }
    }

    fn self_collide(&mut self) {
        let n = self.pos.len();
        if n == 0 {
            return;
        }
        let r = self.self_r;
        let inv = 1.0 / r;
        let tsize = self.h_start.len() - 1;
        let mask = (tsize - 1) as u32;
        let hash = |ix: i32, iy: i32, iz: i32| -> u32 {
            ((ix as u32).wrapping_mul(92837111) ^ (iy as u32).wrapping_mul(689287499) ^ (iz as u32).wrapping_mul(283923481)) & mask
        };
        let cell = |p: V3| ((p[0] * inv).floor() as i32, (p[1] * inv).floor() as i32, (p[2] * inv).floor() as i32);
        self.h_start.iter_mut().for_each(|v| *v = 0);
        for i in 0..n {
            let (a, b, c) = cell(self.pos[i]);
            let k = hash(a, b, c);
            self.h_key[i] = k;
            self.h_start[k as usize] += 1;
        }
        let mut acc = 0u32;
        for k in 0..tsize {
            let c = self.h_start[k];
            self.h_start[k] = acc;
            acc += c;
        }
        self.h_start[tsize] = acc;
        // fill using h_start as cursor, then restore
        for i in 0..n {
            let k = self.h_key[i] as usize;
            let slot = self.h_start[k];
            self.h_ent[slot as usize] = i as u32;
            self.h_start[k] += 1;
        }
        for k in (1..=tsize).rev() {
            self.h_start[k] = self.h_start[k - 1];
        }
        self.h_start[0] = 0;
        let r2 = r * r;
        for i in 0..n {
            let (cx, cy, cz) = cell(self.pos[i]);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let k = hash(cx + dx, cy + dy, cz + dz) as usize;
                        for e in self.h_start[k]..self.h_start[k + 1] {
                            let j = self.h_ent[e as usize] as usize;
                            if j <= i || self.pid[j] == self.pid[i] || (self.no_self[i] && self.no_self[j]) {
                                continue;
                            }
                            let d = sub3(self.pos[j], self.pos[i]);
                            let d2 = dot3(d, d);
                            if d2 >= r2 || d2 < 1e-10 {
                                continue;
                            }
                            let (wi, wj) = (self.w[i], self.w[j]);
                            let ws = wi + wj;
                            if ws == 0.0 {
                                continue;
                            }
                            let dl = d2.sqrt();
                            let s = (r - dl) / dl / ws;
                            self.pos[i] = sub3(self.pos[i], scale3(d, s * wi));
                            self.pos[j] = add3(self.pos[j], scale3(d, s * wj));
                        }
                    }
                }
            }
        }
    }

    /// Swap the collision body (posed or moving mannequin), keeping the garment as it is.
    pub fn set_body(&mut self, body: Body) {
        if body.caps.len() == self.body.caps.len() && self.caps_from.is_none() {
            self.caps_from = Some(std::mem::take(&mut self.body.caps));
        }
        self.body = body;
        self.dress_to = None;
    }

    /// The pose part way through dressing (u = 0: arms raised, 1: the target pose).
    fn dress_pose(target: &crate::body::Measurements, u: f64) -> crate::body::Measurements {
        let mut m = *target;
        let l = |a: f64, b: f64| a + (b - a) * u;
        m.arm_angle = l(DRESS_ANGLE.max(target.arm_angle), target.arm_angle);
        m.leg_spread = l(DRESS_SPREAD.max(target.leg_spread), target.leg_spread);
        m.stride = l(0.0, target.stride);
        m.elbow_bend = l(0.0, target.elbow_bend);
        m.arm_swing = l(0.0, target.arm_swing);
        m
    }

    /// Lower the arms into the target pose once the seams are sewn and welded.
    fn advance_dressing(&mut self) {
        let Some(target) = self.dress_to else { return };
        let begin = self.sew_t + 0.8;
        if self.t < begin || !self.welded {
            return;
        }
        let u = ((self.t - begin) / 1.8).clamp(0.0, 1.0) as f64;
        let u = u * u * (3.0 - 2.0 * u);
        if u >= 1.0 {
            self.body = Body::new(target);
            self.dress_to = None;
        } else {
            self.body = Body::new(Self::dress_pose(&target, u));
        }
    }

    pub fn step(&mut self, dt: f32) {
        let n = self.n();
        if n == 0 {
            return;
        }
        self.advance_dressing();
        let ns = self.substeps;
        let h = dt / ns as f32;
        let a_s = self.fp.c_stretch / (h * h);
        let a_b = self.fp.c_bend / (h * h);
        let a_q = 1e-7 / (h * h);
        let fr = self.fp.friction;
        let sweep = self.caps_from.take().map(|from| (from, self.body.caps.clone()));
        for s in 0..ns {
            if let Some((from, to)) = &sweep {
                let u = (s + 1) as f32 / ns as f32;
                for (k, c) in self.body.caps.iter_mut().enumerate() {
                    *c = from[k].lerp(&to[k], u);
                }
            }
            self.t += h;
            let sew_f = (self.t / self.sew_t).min(1.0);
            let ramp = ((self.t - 0.55 * self.sew_t) / (0.7 * self.sew_t)).clamp(0.0, 1.0);
            let gy = -981.0 * ramp * h;
            let damp = (-(if sew_f < 1.0 { 7.0 } else { 1.2 }) * h).exp();
            for i in 0..n {
                self.prev[i] = self.pos[i];
                if self.w[i] == 0.0 {
                    continue;
                }
                let v = &mut self.vel[i];
                v[0] *= damp;
                v[1] = (v[1] + gy) * damp;
                v[2] *= damp;
                self.pos[i] = add3(self.pos[i], scale3(*v, h));
            }
            if let Some((g, p)) = self.grab {
                if g < n {
                    self.pos[g] = p;
                }
            }
            for _ in 0..self.iterations {
                Self::solve(&mut self.pos, &self.w, &self.stretch, a_s, 1.0);
            }
            Self::solve(&mut self.pos, &self.w, &self.bend, a_b, 1.0);
            if !self.struts.is_empty() {
                Self::solve(&mut self.pos, &self.w, &self.struts, a_s * 20.0, 1.0);
            }
            if !self.sew.is_empty() {
                let alpha = if sew_f < 1.0 { a_q * 50.0 } else { a_q };
                Self::solve(&mut self.pos, &self.w, &self.sew, alpha, (1.0 - sew_f).max(0.0));
            }
            if s % 3 == 0 {
                self.self_collide();
            }
            self.collide();
            if let Some((g, p)) = self.grab {
                if g < n {
                    self.pos[g] = p;
                }
            }
            let ih = 1.0 / h;
            let kf = 1.0 - fr * 0.28;
            const VMAX: f32 = 600.0;
            for i in 0..n {
                let mut v = scale3(sub3(self.pos[i], self.prev[i]), ih);
                if self.contact[i] {
                    v = scale3(v, kf);
                }
                let sp = len3(v);
                if sp > VMAX {
                    v = scale3(v, VMAX / sp);
                }
                self.vel[i] = v;
            }
        }
        // weld once the seams have closed
        if !self.welded {
            self.max_gap = self.sew.iter().map(|c| len3(sub3(self.pos[c.i as usize], self.pos[c.j as usize]))).fold(0.0, f32::max);
            if self.t >= self.sew_t && (self.max_gap < 0.6 || self.t > self.sew_t + 0.8) {
                self.weld();
            }
        }
        let n = self.n();
        self.speed = self.vel.iter().map(|v| v[0].abs() + v[1].abs() + v[2].abs()).sum::<f32>() / n.max(1) as f32;
    }

    /// Smooth per-particle normals over the welded mesh.
    pub fn normals(&self) -> Vec<V3> {
        crate::body::vertex_normals(&self.pos, &self.topo.tris)
    }

    /// Per-particle maximum edge stretch (current / rest − 1) and summary stats.
    pub fn strain(&self) -> (Vec<f32>, StrainStats) {
        let mut st = vec![-1.0f32; self.n()];
        for c in &self.stretch {
            let e = len3(sub3(self.pos[c.j as usize], self.pos[c.i as usize])) / c.rest - 1.0;
            for k in [c.i as usize, c.j as usize] {
                if e > st[k] {
                    st[k] = e;
                }
            }
        }
        let mut v: Vec<f32> = st.iter().copied().filter(|&x| x > -1.0).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let stats = if v.is_empty() {
            StrainStats::default()
        } else {
            StrainStats {
                p95: v[(v.len() as f32 * 0.95) as usize],
                peak: *v.last().unwrap(),
                tight: v.iter().filter(|&&x| x > 0.05).count() as f32 / v.len() as f32,
            }
        };
        (st, stats)
    }
}

/// Closest ray hit on a triangle mesh: (particle nearest to the hit, hit point).
pub fn pick(pos: &[V3], tris: &[[u32; 3]], origin: V3, dir: V3) -> Option<(usize, V3)> {
    let mut best: Option<(f32, usize, V3)> = None;
    for t in tris {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let e1 = sub3(b, a);
        let e2 = sub3(c, a);
        let p = cross3(dir, e2);
        let det = dot3(e1, p);
        if det.abs() < 1e-9 {
            continue;
        }
        let inv = 1.0 / det;
        let s = sub3(origin, a);
        let u = dot3(s, p) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross3(s, e1);
        let v = dot3(dir, q) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let tt = dot3(e2, q) * inv;
        if tt > 0.0 && best.map_or(true, |b| tt < b.0) {
            let hit = add3(origin, scale3(dir, tt));
            let k = *t.iter().min_by(|&&x, &&y| len3(sub3(pos[x as usize], hit)).partial_cmp(&len3(sub3(pos[y as usize], hit))).unwrap()).unwrap();
            best = Some((tt, k as usize, hit));
        }
    }
    best.map(|(_, k, h)| (k, h))
}

//! Hats: a beanie (six gores and a cuff) and a bucket hat (six gores and a sloping brim),
//! drafted to the head. The head is a capsule drawn and collided scaled by `HEAD_SCALE`; a hat's
//! crown follows its curve from a brim line up to the top (`Wrap::Crown`), a brim spreads out
//! from that line (`Wrap::Brim`).

use crate::body::{Body, HEAD_SCALE};
use crate::draft::DraftParams;
use crate::garments::{ei, pack, symmetric};
use crate::pattern::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How far outside the head a hat starts before draping (cm, before scaling).
pub const HAT_GAP: f64 = 1.2;

/// The head's outline from the bottom up, for a capsule of radius `r` (unscaled): points
/// (radius, height above the middle, arc length so far). Arc length is measured on the scaled
/// head (sideways by the mean of the x and z scales), i.e. as cloth lies on it.
pub fn head_profile(r: f64) -> Vec<[f64; 3]> {
    let half = 1.5;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let n = 48;
    for k in 0..=n {
        let t = -FRAC_PI_2 + k as f64 / n as f64 * FRAC_PI_2;
        pts.push((r * t.cos(), -half + r * t.sin()));
    }
    for k in 0..=n {
        let t = k as f64 / n as f64 * FRAC_PI_2;
        pts.push((r * t.cos(), half + r * t.sin()));
    }
    let (ms, sy) = ((HEAD_SCALE[0] + HEAD_SCALE[2]) as f64 / 2.0, HEAD_SCALE[1] as f64);
    let mut out = Vec::with_capacity(pts.len());
    let mut s = 0.0;
    for (i, &(rho, h)) in pts.iter().enumerate() {
        if i > 0 {
            let (pr, ph) = pts[i - 1];
            s += ((rho - pr) * ms).hypot((h - ph) * sy);
        }
        out.push([rho, h, s]);
    }
    out
}

/// Radius and height (unscaled) at arc length `s` up the profile.
pub fn at_arc(prof: &[[f64; 3]], s: f64) -> (f64, f64) {
    let s = s.clamp(0.0, prof.last().map_or(0.0, |p| p[2]));
    for w in prof.windows(2) {
        if s <= w[1][2] {
            let u = if w[1][2] > w[0][2] { (s - w[0][2]) / (w[1][2] - w[0][2]) } else { 0.0 };
            return (w[0][0] + (w[1][0] - w[0][0]) * u, w[0][1] + (w[1][1] - w[0][1]) * u);
        }
    }
    let p = prof.last().copied().unwrap_or([0.0; 3]);
    (p[0], p[1])
}

/// Arc length up the profile where the (scaled, as drawn) height above the head's middle is `hw`.
pub fn arc_at_height(prof: &[[f64; 3]], hw: f64) -> f64 {
    let h = hw / HEAD_SCALE[1] as f64;
    for w in prof.windows(2) {
        if h <= w[1][1] {
            let u = if w[1][1] > w[0][1] { ((h - w[0][1]) / (w[1][1] - w[0][1])).clamp(0.0, 1.0) } else { 0.0 };
            return w[0][2] + (w[1][2] - w[0][2]) * u;
        }
    }
    prof.last().map_or(0.0, |p| p[2])
}

/// Round the scaled head at radius `rho` (an ellipse; Ramanujan's perimeter).
fn girth(rho: f64) -> f64 {
    let (a, b) = (HEAD_SCALE[0] as f64 * rho, HEAD_SCALE[2] as f64 * rho);
    PI * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).sqrt())
}

fn head_r(b: &Body) -> f64 {
    b.caps.iter().find(|c| matches!(c.part, crate::body::Part::Head)).map_or(0.057 * b.h, |c| c.ra as f64)
}

/// Six gores from a brim line at height `hb` (cm above the head's middle, as drawn) to the top:
/// sized `fit` cm out from the head (snug knit: small; woven: more); each a lune `girth / 6` wide at the bottom, narrowing as the head does. Edges: "Brim",
/// "Crown a/b/c R|L" up the sides, "Top R|L" (a small opening at the very top).
fn gores(b: &Body, ids: &[u32], garment: &str, hb: f64, ease: f64, fit: f64, drops: &[f64], rot0: f64) -> Vec<Piece> {
    let r = head_r(b);
    let prof = head_profile(r + fit);
    let s0 = arc_at_height(&prof, hb);
    let total = prof.last().unwrap()[2];
    let (rho0, _) = at_arc(&prof, s0);
    let base = girth(rho0) + ease;
    let k = base / girth(rho0);
    let n = ids.len() as f64;
    // half width at a height y above the brim
    let hw = |y: f64| {
        let (rho, _) = at_arc(&prof, s0 + y);
        girth(rho) * k / n / 2.0
    };
    // stop where the gore is 0.6 cm wide each side: a small opening at the top
    let mut top = total - s0;
    while top > 1.0 && hw(top) < 0.6 {
        top -= 0.1;
    }
    let pt = |y: f64| [hw(y), y];
    let ctrl = |y0: f64, y1: f64| {
        let (a, c, m) = (pt(y0), pt(y1), pt((y0 + y1) / 2.0));
        Some([2.0 * m[0] - (a[0] + c[0]) / 2.0, 2.0 * m[1] - (a[1] + c[1]) / 2.0])
    };
    let (ya, yb) = (top * 0.35, top * 0.7);
    // where the hat sits round the head when draped (the simulation's own radius)
    let sim = head_profile(r + HAT_GAP);
    let s_sim = arc_at_height(&sim, hb);
    ids.iter()
        .enumerate()
        .map(|(i, &id)| {
            let side = if i <= 1 || i + 1 == ids.len() { Side::Front } else { Side::Back };
            let drop = drops.get(i).copied().unwrap_or(0.0);
            let mut half = vec![[0.0, top], [hw(top), top], pt(yb), pt(ya), pt(0.0)];
            let mut edges = vec![(None, "Top"), (ctrl(yb, top), "Crown c"), (ctrl(ya, yb), "Crown b"), (ctrl(0.0, ya), "Crown a")];
            // a gore that carries on down below the brim line (a hood's sides and back)
            if drop > 0.0 {
                half.push(pt(-drop));
                edges.push((ctrl(-drop, 0.0), "Lower"));
            }
            let mut p = symmetric(id, &format!("Crown {}", i + 1), garment, side, &half, &edges, Some((None, if drop > 0.0 { "Hem" } else { "Brim" })));
            p.wrap = Wrap::Crown;
            // its bottom edge sits round the head this much lower
            let (rs, hs) = at_arc(&sim, s_sim - drop);
            let mean = rs * (HEAD_SCALE[0] + HEAD_SCALE[2]) as f64 / 2.0;
            p.place = [(TAU * i as f64 / n + rot0) * mean, if drop > 0.0 { hs * HEAD_SCALE[1] as f64 } else { hb }];
            p.sym = [true, false];
            p
        })
        .collect()
}

/// Sew each gore's right side to the next one's left side, all the way round.
fn sew_gores(pat: &mut Pattern, g: &[Piece], seams: &mut Vec<Seam>) {
    for i in 0..g.len() {
        let (a, b) = (&g[i], &g[(i + 1) % g.len()]);
        for e in ["Crown a", "Crown b", "Crown c"] {
            let id = pat.new_id();
            seams.push(Seam { id, a: (a.id, ei(a, &format!("{e} R"))), b: (b.id, ei(b, &format!("{e} L"))) });
        }
    }
}

fn sew(pat: &mut Pattern, seams: &mut Vec<Seam>, a: (&Piece, &str), b: (&Piece, &str)) {
    let id = pat.new_id();
    seams.push(Seam { id, a: (a.0.id, ei(a.0, a.1)), b: (b.0.id, ei(b.0, b.1)) });
}

/// A beanie: six gores and a cuff round the bottom.
pub(crate) fn beanie(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "beanie";
    let ids: Vec<u32> = (0..7).map(|_| pat.new_id()).collect();
    let cuff_h = 6.0 + prm.length.max(-4.0);
    let hb = 2.0;
    let gs = gores(b, &ids[..6], g, hb, prm.ease, 0.5, &[], 0.0);
    // the cuff: as long as the gores' bottoms, its top split to meet each one
    let r = head_r(b);
    let prof = head_profile(r + HAT_GAP);
    let s0 = arc_at_height(&prof, hb);
    let (_, hc) = at_arc(&prof, s0 - cuff_h);
    let segs: Vec<f64> = gs.iter().map(|p| p.edge_len(ei(p, "Brim"))).collect();
    let len: f64 = segs.iter().sum();
    // clockwise like every piece: the top left to right (one segment per gore), down, back
    let mut corners = vec![[-len / 2.0, cuff_h]];
    let mut names = Vec::new();
    let mut x = -len / 2.0;
    for (j, sg) in segs.iter().enumerate() {
        x += sg;
        corners.push([x, cuff_h]);
        names.push(format!("Top {}", j + 1));
    }
    corners.push([len / 2.0, 0.0]);
    corners.push([-len / 2.0, 0.0]);
    names.extend(["End R".to_string(), "Bottom".to_string(), "End L".to_string()]);
    let n = corners.len();
    let mut cuff = Piece::new(ids[6], "Cuff", g, Side::Front, corners, vec![None; n]);
    cuff.edge_names = names;
    cuff.wrap = Wrap::Crown;
    // turned so its seams line up with the gores' (between them, not across one)
    let mean = at_arc(&prof, s0).0 * (HEAD_SCALE[0] + HEAD_SCALE[2]) as f64 / 2.0;
    cuff.place = [TAU / 12.0 * mean, hc * HEAD_SCALE[1] as f64];
    let mut seams = Vec::new();
    sew_gores(pat, &gs, &mut seams);
    // cuff segment j (left to right, from the back left round the front) meets gore (j + 4) % 6
    for j in 0..6 {
        let gi = (j + 4) % 6;
        sew(pat, &mut seams, (&cuff, &format!("Top {}", j + 1)), (&gs[gi], "Brim"));
    }
    sew(pat, &mut seams, (&cuff, "End R"), (&cuff, "End L"));
    let mut pieces = gs;
    pieces.push(cuff);
    pack(&mut pieces, 70.0);
    (pieces, seams)
}

/// Half a ring (front: below the origin), inner radius `ri`, outer `ro`, in three 60° steps.
/// Edges: "Head 1..3" round the inside, "End R", "Edge 3..1" round the outside, "End L".
fn half_ring(id: u32, name: &str, garment: &str, side: Side, ri: f64, ro: f64) -> Piece {
    let at = |r: f64, th: f64| [r * th.sin(), -r * th.cos()];
    let step = PI / 3.0;
    let ang = |j: usize| -FRAC_PI_2 + j as f64 * step;
    let ctrl = |r: f64, a: f64, b: f64| {
        let m = (a + b) / 2.0;
        Some(at(r / ((b - a) / 2.0).cos(), m))
    };
    let mut corners = Vec::new();
    let mut ctrls = Vec::new();
    let mut names = Vec::new();
    for j in 0..3 {
        corners.push(at(ri, ang(j)));
        ctrls.push(ctrl(ri, ang(j), ang(j + 1)));
        names.push(format!("Head {}", j + 1));
    }
    corners.push(at(ri, ang(3)));
    ctrls.push(None);
    names.push("End R".to_string());
    for j in (1..=3).rev() {
        corners.push(at(ro, ang(j)));
        ctrls.push(ctrl(ro, ang(j - 1), ang(j)));
        names.push(format!("Edge {j}"));
    }
    corners.push(at(ro, ang(0)));
    ctrls.push(None);
    names.push("End L".to_string());
    let mut p = Piece::new(id, name, garment, side, corners, ctrls);
    p.edge_names = names;
    p.wrap = Wrap::Brim;
    p.sym = [true, false];
    p
}

/// A bucket hat: six gores and a brim in two halves, sloping down all round.
pub(crate) fn bucket_hat(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "bucket hat";
    let ids: Vec<u32> = (0..8).map(|_| pat.new_id()).collect();
    let hb = 0.5;
    let gs = gores(b, &ids[..6], g, hb, prm.ease, 1.0, &[], 0.0);
    let c: f64 = gs.iter().map(|p| p.edge_len(ei(p, "Brim"))).sum();
    let ri = c / TAU;
    let brim_w = 6.5 + prm.length.max(-4.0);
    let mut bf = half_ring(ids[6], "Brim front", g, Side::Front, ri, ri + brim_w);
    let mut bk = half_ring(ids[7], "Brim back", g, Side::Back, ri, ri + brim_w);
    bf.place = [0.0, hb];
    bk.place = [0.0, hb];
    let mut seams = Vec::new();
    sew_gores(pat, &gs, &mut seams);
    // front: -90..90° meets gores 6, 1, 2 (at -60, 0, 60°); back: 90..270° meets 3, 4, 5
    for (j, gi) in [5usize, 0, 1].into_iter().enumerate() {
        sew(pat, &mut seams, (&bf, &format!("Head {}", j + 1)), (&gs[gi], "Brim"));
    }
    for (j, gi) in [2usize, 3, 4].into_iter().enumerate() {
        sew(pat, &mut seams, (&bk, &format!("Head {}", j + 1)), (&gs[gi], "Brim"));
    }
    sew(pat, &mut seams, (&bf, "End R"), (&bk, "End L"));
    sew(pat, &mut seams, (&bf, "End L"), (&bk, "End R"));
    let mut pieces = gs;
    pieces.push(bf);
    pieces.push(bk);
    pack(&mut pieces, 90.0);
    (pieces, seams)
}

/// A snug hood with two small rounded ears: six gores over the head, the five at the sides and
/// back carrying on down to the jaw and nape, leaving the face open; each ear is two rounded
/// pieces sewn together and into the seam over the side of the head.
pub(crate) fn ear_hood(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "ear hood";
    let ids: Vec<u32> = (0..10).map(|_| pat.new_id()).collect();
    let hb = 2.5;
    let r = head_r(b);
    // down to the jaw at the sides and back (the front gore stops at the forehead)
    let fitp = head_profile(r + 1.0);
    let drop = arc_at_height(&fitp, hb) - arc_at_height(&fitp, -8.5 + prm.length);
    // turned so a seam runs up the middle of the forehead: the two front gores stop at the
    // forehead and the face opening is as wide as both
    let gs = gores(b, &ids[..6], g, hb, prm.ease, 1.0, &[0.0, drop, drop, drop, drop, 0.0], PI / 6.0);
    let mut seams = Vec::new();
    for i in 0..6 {
        let (a, c) = (&gs[i], &gs[(i + 1) % 6]);
        for e in ["Crown a", "Crown b", "Crown c"] {
            sew(pat, &mut seams, (a, &format!("{e} R")), (c, &format!("{e} L")));
        }
        // below the forehead the side and back gores meet; beside the front ones they're the face edge
        if (1..=3).contains(&i) {
            sew(pat, &mut seams, (a, "Lower R"), (c, "Lower L"));
        }
    }
    // ears: up near the top, on the seams a little forward of each side (between gores 1|2 and
    // 5|6, at 60° either side of the front); two rounded pieces each, the base of both sewn into the top part of that seam
    let mut pieces = gs;
    let sim = head_profile(r + HAT_GAP);
    for (k, (ga, gb)) in [(0usize, 1usize), (4, 5)].into_iter().enumerate() {
        let lb = pieces[ga].edge_len(ei(&pieces[ga], "Crown b R"));
        let eh = (lb * 0.62).clamp(3.5, 5.5);
        let mut front = Piece::new(
            ids[6 + 2 * k],
            &format!("Ear {} front", if k == 0 { "right" } else { "left" }),
            g,
            Side::Front,
            vec![[0.0, 0.0], [0.0, lb], [eh, lb * 0.5]],
            vec![None, Some([eh * 0.95, lb * 1.08]), Some([eh * 0.95, -lb * 0.08])],
        );
        front.edge_names = vec!["Base".into(), "Round a".into(), "Round b".into()];
        front.wrap = Wrap::Ear;
        let mut back = crate::draft::mirrored(&front, ids[7 + 2 * k], &format!("Ear {} back", if k == 0 { "right" } else { "left" }));
        back.side = Side::Back;
        back.wrap = Wrap::Ear;
        // the base sits along the seam: at its azimuth, from where segment b starts
        let e = ei(&pieces[ga], "Crown b R");
        let ya = pieces[ga].corners[e][1].min(pieces[ga].corners[(e + 1) % pieces[ga].n()][1]);
        let s_b = arc_at_height(&sim, hb) + ya;
        let (rs, hs) = at_arc(&sim, s_b);
        let mean = rs * (HEAD_SCALE[0] + HEAD_SCALE[2]) as f64 / 2.0;
        let az = TAU * (ga as f64 + 0.5) / 6.0 + PI / 6.0;
        for e in [&mut front, &mut back] {
            e.place = [az * mean, hs * HEAD_SCALE[1] as f64];
        }
        sew(pat, &mut seams, (&front, "Round a"), (&back, "Round a"));
        sew(pat, &mut seams, (&front, "Round b"), (&back, "Round b"));
        sew(pat, &mut seams, (&front, "Base"), (&pieces[ga], "Crown b R"));
        sew(pat, &mut seams, (&back, "Base"), (&pieces[gb], "Crown b L"));
        pieces.push(front);
        pieces.push(back);
    }
    pack(&mut pieces, 80.0);
    (pieces, seams)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::Garment;

    #[test]
    fn hats_fit_the_head_and_stay_on_it() {
        let body = Body::new(crate::Measurements::default());
        for g in [Garment::Beanie, Garment::BucketHat, Garment::EarHood] {
            let mut pat = Pattern::default();
            crate::draft::apply_draft(&mut pat, g, &body, g.defaults(), false);
            let gores: Vec<&Piece> = pat.pieces.iter().filter(|p| p.name.starts_with("Crown")).collect();
            assert_eq!(gores.len(), 6, "{}", g.label());
            if g != Garment::EarHood {
                let round: f64 = gores.iter().map(|p| p.edge_len(ei(p, "Brim"))).sum();
                assert!(round > 50.0 && round < 66.0, "{}: {round:.1} cm round the head", g.label());
            }
            let mut c = crate::sim::Cloth::new(&pat, &body, &crate::fabric::presets()[1], 2.0);
            for _ in 0..300 {
                c.step(1.0 / 60.0);
            }
            assert!(c.welded, "{}", g.label());
            // it's on the head: everything above the shoulders, the top over the crown
            let top = c.pos.iter().fold(f32::NEG_INFINITY, |m, p| m.max(p[1])) as f64;
            let low = c.pos.iter().fold(f32::INFINITY, |m, p| m.min(p[1])) as f64;
            assert!(low > body.y.shoulder, "{}: hangs down to {low:.1}", g.label());
            assert!(top > body.y.head + 8.0, "{}: top at {top:.1} (head middle {:.1})", g.label(), body.y.head);
        }
    }
}

//! 2D geometry helpers used by patterns and meshing (units: centimetres).

pub type V2 = [f64; 2];
pub type V3 = [f32; 3];

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
#[inline]
pub fn lerp2(a: V2, b: V2, t: f64) -> V2 {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
}
#[inline]
pub fn dist(a: V2, b: V2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Point on a quadratic Bézier.
pub fn quad(a: V2, c: V2, b: V2, t: f64) -> V2 {
    let u = 1.0 - t;
    [
        u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0],
        u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1],
    ]
}

pub fn poly_len(pts: &[V2]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Resample an open polyline at (nearly) equal spacing; keeps both endpoints.
pub fn resample(pts: &[V2], spacing: f64) -> Vec<V2> {
    let mut cum = vec![0.0];
    for w in pts.windows(2) {
        let l = *cum.last().unwrap() + dist(w[0], w[1]);
        cum.push(l);
    }
    let total = *cum.last().unwrap();
    let n = ((total / spacing).round() as usize).max(1);
    let mut out = vec![pts[0]];
    let mut seg = 0;
    for k in 1..n {
        let d = total * k as f64 / n as f64;
        while seg < pts.len() - 2 && cum[seg + 1] < d {
            seg += 1;
        }
        let span = cum[seg + 1] - cum[seg];
        let t = if span > 0.0 { (d - cum[seg]) / span } else { 0.0 };
        out.push(lerp2(pts[seg], pts[seg + 1], t));
    }
    out.push(*pts.last().unwrap());
    out
}

pub fn point_in_poly(p: V2, poly: &[V2]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

pub fn seg_dist(p: V2, a: V2, b: V2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

/// Parameter (0..1) of the closest point on segment ab.
pub fn seg_param(p: V2, a: V2, b: V2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 }
}

/// Signed area (positive = counter-clockwise with y up).
pub fn poly_area(poly: &[V2]) -> f64 {
    let n = poly.len();
    let mut s = 0.0;
    let mut j = n - 1;
    for i in 0..n {
        s += poly[j][0] * poly[i][1] - poly[i][0] * poly[j][1];
        j = i;
    }
    s / 2.0
}

pub fn bbox(pts: &[V2]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

/// Ear-clipping triangulation of a simple polygon (for filled drawing). Returns index triples.
pub fn ear_clip(poly: &[V2]) -> Vec<[u32; 3]> {
    let n = poly.len();
    if n < 3 {
        return vec![];
    }
    let ccw = poly_area(poly) > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    if !ccw {
        idx.reverse();
    }
    let cross = |a: V2, b: V2, c: V2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let inside = |p: V2, a: V2, b: V2, c: V2| cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0;
    let mut out = Vec::with_capacity(n);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if cross(a, b, c) <= 1e-12 {
                continue;
            }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(poly[j], a, b, c)) {
                continue;
            }
            out.push([ia as u32, ib as u32, ic as u32]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            // degenerate: drop the flattest vertex
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    }
    out
}

/// Clip a polygon by a convex counter-clockwise polygon (Sutherland–Hodgman).
fn clip_convex(subject: &[V2], clip: &[V2]) -> Vec<V2> {
    let mut out = subject.to_vec();
    let m = clip.len();
    for i in 0..m {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % m]);
        let side = |p: V2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = std::mem::take(&mut out);
        let n = input.len();
        for k in 0..n {
            let (p, q) = (input[k], input[(k + 1) % n]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push(lerp2(p, q, t));
            }
        }
    }
    out
}

/// The overlap of two simple polygons, as convex pieces (each triangle of one clipped by each
/// triangle of the other). Exact, and fine for the few dozen points of an outline.
pub fn intersection_parts(a: &[V2], b: &[V2]) -> Vec<Vec<V2>> {
    let (ta, tb) = (ear_clip(a), ear_clip(b));
    let tri = |p: &[V2], t: &[u32; 3]| vec![p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
    let tbs: Vec<(Vec<V2>, [f64; 4])> = tb.iter().map(|t| {
        let v = tri(b, t);
        let bb = bbox(&v);
        (v, bb)
    }).collect();
    let mut out = Vec::new();
    for t in &ta {
        let u = tri(a, t);
        let bu = bbox(&u);
        for (v, bv) in &tbs {
            if bu[0] > bv[2] || bv[0] > bu[2] || bu[1] > bv[3] || bv[1] > bu[3] {
                continue;
            }
            let c = clip_convex(&u, v);
            if c.len() >= 3 && poly_area(&c).abs() > 1e-9 {
                out.push(c);
            }
        }
    }
    out
}

/// Area shared by two simple polygons.
pub fn overlap_area(a: &[V2], b: &[V2]) -> f64 {
    if a.iter().all(|q| point_in_poly(*q, b)) && !b.iter().any(|q| point_in_poly(*q, a)) {
        return poly_area(a).abs();
    }
    intersection_parts(a, b).iter().map(|p| poly_area(p).abs()).sum()
}

/// The runs of a closed ring that `keep` says to draw, as open polylines, split exactly where
/// the ring crosses in or out (found by bisection). The whole ring (closed) when all is kept.
pub fn ring_runs(ring: &[V2], keep: impl Fn(V2) -> bool) -> Vec<Vec<V2>> {
    let n = ring.len();
    if n < 2 {
        return vec![];
    }
    let ks: Vec<bool> = ring.iter().map(|q| keep(*q)).collect();
    if ks.iter().all(|&k| k) {
        let mut r = ring.to_vec();
        r.push(ring[0]);
        return vec![r];
    }
    let Some(start) = ks.iter().position(|&k| !k) else { return vec![] };
    let cross = |p: V2, q: V2, kp: bool| {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..14 {
            let m = (lo + hi) / 2.0;
            if keep(lerp2(p, q, m)) == kp {
                lo = m;
            } else {
                hi = m;
            }
        }
        lerp2(p, q, (lo + hi) / 2.0)
    };
    let mut out: Vec<Vec<V2>> = Vec::new();
    let mut cur: Vec<V2> = Vec::new();
    for s in 0..n {
        let i = (start + s) % n;
        let j = (i + 1) % n;
        let (p, q) = (ring[i], ring[j]);
        match (ks[i], ks[j]) {
            (true, true) => {
                if cur.is_empty() {
                    cur.push(p);
                }
                cur.push(q);
            }
            (true, false) => {
                if cur.is_empty() {
                    cur.push(p);
                }
                cur.push(cross(p, q, true));
                out.push(std::mem::take(&mut cur));
            }
            (false, true) => {
                cur = vec![cross(p, q, false), q];
            }
            (false, false) => {}
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

// ---------------- small 3D helpers ----------------
#[inline]
pub fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn scale3(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub fn dot3(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
#[inline]
pub fn len3(a: V3) -> f32 {
    dot3(a, a).sqrt()
}
#[inline]
pub fn norm3(a: V3) -> V3 {
    let l = len3(a);
    if l > 1e-12 {
        scale3(a, 1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn overlaps_and_runs() {
        use super::*;
        let sq = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        // an L-shape (concave) and a square straddling its notch
        let l = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [4.0, 4.0], [4.0, 10.0], [0.0, 10.0]];
        let h = vec![[2.0, 2.0], [8.0, 2.0], [8.0, 8.0], [2.0, 8.0]];
        assert!((overlap_area(&h, &sq) - 36.0).abs() < 1e-9);
        // h ∩ l = [2,8]x[2,4] + [2,4]x[4,8] = 12 + 8
        assert!((overlap_area(&h, &l) - 20.0).abs() < 1e-6, "{}", overlap_area(&h, &l));
        let off = vec![[8.0, 8.0], [14.0, 8.0], [14.0, 14.0], [8.0, 14.0]];
        assert!((overlap_area(&off, &sq) - 4.0).abs() < 1e-6);
        let runs = ring_runs(&off, |q| point_in_poly(q, &sq));
        assert_eq!(runs.len(), 1);
        let r = &runs[0];
        assert!((r[0][0] - 10.0).abs() < 1e-3 || (r[0][1] - 10.0).abs() < 1e-3);
    }

    use super::*;
    #[test]
    fn resample_keeps_ends() {
        let r = resample(&[[0.0, 0.0], [10.0, 0.0]], 2.5);
        assert_eq!(r.len(), 5);
        assert!((r[4][0] - 10.0).abs() < 1e-9);
    }
    #[test]
    fn earclip_concave() {
        let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
        let t = ear_clip(&l);
        assert_eq!(t.len(), 4);
        let area: f64 = t.iter().map(|t| poly_area(&[l[t[0] as usize], l[t[1] as usize], l[t[2] as usize]]).abs()).sum();
        assert!((area - 7.0).abs() < 1e-9);
    }
}

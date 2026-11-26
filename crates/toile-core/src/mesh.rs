//! Triangulating pattern pieces into simulation meshes.

use crate::geom::*;
use crate::pattern::Piece;
use std::collections::HashMap;

/// Bowyer–Watson Delaunay triangulation.
pub fn delaunay(pts: &[V2]) -> Vec<[u32; 3]> {
    let n = pts.len();
    if n < 3 {
        return vec![];
    }
    let b = bbox(pts);
    let dm = (b[2] - b[0]).max(b[3] - b[1]) * 20.0;
    let (mx, my) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let mut p: Vec<V2> = pts.to_vec();
    p.extend_from_slice(&[[mx - dm, my - dm], [mx, my + dm], [mx + dm, my - dm]]);
    #[derive(Clone, Copy)]
    struct T {
        v: [usize; 3],
        x: f64,
        y: f64,
        r2: f64,
    }
    let mk = |p: &[V2], a: usize, b: usize, c: usize| -> T {
        let (ax, ay, bx, by, cx, cy) = (p[a][0], p[a][1], p[b][0], p[b][1], p[c][0], p[c][1]);
        let mut d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
        if d.abs() < 1e-12 {
            d = 1e-12;
        }
        let ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
        let uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
        T { v: [a, b, c], x: ux, y: uy, r2: (ax - ux) * (ax - ux) + (ay - uy) * (ay - uy) }
    };
    let mut tris = vec![mk(&p, n, n + 1, n + 2)];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| {
        let (ri, rj) = ((pts[i][1] / 6.0).floor(), (pts[j][1] / 6.0).floor());
        ri.partial_cmp(&rj).unwrap().then(pts[i][0].partial_cmp(&pts[j][0]).unwrap())
    });
    let mut keep = Vec::new();
    let mut edges: HashMap<(usize, usize), (usize, usize, u8)> = HashMap::new();
    for i in order {
        let (px, py) = (p[i][0], p[i][1]);
        edges.clear();
        keep.clear();
        for t in &tris {
            let (dx, dy) = (px - t.x, py - t.y);
            if dx * dx + dy * dy < t.r2 * (1.0 + 1e-9) {
                for (u, v) in [(t.v[0], t.v[1]), (t.v[1], t.v[2]), (t.v[2], t.v[0])] {
                    let k = if u < v { (u, v) } else { (v, u) };
                    edges.entry(k).and_modify(|e| e.2 += 1).or_insert((u, v, 1));
                }
            } else {
                keep.push(*t);
            }
        }
        for &(u, v, c) in edges.values() {
            if c == 1 {
                keep.push(mk(&p, u, v, i));
            }
        }
        std::mem::swap(&mut tris, &mut keep);
    }
    tris.iter().filter(|t| t.v.iter().all(|&k| k < n)).map(|t| [t.v[0] as u32, t.v[1] as u32, t.v[2] as u32]).collect()
}

/// A meshed pattern piece.
#[derive(Clone, Debug)]
pub struct PieceMesh {
    /// Local (pattern) coordinates of each particle.
    pub pts: Vec<V2>,
    pub tris: Vec<[u32; 3]>,
    /// For each pattern edge, ordered particle indices from its start to end corner (inclusive).
    pub edge_local: Vec<Vec<u32>>,
    /// Particles `0..n_boundary` lie on the outline.
    pub n_boundary: usize,
    pub area: f64,
}

/// Mesh a piece with boundary spacing `h` and a triangular interior lattice.
pub fn mesh_piece(p: &Piece, h: f64) -> PieceMesh {
    let mut pts: Vec<V2> = Vec::new();
    let mut edge_local: Vec<Vec<u32>> = Vec::new();
    for i in 0..p.n() {
        let r = resample(&p.edge_points(i, 48), h);
        let mut idx = Vec::new();
        for q in &r[..r.len() - 1] {
            idx.push(pts.len() as u32);
            pts.push(*q);
        }
        edge_local.push(idx);
    }
    let ne = edge_local.len();
    for i in 0..ne {
        let first = edge_local[(i + 1) % ne][0];
        edge_local[i].push(first);
    }
    let poly = pts.clone();
    // the holes' outlines are boundary too (no seams on them)
    let mut hole_polys: Vec<Vec<V2>> = Vec::new();
    for hole in &p.holes {
        let mut ring = Vec::new();
        for i in 0..hole.n() {
            let r = resample(&hole.edge_points(i, 48), h);
            for q in &r[..r.len() - 1] {
                ring.push(*q);
            }
        }
        pts.extend_from_slice(&ring);
        hole_polys.push(ring);
    }
    // a hole may run off the piece's edge (a notch): the outline inside it and the hole's ring
    // outside the piece are left out
    let in_hole = |q: V2| hole_polys.iter().any(|r| r.len() >= 3 && point_in_poly(q, r));
    let n_outer = poly.len();
    let keep: Vec<bool> = pts.iter().enumerate().map(|(i, q)| if i < n_outer { !in_hole(*q) } else { point_in_poly(*q, &poly) }).collect();
    if keep.iter().any(|k| !k) {
        let mut remap = vec![u32::MAX; pts.len()];
        let mut kept = Vec::with_capacity(pts.len());
        for (i, q) in pts.iter().enumerate() {
            if keep[i] {
                remap[i] = kept.len() as u32;
                kept.push(*q);
            }
        }
        pts = kept;
        for e in &mut edge_local {
            *e = e.iter().filter_map(|&k| (remap[k as usize] != u32::MAX).then(|| remap[k as usize])).collect();
        }
    }
    let n_b = pts.len();
    let bb = bbox(&poly);
    let dy = h * 0.866;
    let mut j = 0;
    let mut y = bb[1] + dy * 0.5;
    while y < bb[3] {
        let mut x = bb[0] + if j % 2 == 1 { h * 0.5 } else { 0.0 };
        while x < bb[2] {
            if point_in_poly([x, y], &poly) && !in_hole([x, y]) {
                let mut ok = true;
                for ring in std::iter::once(&poly).chain(hole_polys.iter()) {
                    let m = ring.len();
                    let mut k = m - 1;
                    for i in 0..m {
                        if seg_dist([x, y], ring[k], ring[i]) < 0.55 * h {
                            ok = false;
                            break;
                        }
                        k = i;
                    }
                    if !ok {
                        break;
                    }
                }
                if ok {
                    pts.push([x, y]);
                }
            }
            x += h;
        }
        y += dy;
        j += 1;
    }
    let max_e = 2.3 * h;
    let tris: Vec<[u32; 3]> = delaunay(&pts)
        .into_iter()
        .filter(|t| {
            let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
            let cen = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            point_in_poly(cen, &poly) && !in_hole(cen) && area > h * h * 0.02 && dist(a, b) < max_e && dist(b, c) < max_e && dist(a, c) < max_e
        })
        .map(|t| {
            // consistent counter-clockwise winding in pattern space
            let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
            if (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]) < 0.0 {
                [t[0], t[2], t[1]]
            } else {
                t
            }
        })
        .collect();
    let area = poly_area(&poly).abs() - hole_polys.iter().map(|r| crate::geom::overlap_area(r, &poly)).sum::<f64>();
    PieceMesh { pts, tris, edge_local, n_boundary: n_b, area }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::*;
    #[test]
    fn square_mesh_covers_area() {
        let p = Piece::new(1, "sq", "x", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]], vec![None; 4]);
        let m = mesh_piece(&p, 2.5);
        let a: f64 = m.tris.iter().map(|t| poly_area(&[m.pts[t[0] as usize], m.pts[t[1] as usize], m.pts[t[2] as usize]])).sum();
        assert!((a - 400.0).abs() < 1.0, "area {a}");
        assert_eq!(m.edge_local.len(), 4);
        assert_eq!(*m.edge_local[3].last().unwrap(), 0);
    }

    #[test]
    fn holes_can_notch_the_edge() {
        let mut p = Piece::new(1, "S", "G", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]], vec![None; 4]);
        // a round notch over the middle of the top edge
        p.holes.push(Hole::circle([10.0, 20.0], 4.0));
        let m = mesh_piece(&p, 1.5);
        // half the circle is cut away
        let want = 400.0 - std::f64::consts::PI * 16.0 / 2.0;
        assert!((m.area - want).abs() < 1.0, "{} vs {want}", m.area);
        assert!((p.area() - want).abs() < 1.0);
        // no particle in the notch, none off the piece
        assert!(m.pts.iter().all(|q| ((q[0] - 10.0).hypot(q[1] - 20.0)) > 3.9 && q[1] < 20.0 + 1e-6));
        // the top edge lost its middle; the others are whole and still end at corners
        assert!(m.edge_local[2].len() < m.edge_local[0].len());
        assert!(m.edge_local.iter().all(|e| e.iter().all(|&k| (k as usize) < m.pts.len())));
        // every particle is in some triangle
        let mut used = vec![false; m.pts.len()];
        for t in &m.tris {
            for &k in t {
                used[k as usize] = true;
            }
        }
        assert!(used.iter().all(|&u| u));
    }

    #[test]
    fn holes_are_left_open() {
        let mut p = Piece::new(1, "sq", "x", Side::Front, vec![[0.0, 0.0], [0.0, 20.0], [20.0, 20.0], [20.0, 0.0]], vec![None; 4]);
        p.holes.push(Hole::circle([10.0, 10.0], 4.0));
        let m = mesh_piece(&p, 1.5);
        let a: f64 = m.tris.iter().map(|t| poly_area(&[m.pts[t[0] as usize], m.pts[t[1] as usize], m.pts[t[2] as usize]]).abs()).sum();
        let want = 400.0 - std::f64::consts::PI * 16.0;
        assert!((a - want).abs() < 6.0, "area {a:.1}, want {want:.1}");
        // nothing inside the hole
        assert!(m.tris.iter().all(|t| {
            let c = [0, 1, 2].map(|k| m.pts[t[k] as usize]);
            let cen = [(c[0][0] + c[1][0] + c[2][0]) / 3.0, (c[0][1] + c[1][1] + c[2][1]) / 3.0];
            (cen[0] - 10.0).hypot(cen[1] - 10.0) > 3.6
        }));
    }
}

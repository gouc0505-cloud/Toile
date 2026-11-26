//! Pattern-table view transform and hit testing (UI-independent so it can be unit tested).

use crate::geom::*;
use crate::pattern::{Pattern, Piece};

/// Maps table centimetres (y up) to screen pixels (y down) relative to the canvas origin.
#[derive(Clone, Copy, Debug)]
pub struct TableView {
    /// pixels per cm
    pub scale: f64,
    /// screen position of table origin, relative to the canvas top-left
    pub off: [f64; 2],
}

impl Default for TableView {
    fn default() -> Self {
        TableView { scale: 3.0, off: [300.0, 600.0] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Corner { piece: u32, i: usize },
    Ctrl { piece: u32, i: usize },
    /// Edge with parameter t along it.
    Edge { piece: u32, i: usize, t: f64 },
    Piece { piece: u32 },
}

impl TableView {
    pub fn to_screen(&self, p: &Piece, c: V2) -> [f64; 2] {
        [self.off[0] + (c[0] + p.layout[0]) * self.scale, self.off[1] - (c[1] + p.layout[1]) * self.scale]
    }
    pub fn to_table(&self, s: [f64; 2]) -> V2 {
        [(s[0] - self.off[0]) / self.scale, (self.off[1] - s[1]) / self.scale]
    }
    /// Local piece coordinates under a screen point.
    pub fn to_local(&self, p: &Piece, s: [f64; 2]) -> V2 {
        let t = self.to_table(s);
        [t[0] - p.layout[0], t[1] - p.layout[1]]
    }
    pub fn zoom_at(&mut self, s: [f64; 2], factor: f64) {
        let ns = (self.scale * factor).clamp(0.4, 40.0);
        let k = ns / self.scale;
        self.off = [s[0] - (s[0] - self.off[0]) * k, s[1] - (s[1] - self.off[1]) * k];
        self.scale = ns;
    }
    /// Fit all pieces into a canvas of size (w, h) pixels.
    pub fn fit(&mut self, pat: &Pattern, w: f64, h: f64) {
        let Some(b) = pat.table_bbox() else {
            self.scale = 3.0;
            self.off = [w / 2.0, h * 0.3 + 140.0 * 3.0];
            return;
        };
        let pad = 34.0;
        self.scale = ((w - 2.0 * pad) / (b[2] - b[0]).max(1.0)).min((h - 2.0 * pad) / (b[3] - b[1]).max(1.0)).clamp(0.4, 40.0);
        self.off = [w / 2.0 - (b[0] + b[2]) / 2.0 * self.scale, h / 2.0 + (b[1] + b[3]) / 2.0 * self.scale];
    }
    pub fn edge_screen(&self, p: &Piece, i: usize) -> Vec<[f64; 2]> {
        p.edge_points(i, 20).into_iter().map(|c| self.to_screen(p, c)).collect()
    }

    /// What is under a screen point. Handles (corners, curve handles) are only offered in edit mode.
    pub fn hit(&self, pat: &Pattern, selected: Option<u32>, edit_handles: bool, s: [f64; 2]) -> Option<Hit> {
        let mut order: Vec<&Piece> = Vec::new();
        if let Some(sp) = selected.and_then(|id| pat.piece(id)) {
            order.push(sp);
        }
        for p in pat.pieces.iter().rev() {
            if Some(p.id) != selected {
                order.push(p);
            }
        }
        if edit_handles {
            if let Some(sp) = selected.and_then(|id| pat.piece(id)) {
                for (i, c) in sp.ctrls.iter().enumerate() {
                    if let Some(c) = c {
                        let q = self.to_screen(sp, *c);
                        if (q[0] - s[0]).hypot(q[1] - s[1]) < 9.0 {
                            return Some(Hit::Ctrl { piece: sp.id, i });
                        }
                    }
                }
            }
            for p in &order {
                let r = if Some(p.id) == selected { 9.0 } else { 7.0 };
                for (i, c) in p.corners.iter().enumerate() {
                    let q = self.to_screen(p, *c);
                    if (q[0] - s[0]).hypot(q[1] - s[1]) < r {
                        return Some(Hit::Corner { piece: p.id, i });
                    }
                }
            }
        }
        let mut best: Option<(f64, Hit)> = None;
        for p in &order {
            for i in 0..p.n() {
                let e = self.edge_screen(p, i);
                let segs = e.len() - 1;
                for k in 1..e.len() {
                    let d = seg_dist(s, e[k - 1], e[k]);
                    if d < 8.0 && best.map_or(true, |b| d < b.0) {
                        let f = seg_param(s, e[k - 1], e[k]);
                        let t = ((k - 1) as f64 + f) / segs as f64;
                        best = Some((d, Hit::Edge { piece: p.id, i, t: t.clamp(0.05, 0.95) }));
                    }
                }
            }
        }
        if let Some((_, h)) = best {
            return Some(h);
        }
        for p in &order {
            if point_in_poly(self.to_local(p, s), &p.outline(16)) {
                return Some(Hit::Piece { piece: p.id });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::*;
    #[test]
    fn hit_order() {
        let mut pat = Pattern::default();
        let id = pat.new_id();
        let mut p = Piece::new(id, "sq", "x", Side::Front, vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]], vec![None; 4]);
        p.layout = [5.0, 5.0];
        pat.pieces.push(p);
        let mut v = TableView::default();
        v.fit(&pat, 400.0, 400.0);
        let pc = pat.pieces[0].clone();
        let corner = v.to_screen(&pc, [20.0, 20.0]);
        assert_eq!(v.hit(&pat, Some(id), true, corner), Some(Hit::Corner { piece: id, i: 2 }));
        let mid = v.to_screen(&pc, [10.0, 0.0]);
        assert!(matches!(v.hit(&pat, Some(id), true, mid), Some(Hit::Edge { i: 0, .. })));
        let inside = v.to_screen(&pc, [10.0, 10.0]);
        assert_eq!(v.hit(&pat, None, true, inside), Some(Hit::Piece { piece: id }));
        let back = v.to_local(&pc, inside);
        assert!((back[0] - 10.0).abs() < 1e-9 && (back[1] - 10.0).abs() < 1e-9);
    }
}

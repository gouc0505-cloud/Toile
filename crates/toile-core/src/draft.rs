//! Garment blocks drafted from body measurements.

use crate::body::Body;
use crate::geom::*;
use crate::pattern::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Garment {
    Tshirt,
    Jeans,
    Tee,
    Dress,
    Skirt,
    TankTop,
    Raglan,
    Hoodie,
    Shirt,
    Blazer,
    WrapDress,
    PencilSkirt,
    CircleSkirt,
    Chinos,
    Shorts,
    Leggings,
    Beanie,
    BucketHat,
    EarHood,
    MedicalGown,
}
/// The wardrobe's sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Tops,
    Dresses,
    Bottoms,
    Hats,
}
impl Category {
    pub const ALL: [Category; 4] = [Category::Tops, Category::Dresses, Category::Bottoms, Category::Hats];
    pub fn label(self) -> &'static str {
        match self {
            Category::Tops => "Tops",
            Category::Dresses => "Dresses",
            Category::Bottoms => "Bottoms",
            Category::Hats => "Hats",
        }
    }
}

/// In the order the garment picker shows them: tops, dresses, bottoms.
pub const GARMENTS: [Garment; 20] = [
    Garment::Tshirt,
    Garment::TankTop,
    Garment::Tee,
    Garment::Raglan,
    Garment::Hoodie,
    Garment::Shirt,
    Garment::Blazer,
    Garment::Dress,
    Garment::WrapDress,
    Garment::MedicalGown,
    Garment::Skirt,
    Garment::PencilSkirt,
    Garment::CircleSkirt,
    Garment::Jeans,
    Garment::Chinos,
    Garment::Shorts,
    Garment::Leggings,
    Garment::Beanie,
    Garment::BucketHat,
    Garment::EarHood,
];

impl Garment {
    pub fn label(self) -> &'static str {
        match self {
            Garment::Tshirt => "T-shirt",
            Garment::Jeans => "Jeans",
            Garment::Tee => "Kimono tee",
            Garment::Dress => "Slip dress",
            Garment::Skirt => "A-line skirt",
            Garment::TankTop => "Tank top",
            Garment::Raglan => "Raglan tee",
            Garment::Hoodie => "Hoodie",
            Garment::Shirt => "Shirt",
            Garment::Blazer => "Blazer",
            Garment::WrapDress => "Wrap dress",
            Garment::PencilSkirt => "Pencil skirt",
            Garment::CircleSkirt => "Circle skirt",
            Garment::Chinos => "Chinos",
            Garment::Shorts => "Shorts",
            Garment::Leggings => "Leggings",
            Garment::Beanie => "Beanie",
            Garment::BucketHat => "Bucket hat",
            Garment::EarHood => "Ear hood",
            Garment::MedicalGown => "Medical gown",
        }
    }
    pub fn defaults(self) -> DraftParams {
        match self {
            Garment::Tshirt => DraftParams { ease: 10.0, length: 0.0, sleeve: 20.0 },
            Garment::Jeans => DraftParams { ease: 4.0, length: 0.0, sleeve: 0.0 },
            Garment::Tee => DraftParams { ease: 10.0, length: 0.0, sleeve: 22.0 },
            Garment::Dress => DraftParams { ease: 6.0, length: 0.0, sleeve: 0.0 },
            Garment::Skirt => DraftParams { ease: 4.0, length: 0.0, sleeve: 0.0 },
            Garment::TankTop => DraftParams { ease: 6.0, length: 0.0, sleeve: 0.0 },
            Garment::Raglan => DraftParams { ease: 10.0, length: 0.0, sleeve: 20.0 },
            Garment::Hoodie => DraftParams { ease: 20.0, length: 0.0, sleeve: 60.0 },
            Garment::Shirt => DraftParams { ease: 12.0, length: 0.0, sleeve: 62.0 },
            Garment::Blazer => DraftParams { ease: 12.0, length: 0.0, sleeve: 60.0 },
            Garment::WrapDress => DraftParams { ease: 6.0, length: 0.0, sleeve: 0.0 },
            Garment::PencilSkirt => DraftParams { ease: 4.0, length: 0.0, sleeve: 0.0 },
            Garment::CircleSkirt => DraftParams { ease: 2.0, length: 0.0, sleeve: 0.0 },
            Garment::Chinos => DraftParams { ease: 6.0, length: 0.0, sleeve: 0.0 },
            Garment::Shorts => DraftParams { ease: 6.0, length: 0.0, sleeve: 0.0 },
            Garment::Leggings => DraftParams { ease: -4.0, length: 0.0, sleeve: 0.0 },
            Garment::Beanie => DraftParams { ease: 0.0, length: 0.0, sleeve: 0.0 },
            Garment::BucketHat => DraftParams { ease: 1.5, length: 0.0, sleeve: 0.0 },
            Garment::EarHood => DraftParams { ease: 3.0, length: 0.0, sleeve: 0.0 },
            Garment::MedicalGown => DraftParams { ease: 26.0, length: 0.0, sleeve: 60.0 },
        }
    }
    /// The wardrobe section the garment is shown in.
    pub fn category(self) -> Category {
        match self {
            Garment::Tshirt | Garment::TankTop | Garment::Tee | Garment::Raglan | Garment::Hoodie | Garment::Shirt | Garment::Blazer => Category::Tops,
            Garment::Dress | Garment::WrapDress | Garment::MedicalGown => Category::Dresses,
            Garment::Beanie | Garment::BucketHat | Garment::EarHood => Category::Hats,
            _ => Category::Bottoms,
        }
    }
    pub fn has_sleeve(self) -> bool {
        matches!(self, Garment::Tee | Garment::Tshirt | Garment::Raglan | Garment::Hoodie | Garment::Shirt | Garment::Blazer | Garment::MedicalGown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DraftParams {
    /// Total ease at bust/hip, cm.
    pub ease: f64,
    /// Length adjustment, cm (positive = longer).
    pub length: f64,
    /// Sleeve length along the arm, cm.
    pub sleeve: f64,
}

pub(crate) fn mirror(p: V2) -> V2 {
    [-p[0], p[1]]
}

struct ShoulderLine {
    nx: f64,
    ny: f64,
    sx: f64,
    sy: f64,
}
impl ShoulderLine {
    fn new(b: &Body) -> Self {
        ShoulderLine { nx: 8.6, ny: b.y.shoulder + 1.0, sx: b.s2, sy: b.y.shoulder - 2.5 }
    }
    fn y_at(&self, x: f64) -> f64 {
        self.ny + (self.sy - self.ny) * (x - self.nx) / (self.sx - self.nx)
    }
}

fn hip_curve_ctrl(p0: V2, p2: V2, target: f64, y_t: f64) -> V2 {
    let t = ((p0[1] - y_t) / (p0[1] - p2[1])).clamp(0.15, 0.7);
    let cy = (p0[1] + p2[1]) / 2.0;
    let cx = (target - (1.0 - t) * (1.0 - t) * p0[0] - t * t * p2[0]) / (2.0 * t * (1.0 - t));
    [cx.max((p0[0] + p2[0]) / 2.0), cy]
}

pub(crate) fn named(mut p: Piece, names: &[&str]) -> Piece {
    p.edge_names = names.iter().map(|s| s.to_string()).collect();
    p
}

/// Length of a quadratic edge.
pub(crate) fn qlen(a: V2, c: V2, b: V2) -> f64 {
    let pts: Vec<V2> = (0..=48).map(|k| quad(a, c, b, k as f64 / 48.0)).collect();
    poly_len(&pts)
}

/// A classic T-shirt: front and back bodices with a round crew neck, sloped shoulders and
/// curved armholes, two set-in sleeves whose caps are sized to the armholes, and a rib neckband
/// (front and back halves) cut a little shorter than the neckline so it hugs the neck.
fn draft_tshirt(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let ids: Vec<u32> = (0..6).map(|_| pat.new_id()).collect();
    let (fid, bid, lid, rid, nfid, nbid) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]);
    // bodice
    let nx = 8.0; // half neck width at the high shoulder point (HPS)
    let ny = b.y.shoulder + 1.0;
    let sp = [b.s2 + 1.0, b.y.shoulder - 3.0];
    let cw = ((b.m.bust + prm.ease) / 4.0).max(sp[0] + 2.0);
    // a T-shirt armhole sits well below the armpit, so the sleeve can move
    let a = [cw, b.y.armpit - 5.5];
    let hem_y = (a[1] - 15.0).min(b.y.hip - 9.0 - prm.length);
    let hw = cw.max((b.m.hip + prm.ease * 0.7) / 4.0 + 1.0);
    let h = [hw, hem_y];
    // armholes: down from the shoulder point, then sweeping out to the underarm (the front
    // scoops a little deeper than the back)
    let arm_f = [sp[0] - 1.2, a[1] + 2.0];
    let arm_b = [sp[0] - 0.4, a[1] + 3.2];
    let make = |id: u32, name: &str, side: Side, neck_depth: f64, arm: V2| {
        let cf = [0.0, ny - neck_depth];
        let r = [[nx, ny], sp, a, h];
        let mut corners = vec![cf];
        corners.extend_from_slice(&r);
        corners.extend(r.iter().rev().map(|&p| mirror(p)));
        // each half of the neckline leaves the centre level and meets the shoulder square
        let neck = [nx * 0.98, cf[1]];
        let ctrls = vec![Some(neck), None, Some(arm), None, None, None, Some(mirror(arm)), None, Some(mirror(neck))];
        named(
            Piece::new(id, name, "t-shirt", side, corners, ctrls),
            &["Neckline R", "Shoulder R", "Armhole R", "Side seam R", "Hem", "Side seam L", "Armhole L", "Shoulder L", "Neckline L"],
        )
    };
    let front = make(fid, "T-shirt front", Side::Front, 8.0, arm_f);
    let back = make(bid, "T-shirt back", Side::Back, 2.2, arm_b);
    // sleeve: bicep width from the arm with ease; cap height found so the cap matches the
    // armholes (plus a little ease to set it in smoothly)
    let ah = (qlen(sp, arm_f, a) + qlen(sp, arm_b, a)) / 2.0;
    let bw = b.arm_c + 4.0 + prm.ease * 0.2;
    let hb = (bw / 2.0).min(ah - 3.0);
    let target = ah + 0.4;
    // the cap: a dome over the top, flattening toward the underarm
    let cap_ctrl = |ch: f64| [hb * 0.55, ch * 1.02];
    let cap_len = |ch: f64| qlen([0.0, ch], cap_ctrl(ch), [hb, 0.0]);
    let (mut lo, mut hi) = (2.0, 30.0);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if cap_len(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let ch = (lo + hi) / 2.0;
    let sl = prm.sleeve.max(ch + 4.0);
    // a gentle taper toward the hem
    let sh = [(hb - 0.12 * (sl - ch)).max(hb * 0.75), ch - sl];
    let sleeve = |id: u32, name: &str, wrap: Wrap| {
        let corners = vec![[0.0, ch], [hb, 0.0], sh, mirror(sh), [-hb, 0.0]];
        let c = cap_ctrl(ch);
        let ctrls = vec![Some(c), None, None, None, Some(mirror(c))];
        let mut p = named(Piece::new(id, name, "t-shirt", Side::Front, corners, ctrls), &["Cap front", "Underarm front", "Sleeve hem", "Underarm back", "Cap back"]);
        p.wrap = wrap;
        p
    };
    let mut sleeve_l = sleeve(lid, "Sleeve left", Wrap::ArmL);
    // the right sleeve is the left one's mirror image (pieces are laid outside-up), paired with it
    let mut sleeve_r = sleeve(rid, "Sleeve right", Wrap::ArmR);
    {
        let n = sleeve_l.n();
        for k in 0..n {
            sleeve_r.corners[k] = mirror(sleeve_l.corners[(n - k) % n]);
            let e = (2 * n - k - 1) % n;
            sleeve_r.ctrls[k] = sleeve_l.ctrls[e].map(mirror);
            sleeve_r.edge_names[k] = sleeve_l.edge_names[e].clone();
        }
        sleeve_l.twin = Some((rid, 0));
        sleeve_r.twin = Some((lid, 0));
    }
    // neckband: a straight strip per half, 88% of its neckline so it lies flat against the neck
    let band_w = 2.5;
    let band = |id: u32, name: &str, side: Side, body: &Piece| {
        let half = body.edge_len(0) * 0.88;
        let cf_y = body.corners[0][1];
        // sit it between the centre and the shoulder points, just above the neckline
        let yb = (cf_y + ny) / 2.0 + 0.5;
        let yt = yb + band_w;
        let corners = vec![[-half, yt], [half, yt], [half, yb], [0.0, yb], [-half, yb]];
        named(Piece::new(id, name, "t-shirt", side, corners, vec![None; 5]), &["Fold", "Shoulder end R", "Neck seam R", "Neck seam L", "Shoulder end L"])
    };
    let band_f = band(nfid, "Neckband front", Side::Front, &front);
    let band_b = band(nbid, "Neckband back", Side::Back, &back);
    let mut seams = Vec::new();
    let mut sew = |a: (u32, usize), b: (u32, usize)| seams.push(Seam { id: pat.new_id(), a, b });
    for e in [1, 3, 5, 7] {
        sew((fid, e), (bid, e));
    }
    // left arm (body x < 0): armholes L, cap front is the sleeve's x > 0 half. The right sleeve
    // is its mirror: its edge k is the left sleeve's edge 4 - k (edge 0 = cap back, 4 = cap front).
    sew((lid, 0), (fid, 6));
    sew((lid, 4), (bid, 6));
    sew((rid, 4), (fid, 2));
    sew((rid, 0), (bid, 2));
    sew((rid, 1), (rid, 3));
    sew((lid, 1), (lid, 3));
    // neckband to the neckline, and its two halves together at the shoulders
    for (bd, body) in [(nfid, fid), (nbid, bid)] {
        sew((bd, 2), (body, 0));
        sew((bd, 3), (body, 8));
    }
    sew((nfid, 1), (nbid, 1));
    sew((nfid, 4), (nbid, 4));
    let mut pieces = vec![front, back];
    layout(&mut pieces, None);
    // sleeves side by side under the bodices, neckbands under the sleeves
    let low = pieces.iter().map(|p| p.layout[1] + hem_y).fold(f64::INFINITY, f64::min);
    let gap = 6.0;
    let sleeve_y = low - gap - ch - 2.0;
    for (k, mut s) in [sleeve_l, sleeve_r].into_iter().enumerate() {
        let x = if k == 0 { -(hb + gap / 2.0) } else { hb + gap / 2.0 };
        s.layout = [x, sleeve_y];
        pieces.push(s);
    }
    let band_row = sleeve_y + (ch - sl) - gap;
    for (k, mut s) in [band_f, band_b].into_iter().enumerate() {
        let top = s.corners[0][1];
        let half = s.corners[1][0];
        s.layout = [if k == 0 { -(half + gap / 2.0) } else { half + gap / 2.0 }, band_row - top];
        pieces.push(s);
    }
    (pieces, seams)
}

/// The mirror image of a piece (corner order reversed so it stays the same way round), as a
/// new piece paired with it; its edge `k` is the original's edge `twin_edge(n, k)`.
pub(crate) fn mirrored(src: &Piece, id: u32, name: &str) -> Piece {
    let n = src.n();
    let mut p = src.clone();
    p.id = id;
    p.name = name.into();
    for k in 0..n {
        p.corners[k] = mirror(src.corners[(n - k) % n]);
        let e = twin_edge(n, k);
        p.ctrls[k] = src.ctrls[e].map(mirror);
        // the mirror image's right-hand edges are the original's left-hand ones
        let nm = &src.edge_names[e];
        p.edge_names[k] = if let Some(b) = nm.strip_suffix(" R") {
            format!("{b} L")
        } else if let Some(b) = nm.strip_suffix(" L") {
            format!("{b} R")
        } else {
            nm.clone()
        };
    }
    p.place = [-src.place[0], src.place[1]];
    p.twin = Some((src.id, 0));
    p
}

/// Which edge of a mirrored twin matches edge `e` of the original (and back).
pub(crate) fn twin_edge(n: usize, e: usize) -> usize {
    (2 * n - e - 1) % n
}

/// Draft a garment. Pieces are in body coordinates (`place` = 0); front/back share edge indices.
pub fn draft(g: Garment, b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    if g == Garment::Tshirt {
        return draft_tshirt(b, prm, pat);
    }
    if g == Garment::Jeans {
        return crate::garments::trousers(b, prm, pat, &crate::garments::TrouserSpec::jeans());
    }
    if let Some(r) = crate::garments::draft(g, b, prm, pat) {
        return r;
    }
    let (fid, bid) = (pat.new_id(), pat.new_id());
    let (front, back, seam_edges): (Piece, Piece, Vec<usize>) = match g {
        Garment::Tee => {
            let th = b.theta;
            let dir = [th.sin(), -th.cos()];
            let perp = [-th.cos(), -th.sin()];
            let sl = ShoulderLine::new(b);
            let sp = [sl.sx, sl.sy];
            let cw = (b.m.bust + prm.ease) / 4.0;
            let open = ((b.arm_c + 6.0 + prm.ease * 0.3) / 2.0).max(13.0);
            let slen = prm.sleeve.max(6.0);
            let t = [sp[0] + dir[0] * slen, sp[1] + dir[1] * slen];
            let u = [t[0] + perp[0] * open, t[1] + perp[1] * open];
            let base = [sp[0] + perp[0] * open, sp[1] + perp[1] * open];
            let s = ((cw - base[0]) / dir[0]).clamp(-20.0, slen - 2.0);
            let q = [base[0] + dir[0] * s, base[1] + dir[1] * s];
            let a = [cw, (b.y.armpit - 2.0).min(q[1] - 4.0)];
            let hem_y = (a[1] - 12.0).min(b.y.hip - 4.0 - prm.length);
            let hw = cw.max((b.m.hip + prm.ease * 0.7) / 4.0 + 1.0);
            let h = [hw, hem_y];
            let make = |id: u32, name: &str, side: Side, dip: f64| {
                let r = [[sl.nx, sl.ny], sp, t, u, a, h];
                let mut corners = vec![[-sl.nx, sl.ny]];
                corners.extend_from_slice(&r);
                corners.extend(r[1..].iter().rev().map(|&p| mirror(p)));
                let ctrls = vec![Some([0.0, sl.ny - 2.0 * dip]), None, None, None, Some(q), None, None, None, Some(mirror(q)), None, None, None];
                named(
                    Piece::new(id, name, "tee", side, corners, ctrls),
                    &["Neckline", "Shoulder R", "Overarm R", "Sleeve hem R", "Underarm R", "Side seam R", "Hem", "Side seam L", "Underarm L", "Sleeve hem L", "Overarm L", "Shoulder L"],
                )
            };
            (make(fid, "Tee front", Side::Front, 8.5), make(bid, "Tee back", Side::Back, 2.4), vec![1, 2, 4, 5, 7, 8, 10, 11])
        }
        Garment::Skirt => {
            let wy = b.y.waist + 1.0;
            let wh = (b.m.waist + 2.0) / 4.0;
            let hh = (b.m.hip + prm.ease * 0.6) / 4.0 + 0.4;
            let hem_y = (b.y.knee + 6.0 - prm.length).max(8.0);
            let hem_half = hh + (b.y.hip - hem_y) * 0.27;
            let make = |id: u32, name: &str, side: Side, dip: f64| {
                let c = [[-wh, wy], [wh, wy], [hem_half, hem_y], [-hem_half, hem_y]];
                let sc = hip_curve_ctrl(c[1], c[2], hh, b.y.hip);
                named(
                    Piece::new(id, name, "skirt", side, c.to_vec(), vec![Some([0.0, wy - dip]), Some(sc), Some([0.0, hem_y - 3.5]), Some(mirror(sc))]),
                    &["Waist", "Side seam R", "Hem", "Side seam L"],
                )
            };
            (make(fid, "Skirt front", Side::Front, 1.6), make(bid, "Skirt back", Side::Back, 0.6), vec![1, 3])
        }
        Garment::Dress => {
            let sl = ShoulderLine::new(b);
            let (in_x, out_x) = (9.2, 13.4);
            let s_in = [in_x, sl.y_at(in_x)];
            let s_out = [out_x, sl.y_at(out_x)];
            let cw = (b.m.bust + prm.ease) / 4.0;
            let a = [cw, b.y.armpit - 2.5];
            let ww = (b.m.waist + prm.ease) / 4.0 + 0.5;
            let w = [ww, b.y.waist];
            let hh = (b.m.hip + prm.ease) / 4.0 + 0.4;
            let hem_y = (b.y.knee + 4.0 - prm.length).max(8.0);
            let hm = [hh + 3.0 + (b.y.hip - hem_y) * 0.05, hem_y];
            let arm_ctrl = [out_x + 1.2, a[1] + 1.5];
            let up_ctrl = [lerp(cw, ww, 0.45) + 0.6, lerp(a[1], w[1], 0.5)];
            let low_ctrl = hip_curve_ctrl(w, hm, hh, b.y.hip);
            let make = |id: u32, name: &str, side: Side, dip_y: f64| {
                let r = [s_in, s_out, a, w, hm];
                let mut corners = vec![[-in_x, s_in[1]]];
                corners.extend_from_slice(&r);
                corners.extend(r[1..].iter().rev().map(|&p| mirror(p)));
                let ctrls = vec![
                    Some([0.0, 2.0 * dip_y - s_in[1]]),
                    None,
                    Some(arm_ctrl),
                    Some(up_ctrl),
                    Some(low_ctrl),
                    Some([0.0, hem_y - 2.5]),
                    Some(mirror(low_ctrl)),
                    Some(mirror(up_ctrl)),
                    Some(mirror(arm_ctrl)),
                    None,
                ];
                named(
                    Piece::new(id, name, "dress", side, corners, ctrls),
                    &["Neckline", "Strap R", "Armhole R", "Bodice side R", "Skirt side R", "Hem", "Skirt side L", "Bodice side L", "Armhole L", "Strap L"],
                )
            };
            (make(fid, "Dress front", Side::Front, b.y.bust + 7.0), make(bid, "Dress back", Side::Back, b.y.bust + 11.0), vec![1, 3, 4, 6, 7, 9])
        }
        _ => unreachable!(),
    };
    let seams = seam_edges.into_iter().map(|e| Seam { id: pat.new_id(), a: (fid, e), b: (bid, e) }).collect();
    let mut pieces = vec![front, back];
    layout(&mut pieces, None);
    (pieces, seams)
}

/// Lay a front/back pair side by side on the table; optionally below `below` (table y).
pub fn layout(pieces: &mut [Piece], below: Option<f64>) {
    let mut w: f64 = 0.0;
    let mut top = f64::NEG_INFINITY;
    for p in pieces.iter() {
        for c in p.outline(12) {
            w = w.max(c[0].abs());
            top = top.max(c[1]);
        }
    }
    let dy = below.map_or(0.0, |b| b - top - 12.0);
    for p in pieces.iter_mut() {
        p.layout = [if p.side == Side::Front { -(w + 5.0) } else { w + 5.0 }, dy];
    }
}

/// Replace the pattern with a new draft, or append it below what is on the table.
pub fn apply_draft(pat: &mut Pattern, g: Garment, b: &Body, prm: DraftParams, append: bool) -> u32 {
    let below = if append { pat.table_bbox().map(|bb| bb[1]) } else { None };
    let (mut pieces, seams) = draft(g, b, prm, pat);
    if let Some(bl) = below {
        // move the whole set down under what's already on the table
        let top = pieces.iter().flat_map(|p| p.outline(12).into_iter().map(move |c| c[1] + p.layout[1])).fold(f64::NEG_INFINITY, f64::max);
        let dy = bl - top - 12.0;
        for p in &mut pieces {
            p.layout[1] += dy;
        }
    }
    let first = pieces[0].id;
    if !append {
        pat.pieces.clear();
        pat.seams.clear();
    }
    for p in &mut pieces {
        // drafted pieces keep their left–right symmetry while edited
        p.sym = [p.symmetry_axis().is_some(), false];
    }
    let start = pat.pieces.len();
    let backs: Vec<u32> = pieces.iter().filter(|p| p.side == Side::Back && matches!(p.wrap, crate::pattern::Wrap::Torso | crate::pattern::Wrap::LegL | crate::pattern::Wrap::LegR)).map(|p| p.id).collect();
    pat.pieces.extend(pieces);
    pat.seams.extend(seams);
    // drafted in body coordinates (as seen from the front); back pieces lie on the table as
    // seen from behind, the mirror image
    for id in backs {
        pat.mirror_in_place(id);
    }
    pat.check_twins();
    add_variables(pat, g, start);
    first
}

/// One end of a named edge: the higher or lower end (pattern y points up), or the end
/// furthest from / nearest to the piece's middle line x = 0.
#[derive(Clone, Copy)]
enum End {
    Hi,
    Lo,
}

/// The corner at one end of the first edge (by name) that the piece has.
fn edge_end(p: &Piece, names: &[&str], end: End) -> Option<usize> {
    let e = names.iter().find_map(|n| p.edge_names.iter().position(|x| x == n))?;
    let (i, j) = (e, p.next(e));
    let (yi, yj) = (p.corners[i][1], p.corners[j][1]);
    Some(match end {
        End::Hi => if yi >= yj { i } else { j },
        End::Lo => if yi < yj { i } else { j },
    })
}

/// Trim pieces (bands, collars, cuffs, …) don't carry the garment's dimensions.
fn is_trim(p: &Piece) -> bool {
    let n = p.name.to_lowercase().replace("hoodie", "");
    ["band", "binding", "tie", "collar", "cuff", "hood", "lapel", "pocket", "placket", "facing", "yoke"].iter().any(|t| n.contains(t))
}

/// Give a freshly drafted garment (pieces from index `start`) its variables — Length, Width,
/// Sleeve, as they apply — and the dimensions they drive on each piece. The variables are
/// grouped under the garment ("T-shirt", or "T-shirt 2" for a second one) and named after it
/// (`tshirt.length`), so several garments on the table never share them.
pub fn add_variables(pat: &mut Pattern, g: Garment, start: usize) {
    use crate::pattern::{ConstraintKind, DimExpr, Variable};
    let mut group = g.label().to_string();
    let mut k = 2;
    while pat.vars.iter().any(|v| v.group.as_deref() == Some(group.as_str())) {
        group = format!("{} {k}", g.label());
        k += 1;
    }
    let mut prefix = crate::expr::slug(&group);
    while pat.vars.iter().any(|v| v.name.starts_with(&format!("{prefix}."))) {
        prefix.push('_');
    }
    // (variable, label, kind, which pieces, near point, far point, share of the variable)
    type Pick = fn(&Piece) -> Option<(usize, usize, f64)>;
    let length: Pick = |p| {
        if is_trim(p) || p.wrap.is_arm() || p.wrap == crate::pattern::Wrap::Head {
            return None;
        }
        let a = edge_end(p, &["Shoulder R", "Shoulder", "Raglan R", "Strap R", "Hip", "Side seam R"], End::Hi)?;
        let b = edge_end(p, &["Side seam R", "Side seam", "Side lower", "Skirt side R", "Outseam (calf)", "Outseam"], End::Lo)?;
        Some((a, b, 1.0))
    };
    let width: Pick = |p| {
        if is_trim(p) || p.wrap != crate::pattern::Wrap::Torso {
            return None;
        }
        for (l, r) in [("Side seam L", "Side seam R"), ("Bodice side L", "Bodice side R")] {
            if let (Some(a), Some(b)) = (edge_end(p, &[l], End::Hi), edge_end(p, &[r], End::Hi)) {
                return Some((a, b, 1.0));
            }
        }
        // one half of a front or back (a left or right twin): from the centre line out
        let a = edge_end(p, &["Centre front", "Centre back", "Centre back lower"], End::Lo)?;
        let b = edge_end(p, &["Side seam", "Side upper"], End::Hi)?;
        Some((a, b, 0.5))
    };
    let sleeve: Pick = |p| {
        if is_trim(p) || !p.wrap.is_arm() {
            return None;
        }
        let a = edge_end(p, &["Cap front", "Cap back", "Neck front", "Neck back"], End::Hi)?;
        let b = edge_end(p, &["Underarm front", "Underarm back", "Seam front", "Seam back"], End::Lo)?;
        Some((a, b, 1.0))
    };
    let mut specs: Vec<(&str, &str, ConstraintKind, Pick)> = vec![("length", "Length", ConstraintKind::DistanceY, length)];
    // the wrap dress's crossover bodices have no centre line to measure a width from
    if !matches!(g, Garment::WrapDress | Garment::CircleSkirt) && g.category() != crate::draft::Category::Bottoms {
        specs.push(("width", "Width", ConstraintKind::DistanceX, width));
    }
    if g.has_sleeve() {
        specs.push(("sleeve", "Sleeve", ConstraintKind::DistanceY, sleeve));
    }
    if g == Garment::CircleSkirt {
        // a circle skirt's hem is an arc: lengthening it isn't a straight stretch
        specs.clear();
    }
    for (key, label, kind, pick) in specs {
        let name = format!("{prefix}.{key}");
        let mut base: Option<f64> = None;
        let mut dims = Vec::new();
        for pi in start..pat.pieces.len() {
            let p = &pat.pieces[pi];
            let Some((a, b, share)) = pick(p) else { continue };
            if a == b {
                continue;
            }
            let k = if kind == ConstraintKind::DistanceX { 0 } else { 1 };
            let d = (p.corners[b][k] - p.corners[a][k]).abs();
            if d < 1.0 {
                continue;
            }
            let full = d / share;
            let b0 = *base.get_or_insert(full);
            // the same garment measure on every piece, plus any offset this piece has
            let off = d - b0 * share;
            let mut expr = if share == 1.0 { name.clone() } else { format!("{name} / {}", 1.0 / share) };
            if off.abs() > 0.05 {
                expr = format!("{expr} {} {:.1}", if off < 0.0 { '-' } else { '+' }, off.abs());
            }
            dims.push((p.id, a, b, d, expr));
        }
        let Some(v) = base else { continue };
        pat.vars.push(Variable { name: name.clone(), label: label.into(), group: Some(group.clone()), value: (v * 10.0).round() / 10.0, min: (v * 0.35).max(1.0).floor(), max: (v * 1.8 + 10.0).ceil() });
        for (pid, a, b, d, expr) in dims {
            let id = pat.new_id();
            pat.constraints.push(crate::pattern::Constraint { id, kind, a: (pid, a), b: (pid, b), value: Some(d) });
            pat.exprs.push(DimExpr { id, expr, stretch: true });
        }
    }
}

//! More garment blocks: tops (tank top, raglan tee, hoodie, shirt, blazer), a wrap dress, and
//! bottoms (pencil and circle skirts, chinos, shorts, leggings). All drafted from the body's
//! measurements in body coordinates (x across, y up, cm), front and back pieces wrapped around
//! the torso, sleeves round the arms, trouser legs round the legs and hoods round the head.

use crate::body::Body;
use crate::draft::{mirror, mirrored, named, qlen, DraftParams, Garment};
use crate::geom::*;
use crate::pattern::*;
use std::f64::consts::{PI, TAU};

/// Index of the edge called `name` (the drafts name every edge).
pub(crate) fn ei(p: &Piece, name: &str) -> usize {
    p.edge_names.iter().position(|n| n == name).unwrap_or_else(|| panic!("{}: no edge called {name}", p.name))
}

/// A symmetric piece from its right half. `half` runs from a point on the centre line (x = 0)
/// round the right side; `edges[i]` is the curve handle and name of the edge from `half[i]` to
/// `half[i + 1]` (names get " R", and " L" on the mirrored side). If the last point is off the
/// centre line, `across` joins it to its mirror image (a hem or a top edge).
pub(crate) fn symmetric(id: u32, name: &str, garment: &str, side: Side, half: &[V2], edges: &[(Option<V2>, &str)], across: Option<(Option<V2>, &str)>) -> Piece {
    let k = half.len() - 1;
    assert_eq!(edges.len(), k);
    let mut corners: Vec<V2> = half.to_vec();
    let mut ctrls: Vec<Option<V2>> = edges.iter().map(|e| e.0).collect();
    let mut names: Vec<String> = edges.iter().map(|e| format!("{} R", e.1)).collect();
    let start = match across {
        Some((c, n)) => {
            corners.push(mirror(half[k]));
            ctrls.push(c);
            names.push(n.to_string());
            k
        }
        None => k - 1,
    };
    // the left half, walked back up: corners mirror(half[j]) for j = start..1
    for j in (1..=start).rev() {
        if j != k || across.is_none() {
            corners.push(mirror(half[j]));
        }
    }
    // edges of the left half: mirror of edge j (from half[j+1] to half[j]), j = k-1 .. 0
    for j in (0..k).rev() {
        ctrls.push(edges[j].0.map(mirror));
        names.push(format!("{} L", edges[j].1));
    }
    // corners: with `across`, mirror(half[k]) was pushed above; without, half[k] is shared
    let mut p = Piece::new(id, name, garment, side, corners, ctrls);
    p.edge_names = names;
    assert_eq!(p.corners.len(), p.ctrls.len(), "{name}");
    p
}

/// A straight band (cuff, waistband, hem band, collar half): `len` wide, `h` tall, its bottom
/// edge at `y0` and split into seams of the given lengths (left to right), named "Seam 1"…; the
/// other edges are "Top", "End R" and "End L".
pub(crate) fn band(id: u32, name: &str, garment: &str, side: Side, segs: &[f64], h: f64, y0: f64) -> Piece {
    let len: f64 = segs.iter().sum();
    let hl = len / 2.0;
    let mut corners = vec![[-hl, y0 + h], [hl, y0 + h], [hl, y0]];
    let mut names = vec!["Top".to_string(), "End R".to_string()];
    // bottom: right to left
    let mut x = hl;
    for (i, s) in segs.iter().enumerate().rev() {
        x -= s;
        names.push(format!("Seam {}", i + 1));
        if i > 0 {
            corners.push([x, y0]);
        }
    }
    corners.push([-hl, y0]);
    names.push("End L".to_string());
    let n = corners.len();
    let mut p = Piece::new(id, name, garment, side, corners, vec![None; n]);
    p.edge_names = names;
    p
}

/// Sleeve cap height so the cap (two quadratic halves from the top to the underarm, half width
/// `hb`) is `target` long on each side.
fn cap_height(target: f64, hb: f64) -> f64 {
    let len = |ch: f64| qlen([0.0, ch], [hb * 0.55, ch * 1.02], [hb, 0.0]);
    let (mut lo, mut hi) = (0.5, 35.0);
    for _ in 0..60 {
        let m = (lo + hi) / 2.0;
        if len(m) < target {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo + hi) / 2.0
}

/// A pair of set-in sleeves (left first), cap sized to the armhole: `ah` is the armhole length
/// per side (front/back average), `bw` the width at the bicep, `sl` the length from the cap top
/// to the hem, `hem_w` the width at the hem. Left sleeve's x > 0 half is the front.
fn set_in_sleeves(ids: (u32, u32), garment: &str, ah: f64, bw: f64, sl: f64, hem_w: f64) -> (Piece, Piece, f64) {
    let hb = (bw / 2.0).min(ah - 2.5);
    let ch = cap_height(ah + 0.5, hb);
    let sl = sl.max(ch + 4.0);
    let hh = (hem_w / 2.0).min(hb);
    let mut l = symmetric(
        ids.0,
        "Sleeve left",
        garment,
        Side::Front,
        &[[0.0, ch], [hb, 0.0], [hh, ch - sl]],
        &[(Some([hb * 0.55, ch * 1.02]), "Cap"), (None, "Underarm")],
        Some((None, "Sleeve hem")),
    );
    for n in l.edge_names.iter_mut() {
        *n = n.replace(" R", " front").replace(" L", " back");
    }
    l.wrap = Wrap::ArmL;
    let mut r = mirrored(&l, ids.1, "Sleeve right");
    r.wrap = Wrap::ArmR;
    l.twin = Some((ids.1, 0));
    (l, r, sl)
}

/// Cuffs for a pair of sleeves: a band round each wrist, placed down the arm at the sleeve hem.
fn cuffs(ids: (u32, u32), garment: &str, len: f64, h: f64, at: f64) -> (Piece, Piece) {
    let mut l = band(ids.0, "Cuff left", garment, Side::Front, &[len], h, 0.0);
    l.wrap = Wrap::ArmL;
    l.place = [0.0, -at];
    let mut r = mirrored(&l, ids.1, "Cuff right");
    r.wrap = Wrap::ArmR;
    l.twin = Some((ids.1, 0));
    (l, r)
}

/// The usual bodice shape (one symmetric piece): centre neck, high shoulder point, shoulder
/// point, underarm, then down the side to the hem.
struct Block {
    nx: f64,
    ny: f64,
    sp: V2,
    a: V2,
    hem: V2,
    arm_f: V2,
    arm_b: V2,
}
impl Block {
    fn new(b: &Body, prm: DraftParams, nx: f64, sp: V2, arm_drop: f64, hem_y: f64) -> Block {
        let ny = b.y.shoulder + 1.0;
        let cw = ((b.m.bust + prm.ease) / 4.0).max(sp[0] + 2.0);
        let a = [cw, b.y.armpit - arm_drop];
        let hw = cw.max((b.m.hip + prm.ease * 0.7) / 4.0 + 1.0);
        Block { nx, ny, sp, a, hem: [hw, hem_y], arm_f: [sp[0] - 1.2, a[1] + 2.0], arm_b: [sp[0] - 0.4, a[1] + 3.2] }
    }
    fn piece(&self, id: u32, name: &str, garment: &str, side: Side, neck_depth: f64) -> Piece {
        let cf = [0.0, self.ny - neck_depth];
        let arm = if side == Side::Front { self.arm_f } else { self.arm_b };
        symmetric(
            id,
            name,
            garment,
            side,
            &[cf, [self.nx, self.ny], self.sp, self.a, self.hem],
            &[(Some([self.nx * 0.98, cf[1]]), "Neckline"), (None, "Shoulder"), (Some(arm), "Armhole"), (None, "Side seam")],
            Some((None, "Hem")),
        )
    }
    fn armhole(&self) -> f64 {
        (qlen(self.sp, self.arm_f, self.a) + qlen(self.sp, self.arm_b, self.a)) / 2.0
    }
}

struct Sewing<'a> {
    pat: &'a mut Pattern,
    seams: Vec<Seam>,
}
impl Sewing<'_> {
    fn sew(&mut self, a: (&Piece, &str), b: (&Piece, &str)) {
        let id = self.pat.new_id();
        self.seams.push(Seam { id, a: (a.0.id, ei(a.0, a.1)), b: (b.0.id, ei(b.0, b.1)) });
    }
}

/// Lay pieces out on the table in rows (each row centred), in the given order.
pub(crate) fn pack(pieces: &mut [Piece], row_w: f64) {
    let gap = 6.0;
    let mut rows: Vec<Vec<usize>> = vec![vec![]];
    let mut x = 0.0;
    for (i, p) in pieces.iter().enumerate() {
        let bb = bbox(&p.outline(12));
        let w = bb[2] - bb[0];
        if x > 0.0 && x + w > row_w {
            rows.push(vec![]);
            x = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        x += w + gap;
    }
    let mut top = 0.0;
    for row in rows {
        let bbs: Vec<[f64; 4]> = row.iter().map(|&i| bbox(&pieces[i].outline(12))).collect();
        let total: f64 = bbs.iter().map(|b| b[2] - b[0]).sum::<f64>() + gap * (row.len() as f64 - 1.0);
        let h = bbs.iter().map(|b| b[3] - b[1]).fold(0.0, f64::max);
        let mut x = -total / 2.0;
        for (k, &i) in row.iter().enumerate() {
            let b = bbs[k];
            pieces[i].layout = [x - b[0], top - b[3]];
            x += b[2] - b[0] + gap;
        }
        top -= h + gap * 1.5;
    }
}

pub(crate) fn draft(g: Garment, b: &Body, prm: DraftParams, pat: &mut Pattern) -> Option<(Vec<Piece>, Vec<Seam>)> {
    Some(match g {
        Garment::TankTop => tank_top(b, prm, pat),
        Garment::Raglan => raglan(b, prm, pat),
        Garment::Hoodie => hoodie(b, prm, pat),
        Garment::Shirt => shirt(b, prm, pat),
        Garment::Blazer => blazer(b, prm, pat),
        Garment::WrapDress => wrap_dress(b, prm, pat),
        Garment::PencilSkirt => pencil_skirt(b, prm, pat),
        Garment::CircleSkirt => circle_skirt(b, prm, pat),
        Garment::Chinos => trousers(b, prm, pat, &TrouserSpec::chinos()),
        Garment::Shorts => trousers(b, prm, pat, &TrouserSpec::shorts()),
        Garment::Leggings => trousers(b, prm, pat, &TrouserSpec::leggings()),
        Garment::Beanie => crate::hats::beanie(b, prm, pat),
        Garment::BucketHat => crate::hats::bucket_hat(b, prm, pat),
        Garment::EarHood => crate::hats::ear_hood(b, prm, pat),
        Garment::MedicalGown => medical_gown(b, prm, pat),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------- tops

fn tank_top(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "tank top";
    let (fid, bid) = (pat.new_id(), pat.new_id());
    let nx = 10.0;
    let ny = b.y.shoulder + 1.0;
    // narrow straps, a deep scooped armhole
    let sp = [nx + 5.0, ny - 1.6];
    let mut bk = Block::new(b, prm, nx, sp, 3.5, b.y.hip - 4.0 - prm.length);
    bk.arm_f = [sp[0] + 0.3, bk.a[1] + 0.6];
    bk.arm_b = [sp[0] + 0.8, bk.a[1] + 1.5];
    let front = bk.piece(fid, "Tank front", g, Side::Front, 13.0);
    let back = bk.piece(bid, "Tank back", g, Side::Back, 6.0);
    let mut s = Sewing { pat, seams: vec![] };
    for e in ["Shoulder R", "Shoulder L", "Side seam R", "Side seam L"] {
        s.sew((&front, e), (&back, e));
    }
    let seams = s.seams;
    let mut pieces = vec![front, back];
    pack(&mut pieces, 140.0);
    (pieces, seams)
}

fn raglan(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "raglan tee";
    let ids: Vec<u32> = (0..4).map(|_| pat.new_id()).collect();
    let nx = 8.0;
    let ny = b.y.shoulder + 1.0;
    let cw = (b.m.bust + prm.ease) / 4.0;
    let a = [cw, b.y.armpit - 4.5];
    let hem_y = (a[1] - 15.0).min(b.y.hip - 9.0 - prm.length);
    let hw = cw.max((b.m.hip + prm.ease * 0.7) / 4.0 + 1.0);
    // the raglan line runs from the neckline (a little in from the shoulder) to the underarm
    let body = |id: u32, name: &str, side: Side, depth: f64, rn: V2| {
        let cf = [0.0, ny - depth];
        // the raglan line leaves the neck heading out over the shoulder, then curves down to
        // the underarm
        let rag = [rn[0] + (a[0] - rn[0]) * 0.55, rn[1] - (rn[1] - a[1]) * 0.22];
        let p = symmetric(id, name, g, side, &[cf, rn, a, [hw, hem_y]], &[(Some([rn[0] * 0.85, cf[1] + (rn[1] - cf[1]) * 0.15]), "Neckline"), (Some(rag), "Raglan"), (None, "Side seam")], Some((None, "Hem")));
        (p, qlen(rn, rag, a))
    };
    let (front, lf) = body(ids[0], "Raglan front", Side::Front, 8.5, [nx - 0.5, ny - 2.5]);
    let (back, lb) = body(ids[1], "Raglan back", Side::Back, 2.5, [nx - 0.5, ny - 0.8]);
    // sleeve: a strip of neck at the top, raglan seams down to the underarm, then the sleeve
    let lr = (lf + lb) / 2.0;
    let g_n = 3.0;
    let hb = (b.arm_c + 6.0 + prm.ease * 0.3) / 2.0;
    let drop = (lr * lr - (hb - g_n) * (hb - g_n)).max(16.0).sqrt();
    let shoulder = (b.s2 + 1.0) - (nx - 0.5);
    let top = 0.0;
    let total = (shoulder + prm.sleeve).max(drop + 5.0);
    let hh = hb - 0.08 * (total - drop);
    let rag = [g_n + (hb - g_n) * 0.55, top - drop * 0.22];
    let mut sl = symmetric(ids[2], "Sleeve left", g, Side::Front, &[[0.0, top], [g_n, top], [hb, top - drop], [hh.max(hb * 0.75), top - total]], &[(None, "Neck"), (Some(rag), "Raglan"), (None, "Underarm")], Some((None, "Sleeve hem")));
    for n in sl.edge_names.iter_mut() {
        *n = n.replace(" R", " front").replace(" L", " back");
    }
    sl.wrap = Wrap::ArmL;
    // the top of the sleeve reaches in to the neck
    sl.place = [0.0, shoulder];
    let mut sr = mirrored(&sl, ids[3], "Sleeve right");
    sr.wrap = Wrap::ArmR;
    sl.twin = Some((ids[3], 0));
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&front, "Side seam R"), (&back, "Side seam R"));
    s.sew((&front, "Side seam L"), (&back, "Side seam L"));
    s.sew((&sl, "Raglan front"), (&front, "Raglan L"));
    s.sew((&sl, "Raglan back"), (&back, "Raglan L"));
    s.sew((&sr, "Raglan front"), (&front, "Raglan R"));
    s.sew((&sr, "Raglan back"), (&back, "Raglan R"));
    s.sew((&sl, "Underarm front"), (&sl, "Underarm back"));
    s.sew((&sr, "Underarm front"), (&sr, "Underarm back"));
    let seams = s.seams;
    let mut pieces = vec![front, back, sl, sr];
    pack(&mut pieces, 140.0);
    (pieces, seams)
}

fn hoodie(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "hoodie";
    let ids: Vec<u32> = (0..10).map(|_| pat.new_id()).collect();
    let nx = 9.5;
    let band_h = 7.0;
    let hem_y = b.y.hip - 7.0 - prm.length + band_h;
    // a dropped shoulder and a roomy, deep armhole
    let mut bk = Block::new(b, prm, nx, [b.s2 + 3.5, b.y.shoulder - 4.5], 7.0, hem_y);
    bk.hem = [bk.a[0], hem_y];
    let front = bk.piece(ids[0], "Hoodie front", g, Side::Front, 9.0);
    let back = bk.piece(ids[1], "Hoodie back", g, Side::Back, 2.5);
    // long sleeves gathered into rib cuffs
    let cuff_h = 7.0;
    let cuff_len = b.arm_c * 0.62 + 4.0;
    let (sl, sr, sleeve_len) = set_in_sleeves((ids[2], ids[3]), g, bk.armhole(), b.arm_c + 12.0, prm.sleeve - cuff_h, cuff_len * 1.3);
    let (cl, cr) = cuffs((ids[4], ids[5]), g, cuff_len, cuff_h, sleeve_len);
    // rib hem band (front and back halves)
    // a little shorter than the hem (rib hugs), but always clear of the hips so it sits there
    let hem_len = 2.0 * bk.hem[0];
    let band_len = (hem_len * 0.9).max((b.m.hip + 8.0) / 2.0);
    let mut bf = band(ids[6], "Hem band front", g, Side::Front, &[band_len], band_h, hem_y - band_h - 0.5);
    let mut bb = band(ids[7], "Hem band back", g, Side::Back, &[band_len], band_h, hem_y - band_h - 0.5);
    bf.sym = [true, false];
    bb.sym = [true, false];
    // hood, two halves round the head: face edge at x = 0, neck edge along the bottom (front
    // part to the front neckline, back part to the back neckline), crown seam over the top
    let lf = front.edge_len(ei(&front, "Neckline R")) + 1.5;
    let lb = back.edge_len(ei(&back, "Neckline R"));
    let w = lf + lb;
    let hh = 34.0;
    let mut hr = Piece::new(ids[8], "Hood right", g, Side::Front, vec![[0.0, 0.0], [2.5, hh], [w, 0.5], [lf, -0.8]], vec![Some([-1.5, hh / 2.0]), Some([w + 7.0, hh + 4.0]), None, Some([lf / 2.0, -1.2])]);
    hr.edge_names = vec!["Face".into(), "Crown".into(), "Neck back".into(), "Neck front".into()];
    hr.wrap = Wrap::Head;
    let mut hl = mirrored(&hr, ids[9], "Hood left");
    hl.wrap = Wrap::Head;
    hr.twin = Some((ids[9], 0));
    let mut s = Sewing { pat, seams: vec![] };
    for e in ["Shoulder R", "Shoulder L", "Side seam R", "Side seam L"] {
        s.sew((&front, e), (&back, e));
    }
    s.sew((&sl, "Cap front"), (&front, "Armhole L"));
    s.sew((&sl, "Cap back"), (&back, "Armhole L"));
    s.sew((&sr, "Cap front"), (&front, "Armhole R"));
    s.sew((&sr, "Cap back"), (&back, "Armhole R"));
    for sv in [&sl, &sr] {
        s.sew((sv, "Underarm front"), (sv, "Underarm back"));
    }
    s.sew((&cl, "Top"), (&sl, "Sleeve hem"));
    s.sew((&cr, "Top"), (&sr, "Sleeve hem"));
    for c in [&cl, &cr] {
        s.sew((c, "End R"), (c, "End L"));
    }
    s.sew((&bf, "Top"), (&front, "Hem"));
    s.sew((&bb, "Top"), (&back, "Hem"));
    s.sew((&bf, "End R"), (&bb, "End R"));
    s.sew((&bf, "End L"), (&bb, "End L"));
    s.sew((&hr, "Neck front"), (&front, "Neckline R"));
    s.sew((&hr, "Neck back"), (&back, "Neckline R"));
    s.sew((&hl, "Neck front"), (&front, "Neckline L"));
    s.sew((&hl, "Neck back"), (&back, "Neckline L"));
    s.sew((&hr, "Crown"), (&hl, "Crown"));
    let seams = s.seams;
    let mut pieces = vec![front, back, sl, sr, hl, hr, cl, cr, bf, bb];
    pack(&mut pieces, 150.0);
    (pieces, seams)
}

fn shirt(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "shirt";
    let ids: Vec<u32> = (0..9).map(|_| pat.new_id()).collect();
    let nx = 7.5;
    let ny = b.y.shoulder + 1.0;
    let hem_y = b.y.hip - 8.0 - prm.length;
    let bk = Block::new(b, prm, nx, [b.s2 + 1.0, b.y.shoulder - 3.5], 4.5, hem_y);
    let hw = bk.hem[0];
    // shirt-tail hem: higher at the sides
    let side_hem = [hw, hem_y + 6.0];
    let tail = Some([hw * 0.6, hem_y - 0.5]);
    // a front half (buttoned at the centre front; the button stand is the centre seam here)
    let cf = [0.0, ny - 7.5];
    let mut fr = Piece::new(
        ids[0],
        "Shirt front right",
        g,
        Side::Front,
        vec![cf, [nx, ny], bk.sp, bk.a, side_hem, [0.0, hem_y]],
        vec![Some([nx * 0.98, cf[1]]), None, Some(bk.arm_f), None, tail.map(|t| [t[0], t[1]]), None],
    );
    // the hem from the side down to the centre (handle mirrored left-right for its direction)
    fr.ctrls[4] = Some([hw * 0.55, hem_y]);
    fr.edge_names = ["Neckline", "Shoulder", "Armhole", "Side seam", "Hem", "Centre front"].iter().map(|s| s.to_string()).collect();
    let mut fl = mirrored(&fr, ids[1], "Shirt front left");
    fr.twin = Some((ids[1], 0));
    let cb = [0.0, ny - 2.0];
    let back = symmetric(
        ids[2],
        "Shirt back",
        g,
        Side::Back,
        &[cb, [nx, ny], bk.sp, bk.a, side_hem, [0.0, hem_y - 1.5]],
        &[(Some([nx * 0.98, cb[1]]), "Neckline"), (None, "Shoulder"), (Some(bk.arm_b), "Armhole"), (None, "Side seam"), (Some([hw * 0.55, hem_y - 1.5]), "Hem")],
        None,
    );
    let cuff_h = 6.0;
    let cuff_len = b.arm_c * 0.6 + 5.0;
    let (sl, sr, sleeve_len) = set_in_sleeves((ids[3], ids[4]), g, bk.armhole(), b.arm_c + 8.0, prm.sleeve - cuff_h, cuff_len + 5.0);
    let (cl, cr) = cuffs((ids[5], ids[6]), g, cuff_len, cuff_h, sleeve_len);
    // collar: a stand-up band round the neck, front and back halves
    let collar_h = 6.0;
    let lf = fr.edge_len(ei(&fr, "Neckline"));
    let lb = back.edge_len(ei(&back, "Neckline R"));
    let mut kf = band(ids[7], "Collar front", g, Side::Front, &[lf, lf], collar_h, (cf[1] + ny) / 2.0 + 0.5);
    let mut kb = band(ids[8], "Collar back", g, Side::Back, &[lb, lb], collar_h, (cb[1] + ny) / 2.0 + 0.5);
    kf.sym = [true, false];
    kb.sym = [true, false];
    let _ = &mut fl;
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&fr, "Shoulder"), (&back, "Shoulder R"));
    s.sew((&fl, "Shoulder"), (&back, "Shoulder L"));
    s.sew((&fr, "Side seam"), (&back, "Side seam R"));
    s.sew((&fl, "Side seam"), (&back, "Side seam L"));
    s.sew((&fr, "Centre front"), (&fl, "Centre front"));
    s.sew((&sl, "Cap front"), (&fl, "Armhole"));
    s.sew((&sl, "Cap back"), (&back, "Armhole L"));
    s.sew((&sr, "Cap front"), (&fr, "Armhole"));
    s.sew((&sr, "Cap back"), (&back, "Armhole R"));
    for sv in [&sl, &sr] {
        s.sew((sv, "Underarm front"), (sv, "Underarm back"));
    }
    s.sew((&cl, "Top"), (&sl, "Sleeve hem"));
    s.sew((&cr, "Top"), (&sr, "Sleeve hem"));
    for c in [&cl, &cr] {
        s.sew((c, "End R"), (c, "End L"));
    }
    s.sew((&kf, "Seam 1"), (&fl, "Neckline"));
    s.sew((&kf, "Seam 2"), (&fr, "Neckline"));
    s.sew((&kb, "Seam 1"), (&back, "Neckline L"));
    s.sew((&kb, "Seam 2"), (&back, "Neckline R"));
    s.sew((&kf, "End R"), (&kb, "End R"));
    s.sew((&kf, "End L"), (&kb, "End L"));
    let seams = s.seams;
    let mut pieces = vec![fl, fr, back, sl, sr, cl, cr, kf, kb];
    pack(&mut pieces, 150.0);
    (pieces, seams)
}

/// A medical (isolation) gown: a roomy knee-length front cut in one piece, two back panels
/// left open down the centre back (they tie in real life), long set-in sleeves finished with
/// rib cuffs, and a bound crew neck (a binding strip on the front and on each back panel).
fn medical_gown(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "medical gown";
    let ids: Vec<u32> = (0..10).map(|_| pat.new_id()).collect();
    let nx = 8.0;
    let ny = b.y.shoulder + 1.0;
    let hem_y = b.y.knee - 6.0 - prm.length;
    // a slightly dropped shoulder and a deep armhole, so it slips on over clothes
    let mut bk = Block::new(b, prm, nx, [b.s2 + 2.5, b.y.shoulder - 4.0], 6.0, hem_y);
    // a gentle A-line down to the knee
    let hw = bk.hem[0].max((b.m.hip + prm.ease) / 4.0) + 5.0;
    bk.hem = [hw, hem_y];
    let front = bk.piece(ids[0], "Gown front", g, Side::Front, 7.5);
    // back panels: a half back each, open at the centre back, wide enough to wrap past it a
    // little (they overlap and tie in real life)
    let wrap = 5.0;
    let cb = [-wrap * 0.4, ny - 2.2];
    let mut br = Piece::new(
        ids[1],
        "Gown back right",
        g,
        Side::Back,
        vec![cb, [nx, ny], bk.sp, bk.a, bk.hem, [-wrap, hem_y]],
        vec![Some([nx * 0.98, cb[1]]), None, Some(bk.arm_b), None, None, None],
    );
    br.edge_names = ["Neckline", "Shoulder", "Armhole", "Side seam", "Hem", "Centre back"].iter().map(|s| s.to_string()).collect();
    let bl = mirrored(&br, ids[2], "Gown back left");
    br.twin = Some((ids[2], 0));
    // long sleeves into rib cuffs
    let cuff_h = 7.0;
    let cuff_len = b.arm_c * 0.62 + 4.0;
    let (sl, sr, sleeve_len) = set_in_sleeves((ids[3], ids[4]), g, bk.armhole(), b.arm_c + 14.0, prm.sleeve - cuff_h, cuff_len * 1.35);
    let (cl, cr) = cuffs((ids[5], ids[6]), g, cuff_len, cuff_h, sleeve_len);
    // neck binding: a narrow strip on the front neckline, and one on each back panel
    let bind_h = 2.5;
    let lf = front.edge_len(ei(&front, "Neckline R"));
    let lb = br.edge_len(ei(&br, "Neckline"));
    let mut nf = band(ids[7], "Neck binding front", g, Side::Front, &[lf, lf], bind_h, ny - 3.0);
    nf.sym = [true, false];
    let mut nbr = band(ids[8], "Neck binding back right", g, Side::Back, &[lb], bind_h, ny - 0.5);
    for c in nbr.corners.iter_mut() {
        c[0] += lb / 2.0;
    }
    let nbl = mirrored(&nbr, ids[9], "Neck binding back left");
    nbr.twin = Some((ids[9], 0));
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&br, "Shoulder"), (&front, "Shoulder R"));
    s.sew((&bl, "Shoulder"), (&front, "Shoulder L"));
    s.sew((&br, "Side seam"), (&front, "Side seam R"));
    s.sew((&bl, "Side seam"), (&front, "Side seam L"));
    s.sew((&sl, "Cap front"), (&front, "Armhole L"));
    s.sew((&sl, "Cap back"), (&bl, "Armhole"));
    s.sew((&sr, "Cap front"), (&front, "Armhole R"));
    s.sew((&sr, "Cap back"), (&br, "Armhole"));
    for sv in [&sl, &sr] {
        s.sew((sv, "Underarm front"), (sv, "Underarm back"));
    }
    s.sew((&cl, "Top"), (&sl, "Sleeve hem"));
    s.sew((&cr, "Top"), (&sr, "Sleeve hem"));
    for c in [&cl, &cr] {
        s.sew((c, "End R"), (c, "End L"));
    }
    s.sew((&nf, "Seam 1"), (&front, "Neckline L"));
    s.sew((&nf, "Seam 2"), (&front, "Neckline R"));
    s.sew((&nbr, "Seam 1"), (&br, "Neckline"));
    s.sew((&nbl, "Seam 1"), (&bl, "Neckline"));
    s.sew((&nf, "End R"), (&nbr, "End R"));
    s.sew((&nf, "End L"), (&nbl, "End L"));
    let seams = s.seams;
    let mut pieces = vec![front, br, bl, sl, sr, cl, cr, nf, nbr, nbl];
    pack(&mut pieces, 170.0);
    (pieces, seams)
}

/// Split a quadratic edge (a, ctrl c, b) at t: (point, handle of the first part, handle of the second).
fn split_quad(a: V2, c: V2, b: V2, t: f64) -> (V2, V2, V2) {
    let q0 = lerp2(a, c, t);
    let q1 = lerp2(c, b, t);
    (lerp2(q0, q1, t), q0, q1)
}

fn blazer(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "blazer";
    let ids: Vec<u32> = (0..11).map(|_| pat.new_id()).collect();
    let nx = 8.5;
    let ny = b.y.shoulder + 1.0;
    let sp = [b.s2 + 1.5, b.y.shoulder - 2.5];
    let cw = ((b.m.bust + prm.ease) / 4.0).max(sp[0] + 2.0);
    let a = [cw, b.y.armpit - 4.0];
    let wst = [cw - 1.8, b.y.waist];
    let hem_y = b.y.hip - 6.0 - prm.length;
    let h = [cw.max((b.m.hip + prm.ease) / 4.0 + 0.5), hem_y];
    let break_y = b.y.waist + 5.0;
    // armholes split at the pitch points, where the two sleeve pieces meet
    let (pf, uf, lf_c) = split_quad(sp, [sp[0] - 1.2, a[1] + 2.0], a, 0.62);
    let (pb, ub, lb_c) = split_quad(sp, [sp[0] - 0.4, a[1] + 3.2], a, 0.55);
    // front right: closed (buttoned) at the centre front below the break, a V above it
    let side_c = Some([wst[0] + 0.6, (wst[1] + h[1]) / 2.0]);
    let mut fr = Piece::new(
        ids[0],
        "Blazer front right",
        g,
        Side::Front,
        vec![[nx, ny], sp, pf, a, wst, h, [0.0, hem_y - 1.0], [0.0, break_y]],
        vec![None, Some(uf), Some(lf_c), Some([a[0] - 0.4, (a[1] + wst[1]) / 2.0]), side_c, Some([h[0] * 0.5, hem_y - 1.5]), None, None],
    );
    fr.edge_names = ["Shoulder", "Armhole upper", "Armhole lower", "Side upper", "Side lower", "Hem", "Centre front", "Front edge"].iter().map(|s| s.to_string()).collect();
    let fl = mirrored(&fr, ids[1], "Blazer front left");
    fr.twin = Some((ids[1], 0));
    // back right: a shaped centre back seam
    let cb = [0.0, ny - 2.0];
    let mut br = Piece::new(
        ids[2],
        "Blazer back right",
        g,
        Side::Back,
        vec![cb, [nx, ny], sp, pb, a, wst, h, [0.0, hem_y], [1.3, b.y.waist]],
        vec![Some([nx * 0.98, cb[1]]), None, Some(ub), Some(lb_c), Some([a[0] - 0.4, (a[1] + wst[1]) / 2.0]), side_c, None, Some([0.9, (hem_y + b.y.waist) / 2.0]), Some([0.2, (b.y.waist + cb[1]) / 2.0])],
    );
    br.edge_names = ["Neckline", "Shoulder", "Armhole upper", "Armhole lower", "Side upper", "Side lower", "Hem", "Centre back lower", "Centre back upper"].iter().map(|s| s.to_string()).collect();
    let bl = mirrored(&br, ids[3], "Blazer back left");
    br.twin = Some((ids[3], 0));
    // two-piece sleeves: the top sleeve over the arm, the under sleeve beneath it
    let (fu, fl_len) = (qlen(sp, uf, pf), qlen(pf, lf_c, a));
    let (bu, bl_len) = (qlen(sp, ub, pb), qlen(pb, lb_c, a));
    let sleeve_total = prm.sleeve.max(30.0);
    let top_hw = (b.arm_c + 4.0) * 0.36;
    let under_hw = (b.arm_c + 4.0) * 0.16;
    let ch = cap_height((fu + bu) / 2.0 + 0.6, top_hw);
    let hem_hw = top_hw * 0.72;
    let mut ts = symmetric(ids[4], "Top sleeve left", g, Side::Front, &[[0.0, ch], [top_hw, 0.0], [hem_hw, ch - sleeve_total]], &[(Some([top_hw * 0.55, ch * 1.02]), "Cap"), (None, "Seam")], Some((None, "Hem")));
    // under sleeve: a shallow scoop from the underarm up to the pitch points
    let lower = (fl_len + bl_len) / 2.0;
    let scoop = ((lower * lower - under_hw * under_hw).max(4.0)).sqrt() * 0.55;
    let mut us = symmetric(ids[5], "Under sleeve left", g, Side::Front, &[[0.0, 0.0], [under_hw, scoop], [under_hw * 0.8, ch - sleeve_total]], &[(Some([under_hw * 0.55, scoop * 0.8]), "Cap"), (None, "Seam")], Some((None, "Hem")));
    for p in [&mut ts, &mut us] {
        for n in p.edge_names.iter_mut() {
            *n = n.replace(" R", " front").replace(" L", " back");
        }
        p.wrap = Wrap::ArmL;
    }
    // the under sleeve sits under the arm: half way round, and lower (its top is the underarm)
    let r_arm = b.arm_c / TAU + 1.6;
    us.place = [PI * r_arm, -ch + scoop];
    // half way round flips which side faces front: rename so "front" really is in front
    for n in us.edge_names.iter_mut() {
        *n = if n.ends_with(" front") { n.replace(" front", " back") } else { n.replace(" back", " front") };
    }
    let mut tsr = mirrored(&ts, ids[6], "Top sleeve right");
    let mut usr = mirrored(&us, ids[7], "Under sleeve right");
    tsr.wrap = Wrap::ArmR;
    usr.wrap = Wrap::ArmR;
    ts.twin = Some((ids[6], 0));
    us.twin = Some((ids[7], 0));
    // lapels: turned back over the chest (lying on top of the fronts)
    // gorge line out from the neck to the notch, the lapel's top edge down to its point, then
    // the outer edge curving back in to the break
    let mut lr = Piece::new(
        ids[8],
        "Lapel right",
        g,
        Side::Front,
        vec![[nx, ny], [nx + 4.0, ny - 2.5], [nx + 8.0, ny - 9.0], [2.5, break_y], [0.0, break_y]],
        vec![None, None, Some([nx + 6.0, (ny - 9.0 + break_y) / 2.0 + 1.0]), None, None],
    );
    lr.edge_names = ["Gorge", "Lapel top", "Lapel edge", "Break", "Roll line"].iter().map(|s| s.to_string()).collect();
    lr.lift = 0.8;
    let mut ll = mirrored(&lr, ids[9], "Lapel left");
    ll.lift = 0.8;
    lr.twin = Some((ids[9], 0));
    // collar round the back of the neck
    let lbk = br.edge_len(ei(&br, "Neckline"));
    let mut col = band(ids[10], "Collar", g, Side::Back, &[lbk, lbk], 5.0, cb[1] + 1.0);
    col.sym = [true, false];
    col.lift = 0.3;
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&fr, "Shoulder"), (&br, "Shoulder"));
    s.sew((&fl, "Shoulder"), (&bl, "Shoulder"));
    for e in ["Side upper", "Side lower"] {
        s.sew((&fr, e), (&br, e));
        s.sew((&fl, e), (&bl, e));
    }
    s.sew((&fr, "Centre front"), (&fl, "Centre front"));
    s.sew((&br, "Centre back upper"), (&bl, "Centre back upper"));
    s.sew((&br, "Centre back lower"), (&bl, "Centre back lower"));
    // sleeves: top caps to the upper armholes, under caps to the lower ones, then the two
    // sleeve seams
    s.sew((&ts, "Cap front"), (&fl, "Armhole upper"));
    s.sew((&ts, "Cap back"), (&bl, "Armhole upper"));
    s.sew((&us, "Cap front"), (&fl, "Armhole lower"));
    s.sew((&us, "Cap back"), (&bl, "Armhole lower"));
    s.sew((&tsr, "Cap front"), (&fr, "Armhole upper"));
    s.sew((&tsr, "Cap back"), (&br, "Armhole upper"));
    s.sew((&usr, "Cap front"), (&fr, "Armhole lower"));
    s.sew((&usr, "Cap back"), (&br, "Armhole lower"));
    s.sew((&ts, "Seam front"), (&us, "Seam front"));
    s.sew((&ts, "Seam back"), (&us, "Seam back"));
    s.sew((&tsr, "Seam front"), (&usr, "Seam front"));
    s.sew((&tsr, "Seam back"), (&usr, "Seam back"));
    s.sew((&lr, "Roll line"), (&fr, "Front edge"));
    s.sew((&ll, "Roll line"), (&fl, "Front edge"));
    s.sew((&col, "Seam 1"), (&bl, "Neckline"));
    s.sew((&col, "Seam 2"), (&br, "Neckline"));
    let seams = s.seams;
    let mut pieces = vec![fl, fr, bl, br, ts, us, tsr, usr, ll, lr, col];
    pack(&mut pieces, 160.0);
    (pieces, seams)
}

// --------------------------------------------------------------------------------- dresses

fn wrap_dress(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    // a wrap-look ("faux wrap") dress: two bodice fronts cross over each other, each reaching
    // the opposite side of the waist, and are sewn into the waist seam with the skirt, so the
    // wrap stays closed
    let g = "wrap dress";
    let ids: Vec<u32> = (0..5).map(|_| pat.new_id()).collect();
    let nx = 8.0;
    let ny = b.y.shoulder + 1.0;
    let sp = [b.s2 - 0.5, b.y.shoulder - 2.5];
    let cw = ((b.m.bust + prm.ease) / 4.0).max(sp[0] + 2.0);
    let a = [cw, b.y.armpit - 3.0];
    let yw = b.y.waist;
    let wx = (b.m.waist + prm.ease) / 4.0 + 1.0;
    let c = wx * 0.4;
    let hip = [(b.m.hip + prm.ease) / 4.0 + 1.5, b.y.hip];
    let hem_y = b.y.knee + 2.0 - prm.length;
    let hs = [hip[0] + 0.14 * (hip[1] - hem_y), hem_y];
    let side_c = Some([a[0] - 0.8, (a[1] + yw) / 2.0]);
    // bodice front: right shoulder, round the right armhole, along the waist all the way to the
    // left side, then the crossover neckline back up to the right shoulder
    let mut fr = Piece::new(
        ids[0],
        "Bodice front right",
        g,
        Side::Front,
        vec![[nx, ny], sp, a, [wx, yw], [c, yw], [0.0, yw], [-c, yw], [-wx, yw], [-wx, yw + 3.0]],
        vec![None, Some([sp[0] - 1.2, a[1] + 2.0]), side_c, None, None, None, None, None, Some([nx * 0.2, (ny + yw) / 2.0 - 3.0])],
    );
    // (a short straight end at the far side, rather than a sharp point)
    fr.edge_names = ["Shoulder", "Armhole", "Side", "Waist side R", "Waist mid R", "Waist mid L", "Waist side L", "Wrap end", "Neckline"].iter().map(|s| s.to_string()).collect();
    // the right front wraps over the left
    fr.lift = 0.9;
    let mut fl = mirrored(&fr, ids[1], "Bodice front left");
    fl.lift = 0.0;
    fr.twin = Some((ids[1], 0));
    let cb = [0.0, ny - 2.0];
    let back = symmetric(
        ids[2],
        "Bodice back",
        g,
        Side::Back,
        &[cb, [nx, ny], sp, a, [wx, yw], [0.0, yw]],
        &[(Some([nx * 0.98, cb[1]]), "Neckline"), (None, "Shoulder"), (Some([sp[0] - 0.4, a[1] + 3.2]), "Armhole"), (side_c, "Side"), (None, "Waist")],
        None,
    );
    let skirt_c = Some([hip[0] + 0.4, (yw + hs[1]) / 2.0 + 6.0]);
    let skirt_f = symmetric(
        ids[3],
        "Skirt front",
        g,
        Side::Front,
        &[[0.0, yw], [c, yw], [wx, yw], hs],
        &[(None, "Waist mid"), (None, "Waist side"), (skirt_c, "Side seam")],
        Some((Some([0.0, hem_y - 2.0]), "Hem")),
    );
    let skirt_b = symmetric(ids[4], "Skirt back", g, Side::Back, &[[0.0, yw], [wx, yw], hs], &[(None, "Waist"), (skirt_c, "Side seam")], Some((Some([0.0, hem_y - 2.0]), "Hem")));
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&fr, "Shoulder"), (&back, "Shoulder R"));
    s.sew((&fl, "Shoulder"), (&back, "Shoulder L"));
    s.sew((&fr, "Side"), (&back, "Side R"));
    s.sew((&fl, "Side"), (&back, "Side L"));
    for bf in [&fr, &fl] {
        for e in ["Waist side R", "Waist mid R", "Waist mid L", "Waist side L"] {
            s.sew((bf, e), (&skirt_f, e));
        }
    }
    s.sew((&back, "Waist R"), (&skirt_b, "Waist R"));
    s.sew((&back, "Waist L"), (&skirt_b, "Waist L"));
    s.sew((&skirt_f, "Side seam R"), (&skirt_b, "Side seam R"));
    s.sew((&skirt_f, "Side seam L"), (&skirt_b, "Side seam L"));
    let seams = s.seams;
    let mut pieces = vec![fl, fr, back, skirt_f, skirt_b];
    pack(&mut pieces, 170.0);
    (pieces, seams)
}

// ---------------------------------------------------------------------------------- skirts

/// A waistband in front and back halves round a set of waist edges (left to right), joined at
/// the sides.
fn waistband(ids: (u32, u32), g: &str, front: &[(&Piece, &str)], back: &[(&Piece, &str)], h: f64, y0: f64, s: &mut Sewing) -> (Piece, Piece) {
    let lens = |es: &[(&Piece, &str)]| es.iter().map(|(p, e)| p.edge_len(ei(p, e))).collect::<Vec<f64>>();
    let mut wf = band(ids.0, "Waistband front", g, Side::Front, &lens(front), h, y0);
    let mut wb = band(ids.1, "Waistband back", g, Side::Back, &lens(back), h, y0);
    for (k, (p, e)) in front.iter().enumerate() {
        s.sew((&wf, &format!("Seam {}", k + 1)), (p, e));
    }
    for (k, (p, e)) in back.iter().enumerate() {
        s.sew((&wb, &format!("Seam {}", k + 1)), (p, e));
    }
    s.sew((&wf, "End R"), (&wb, "End R"));
    s.sew((&wf, "End L"), (&wb, "End L"));
    wf.sym = [true, false];
    wb.sym = [true, false];
    (wf, wb)
}

fn pencil_skirt(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "pencil skirt";
    let ids: Vec<u32> = (0..4).map(|_| pat.new_id()).collect();
    let yw = b.y.waist;
    let yh = b.y.hip;
    let hq = (b.m.hip + prm.ease) / 4.0;
    let hem_y = b.y.knee + 4.0 - prm.length;
    let panel = |id: u32, name: &str, side: Side, dw: f64, dl: f64| {
        // waist darts take in the difference between waist and hip
        let sw = (b.m.waist + 2.0) / 4.0 + dw + 0.5;
        let dx = hq * 0.42;
        symmetric(
            id,
            name,
            g,
            side,
            &[[0.0, yw], [dx - dw / 2.0, yw], [dx, yw - dl], [dx + dw / 2.0, yw], [sw, yw + 0.6], [hq, yh], [hq - 2.0, hem_y]],
            &[(None, "Waist"), (None, "Dart in"), (None, "Dart out"), (None, "Waist side"), (Some([hq + 0.2, (yw + yh) / 2.0 + 3.0]), "Hip"), (None, "Side seam")],
            Some((None, "Hem")),
        )
    };
    let front = panel(ids[0], "Skirt front", Side::Front, 2.0, 9.0);
    let back = panel(ids[1], "Skirt back", Side::Back, 3.0, 13.0);
    let mut s = Sewing { pat, seams: vec![] };
    for p in [&front, &back] {
        s.sew((p, "Dart in R"), (p, "Dart out R"));
        s.sew((p, "Dart in L"), (p, "Dart out L"));
    }
    for e in ["Hip R", "Hip L", "Side seam R", "Side seam L"] {
        s.sew((&front, e), (&back, e));
    }
    let order = ["Waist side L", "Waist L", "Waist R", "Waist side R"];
    let fe: Vec<(&Piece, &str)> = order.iter().map(|e| (&front, *e)).collect();
    let be: Vec<(&Piece, &str)> = order.iter().map(|e| (&back, *e)).collect();
    let (wf, wb) = waistband((ids[2], ids[3]), g, &fe, &be, 3.5, yw + 0.4, &mut s);
    let seams = s.seams;
    let mut pieces = vec![front, back, wf, wb];
    pack(&mut pieces, 130.0);
    (pieces, seams)
}

fn circle_skirt(b: &Body, prm: DraftParams, pat: &mut Pattern) -> (Vec<Piece>, Vec<Seam>) {
    let g = "circle skirt";
    let ids: Vec<u32> = (0..4).map(|_| pat.new_id()).collect();
    let yw = b.y.waist;
    // a full circle: the waist is a circle of the waist's girth, the hem a circle `len` further out
    let r = (b.m.waist + prm.ease) / TAU;
    let len = (yw - (b.y.knee + 4.0) + prm.length).max(20.0);
    let rr = r + len;
    let c = [0.0, yw + r];
    // arcs from straight down (-90°) to the side (0°), in two quadratic pieces each
    let at = |rad: f64, deg: f64| [c[0] + rad * deg.to_radians().cos(), c[1] + rad * deg.to_radians().sin()];
    let ctrl = |rad: f64, d0: f64, d1: f64| at(rad / ((d1 - d0).abs() / 2.0).to_radians().cos(), (d0 + d1) / 2.0);
    let panel = |id: u32, name: &str, side: Side| {
        symmetric(
            id,
            name,
            g,
            side,
            &[at(r, -90.0), at(r, -45.0), at(r, 0.0), at(rr, 0.0), at(rr, -45.0), at(rr, -90.0)],
            &[(Some(ctrl(r, -90.0, -45.0)), "Waist a"), (Some(ctrl(r, -45.0, 0.0)), "Waist b"), (None, "Side seam"), (Some(ctrl(rr, 0.0, -45.0)), "Hem b"), (Some(ctrl(rr, -45.0, -90.0)), "Hem a")],
            None,
        )
    };
    let front = panel(ids[0], "Circle skirt front", Side::Front);
    let back = panel(ids[1], "Circle skirt back", Side::Back);
    let mut s = Sewing { pat, seams: vec![] };
    s.sew((&front, "Side seam R"), (&back, "Side seam R"));
    s.sew((&front, "Side seam L"), (&back, "Side seam L"));
    let order = ["Waist b L", "Waist a L", "Waist a R", "Waist b R"];
    let fe: Vec<(&Piece, &str)> = order.iter().map(|e| (&front, *e)).collect();
    let be: Vec<(&Piece, &str)> = order.iter().map(|e| (&back, *e)).collect();
    let (wf, wb) = waistband((ids[2], ids[3]), g, &fe, &be, 3.5, yw + 0.4, &mut s);
    let seams = s.seams;
    let mut pieces = vec![front, back, wf, wb];
    pack(&mut pieces, 180.0);
    (pieces, seams)
}

// -------------------------------------------------------------------------------- trousers

/// What varies between trouser styles.
pub(crate) struct TrouserSpec {
    pub label: &'static str,
    pub garment: &'static str,
    /// Waist line relative to the natural waist (negative: lower rise).
    pub rise: f64,
    /// Hem height above the ankle (cm); shorts: below the crotch instead (see `short`).
    pub hem_above_ankle: f64,
    /// Shorts: hem this far below the crotch.
    pub short: Option<f64>,
    /// Knee and hem girths as fractions of the hip (plus a constant).
    pub knee: (f64, f64),
    pub hem: (f64, f64),
    /// Crotch extensions (front, back) as fractions of the hip.
    pub ext: (f64, f64),
    pub band_h: f64,
    /// A dart in each back panel's waist (width, length).
    pub back_dart: Option<(f64, f64)>,
}
impl TrouserSpec {
    pub fn jeans() -> Self {
        TrouserSpec { label: "Jeans", garment: "jeans", rise: -3.0, hem_above_ankle: 1.5, short: None, knee: (0.40, 6.0), hem: (0.38, 3.0), ext: (1.0 / 16.0, 0.1), band_h: 4.0, back_dart: None }
    }
    fn chinos() -> Self {
        TrouserSpec { label: "Chinos", garment: "chinos", rise: -1.5, hem_above_ankle: 3.0, short: None, knee: (0.43, 8.0), hem: (0.41, 4.0), ext: (1.0 / 16.0, 0.1), band_h: 4.0, back_dart: Some((2.0, 10.0)) }
    }
    fn shorts() -> Self {
        TrouserSpec { label: "Shorts", garment: "shorts", rise: -3.0, hem_above_ankle: 0.0, short: Some(14.0), knee: (0.0, 0.0), hem: (0.64, 6.0), ext: (1.0 / 16.0, 0.1), band_h: 4.0, back_dart: None }
    }
    fn leggings() -> Self {
        TrouserSpec { label: "Leggings", garment: "leggings", rise: -1.0, hem_above_ankle: -1.0, short: None, knee: (0.35, 0.0), hem: (0.22, 0.0), ext: (1.0 / 20.0, 1.0 / 13.0), band_h: 5.0, back_dart: None }
    }
}

/// Trousers: front and back panels for each leg (left ones mirror the right ones, paired), and a
/// waistband in front and back halves.
pub(crate) fn trousers(b: &Body, prm: DraftParams, pat: &mut Pattern, sp: &TrouserSpec) -> (Vec<Piece>, Vec<Seam>) {
    let g = sp.garment;
    let ids: Vec<u32> = (0..6).map(|_| pat.new_id()).collect();
    let (frid, flid, brid, blid) = (ids[0], ids[1], ids[2], ids[3]);
    let m = &b.m;
    let yw = b.y.waist + sp.rise;
    let (yh, yc, yk) = (b.y.hip, b.y.crotch, b.y.knee);
    let yhem = match sp.short {
        Some(d) => yc - d - prm.length,
        None => (b.y.ankle + sp.hem_above_ankle - prm.length).min(yk - 10.0),
    };
    let wl = m.waist + (m.hip - m.waist) * (-sp.rise / 3.0 * 0.18).clamp(0.0, 0.3) + 2.0 + prm.ease.min(0.0);
    let hq = (m.hip + prm.ease) / 4.0;
    let knee = m.hip * sp.knee.0 + sp.knee.1;
    let hem = (m.hip * sp.hem.0 + sp.hem.1).max(if sp.short.is_none() { 0.0 } else { 0.0 });
    let has_knee = yhem < yk - 3.0;
    let panel = |id: u32, name: &str, side: Side, back: bool| {
        let ext = m.hip * if back { sp.ext.1 } else { sp.ext.0 } + if back { 1.0 } else { 0.5 };
        let cut = if back { 1.0 } else { 0.0 };
        let side_hip = hq + cut;
        let crotch_pt = [-ext, yc - if back { 3.0 } else { 2.0 }];
        let crease = (side_hip + crotch_pt[0]) / 2.0;
        let (kh, hh) = (knee / 4.0 + cut * 0.5, hem / 4.0 + cut * 0.5);
        let (top_in, low_in) = if back { ([3.5, yw + 3.0], [1.0, yc + 6.0]) } else { ([1.0, yw - 0.5], [0.0, yc + 5.0]) };
        let dart = if back { sp.back_dart } else { None };
        let side_waist = [top_in[0] + wl / 4.0 + if back { 0.6 } else { -0.6 } + dart.map_or(0.0, |d| d.0), yw];
        let hip_side = [side_hip, yh];
        let mut corners: Vec<V2> = vec![top_in];
        let mut ctrls: Vec<Option<V2>> = vec![];
        let mut names: Vec<&str> = vec![];
        if let Some((dw, dl)) = dart {
            // a dart half way along the back waist
            let mx = (top_in[0] + side_waist[0]) / 2.0;
            let my = (top_in[1] + side_waist[1]) / 2.0;
            corners.extend([[mx - dw / 2.0, my], [mx, my - dl], [mx + dw / 2.0, my]]);
            ctrls.extend([None, None, None, None]);
            names.extend(["Waist", "Dart in", "Dart out", "Waist side"]);
        } else {
            ctrls.push(Some([(top_in[0] + side_waist[0]) / 2.0, (top_in[1] + side_waist[1]) / 2.0 - 0.6]));
            names.push("Waist");
        }
        corners.extend([side_waist, hip_side]);
        ctrls.push(Some([side_hip + 0.4, (yw + yh) / 2.0 + 2.0]));
        names.push("Hip");
        let hem_out = [crease + hh, yhem];
        let hem_in = [crease - hh, yhem];
        if has_knee {
            corners.extend([[crease + kh, yk], hem_out, hem_in, [crease - kh, yk]]);
            ctrls.extend([None, None, None, None]);
            names.extend(["Outseam (thigh)", "Outseam (calf)", "Hem", "Inseam (calf)"]);
        } else {
            corners.extend([hem_out, hem_in]);
            ctrls.extend([None, None]);
            names.extend(["Outseam", "Hem"]);
        }
        let last = *corners.last().unwrap();
        corners.extend([crotch_pt, low_in]);
        ctrls.push(Some([(last[0] + crotch_pt[0]) / 2.0 + 1.6, (last[1] + crotch_pt[1]) / 2.0]));
        names.push(if has_knee { "Inseam (thigh)" } else { "Inseam" });
        ctrls.push(Some([low_in[0] - if back { 0.5 } else { 0.0 }, crotch_pt[1]]));
        names.push(if back { "Back crotch" } else { "Front crotch" });
        ctrls.push(None);
        names.push(if back { "Centre back" } else { "Centre front" });
        let mut p = named(Piece::new(id, name, g, side, corners, ctrls), &names);
        p.wrap = Wrap::LegR;
        p
    };
    let mut front_r = panel(frid, &format!("{} front right", sp.label), Side::Front, false);
    let mut back_r = panel(brid, &format!("{} back right", sp.label), Side::Back, true);
    let mut front_l = mirrored(&front_r, flid, &format!("{} front left", sp.label));
    let mut back_l = mirrored(&back_r, blid, &format!("{} back left", sp.label));
    front_l.wrap = Wrap::LegL;
    back_l.wrap = Wrap::LegL;
    front_r.twin = Some((flid, 0));
    back_r.twin = Some((blid, 0));
    let mut s = Sewing { pat, seams: vec![] };
    let leg_seams: &[&str] = if has_knee { &["Hip", "Outseam (thigh)", "Outseam (calf)", "Inseam (calf)", "Inseam (thigh)"] } else { &["Hip", "Outseam", "Inseam"] };
    for e in leg_seams {
        s.sew((&front_r, e), (&back_r, e));
        s.sew((&front_l, e), (&back_l, e));
    }
    s.sew((&front_r, "Front crotch"), (&front_l, "Front crotch"));
    s.sew((&front_r, "Centre front"), (&front_l, "Centre front"));
    s.sew((&back_r, "Back crotch"), (&back_l, "Back crotch"));
    s.sew((&back_r, "Centre back"), (&back_l, "Centre back"));
    if sp.back_dart.is_some() {
        for p in [&back_r, &back_l] {
            s.sew((p, "Dart in"), (p, "Dart out"));
        }
    }
    let fe = vec![(&front_l, "Waist"), (&front_r, "Waist")];
    let be: Vec<(&Piece, &str)> = if sp.back_dart.is_some() { vec![(&back_l, "Waist side"), (&back_l, "Waist"), (&back_r, "Waist"), (&back_r, "Waist side")] } else { vec![(&back_l, "Waist"), (&back_r, "Waist")] };
    let y0 = front_r.corners[ei(&front_r, "Hip")][1] + 0.5;
    let (wf, wb) = waistband((ids[4], ids[5]), g, &fe, &be, sp.band_h, y0, &mut s);
    let seams = s.seams;
    let mut pieces = vec![front_l, front_r, back_l, back_r, wf, wb];
    pack(&mut pieces, 190.0);
    (pieces, seams)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Measurements;

    #[test]
    fn every_garment_drafts_sews_and_stays_on() {
        let body = Body::new(Measurements::default());
        for g in crate::draft::GARMENTS {
            let mut pat = Pattern::default();
            crate::draft::apply_draft(&mut pat, g, &body, g.defaults(), false);
            assert!(pat.pieces.len() >= 2, "{}", g.label());
            // every seam joins two real edges, and every piece is a simple closed outline
            for s in &pat.seams {
                for e in [s.a, s.b] {
                    let p = pat.piece(e.0).unwrap_or_else(|| panic!("{}: seam to a missing piece", g.label()));
                    assert!(e.1 < p.n(), "{}: seam to a missing edge of {}", g.label(), p.name);
                }
            }
            for p in &pat.pieces {
                assert_eq!(p.edge_names.len(), p.n(), "{} {}", g.label(), p.name);
                assert!(poly_area(&p.outline(8)).abs() > 10.0, "{} {} has no area", g.label(), p.name);
            }
            // pairs really are mirror images
            for p in &pat.pieces {
                if let Some((t, _)) = p.twin {
                    assert!(twin_offset(p, pat.piece(t).unwrap()).is_some(), "{} {} isn't the mirror of its twin", g.label(), p.name);
                }
            }
            // it sews up and doesn't fall off: the top stays above the waist (tops, dresses,
            // skirts and trousers all hang from the shoulders or the waist)
            let mut c = crate::sim::Cloth::new(&pat, &body, &crate::fabric::presets()[1], 4.0);
            for _ in 0..220 {
                c.step(1.0 / 60.0);
            }
            assert!(c.welded, "{}: seams didn't close", g.label());
            let top = c.pos.iter().fold(f32::NEG_INFINITY, |m, p| m.max(p[1])) as f64;
            assert!(top > body.y.waist - 6.0, "{}: top at {top:.1}", g.label());
            assert!(c.pos.iter().all(|p| p.iter().all(|v| v.is_finite())), "{}", g.label());
        }
    }

    #[test]
    fn garment_variables_drive_their_dimensions() {
        let body = Body::new(Measurements::default());
        let bn = crate::pattern::body_names(&body.m);
        for g in crate::draft::GARMENTS {
            let mut pat = Pattern::default();
            crate::draft::apply_draft(&mut pat, g, &body, g.defaults(), false);
            if matches!(g, Garment::CircleSkirt | Garment::Beanie | Garment::BucketHat | Garment::EarHood) {
                assert!(pat.vars.is_empty());
                continue;
            }
            let names: Vec<String> = pat.vars.iter().map(|v| v.name.clone()).collect();
            assert!(names.iter().any(|n| n.ends_with(".length")), "{}: {names:?}", g.label());
            assert_eq!(names.iter().any(|n| n.ends_with(".sleeve")), pat.pieces.iter().any(|p| p.wrap.is_arm()), "{}: {names:?}", g.label());
            // nothing moves until a variable changes
            let before = pat.clone();
            assert!(pat.apply_vars(&bn).is_empty());
            for (p, q) in pat.pieces.iter().zip(&before.pieces) {
                for (a, b) in p.corners.iter().zip(&q.corners) {
                    assert!((a[0] - b[0]).abs() < 0.06 && (a[1] - b[1]).abs() < 0.06, "{} {} moved", g.label(), p.name);
                }
            }
            for dv in [7.0, -9.0] {
                for k in 0..pat.vars.len() {
                    pat.vars[k].value += dv;
                    assert!(pat.apply_vars(&bn).is_empty());
                    for e in &pat.exprs {
                        let c = *pat.constraints.iter().find(|c| c.id == e.id).unwrap();
                        let want = crate::expr::eval(&e.expr, &|n| pat.lookup(n, &bn)).unwrap();
                        let got = pat.constraint_measure(&c).unwrap();
                        assert!((got - want).abs() < 0.05, "{} {}: {} measures {got:.2}, wants {want:.2}", g.label(), pat.piece(c.a.0).unwrap().name, e.expr);
                    }
                    for p in &pat.pieces {
                        assert!(poly_area(&p.outline(8)).abs() > 10.0, "{} {}", g.label(), p.name);
                        if p.sym[0] {
                            assert!(p.symmetry_axis().is_some(), "{} {} lost its symmetry", g.label(), p.name);
                        }
                        if let Some((t, _)) = p.twin {
                            assert!(twin_offset(p, pat.piece(t).unwrap()).is_some(), "{} {} no longer mirrors its twin", g.label(), p.name);
                        }
                    }
                }
            }
        }
        // two of the same garment get separate variables
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, Garment::Tee, &body, Garment::Tee.defaults(), false);
        crate::draft::apply_draft(&mut pat, Garment::Tee, &body, Garment::Tee.defaults(), true);
        let groups: std::collections::BTreeSet<_> = pat.vars.iter().filter_map(|v| v.group.clone()).collect();
        assert_eq!(groups.len(), 2);
        let n = pat.vars.iter().filter(|v| v.name.ends_with(".length")).count();
        assert_eq!(n, 2);
        pat.apply_vars(&bn);
        let first = pat.pieces[0].corners.clone();
        let k = pat.vars.iter().position(|v| v.name == "kimonotee2.length").unwrap_or_else(|| panic!("{:?}", pat.vars.iter().map(|v| &v.name).collect::<Vec<_>>()));
        pat.vars[k].value += 10.0;
        pat.apply_vars(&bn);
        assert_eq!(pat.pieces[0].corners, first, "the first T-shirt doesn't change");
    }
}

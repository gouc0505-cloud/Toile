//! Write the drafted pattern pieces as an SVG (table layout): cargo run --example patsvg -- tshirt out.svg
use toile_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let gname = a.get(1).cloned().unwrap_or_default().to_lowercase().replace(['-', ' '], "");
    let g = draft::GARMENTS.iter().copied().find(|g| g.label().to_lowercase().replace(['-', ' '], "") == gname).unwrap_or(Garment::Tshirt);
    let b = Body::new(body::size_preset("M"));
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, g, &b, g.defaults(), false);
    let orig = pat.clone();
    // optional variable changes: length=+15 width=-6 …
    for kv in a.iter().skip(3) {
        if let Some((k, v)) = kv.split_once('=') {
            if let Some(var) = pat.vars.iter_mut().find(|x| x.name.ends_with(&format!(".{k}"))) {
                var.value += v.parse::<f64>().unwrap_or(0.0);
            }
        }
    }
    pat.apply_vars(&pattern::body_names(&b.m));
    let bb = pat.table_bbox().unwrap();
    let pad = 6.0;
    let (w, h) = (bb[2] - bb[0] + 2.0 * pad, bb[3] - bb[1] + 2.0 * pad);
    let mut s = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' width='{}' height='{}'><rect width='100%' height='100%' fill='#f6efe6'/>", w * 8.0, h * 8.0);
    for p in &orig.pieces {
        let pts: Vec<String> = p.outline(24).iter().map(|c| format!("{:.2},{:.2}", c[0] + p.layout[0] - bb[0] + pad, bb[3] - (c[1] + p.layout[1]) + pad)).collect();
        s += &format!("<polygon points='{}' fill='none' stroke='#39f' stroke-width='0.25' stroke-dasharray='1 0.6'/>", pts.join(" "));
    }
    for p in &pat.pieces {
        let pts: Vec<String> = p.outline(24).iter().map(|c| format!("{:.2},{:.2}", c[0] + p.layout[0] - bb[0] + pad, bb[3] - (c[1] + p.layout[1]) + pad)).collect();
        s += &format!("<polygon points='{}' fill='rgba(255,255,255,0.6)' stroke='#222' stroke-width='0.25'/>", pts.join(" "));
        for (i, n) in p.edge_names.iter().enumerate() {
            let q = p.edge_at(i, 0.5);
            s += &format!("<text x='{:.1}' y='{:.1}' font-size='1.6' fill='#c33' text-anchor='middle'>{} {:.1}</text>", q[0] + p.layout[0] - bb[0] + pad, bb[3] - (q[1] + p.layout[1]) + pad, n, p.edge_len(i));
        }
        let c = p.outline(8).iter().fold([0.0, 0.0], |a, c| [a[0] + c[0], a[1] + c[1]]);
        let k = p.outline(8).len() as f64;
        s += &format!("<text x='{:.1}' y='{:.1}' font-size='2.6' text-anchor='middle'>{}</text>", c[0] / k + p.layout[0] - bb[0] + pad, bb[3] - (c[1] / k + p.layout[1]) + pad, p.name);
    }
    s += "</svg>";
    std::fs::write(a.get(2).cloned().unwrap_or("pattern.svg".into()), s).unwrap();
}

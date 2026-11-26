//! Export a drafted tee + skirt as a tiled PDF.  cargo run --release --example pdf -- out.pdf [Letter|A4|...] [landscape] [imperial]
use toile_core::print::*;
use toile_core::*;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or("pattern.pdf".into());
    let body = Body::new(Measurements::default());
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, Garment::Tee, &body, Garment::Tee.defaults(), false);
    draft::apply_draft(&mut pat, Garment::Skirt, &body, Garment::Skirt.defaults(), true);
    let mut lay = PrintLayout::default();
    lay.page.paper = Paper::from_label(args.get(2).map(|s| s.as_str()).unwrap_or("Letter"));
    lay.page.landscape = args.iter().any(|a| a == "landscape");
    lay.arrange(&pat);
    let (c, r) = lay.grid(&pat);
    let units = if args.iter().any(|a| a == "imperial") { units::Units::Imperial } else { units::Units::Metric };
    let pdf = export_pdf(&pat, &lay, "Kimono tee + A-line skirt", units);
    std::fs::write(&out, &pdf).unwrap();
    println!("{out}: {} printed sheets (grid {c}×{r}) + cover, {} bytes", lay.used_sheets(&pat).len(), pdf.len());
}

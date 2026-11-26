use std::time::Instant;
use toile_core::*;
fn main() {
    for sz in ["XS", "M", "XL"] {
        for (fi, f) in fabric::presets().iter().enumerate() {
            if ![0usize, 1, 3, 5].contains(&fi) { continue; }
            for g in draft::GARMENTS {
                let body = Body::new(body::size_preset(sz));
                let mut pat = Pattern::default();
                draft::apply_draft(&mut pat, g, &body, g.defaults(), false);
                let mut cl = Cloth::new(&pat, &body, f, 2.5);
                let n0 = cl.n();
                let t0 = Instant::now();
                for _ in 0..300 { cl.step(1.0 / 60.0); }
                let ms = t0.elapsed().as_secs_f64() * 1000.0 / 300.0;
                let ymax = cl.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
                let nan = cl.pos.iter().any(|p| !p[0].is_finite());
                let (_, st) = cl.strain();
                println!("{sz:2} {:15} {:12} n {n0}->{} welded {} ms/frame {ms:.2} top {ymax:.0} p95 {:.1}% speed {:.2}{}",
                    f.label, g.label(), cl.n(), cl.welded, st.p95 * 100.0, cl.speed, if nan { " NAN" } else { "" });
            }
        }
    }
}

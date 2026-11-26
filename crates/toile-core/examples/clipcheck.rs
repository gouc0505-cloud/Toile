//! How much cloth ends up inside the walking body on the catwalk.
//! cargo run --release --example clipcheck -- <garment> [every N steps a new body] [seconds] [out.png]
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::*;

fn depth(b: &Body, p: [f32; 3]) -> f32 {
    let mut d = 0.0f32;
    for c in &b.caps {
        let ab = [c.b[0] - c.a[0], c.b[1] - c.a[1], c.b[2] - c.a[2]];
        let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
        let ap = [p[0] - c.a[0], p[1] - c.a[1], p[2] - c.a[2]];
        let t = if l2 > 0.0 { ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let q = [c.a[0] + ab[0] * t, c.a[1] + ab[1] * t, c.a[2] + ab[2] * t];
        let r = c.ra + (c.rb - c.ra) * t;
        let dl = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        d = d.max(r - dl);
    }
    d
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map_or(false, |a| a == "bench") {
        let a = std::time::Instant::now();
        for k in 0..600 {
            std::hint::black_box(catwalk::body_at(&Measurements::default(), k as f32 / 60.0));
        }
        println!("Body::new {:.3} ms", a.elapsed().as_secs_f64() * 1000.0 / 600.0);
        return;
    }
    let gname = args.get(1).cloned().unwrap_or("jeans".into()).to_lowercase();
    let every: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let secs: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let garment = draft::GARMENTS.iter().copied().find(|g| g.label().to_lowercase().replace(['-', ' '], "") == gname).unwrap_or(Garment::Dress);
    let base = Measurements::default();
    let fab = fabric::presets()[0].clone();
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, garment, &Body::new(base), garment.defaults(), false);
    let mut cloth = Cloth::new(&pat, &catwalk::body_at(&base, 0.0), &fab, 2.5);
    for _ in 0..420 {
        cloth.step(1.0 / 60.0);
    }
    let steps = (secs * 60.0) as usize;
    let (mut sum, mut worst, mut worst_t, mut n) = (0.0f64, 0.0f32, 0.0f32, 0usize);
    let mut tri_sum = 0.0f64;
    for k in 0..steps {
        let t = k as f32 / 60.0;
        if k % every == 0 {
            cloth.set_body(catwalk::body_at(&base, t + every as f32 / 60.0));
        }
        cloth.step(1.0 / 60.0);
        // the body as it really is at the end of the step
        let b = cloth.body.clone();
        let inside = cloth.pos.iter().filter(|p| depth(&b, **p) > 0.3).count();
        let tris = cloth.topo.tris.iter().filter(|t| {
            let (a, bb, c) = (cloth.pos[t[0] as usize], cloth.pos[t[1] as usize], cloth.pos[t[2] as usize]);
            depth(&b, [(a[0] + bb[0] + c[0]) / 3.0, (a[1] + bb[1] + c[1]) / 3.0, (a[2] + bb[2] + c[2]) / 3.0]) > 0.3
        }).count();
        let md = cloth.pos.iter().map(|p| depth(&b, *p)).fold(0.0f32, f32::max);
        sum += inside as f64 / cloth.n() as f64;
        tri_sum += tris as f64 / cloth.topo.tris.len() as f64;
        if std::env::var("PARTS").is_ok() && k % 60 == 0 {
            let mut h: std::collections::BTreeMap<String, (usize, f32)> = Default::default();
            for p in &cloth.pos {
                for c in &b.caps {
                    let ab = [c.b[0] - c.a[0], c.b[1] - c.a[1], c.b[2] - c.a[2]];
                    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
                    let tt = (((p[0] - c.a[0]) * ab[0] + (p[1] - c.a[1]) * ab[1] + (p[2] - c.a[2]) * ab[2]) / l2).clamp(0.0, 1.0);
                    let q = [c.a[0] + ab[0] * tt, c.a[1] + ab[1] * tt, c.a[2] + ab[2] * tt];
                    let r = c.ra + (c.rb - c.ra) * tt;
                    let dl = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                    if r - dl > 0.3 {
                        let e = h.entry(format!("{:?}@{:.0}", c.part, p[1])).or_insert((0, 0.0));
                        e.0 += 1;
                        e.1 = e.1.max(r - dl);
                    }
                }
            }
            println!("t={t:.1} {:?}", h);
        }
        if md > worst {
            worst = md;
            worst_t = t;
        }
        n += 1;
    }
    println!("{}: body every {every} step(s): particles inside {:.3}% · triangle centres inside {:.3}% · deepest {worst:.1} cm at t={worst_t:.2}", garment.label(), sum / n as f64 * 100.0, tri_sum / n as f64 * 100.0);
    if let Some(out) = args.get(4) {
        let b = catwalk::body_at(&base, secs);
        let mut scene = SceneCache::default();
        scene.update_body(&b);
        let (st, _) = cloth.strain();
        scene.update_cloth(&cloth.topo, &cloth.pos, &cloth.normals(), &st);
        let cam = Camera { theta: 0.9, dist: 200.0, phi: 1.5, target: [0.0, 55.0, 0.0], ..Camera::default() };
        let mut r = Renderer::new();
        let px = r.render(&cam, &scene.draw_list(&fab, View::Fabric, true), &Theme::default(), 600, 700, 2).to_vec();
        std::fs::write(out, png::encode_rgba(600, 700, &px)).unwrap();
    }
}
#[allow(dead_code)]
fn bench_body() {}

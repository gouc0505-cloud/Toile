use std::time::Instant;
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::*;
fn main() {
    let body = Body::new(Measurements::default());
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, Garment::Tee, &body, Garment::Tee.defaults(), false);
    let fab = fabric::presets()[2].clone();
    let mut cl = Cloth::new(&pat, &body, &fab, 2.5);
    for _ in 0..200 { cl.step(1.0 / 60.0); }
    let (st, _) = cl.strain();
    let mut scene = SceneCache::default();
    let t = Instant::now();
    scene.update_body(&body);
    println!("body mesh build {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    scene.update_cloth(&cl.topo, &cl.pos, &cl.normals(), &st);
    let mut r = Renderer::new();
    println!("threads {}", r.threads);
    for (w, h, ss) in [(700, 760, 1), (1000, 900, 1), (700, 760, 2)] {
        let mut cam = Camera::default();
        let mut times = vec![];
        for i in 0..12 {
            cam.theta = 0.3 + i as f32 * 0.01; // camera moves each frame
            let t = Instant::now();
            r.render(&cam, &scene.draw_list(&fab, View::Fabric, true), &Theme::default(), w, h, ss);
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("{w}x{h} ss{ss}: median {:.1} ms  timings {:?}", times[6], r.timings);
    }
    let t = Instant::now();
    for _ in 0..60 { cl.step(1.0 / 60.0); let _ = cl.normals(); let _ = cl.strain(); }
    println!("sim step + normals + strain: {:.2} ms", t.elapsed().as_secs_f64() * 1e3 / 60.0);
}

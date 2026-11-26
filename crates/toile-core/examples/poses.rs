//! Render the mannequin and a draped dress in each preset pose.  cargo run --release --example poses -- out_dir
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::*;
fn main() {
    let out = std::env::args().nth(1).unwrap_or(".".into());
    let fab = fabric::presets()[3].clone();
    for (i, pose) in body::POSES.iter().enumerate() {
        let mut m = Measurements::default();
        m.set_pose(pose);
        let body = Body::new(m);
        let mut pat = Pattern::default();
        draft::apply_draft(&mut pat, Garment::Dress, &body, Garment::Dress.defaults(), false);
        let mut cl = Cloth::new(&pat, &body, &fab, 2.5);
        for _ in 0..300 { cl.step(1.0 / 60.0); }
        let (st, stats) = cl.strain();
        let mut scene = SceneCache::default();
        scene.update_body(&body);
        scene.update_cloth(&cl.topo, &cl.pos, &cl.normals(), &st);
        let cam = Camera { theta: 0.75, dist: 390.0, target: [0.0, 92.0, 0.0], ..Camera::default() };
        let px = Renderer::new().render(&cam, &scene.draw_list(&fab, View::Fabric, true), &Theme::default(), 360, 520, 2).to_vec();
        std::fs::write(format!("{out}/pose_{i}.png"), png::encode_rgba(360, 520, &px)).unwrap();
        println!("{}: welded {} p95 {:.1}% nan {}", pose.name, cl.welded, stats.p95 * 100.0, cl.pos.iter().any(|p| !p[0].is_finite()));
    }
}

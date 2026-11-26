//! Render the Catwalk headlessly: live cloth on the walking model, venue, camera shots, flashes.
//! cargo run --release --example catwalk -- out_dir [seconds] [garment] [fabric index]
use toile_core::catwalk::{self, Venue};
use toile_core::render::{Renderer, Shade};
use toile_core::scene::{SceneCache, View};
use toile_core::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or("catwalk".into());
    let secs: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12.0);
    let garment = match args.get(3).map(|s| s.as_str()) { Some("tee") => Garment::Tee, Some("skirt") => Garment::Skirt, _ => Garment::Dress };
    let fab = fabric::presets()[args.get(4).and_then(|s| s.parse().ok()).unwrap_or(3)].clone();
    std::fs::create_dir_all(&out).unwrap();
    let base = Measurements::default();
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, garment, &Body::new(base), garment.defaults(), false);
    let t0 = 0.0f32;
    let mut cloth = Cloth::new(&pat, &catwalk::body_at(&base, t0), &fab, 2.5);
    for _ in 0..300 {
        cloth.step(1.0 / 60.0);
    }
    let venue = Venue::new();
    let mut moved = Vec::new();
    let mut scene = SceneCache::default();
    let mut r = Renderer::new();
    let (w, h) = (854usize, 480usize);
    let fps = 30.0;
    let frames = (secs * fps) as usize;
    let theme = catwalk::theme();
    let clock = std::time::Instant::now();
    let (mut t_sim, mut t_ren) = (0.0f32, 0.0f32);
    for f in 0..frames {
        let t = t0 + f as f32 / fps;
        let a = std::time::Instant::now();
        for k in 0..2 {
            let ts = t + k as f32 / 60.0;
            cloth.set_body(catwalk::body_at(&base, ts));
            cloth.step(1.0 / 60.0);
        }
        t_sim += a.elapsed().as_secs_f32();
        let a = std::time::Instant::now();
        let body = catwalk::body_at(&base, t + 1.0 / 30.0);
        scene.update_body(&body);
        let (st, _) = cloth.strain();
        scene.update_cloth(&cloth.topo, &cloth.pos, &cloth.normals(), &st);
        catwalk::venue_in_model_frame(&venue, t, &mut moved);
        let mut list: Vec<_> = scene.draw_list(&fab, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
        list.extend(catwalk::venue_draw_list(&venue, &moved));
        let cam = catwalk::camera_at(t);
        let mut px = r.render(&cam, &list, &theme, w, h, 1).to_vec();
        catwalk::paint_flashes(&mut px, w, h, &cam, t, &catwalk::flashes_at(&venue, t));
        t_ren += a.elapsed().as_secs_f32();
        std::fs::write(format!("{out}/f_{f:04}.png"), png::encode_rgba(w, h, &px)).unwrap();
    }
    println!("{frames} frames in {:.1}s (sim {:.1} ms/frame, render {:.1} ms/frame)", clock.elapsed().as_secs_f32(), t_sim * 1000.0 / frames as f32, t_ren * 1000.0 / frames as f32);
}

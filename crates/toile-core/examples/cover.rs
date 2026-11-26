//! Headless cover shoot: the garment on the posing model in the studio, a PNG per pose.
//! cargo run --release --example cover -- out_dir [garment] [fabric index]
use toile_core::render::{Renderer, Shade};
use toile_core::scene::{SceneCache, View};
use toile_core::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or("cover".into());
    let gname = args.get(2).cloned().unwrap_or("wrapdress".into());
    let garment = draft::GARMENTS.iter().copied().find(|g| g.label().to_lowercase().replace(['-', ' '], "") == gname).unwrap_or(Garment::WrapDress);
    let fab = fabric::presets()[args.get(3).and_then(|s| s.parse().ok()).unwrap_or(3)].clone();
    std::fs::create_dir_all(&out).unwrap();
    let base = Measurements::default();
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, garment, &Body::new(base), garment.defaults(), false);
    let mut cloth = Cloth::new(&pat, &Body::new(base), &fab, 2.5);
    for _ in 0..360 {
        cloth.step(1.0 / 60.0);
    }
    let paper = studio::PAPER;
    let bd = studio::backdrop(paper);
    let mut r = Renderer::new();
    let (w, h) = (480usize, 640usize);
    let mut scene = SceneCache::default();
    let (mut t, mut ease) = (0.0f32, 0.0f32);
    let per = studio::HOLD + studio::MOVE;
    for k in 0..studio::POSES.len() {
        // run the shoot to 2.4 s into pose k
        let until = k as f32 * per + 2.4;
        while t < until {
            t += 1.0 / 60.0;
            ease += 1.0 / 60.0;
            cloth.set_body(Body::new(studio::shoot_pose(&base, t, ease / 1.5)));
            cloth.step(1.0 / 60.0);
        }
        let body = cloth.body.clone();
        scene.update_body(&body);
        let (st, _) = cloth.strain();
        scene.update_cloth(&cloth.topo, &cloth.pos, &cloth.normals(), &st);
        let model: Vec<_> = scene.draw_list(&fab, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
        let mut list: Vec<_> = scene.draw_list(&fab, View::Fabric, true).into_iter().filter(|m| !matches!(m.shade, Shade::Floor)).collect();
        list.push(render::DrawMesh { pos: &bd.0, nrm: &bd.1, uv: None, scalar: None, tris: &bd.2, shade: bd.3, two_sided: true, cast_shadow: false });
        let cam = studio::camera_at(t, &body);
        let px = r.render(&cam, &list, &studio::theme(paper, false), w, h, 2).to_vec();
        std::fs::write(format!("{out}/pose_{k}.png"), png::encode_rgba(w, h, &px)).unwrap();
        // the model alone, see-through around her (to lay over the cover's title)
        let px = r.render(&cam, &model, &studio::theme(paper, true), w, h, 2).to_vec();
        std::fs::write(format!("{out}/model_{k}.png"), png::encode_rgba(w, h, &px)).unwrap();
        println!("pose {} ({})", k, studio::POSES[k].name);
    }
}

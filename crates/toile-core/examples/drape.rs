//! Headless drape: simulate a garment and write a PNG (and optionally an OBJ).
//!
//! cargo run --release --example drape -- --garment tee --fabric 0 --size M --view fabric --out tee.png [--obj tee.obj] [--seconds 6] [--pose "Arms down"]
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str, d: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned().unwrap_or(d.to_string());
    let gname = get("--garment", "tee").to_lowercase().replace(['-', ' '], "");
    let garment = draft::GARMENTS.iter().copied().find(|g| g.label().to_lowercase().replace(['-', ' '], "") == gname || (gname == "tee" && *g == Garment::Tee) || (gname == "dress" && *g == Garment::Dress) || (gname == "skirt" && *g == Garment::Skirt)).unwrap_or(Garment::Tee);
    let fabrics = fabric::presets();
    let fabric = fabrics[get("--fabric", "0").parse::<usize>().unwrap_or(0).min(fabrics.len() - 1)].clone();
    let mut bm = body::size_preset(&get("--size", "M"));
    if let Some(pose) = body::POSES.iter().find(|p| p.name.eq_ignore_ascii_case(&get("--pose", "A-pose"))) {
        bm.set_pose(pose);
    }
    let body = Body::new(bm);
    let draft_body = Body::new(body::size_preset(&get("--draft-size", &get("--size", "M"))));
    let view = match get("--view", "fabric").as_str() { "stretch" => View::Stretch, "mesh" => View::Mesh, _ => View::Fabric };
    let seconds: f32 = get("--seconds", "6").parse().unwrap_or(6.0);
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, garment, &draft_body, garment.defaults(), false);
    // --hole R: a round hole of radius R cm in the middle of the first piece
    if let Ok(r) = get("--hole", "x").parse::<f64>() {
        let f = pat.pieces[0].clone();
        let bb = geom::bbox(&f.outline(8));
        let _ = pat.add_hole(pattern::Hole::circle([(bb[0] + bb[2]) / 2.0 + f.layout[0], bb[1] * 0.4 + bb[3] * 0.6 + f.layout[1]], r));
    }
    let mut cloth = Cloth::new(&pat, &body, &fabric, get("--spacing", "2.5").parse().unwrap_or(2.5));
    let t0 = std::time::Instant::now();
    for _ in 0..(seconds * 60.0) as usize { cloth.step(1.0 / 60.0); }
    let sim_s = t0.elapsed().as_secs_f32();
    let (strain, stats) = cloth.strain();
    let mut scene = SceneCache::default();
    scene.update_body(&body);
    scene.update_cloth(&cloth.topo, &cloth.pos, &cloth.normals(), &strain);
    let cam = Camera { theta: get("--theta", "0.45").parse().unwrap_or(0.45), dist: get("--dist", "330").parse().unwrap_or(330.0), target: [0.0, (body.h * get("--ty", "0.6").parse::<f64>().unwrap_or(0.6)) as f32, 0.0], ..Camera::default() };
    let (w, h) = (get("--w", "800").parse().unwrap_or(800), get("--h", "900").parse().unwrap_or(900));
    let mut r = Renderer::new();
    let t1 = std::time::Instant::now();
    let px = r.render(&cam, &scene.draw_list(&fabric, view, true), &Theme::default(), w, h, get("--ss", "2").parse().unwrap_or(2)).to_vec();
    let render_ms = t1.elapsed().as_secs_f32() * 1000.0;
    std::fs::write(get("--out", "drape.png"), png::encode_rgba(w, h, &px)).unwrap();
    if args.iter().any(|a| a == "--obj") { std::fs::write(get("--obj", "drape.obj"), io::cloth_to_obj(&cloth)).unwrap(); }
    println!("{} in {} on {:?}: {} particles, welded {}, sim {:.2}s ({:.2} ms/frame), render {:.0} ms, stretch p95 {:.1}%",
        garment.label(), fabric.label, body.m.height, cloth.n(), cloth.welded, sim_s, sim_s * 1000.0 / (seconds * 60.0), render_ms, stats.p95 * 100.0);
}

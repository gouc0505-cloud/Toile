//! Draw a half-pattern skirt with the pen (mirrored on the fold), duplicate it as the back,
//! sew the sides, drape and render.  cargo run --release --example drawn -- out.png
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::sketch::*;
use toile_core::*;
fn main() {
    let out = std::env::args().nth(1).unwrap_or("drawn.png".into());
    let body = Body::new(Measurements::default());
    let mut pat = Pattern::default();
    let (wh, hh, hem) = ((body.m.waist + 2.0) / 4.0, (body.m.hip + 3.0) / 4.0 + 0.5, (body.m.hip + 3.0) / 4.0 + 9.0);
    let drop = body.y.waist - body.y.hip;
    let mut s = Sketch::new(true);
    s.add([0.0, 0.0], None);
    s.add([wh, 0.0], None);
    s.add([hh, -drop], Some([hh + 1.0, -drop - 6.0]));
    s.add([hem, -58.0], Some([hem + 4.0, -64.0]));
    s.add([0.0, -60.0], None);
    let (c, k) = s.outline(None).unwrap();
    let front = into_piece(&mut pat, &body, c, k, s.fold).unwrap();
    pat.piece_mut(front).unwrap().place[1] = body.y.waist + 1.0 - (body.y.shoulder + 2.0).round();
    let back = pat.duplicate_opposite(front).unwrap();
    for e in [1, 2, 5, 6] {
        pat.add_seam((front, e), (back, e)).unwrap();
    }
    let fab = fabric::presets()[2].clone();
    let mut cl = Cloth::new(&pat, &body, &fab, 2.5);
    for _ in 0..360 { cl.step(1.0 / 60.0); }
    let (strain, _) = cl.strain();
    let mut scene = SceneCache::default();
    scene.update_body(&body);
    scene.update_cloth(&cl.topo, &cl.pos, &cl.normals(), &strain);
    let cam = Camera { theta: 0.6, dist: 300.0, target: [0.0, 85.0, 0.0], ..Camera::default() };
    let mut r = Renderer::new();
    let px = r.render(&cam, &scene.draw_list(&fab, View::Fabric, true), &Theme::default(), 520, 640, 2).to_vec();
    std::fs::write(&out, png::encode_rgba(520, 640, &px)).unwrap();
    println!("pieces {} seams {} welded {} top {:.0}", pat.pieces.len(), pat.seams.len(), cl.welded, cl.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max));
}

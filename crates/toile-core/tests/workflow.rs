use std::time::{Duration, Instant};
use toile_core::runner::{Command, Phase, SimRunner};
use toile_core::*;

fn wait_for(r: &SimRunner, secs: f32, f: impl Fn(&runner::Snapshot) -> bool) -> Option<std::sync::Arc<runner::Snapshot>> {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f32() < secs {
        if let Some(s) = r.latest() {
            if f(&s) {
                return Some(s);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn threaded_runner_sews_welds_settles_and_pulls() {
    let body = Body::new(Measurements::default());
    let mut pat = Pattern::default();
    draft::apply_draft(&mut pat, Garment::Skirt, &body, Garment::Skirt.defaults(), false);
    let r = SimRunner::spawn();
    r.send(Command::Rebuild { pattern: Box::new(pat), body: Box::new(body.clone()), fabric: fabric::presets()[0].clone(), spacing: 3.2 });
    let s = wait_for(&r, 30.0, |s| s.welded).expect("seams weld");
    assert!(s.pos.len() < s.topo.pieces.iter().map(|p| p.map.len()).sum::<usize>(), "welding merged seam particles");
    let s = wait_for(&r, 60.0, |s| s.phase == Phase::Settled).expect("drape settles");
    let ymax = s.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(ymax > body.y.hip as f32, "skirt stays on the hips (top at {ymax})");
    // pull the hem forward, then release
    let k = s.pos.iter().enumerate().min_by(|a, b| a.1[1].partial_cmp(&b.1[1]).unwrap()).unwrap().0;
    let p = s.pos[k];
    r.send(Command::Grab(Some((k, p))));
    r.send(Command::MoveGrab([p[0], p[1] + 10.0, p[2] + 25.0]));
    let s2 = wait_for(&r, 20.0, |s| s.phase == Phase::Pulling && (s.pos[k][2] - p[2]) > 15.0).expect("grab moves fabric");
    assert!(s2.pos.iter().all(|q| q[0].is_finite()));
    r.send(Command::Grab(None));
    r.send(Command::Run(false));
    wait_for(&r, 5.0, |s| s.phase == Phase::Paused).expect("pauses");
}

#[test]
fn svg_import_sew_and_drape() {
    let body = Body::new(Measurements::default());
    let mut pat = Pattern::default();
    let mut pieces = io::import_svg(io::SAMPLE_SVG, &mut pat, &body).unwrap();
    io::place_imported(&pat, &mut pieces);
    pat.pieces.extend(pieces);
    let (f, b) = (pat.pieces[0].clone(), pat.pieces[1].clone());
    // sew edges whose endpoints coincide on the body and that are shoulders (short) or sides (long, near-vertical)
    for i in 0..f.n() {
        let (a0, a1) = (f.corners[i], f.corners[f.next(i)]);
        let len = f.edge_len(i);
        let vertical = (a1[1] - a0[1]).abs() > 30.0;
        let shoulder = len < 10.0 && f.ctrls[i].is_none();
        if !(vertical || shoulder) { continue; }
        if let Some(j) = (0..b.n()).find(|&j| {
            let (b0, b1) = (b.corners[j], b.corners[b.next(j)]);
            geom::dist(a0, b0) + geom::dist(a1, b1) < 1.0
        }) {
            pat.add_seam((f.id, i), (b.id, j)).unwrap();
        }
    }
    assert_eq!(pat.seams.len(), 4, "two shoulders and two sides");
    let mut cl = Cloth::new(&pat, &body, &fabric::presets()[2], 3.2);
    for _ in 0..300 { cl.step(1.0 / 60.0); }
    assert!(cl.welded);
    let ymax = cl.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(ymax > body.y.shoulder as f32 - 3.0, "shell top hangs from the shoulders (top {ymax})");
    let obj = io::cloth_to_obj(&cl);
    assert!(obj.lines().filter(|l| l.starts_with("f ")).count() > 500);
}

//! Renders the 3D track of the narrated tutorial: every simulation in it is run with the same
//! actions the desktop app performs (re-drape on body change, redraft, point edits, import,
//! sewing seam by seam, pulling the fabric, switching fabrics), and every frame of the fitting
//! view is rendered with the real renderer.
//!
//! cargo run --release --example tutorial -- <plan.json> <out_dir>

use std::collections::HashMap;
use std::sync::Arc;
use toile_core::json::Json;
use toile_core::render::{Camera, Renderer, Theme};
use toile_core::scene::{SceneCache, View};
use toile_core::sim::Topology;
use toile_core::*;

const W: usize = 520;
const H: usize = 606;
const FPS: f32 = 30.0;

struct Frame {
    topo: Arc<Topology>,
    pos: Vec<[f32; 3]>,
    strain: Vec<f32>,
    p95: f32,
    tight: f32,
    welded: bool,
    t: f32,
    speed: f32,
}

struct Shot {
    frames: Vec<Frame>,
    pattern: Pattern,
    step_ms: f32,
}

#[allow(clippy::type_complexity)]
fn run_shot(pat: &Pattern, body: &Body, seconds: f32, events: &[(f32, Box<dyn Fn(&mut Cloth)>)]) -> Shot {
    let mut cl = Cloth::new(pat, body, &fabric::presets()[0], 2.5);
    let mut frames = Vec::new();
    let steps = (seconds * 60.0) as usize;
    let mut fired = vec![false; events.len()];
    let t0 = std::time::Instant::now();
    for s in 0..=steps {
        for (k, (at, f)) in events.iter().enumerate() {
            if !fired[k] && cl.t >= *at {
                f(&mut cl);
                fired[k] = true;
            }
        }
        if s % 2 == 0 {
            let (strain, st) = cl.strain();
            frames.push(Frame { topo: cl.topo.clone(), pos: cl.pos.clone(), strain, p95: st.p95, tight: st.tight, welded: cl.welded, t: cl.t, speed: cl.speed });
        }
        if s < steps {
            cl.step(1.0 / 60.0);
        }
    }
    let step_ms = t0.elapsed().as_secs_f32() * 1000.0 / steps.max(1) as f32;
    Shot { frames, pattern: pat.clone(), step_ms }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let plan = Json::parse(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let out = std::path::PathBuf::from(&args[2]);
    std::fs::create_dir_all(out.join("frames")).unwrap();
    let mut seg = HashMap::new();
    for s in plan.get("segments").unwrap().as_arr().unwrap() {
        seg.insert(s.get("name").unwrap().as_str().unwrap().to_string(), (s.get("t0").unwrap().as_f64().unwrap() as f32, s.get("d").unwrap().as_f64().unwrap() as f32));
    }
    let total = plan.get("total").unwrap().as_f64().unwrap() as f32;
    let at = |name: &str, local: f32| seg[name].0 + local;

    let fabrics = fabric::presets();
    let body_m = Body::new(body::size_preset("M"));
    let body_l = Body::new(body::size_preset("L"));

    // ---------- patterns ----------
    let mut tee = Pattern::default();
    draft::apply_draft(&mut tee, Garment::Tee, &body_m, Garment::Tee.defaults(), false);
    let mut dress = Pattern::default();
    dress.next_id = 100;
    draft::apply_draft(&mut dress, Garment::Dress, &body_l, DraftParams { ease: 8.0, ..Garment::Dress.defaults() }, false);
    let mut d1 = dress.clone();
    {
        // in the app a drag edits the dragged piece only (mirror edits keep its two halves symmetric)
        let p = &mut d1.pieces[0];
        let h = p.corners[5];
        p.corners[5] = [h[0] + 6.0, h[1] - 2.0];
        p.corners[6] = [-(h[0] + 6.0), h[1] - 2.0];
    }
    let mut d2 = d1.clone();
    let front = d2.pieces[0].id;
    if let Some(c) = d2.piece_mut(front).unwrap().ctrls[0].as_mut() {
        c[1] -= 8.0;
    }
    let mut d3 = d2.clone();
    d3.insert_corner(front, 5, 0.5);
    let mut shell = Pattern::default();
    shell.next_id = 200;
    let mut pieces = io::import_svg(io::SAMPLE_SVG, &mut shell, &body_l).unwrap();
    io::place_imported(&shell, &mut pieces);
    shell.pieces.extend(pieces);
    let (sf, sb) = (shell.pieces[0].clone(), shell.pieces[1].clone());
    let mut shell_seams: Vec<((u32, usize), (u32, usize))> = Vec::new();
    for i in 0..sf.n() {
        let (a0, a1) = (sf.corners[i], sf.corners[sf.next(i)]);
        let vertical = (a1[1] - a0[1]).abs() > 30.0;
        let shoulder = sf.edge_len(i) < 10.0 && sf.ctrls[i].is_none();
        if !(vertical || shoulder) {
            continue;
        }
        if let Some(j) = (0..sb.n()).find(|&j| geom::dist(a0, sb.corners[j]) + geom::dist(a1, sb.corners[sb.next(j)]) < 1.0) {
            shell_seams.push(((sf.id, i), (sb.id, j)));
        }
    }
    // sewing order: right shoulder, right side, left shoulder, left side
    shell_seams.sort_by(|a, b| {
        let key = |e: &((u32, usize), (u32, usize))| {
            let c = sf.edge_at(e.0 .1, 0.5);
            ((c[0] < 0.0) as i32, (sf.edge_len(e.0 .1) > 10.0) as i32)
        };
        key(a).cmp(&key(b))
    });
    let shell_k = |k: usize| {
        let mut p = shell.clone();
        for s in &shell_seams[..k] {
            p.add_seam(s.0, s.1).unwrap();
        }
        p
    };

    // ---------- shots ----------
    eprintln!("simulating…");
    let none: Vec<(f32, Box<dyn Fn(&mut Cloth)>)> = vec![];
    let sew_click2 = |k: usize| 1.7 + 1.5 * k as f32;
    let f4_start = at("sew", sew_click2(3) + 0.05);
    let tail = total - f4_start + 0.5;
    let grab_t0 = at("drape", 1.0) - f4_start;
    let grab_t1 = at("drape", 4.2) - f4_start;
    let fab_poplin = at("fabric", 3.0) - f4_start;
    let fab_silk = at("fabric", 7.0) - f4_start;
    let f2 = fabrics[2].clone();
    let f3 = fabrics[3].clone();
    let grab_state: std::rc::Rc<std::cell::RefCell<Option<(usize, [f32; 3])>>> = Default::default();
    let gs1 = grab_state.clone();
    let gs2 = grab_state.clone();
    let mut f4_events: Vec<(f32, Box<dyn Fn(&mut Cloth)>)> = vec![
        (fab_poplin, Box::new(move |c: &mut Cloth| c.set_fabric(&f2))),
        (fab_silk, Box::new(move |c: &mut Cloth| c.set_fabric(&f3))),
        (grab_t1, Box::new(move |c: &mut Cloth| {
            c.grab = None;
            *gs2.borrow_mut() = None;
        })),
    ];
    // the pull: pick the front hem centre at grab start, then move it along a smooth path
    let n_pull = 40;
    for k in 0..=n_pull {
        let tk = grab_t0 + (grab_t1 - grab_t0) * k as f32 / n_pull as f32 - 1e-3;
        let gs = gs1.clone();
        let u = (std::f32::consts::PI * k as f32 / n_pull as f32).sin();
        f4_events.push((tk, Box::new(move |c: &mut Cloth| {
            let mut g = gs.borrow_mut();
            if g.is_none() {
                // lowest particle in front of the body near the centre line
                let (i, p) = c.pos.iter().enumerate().filter(|(_, p)| p[2] > 0.0 && p[0].abs() < 6.0).min_by(|a, b| a.1[1].partial_cmp(&b.1[1]).unwrap()).map(|(i, p)| (i, *p)).unwrap();
                *g = Some((i, p));
            }
            let (i, p0) = g.unwrap();
            c.grab = Some((i, [p0[0] + 8.0 * u, p0[1] + 12.0 * u, p0[2] + 26.0 * u]));
        })));
    }
    let shots: Vec<(&str, Shot)> = vec![
        ("A", run_shot(&tee, &body_m, 6.0, &none)),
        ("B", run_shot(&tee, &body_l, 7.0, &none)),
        ("C", run_shot(&dress, &body_l, 7.0, &none)),
        ("D1", run_shot(&d1, &body_l, 6.0, &none)),
        ("D2", run_shot(&d2, &body_l, 3.0, &none)),
        ("D3", run_shot(&d3, &body_l, 6.0, &none)),
        ("F0", run_shot(&shell_k(0), &body_l, 7.0, &none)),
        ("F1", run_shot(&shell_k(1), &body_l, 2.0, &none)),
        ("F2", run_shot(&shell_k(2), &body_l, 2.0, &none)),
        ("F3", run_shot(&shell_k(3), &body_l, 2.0, &none)),
        ("F4", run_shot(&shell_k(4), &body_l, tail, &f4_events)),
    ];
    let shots: HashMap<&str, Shot> = shots.into_iter().collect();
    eprintln!("simulated");

    // ---------- which shot is on screen when ----------
    let starts: Vec<(f32, Option<&str>)> = vec![
        (0.0, Some("A")),
        (at("body", 4.3), Some("B")),
        (at("draft", 7.2), Some("C")),
        (at("edit", 3.3), Some("D1")),
        (at("edit", 8.1), Some("D2")),
        (at("edit", 10.5), Some("D3")),
        (at("import", 2.5), None),
        (at("import", 6.8), Some("F0")),
        (at("sew", sew_click2(0) + 0.05), Some("F1")),
        (at("sew", sew_click2(1) + 0.05), Some("F2")),
        (at("sew", sew_click2(2) + 0.05), Some("F3")),
        (f4_start, Some("F4")),
    ];
    let shot_at = |t: f32| -> (Option<&str>, f32) {
        let mut cur = (None, 0.0);
        for &(s, name) in &starts {
            if t >= s {
                cur = (name, t - s);
            }
        }
        // the very first shot is shown already settled
        if cur.0 == Some("A") {
            cur.1 = 1e9;
        }
        cur
    };
    let cam_at = |t: f32, body: &Body| -> Camera {
        let h = body.h as f32;
        let mut c = Camera { target: [0.0, h * 0.57, 0.0], dist: h * 2.2, theta: 0.35, phi: 1.38, ..Camera::default() };
        let (l0, _) = seg["layout"];
        if t < seg["body"].0 {
            c.theta = 0.35 + 0.035 * (t - l0 + 6.0).max(0.0);
        } else if t < seg["drape"].0 {
            c.theta = 0.35;
        } else {
            let ld = t - seg["drape"].0;
            let orbit = smooth(5.0, 7.0, ld);
            let pan = smooth(7.2, 8.2, ld);
            let zoom = smooth(8.4, 10.0, ld);
            c.theta = 0.35 - 1.2 * orbit;
            c.target[1] += 14.0 * pan;
            c.dist = h * 2.2 - (h * 2.2 - 290.0) * zoom;
            if t >= seg["fabric"].0 {
                let lf = t - seg["fabric"].0;
                c.theta += 0.05 * lf;
            }
            if t >= seg["fit"].0 {
                let lt = t - seg["fit"].0;
                let back = smooth(0.0, 1.2, lt);
                c.target[1] -= 14.0 * back * 0.0;
                let th_end = 0.35 - 1.2 + 0.05 * seg["fabric"].1;
                c.theta = th_end + (0.55 - th_end) * back + 0.04 * lt;
                c.dist = 290.0 + (320.0 - 290.0) * back;
            }
            if t >= seg["save"].0 {
                let ls = t - seg["save"].0;
                c.theta = 0.55 + 0.04 * seg["fit"].1 + 0.06 * ls;
            }
        }
        c
    };
    let view_at = |t: f32| if t >= at("fit", 1.5) && t < at("save", 1.0) { View::Stretch } else { View::Fabric };
    let fabric_at = |t: f32| if t >= at("fabric", 7.0) { 3 } else if t >= at("fabric", 3.0) { 2 } else { 0 };

    // ---------- render ----------
    let mut renderer = Renderer::new();
    let theme = Theme::default();
    let mut scene = SceneCache::default();
    let n_frames = (total * FPS).ceil() as usize;
    let first = (at("launch", 6.2) * FPS) as usize;
    let mut track = Vec::new();
    let mut last_key = String::new();
    let mut last_file = String::new();
    let t_start = std::time::Instant::now();
    for fi in 0..n_frames {
        let t = fi as f32 / FPS;
        if fi < first {
            track.push(Json::Null);
            continue;
        }
        let (name, lt) = shot_at(t);
        let body = match name {
            Some("A") => &body_m,
            _ => &body_l,
        };
        let cam = cam_at(t, body);
        let view = view_at(t);
        let fidx = fabric_at(t);
        let shot = name.map(|n| &shots[n]);
        let frame = shot.map(|s| &s.frames[((lt * FPS) as usize).min(s.frames.len() - 1)]);
        let fidx_key = if view == View::Stretch { 9 } else { fidx };
        let key = format!("{:?}:{}:{:?}:{:.4}:{:.4}:{:.2}:{:.2}:{}", name, frame.map_or(0, |f| (f.t * 1000.0) as i64), view, cam.theta, cam.dist, cam.target[1], body.h, fidx_key);
        let file = format!("frames/f{fi:05}.png");
        let stride: usize = std::env::var("TUT_STRIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        if key == last_key || (fi % stride != 0 && !last_file.is_empty()) {
            std::fs::hard_link(out.join(&last_file), out.join(&file)).or_else(|_| std::fs::copy(out.join(&last_file), out.join(&file)).map(|_| ())).unwrap();
        } else {
            scene.update_body(body);
            match frame {
                Some(f) => {
                    let nrm = body::vertex_normals(&f.pos, &f.topo.tris);
                    scene.update_cloth(&f.topo, &f.pos, &nrm, &f.strain);
                }
                None => scene.clear_cloth(),
            }
            let fab = &fabrics[fidx];
            let px = renderer.render(&cam, &scene.draw_list(fab, view, true), &theme, W, H, 2).to_vec();
            std::fs::write(out.join(&file), png::encode_rgba(W, H, &px)).unwrap();
            last_key = key;
            last_file = file.clone();
        }
        // metadata for the UI overlay
        let phase = match (shot, frame) {
            (None, _) | (_, None) => "Idle",
            (Some(_), Some(f)) => {
                if f.t < 1.4 || !f.welded {
                    "Sewing"
                } else if name == Some("F4") && t >= at("drape", 1.0) && t < at("drape", 4.2) {
                    "Pulling fabric"
                } else if f.speed < 0.9 {
                    "Settled"
                } else {
                    "Draping"
                }
            }
        };
        let pat: Option<&Pattern> = shot.map(|s| &s.pattern);
        let fit = Json::Arr(
            [("Bust", body.y.bust, body.m.bust), ("Waist", body.y.waist, body.m.waist), ("Hip", body.y.hip, body.m.hip)]
                .iter()
                .map(|(n, y, b)| {
                    let g = pat.and_then(|p| p.girth_at(*y));
                    Json::Arr(vec![Json::Str(n.to_string()), Json::Num(*b), g.map_or(Json::Null, Json::Num)])
                })
                .collect(),
        );
        let mut grab = Json::Null;
        if name == Some("F4") && t >= at("drape", 0.6) && t < at("drape", 4.6) {
            if let Some(f) = frame {
                // cursor follows the hem centre particle (lowest front point near centre at grab start)
                let fr0 = &shot.unwrap().frames[(((at("drape", 1.0) - f4_start) * FPS) as usize).min(shot.unwrap().frames.len() - 1)];
                let (i, _) = fr0.pos.iter().enumerate().filter(|(_, p)| p[2] > 0.0 && p[0].abs() < 6.0).min_by(|a, b| a.1[1].partial_cmp(&b.1[1]).unwrap()).unwrap();
                if let Some((x, y, _)) = cam.project(f.pos[i], W as f32, H as f32) {
                    grab = Json::Arr(vec![Json::Num(x as f64), Json::Num(y as f64)]);
                }
            }
        }
        track.push(Json::Obj(vec![
            ("img".into(), Json::Str(file)),
            ("phase".into(), Json::Str(phase.into())),
            ("seams".into(), Json::Num(pat.map_or(0, |p| p.seams.len()) as f64)),
            ("n".into(), Json::Num(frame.map_or(0, |f| f.pos.len()) as f64)),
            ("ms".into(), Json::Num(shot.map_or(0.0, |s| s.step_ms) as f64)),
            ("p95".into(), Json::Num(frame.map_or(0.0, |f| f.p95) as f64)),
            ("tight".into(), Json::Num(frame.map_or(0.0, |f| f.tight) as f64)),
            ("fit".into(), fit),
            ("view".into(), Json::Str(format!("{view:?}"))),
            ("fabric".into(), Json::Num(fidx as f64)),
            ("grab".into(), grab),
        ]));
        if fi % 300 == 0 {
            eprintln!("frame {fi}/{n_frames} ({:.0}s)", t_start.elapsed().as_secs_f32());
        }
    }
    std::fs::write(out.join("track.json"), Json::Arr(track).to_string_pretty()).unwrap();

    // ---------- pattern data for the 2D table ----------
    let pj = |p: &Pattern| Json::parse(&io::pattern_to_json(p, &body_l.m)).unwrap();
    let seams_j = Json::Arr(
        shell_seams
            .iter()
            .map(|s| Json::Arr(vec![Json::Num(s.0 .0 as f64), Json::Num(s.0 .1 as f64), Json::Num(s.1 .0 as f64), Json::Num(s.1 .1 as f64)]))
            .collect(),
    );
    let fabrics_j = Json::Arr(fabrics.iter().map(|f| Json::Obj(vec![
        ("label".into(), Json::Str(f.label.clone())),
        ("weight".into(), Json::Num(f.weight)),
        ("color".into(), Json::Arr(f.color.iter().map(|&c| Json::Num(c as f64)).collect())),
        ("print".into(), Json::Str(f.print.label().into())),
        ("stretch".into(), Json::Num(f.stretch)),
        ("bend".into(), Json::Num(f.bend)),
        ("friction".into(), Json::Num(f.friction)),
    ])).collect());
    let data = Json::Obj(vec![
        ("tee".into(), pj(&tee)),
        ("dress".into(), pj(&dress)),
        ("d1".into(), pj(&d1)),
        ("d2".into(), pj(&d2)),
        ("d3".into(), pj(&d3)),
        ("shell".into(), pj(&shell)),
        ("shellSeams".into(), seams_j),
        ("fabrics".into(), fabrics_j),
        ("sizes".into(), Json::Obj(["M", "L"].iter().map(|s| {
            let m = body::size_preset(s);
            (s.to_string(), Json::Arr(vec![Json::Num(m.height), Json::Num(m.bust), Json::Num(m.waist), Json::Num(m.hip), Json::Num(m.shoulder)]))
        }).collect())),
    ]);
    std::fs::write(out.join("patterns.json"), data.to_string_pretty()).unwrap();
    eprintln!("done in {:.0}s", t_start.elapsed().as_secs_f32());
}

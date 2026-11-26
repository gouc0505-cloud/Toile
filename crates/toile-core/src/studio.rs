//! The cover shoot: the model poses in a photo studio (a seamless paper sweep), moving from
//! pose to pose on a loop while the photographer shoots, for the magazine cover.
//!
//! Like the catwalk, everything is a pure function of time, so the app and the headless
//! example agree; the cloth is simulated live on the posing body.

use crate::body::Measurements;
use crate::fabric::Print;
use crate::geom::*;
use crate::render::{rgb_lin, Camera, Shade, Theme};

/// Seconds each pose is held, and the move between two poses.
pub const HOLD: f32 = 3.4;
pub const MOVE: f32 = 1.1;

/// A studio pose (body angles in degrees; `lean` bends forward at the hips, `sit` sits on the
/// stool) and how the photographer shoots it: angle round the model, height of view (polar
/// angle: below 1.57 looks down, above looks up), distance (× body height) and aim (× height).
#[derive(Clone, Copy, Debug)]
pub struct StudioPose {
    pub name: &'static str,
    pub arm_angle: f64,
    pub elbow_bend: f64,
    pub leg_spread: f64,
    pub stride: f64,
    pub arm_swing: f64,
    pub knee_l: f64,
    pub knee_r: f64,
    pub lean: f64,
    pub sit: f64,
    pub cam: [f32; 4],
}

const fn pose(name: &'static str, arm: f64, elbow: f64, spread: f64, stride: f64, swing: f64, kl: f64, kr: f64, lean: f64, sit: f64, cam: [f32; 4]) -> StudioPose {
    StudioPose { name, arm_angle: arm, elbow_bend: elbow, leg_spread: spread, stride, arm_swing: swing, knee_l: kl, knee_r: kr, lean, sit, cam }
}

pub const POSES: [StudioPose; 8] = [
    // low and close, looking up: a power pose
    pose("Power", 30.0, 72.0, 7.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.25, 1.72, 1.7, 0.6]),
    // full length, mid-stride, from the side
    pose("Mid-stride", 16.0, 14.0, 0.0, 18.0, 16.0, 4.0, 22.0, 4.0, 0.0, [-0.75, 1.55, 1.85, 0.5]),
    // bent forward at the hips, in profile
    pose("Bend", 14.0, 28.0, 4.0, 4.0, 10.0, 8.0, 8.0, 38.0, 0.0, [0.95, 1.52, 1.75, 0.5]),
    // sitting on the stool, from a little above
    pose("Seated", 22.0, 62.0, 8.0, 6.0, 0.0, 0.0, 10.0, 10.0, 1.0, [0.45, 1.38, 1.5, 0.55]),
    // arms flung out, wide and low
    pose("Arms out", 66.0, 30.0, 10.0, 0.0, 0.0, 0.0, 0.0, -4.0, 0.0, [-0.2, 1.72, 2.0, 0.5]),
    // close-up on the top half
    pose("Close-up", 24.0, 48.0, 3.0, 0.0, -8.0, 0.0, 6.0, 6.0, 0.0, [0.55, 1.5, 0.95, 0.73]),
    // perched on the edge of the stool, leaning in to the camera
    pose("Perched", 18.0, 36.0, 12.0, -4.0, 0.0, 14.0, 0.0, 22.0, 0.85, [-0.4, 1.45, 1.4, 0.55]),
    // over the shoulder, three-quarter back
    pose("Over the shoulder", 20.0, 40.0, 4.0, 8.0, -12.0, 10.0, 0.0, -6.0, 0.0, [-0.95, 1.5, 1.45, 0.6]),
];

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Which pose the shoot is on at time t, the one it's moving to, and how far (0 holding, …1).
pub fn shoot_at(t: f32) -> (usize, usize, f32) {
    let cycle = HOLD + MOVE;
    let t = t.max(0.0);
    let k = (t / cycle).floor() as usize;
    let into = t - k as f32 * cycle;
    let (a, b) = (k % POSES.len(), (k + 1) % POSES.len());
    if into < HOLD {
        (a, b, 0.0)
    } else {
        (a, b, smooth((into - HOLD) / MOVE))
    }
}

/// The body posed at time t of the shoot, eased in from the standing pose of `base` over
/// u = 0..1 (like the catwalk, so the arms don't swing through the garment).
pub fn shoot_pose(base: &Measurements, t: f32, u: f32) -> Measurements {
    let (a, b, f) = shoot_at(t);
    let (pa, pb) = (POSES[a], POSES[b]);
    let l = |x: f64, y: f64| x + (y - x) * f as f64;
    let e = smooth(u) as f64;
    let mix = |s: f64, w: f64| s + (w - s) * e;
    let mut m = *base;
    m.arm_angle = mix(base.arm_angle, l(pa.arm_angle, pb.arm_angle));
    m.elbow_bend = mix(base.elbow_bend, l(pa.elbow_bend, pb.elbow_bend));
    m.leg_spread = mix(base.leg_spread, l(pa.leg_spread, pb.leg_spread));
    m.stride = mix(base.stride, l(pa.stride, pb.stride));
    m.arm_swing = mix(base.arm_swing, l(pa.arm_swing, pb.arm_swing));
    m.knee_l = mix(base.knee_l, l(pa.knee_l, pb.knee_l));
    m.knee_r = mix(base.knee_r, l(pa.knee_r, pb.knee_r));
    m.lean = mix(base.lean, l(pa.lean, pb.lean));
    // getting up and sitting down happen in the middle of the move
    let fs = smooth(((f - 0.15) / 0.7).clamp(0.0, 1.0)) as f64;
    m.sit = mix(base.sit, pa.sit + (pb.sit - pa.sit) * fs);
    // never quite still: breathing, a shifting weight, hands that move
    let tt = t as f64;
    let alive = e * (1.0 - m.sit * 0.6);
    m.arm_swing += alive * 5.0 * (tt * 1.3).sin();
    m.elbow_bend += alive * 6.0 * (tt * 0.9 + 1.0).sin();
    m.arm_angle += alive * 3.0 * (tt * 0.7).sin();
    m.stride += alive * 3.0 * (tt * 0.6 + 0.5).sin();
    m.lean += alive * 2.0 * (tt * 0.8).sin();
    m.knee_l = (m.knee_l + alive * 4.0 * (tt * 0.6).sin().max(0.0)).max(0.0);
    m.knee_r = (m.knee_r + alive * 4.0 * (-(tt * 0.6).sin()).max(0.0)).max(0.0);
    m
}

/// The photographer's camera at time t: each pose's framing (angle, height of view, distance,
/// aim), swinging round to the next between poses and creeping in while a pose is held.
pub fn camera_at(t: f32, body: &crate::Body) -> Camera {
    // framed on the model as she is now (sitting brings her down)
    let h = (body.y.head + 0.06 * body.h) as f32;
    let (a, b, f) = shoot_at(t);
    let cycle = HOLD + MOVE;
    let held = (t.max(0.0) % cycle).min(HOLD) / HOLD;
    let (ca, cb) = (POSES[a].cam, POSES[b].cam);
    let l = |i: usize| ca[i] + (cb[i] - ca[i]) * f;
    // creep in while holding, and drift a little sideways
    let push = 1.0 - 0.08 * smooth(held) * (1.0 - f);
    let drift = 0.08 * (held - 0.5) * (1.0 - f);
    Camera { target: [0.0, h * l(3), 0.0], theta: l(0) + drift, phi: l(1), dist: body.h as f32 * l(2) * push, fov_y: 0.6 }
}

/// Brightness of the photographer's flash at time t (it fires as each pose lands, then once
/// more mid-pose).
pub fn flash_at(t: f32) -> f32 {
    let cycle = HOLD + MOVE;
    let into = t.max(0.0) % cycle;
    let pop = |at: f32| {
        let d = into - at;
        if (0.0..0.35).contains(&d) { (1.0 - d / 0.35).powi(2) } else { 0.0 }
    };
    pop(0.25).max(pop(HOLD * 0.6) * 0.8)
}

/// The studio's lights: the paper colour behind, `transparent` to render the model alone (to
/// lay over the cover's title).
pub fn theme(paper: [u8; 3], transparent: bool) -> Theme {
    let dim = |k: f32| [(paper[0] as f32 * k) as u8, (paper[1] as f32 * k) as u8, (paper[2] as f32 * k) as u8];
    Theme { bg_top: dim(1.15), bg_bottom: dim(0.6), floor: paper, form: [196, 200, 196], transparent }
}

/// The studio's paper: the deep green of the app, a shade lighter so the model reads against it.
pub const PAPER: [u8; 3] = [34, 70, 58];

/// The seamless paper backdrop: a floor that curves up into a wall behind the model.
/// (positions, normals, triangles, shade).
pub fn backdrop(paper: [u8; 3]) -> (Vec<V3>, Vec<V3>, Vec<[u32; 3]>, Shade) {
    let (x0, x1) = (-1200.0f32, 1200.0f32);
    let (z_front, z_wall, r) = (1100.0f32, -220.0f32, 110.0f32);
    // the profile from the front edge of the floor back and up the wall: (z, y, normal z, normal y)
    let mut prof: Vec<(f32, f32, f32, f32)> = Vec::new();
    let nfloor = 10;
    for k in 0..=nfloor {
        let z = z_front + (z_wall + r - z_front) * k as f32 / nfloor as f32;
        prof.push((z, 0.0, 0.0, 1.0));
    }
    let ncurve = 12;
    for k in 1..=ncurve {
        let a = k as f32 / ncurve as f32 * std::f32::consts::FRAC_PI_2;
        // centre of the cove at (z_wall + r, r)
        let (z, y) = (z_wall + r - r * a.sin(), r - r * a.cos());
        prof.push((z, y, a.sin(), a.cos()));
    }
    let nwall = 8;
    for k in 1..=nwall {
        prof.push((z_wall, r + 900.0 * k as f32 / nwall as f32, 1.0, 0.0));
    }
    let cols = 40;
    let mut pos = Vec::new();
    let mut nrm = Vec::new();
    for &(z, y, nz, ny) in &prof {
        for c in 0..=cols {
            let x = x0 + (x1 - x0) * c as f32 / cols as f32;
            pos.push([x, y, z]);
            nrm.push([0.0, ny, nz]);
        }
    }
    let mut tris = Vec::new();
    let w = cols as u32 + 1;
    for r_ in 0..prof.len() as u32 - 1 {
        for c in 0..cols as u32 {
            let a = r_ * w + c;
            tris.push([a, a + w, a + 1]);
            tris.push([a + 1, a + w, a + w + 1]);
        }
    }
    let shade = Shade::Fabric { color: rgb_lin(paper), print: Print::Solid, tile: 50.0, sheen: 0.02 };
    (pos, nrm, tris, shade)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shoot_loops_through_every_pose_smoothly() {
        let base = Measurements::default();
        let mut seen = vec![false; POSES.len()];
        let mut prev = shoot_pose(&base, 0.0, 1.0);
        let n = 4000;
        let len = (HOLD + MOVE) * POSES.len() as f32;
        for k in 1..=n {
            let t = len * k as f32 / n as f32;
            let (a, _, f) = shoot_at(t);
            if f == 0.0 {
                seen[a] = true;
            }
            let m = shoot_pose(&base, t, 1.0);
            assert!((m.arm_angle - prev.arm_angle).abs() < 3.0 && (m.elbow_bend - prev.elbow_bend).abs() < 3.0 && (m.sit - prev.sit).abs() < 0.1, "no jumps at {t}");
            prev = m;
        }
        assert!(seen.iter().all(|&s| s));
        // easing in starts from the standing pose
        let m0 = shoot_pose(&base, 0.0, 0.0);
        assert_eq!(m0.arm_angle, base.arm_angle);
        // sitting puts the feet on the floor and a stool under her
        let mut sm = base;
        sm.sit = 1.0;
        let b = crate::Body::new(sm);
        let feet = b.caps.iter().filter(|c| matches!(c.part, crate::body::Part::Foot)).map(|c| c.a[1]).fold(f32::INFINITY, f32::min);
        assert!((feet as f64 - b.y.ankle).abs() < 0.5, "feet at {feet}");
        assert!(b.caps.iter().any(|c| matches!(c.part, crate::body::Part::Prop)));
        assert!(b.y.hip < crate::Body::new(base).y.hip - 20.0);
        assert!(flash_at(0.3) > 0.5 && flash_at(2.0) < 0.01);
        let (p, _, t, _) = backdrop(PAPER);
        assert!(p.len() > 100 && !t.is_empty());
    }
}

//! The Catwalk: the model walks the garment up and down a runway in an endless loop, with a
//! seated audience, a photographers' pit, flashes and a camera that follows the model with
//! dramatic zooms.
//!
//! Everything is computed as a pure function of time, so the desktop app and the headless
//! video example produce the same show. The cloth is simulated live on the walking body: the
//! model walks "on a treadmill" in its own frame (where the cloth lives) and the world moves
//! around it.

use crate::body::{Body, Measurements};
use crate::fabric::Print;
use crate::geom::*;
use crate::render::{rgb_lin, Camera, DrawMesh, Shade, Theme};

/// Runway length (cm) the model walks, end to end.
pub const RUNWAY: f32 = 860.0;
const SPEED: f32 = 125.0; // cm/s
const GAIT: f32 = 1.08; // s per full gait cycle (two steps)
const POSE: f32 = 1.7; // s posing at the end of the runway
const TURN: f32 = 1.1; // s for a half turn
const BACK_PAUSE: f32 = 0.5;

pub fn theme() -> Theme {
    Theme { bg_top: [16, 12, 22], bg_bottom: [6, 5, 9], floor: [214, 212, 220], form: [146, 152, 147], transparent: false }
}

/// Where the model is in the loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leg {
    Out,
    Pose,
    TurnFront,
    Back,
    TurnBack,
}

/// The model's state at time t.
#[derive(Clone, Copy, Debug)]
pub struct ModelState {
    pub leg: Leg,
    /// Distance along the runway (0 = back stage, RUNWAY = the photographers' end).
    pub along: f32,
    /// Heading: 0 = walking toward the photographers (+z in the world).
    pub heading: f32,
    /// Gait phase (radians) and walking amount (0 standing .. 1 full stride).
    pub phase: f32,
    pub amount: f32,
    /// Body bob and sway in the model's frame (cm).
    pub bob: f32,
    pub sway: f32,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn cycle_len() -> f32 {
    let walk = RUNWAY / SPEED;
    2.0 * walk + POSE + 2.0 * TURN + BACK_PAUSE
}

pub fn model_at(t: f32) -> ModelState {
    let walk = RUNWAY / SPEED;
    let tc = t.rem_euclid(cycle_len());
    let phase = t / GAIT * std::f32::consts::TAU;
    let mut s = ModelState { leg: Leg::Out, along: 0.0, heading: 0.0, phase, amount: 1.0, bob: 0.0, sway: 0.0 };
    let ramp = |x: f32, len: f32| smooth(x / 0.45).min(smooth((len - x) / 0.45));
    let mut k = tc;
    if k < walk {
        s.leg = Leg::Out;
        s.along = k * SPEED;
        s.amount = ramp(k, walk).max(0.35);
    } else if {
        k -= walk;
        k < POSE
    } {
        s.leg = Leg::Pose;
        s.along = RUNWAY;
        s.amount = 0.0;
    } else if {
        k -= POSE;
        k < TURN
    } {
        s.leg = Leg::TurnFront;
        s.along = RUNWAY;
        s.heading = std::f32::consts::PI * smooth(k / TURN);
        s.amount = 0.35;
    } else if {
        k -= TURN;
        k < walk
    } {
        s.leg = Leg::Back;
        s.along = RUNWAY - k * SPEED;
        s.heading = std::f32::consts::PI;
        s.amount = ramp(k, walk).max(0.35);
    } else {
        k -= walk;
        s.leg = Leg::TurnBack;
        s.along = 0.0;
        let tt = ((k - BACK_PAUSE) / TURN).clamp(0.0, 1.0);
        s.heading = std::f32::consts::PI * (1.0 + smooth(tt));
        s.amount = if k < BACK_PAUSE { 0.0 } else { 0.35 };
    }
    // weight shifts: the body is highest over the standing leg and sways toward it
    let a = s.amount;
    s.bob = a * 1.6 * (1.0 - phase.sin().abs()) - 0.8 * a;
    s.sway = a * 1.4 * phase.sin();
    s
}

/// Walking pose for the body at time t (the base measurements keep size and shape).
pub fn pose_at(base: &Measurements, t: f32) -> Measurements {
    let s = model_at(t);
    let mut m = *base;
    let a = s.amount as f64;
    let ph = s.phase as f64;
    m.arm_angle = 13.0 + 6.0 * (1.0 - a);
    m.elbow_bend = 9.0 + 5.0 * a;
    m.leg_spread = if s.leg == Leg::Pose { 3.5 } else { 0.0 };
    m.stride = 24.0 * a * ph.sin();
    m.arm_swing = -15.0 * a * ph.sin();
    // the swinging leg bends its knee as it passes under the body; the standing leg stays straight
    let swing = |x: f64| (x.max(0.0)).powf(1.4);
    m.knee_l = a * (6.0 + 46.0 * swing(ph.cos()));
    m.knee_r = a * (6.0 + 46.0 * swing(-ph.cos()));
    m
}

/// Seats where the camera operator sits in the audience (world space, eye height):
/// (side, row, distance along the runway). The person who would sit there is left out.
const CAMERA_SEATS: [(f32, usize, f32); 6] = [
    (-1.0, 0, 430.0),           // front row, halfway down
    (1.0, 4, 520.0),            // back row, high and wide
    (1.0, 0, 70.0),             // front row by the entrance
    (1.0, 2, RUNWAY - 90.0),    // near the end of the runway
    (-1.0, 3, 160.0),           // high up by the entrance
    (-1.0, 1, RUNWAY - 120.0),  // the pose seat: the photographers' pit beyond the model
];

fn seat_row_x(side: f32, row: usize) -> f32 {
    side * (175.0 + row as f32 * 78.0)
}

/// Eye position (world) of a camera seat: a seated person's eye height on that tier.
pub fn seat_eye(k: usize) -> V3 {
    let (side, row, z) = CAMERA_SEATS[k % CAMERA_SEATS.len()];
    let floor = -60.0 + row as f32 * 26.0;
    // camera held up at about head height of the seated operator
    [seat_row_x(side, row) - side * 6.0, floor + 92.0, z]
}

/// Hand-held shake: small, smooth, never repeating (sum of incommensurate sines), in radians.
fn shake(t: f32, seed: f32) -> f32 {
    0.0019 * (t * 7.1 + seed).sin() + 0.0012 * (t * 12.7 + seed * 2.3).sin() + 0.0009 * (t * 2.3 + seed * 0.7).sin() + 0.0005 * (t * 23.9 + seed * 1.9).sin()
}

/// Camera at time t, in the model's frame: an operator filming from a seat in the audience
/// with a hand-held camera. The seat stays put; the shot pans to follow the model, zooms with
/// the lens (wide shots, slow push-ins and crash zooms to the face), and shakes a little.
pub fn camera_at(t: f32) -> Camera {
    let ms = model_at(t);
    let model = [0.0f32, 0.0, ms.along]; // where the model is on the runway (world)
    let walk = RUNWAY / SPEED;
    // which seat and how tight a frame (height of the picture at the model, cm) and aim height
    let (seat, frame_h, aim) = if ms.leg == Leg::Pose {
        // from the side, with the photographers' flashes going off behind her, then a crash zoom
        let k = (t.rem_euclid(cycle_len()) - walk) / POSE;
        let z = smooth((k - 0.5) / 0.18);
        (5, 230.0 - 175.0 * z, 98.0 + 54.0 * z)
    } else {
        let shot_len = 4.2;
        let n = (t / shot_len).floor() as i64;
        let u = (t - n as f32 * shot_len) / shot_len;
        // pick the next seat that isn't right on top of the model
        let mut k = (n.rem_euclid(5)) as usize;
        for _ in 0..5 {
            let e = seat_eye(k);
            if (e[0] - model[0]).hypot(e[2] - model[2]) > 230.0 {
                break;
            }
            k = (k + 1) % 5;
        }
        let (fh, aim) = match n.rem_euclid(4) {
            0 => (430.0 - 60.0 * smooth(u), 92.0),                                      // wide, slow push
            1 => (380.0 - 310.0 * smooth((u - 0.25) / 0.22), 92.0 + 60.0 * smooth((u - 0.25) / 0.22)), // crash zoom to the face
            2 => (240.0 - 70.0 * smooth(u), 100.0),                                     // full length, push in
            _ => (125.0, 112.0 + 8.0 * (u * 3.0).sin()),                                // the garment, close
        };
        (k, fh, aim)
    };
    let to_model = world_to_model(t);
    let eye = to_model(seat_eye(seat));
    // aim at the model, then shake the aim point a little (more noticeable at long zoom, as with
    // a real hand-held camera)
    let mut target = [0.0f32, aim, 0.0];
    let d0 = sub3(eye, target);
    let dist = (d0[0] * d0[0] + d0[1] * d0[1] + d0[2] * d0[2]).sqrt().max(1.0);
    let right = norm3([d0[2], 0.0, -d0[0]]);
    let (yaw, pitch) = (shake(t, 0.0), shake(t, 4.0) * 0.8);
    target = [target[0] + right[0] * dist * yaw, target[1] + dist * pitch, target[2] + right[2] * dist * yaw];
    let d = sub3(eye, target);
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0);
    let phi = (d[1] / dist).clamp(-1.0, 1.0).acos();
    let theta = d[0].atan2(d[2]);
    let fov_y = 2.0 * (frame_h * 0.5 / dist).atan();
    Camera { target, theta, phi, dist, fov_y: fov_y.clamp(0.03, 1.1) }
}

fn hash(i: i64, salt: u64) -> f32 {
    let mut x = (i as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ salt.wrapping_mul(0xD1B54A32D192ED03);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 29;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// The venue: runway, raked seating with the audience, photographers' pit, backdrop.
/// Meshes are in world space (runway along +z from 0 to RUNWAY, floor of the runway at y = 0).
pub struct Venue {
    pub meshes: Vec<(Vec<V3>, Vec<V3>, Vec<[u32; 3]>, Shade)>,
    /// Where camera flashes can go off (world), with a weight (photographers flash more).
    pub flash_spots: Vec<(V3, f32)>,
}

#[derive(Default)]
struct MeshBuf {
    pos: Vec<V3>,
    nrm: Vec<V3>,
    tris: Vec<[u32; 3]>,
}

impl MeshBuf {
    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3) {
        let n = norm3(cross3(sub3(b, a), sub3(c, a)));
        let base = self.pos.len() as u32;
        self.pos.extend_from_slice(&[a, b, c, d]);
        self.nrm.extend_from_slice(&[n, n, n, n]);
        self.tris.push([base, base + 1, base + 2]);
        self.tris.push([base, base + 2, base + 3]);
    }
    /// Axis-aligned box (all six faces).
    fn boxed(&mut self, lo: V3, hi: V3) {
        let [x0, y0, z0] = lo;
        let [x1, y1, z1] = hi;
        self.quad([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]); // top
        self.quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]); // +z
        self.quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]); // -z
        self.quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]); // +x
        self.quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]); // -x
    }
    /// Low-poly ellipsoid.
    fn blob(&mut self, c: V3, r: V3) {
        let (nu, nv) = (8usize, 5usize);
        let base = self.pos.len() as u32;
        for j in 0..=nv {
            let v = j as f32 / nv as f32 * std::f32::consts::PI;
            for i in 0..=nu {
                let u = i as f32 / nu as f32 * std::f32::consts::TAU;
                let n = [v.sin() * u.cos(), v.cos(), v.sin() * u.sin()];
                self.pos.push([c[0] + n[0] * r[0], c[1] + n[1] * r[1], c[2] + n[2] * r[2]]);
                self.nrm.push(norm3([n[0] / r[0], n[1] / r[1], n[2] / r[2]]));
            }
        }
        let w = nu as u32 + 1;
        for j in 0..nv as u32 {
            for i in 0..nu as u32 {
                let (a, b) = (base + j * w + i, base + (j + 1) * w + i);
                self.tris.push([a, b + 1, b]);
                self.tris.push([a, a + 1, b + 1]);
            }
        }
    }
}

const CLOTHES: [[u8; 3]; 9] = [[22, 22, 26], [30, 36, 64], [120, 28, 40], [210, 200, 182], [70, 82, 52], [150, 150, 156], [40, 40, 44], [176, 120, 60], [96, 52, 110]];
const SKIN: [[u8; 3]; 5] = [[236, 200, 170], [214, 166, 128], [170, 116, 82], [124, 82, 58], [86, 58, 44]];

impl Venue {
    pub fn new() -> Venue {
        let mut runway = MeshBuf::default();
        let (rw, z0, z1) = (95.0f32, -260.0f32, RUNWAY + 170.0);
        // runway top (lit by the follow spot) and its sides
        let segs = 24;
        for k in 0..segs {
            let za = z0 + (z1 - z0) * k as f32 / segs as f32;
            let zb = z0 + (z1 - z0) * (k + 1) as f32 / segs as f32;
            runway.quad([-rw, 0.0, za], [-rw, 0.0, zb], [rw, 0.0, zb], [rw, 0.0, za]);
        }
        let mut dark = MeshBuf::default();
        dark.quad([rw, -60.0, z1], [rw, -60.0, z0], [rw, 0.0, z0], [rw, 0.0, z1]);
        dark.quad([-rw, -60.0, z0], [-rw, -60.0, z1], [-rw, 0.0, z1], [-rw, 0.0, z0]);
        dark.quad([-rw, -60.0, z1], [rw, -60.0, z1], [rw, 0.0, z1], [-rw, 0.0, z1]);
        // room floor
        dark.quad([-1400.0, -60.0, -900.0], [-1400.0, -60.0, 2200.0], [1400.0, -60.0, 2200.0], [1400.0, -60.0, -900.0]);
        // backdrop with a lit frame around the entrance
        let mut back = MeshBuf::default();
        back.quad([-900.0, -60.0, z0 - 40.0], [900.0, -60.0, z0 - 40.0], [900.0, 520.0, z0 - 40.0], [-900.0, 520.0, z0 - 40.0]);
        let mut neon = MeshBuf::default();
        for (xa, xb) in [(-150.0, -138.0), (138.0, 150.0)] {
            neon.boxed([xa, 0.0, z0 - 38.0], [xb, 300.0, z0 - 30.0]);
        }
        neon.boxed([-150.0, 288.0, z0 - 38.0], [150.0, 300.0, z0 - 30.0]);

        // audience: raked rows both sides, people in assorted clothes
        let mut groups: Vec<MeshBuf> = (0..CLOTHES.len() + SKIN.len()).map(|_| MeshBuf::default()).collect();
        let mut seats = MeshBuf::default();
        let mut spots = Vec::new();
        let mut idx = 0i64;
        for side in [-1.0f32, 1.0] {
            for row in 0..5 {
                let x = side * (175.0 + row as f32 * 78.0);
                let floor = -60.0 + row as f32 * 26.0;
                // the tier itself
                seats.boxed([x - 39.0, -60.0, -120.0], [x + 39.0, floor, RUNWAY + 120.0]);
                let mut z = -60.0;
                while z < RUNWAY + 90.0 {
                    idx += 1;
                    let taken = (0..CAMERA_SEATS.len()).any(|k| {
                        let e = seat_eye(k);
                        // the operator's seat, and the neighbours right beside it
                        (e[0] - x).abs() < 30.0 && (e[2] - z).abs() < 95.0
                    });
                    if !taken && hash(idx, 1) > 0.12 {
                        let jit = (hash(idx, 2) - 0.5) * 14.0;
                        let (zc, h) = (z + jit, 0.9 + hash(idx, 3) * 0.22);
                        let cloth = &mut groups[(hash(idx, 4) * CLOTHES.len() as f32) as usize % CLOTHES.len()];
                        // seated torso (leaning slightly toward the runway) and lap
                        cloth.blob([x - side * 4.0, floor + 38.0 * h, zc], [17.0, 26.0 * h, 12.0]);
                        cloth.blob([x - side * 18.0, floor + 14.0, zc], [16.0, 9.0, 12.0]);
                        let skin = &mut groups[CLOTHES.len() + (hash(idx, 5) * SKIN.len() as f32) as usize % SKIN.len()];
                        skin.blob([x - side * 7.0, floor + 74.0 * h, zc], [9.5, 11.5, 10.0]);
                        spots.push(([x - side * 14.0, floor + 72.0 * h, zc], 0.25));
                    }
                    z += 52.0;
                }
            }
        }
        // photographers' pit at the end of the runway: standing, cameras up
        let mut cams = MeshBuf::default();
        for row in 0..3 {
            let zc = RUNWAY + 270.0 + row as f32 * 70.0;
            let mut x = -330.0 + row as f32 * 25.0;
            while x < 330.0 {
                idx += 1;
                let y0 = -60.0 + row as f32 * 18.0;
                let h = 0.95 + hash(idx, 6) * 0.15;
                let cloth = &mut groups[(hash(idx, 7) * 3.0) as usize]; // dark clothes
                cloth.blob([x, y0 + 105.0 * h, zc], [20.0, 46.0 * h, 13.0]);
                let skin = &mut groups[CLOTHES.len() + (hash(idx, 8) * SKIN.len() as f32) as usize % SKIN.len()];
                skin.blob([x, y0 + 162.0 * h, zc + 2.0], [10.0, 12.0, 10.5]);
                // camera held up in front of the face, facing the runway
                cams.boxed([x - 9.0, y0 + 152.0 * h, zc - 22.0], [x + 9.0, y0 + 166.0 * h, zc - 10.0]);
                spots.push(([x, y0 + 159.0 * h, zc - 23.0], 1.0));
                x += 48.0 + hash(idx, 9) * 18.0;
            }
        }
        let solid = |c: [u8; 3], sheen: f32| Shade::Fabric { color: rgb_lin(c), print: Print::Solid, tile: 4.0, sheen };
        let mut meshes = vec![
            (runway.pos, runway.nrm, runway.tris, Shade::Floor),
            (dark.pos, dark.nrm, dark.tris, solid([18, 16, 22], 0.2)),
            (back.pos, back.nrm, back.tris, solid([34, 22, 40], 0.0)),
            (neon.pos, neon.nrm, neon.tris, solid([255, 120, 175], 0.9)),
            (seats.pos, seats.nrm, seats.tris, solid([30, 26, 34], 0.1)),
            (cams.pos, cams.nrm, cams.tris, solid([12, 12, 14], 0.6)),
        ];
        for (k, g) in groups.into_iter().enumerate() {
            let c = if k < CLOTHES.len() { CLOTHES[k] } else { SKIN[k - CLOTHES.len()] };
            meshes.push((g.pos, g.nrm, g.tris, solid(c, if k < CLOTHES.len() { 0.15 } else { 0.25 })));
        }
        Venue { meshes, flash_spots: spots }
    }
}

impl Default for Venue {
    fn default() -> Self {
        Venue::new()
    }
}

/// World -> model frame at time t (the model stands at the origin facing +z in its frame).
pub fn world_to_model(t: f32) -> impl Fn(V3) -> V3 {
    let s = model_at(t);
    let (sh, ch) = s.heading.sin_cos();
    let along = s.along;
    let (bob, sway) = (s.bob, s.sway);
    move |p: V3| {
        // world -> model: undo the walk along z, then the heading
        let (dx, dz) = (p[0], p[2] - along);
        let (x, z) = (dx * ch - dz * sh, dx * sh + dz * ch);
        [x - sway, p[1] - bob, z]
    }
}

pub fn dir_to_model(t: f32) -> impl Fn(V3) -> V3 {
    let s = model_at(t);
    let (sh, ch) = s.heading.sin_cos();
    move |n: V3| [n[0] * ch - n[2] * sh, n[1], n[0] * sh + n[2] * ch]
}

/// Venue meshes transformed into the model's frame for time t (reuse `out` between frames).
pub fn venue_in_model_frame(venue: &Venue, t: f32, out: &mut Vec<(Vec<V3>, Vec<V3>)>) {
    let p = world_to_model(t);
    let d = dir_to_model(t);
    out.resize_with(venue.meshes.len(), Default::default);
    for (k, m) in venue.meshes.iter().enumerate() {
        out[k].0.clear();
        out[k].1.clear();
        out[k].0.extend(m.0.iter().map(|&q| p(q)));
        out[k].1.extend(m.1.iter().map(|&n| d(n)));
    }
}

/// Draw meshes for the venue (already moved into the model frame).
pub fn venue_draw_list<'a>(venue: &'a Venue, moved: &'a [(Vec<V3>, Vec<V3>)]) -> Vec<DrawMesh<'a>> {
    venue
        .meshes
        .iter()
        .zip(moved.iter())
        .map(|(m, (p, n))| DrawMesh { pos: p, nrm: n, uv: None, scalar: None, tris: &m.2, shade: m.3, two_sided: false, cast_shadow: false })
        .collect()
}

/// Camera flashes going off at time t: (world position, brightness 0..1).
pub fn flashes_at(venue: &Venue, t: f32) -> Vec<(V3, f32)> {
    let s = model_at(t);
    // more flashes as the model comes toward the photographers, a storm while posing
    let near = (s.along / RUNWAY).powf(2.0);
    let storm = if s.leg == Leg::Pose { 1.0 } else { 0.0 };
    let slot = 0.045;
    let mut out = Vec::new();
    let now = (t / slot).floor() as i64;
    for k in now - 4..=now {
        let rate = 0.35 + 1.6 * near + 7.0 * storm;
        let count = (rate * hash(k, 11) * 2.0) as usize;
        for c in 0..count {
            let pick = hash(k * 7 + c as i64, 12);
            let i = (pick * venue.flash_spots.len() as f32) as usize % venue.flash_spots.len().max(1);
            let (p, w) = venue.flash_spots[i];
            if hash(k * 13 + c as i64, 13) > w + 0.15 {
                continue;
            }
            let age = t - k as f32 * slot;
            let b = (1.0 - age / 0.2).clamp(0.0, 1.0).powf(1.4);
            if b > 0.01 {
                out.push((p, b));
            }
        }
    }
    out
}

/// Paint flashes onto a rendered RGBA image: a hot core and a soft bloom per flash, plus a
/// faint whole-frame lift when many go off at once.
pub fn paint_flashes(rgba: &mut [u8], w: usize, h: usize, cam: &Camera, t: f32, flashes: &[(V3, f32)]) {
    let to_model = world_to_model(t);
    let mut lift = 0.0f32;
    // the model's silhouette box on screen and depth: flashes behind her are hidden by her
    let (mut bx0, mut by0, mut bx1, mut by1, mut bz) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MAX);
    for x in [-26.0f32, 26.0] {
        for y in [0.0f32, 90.0, 178.0] {
            for z in [-16.0f32, 16.0] {
                if let Some((sx, sy, d)) = cam.project([x, y, z], w as f32, h as f32) {
                    bx0 = bx0.min(sx);
                    bx1 = bx1.max(sx);
                    by0 = by0.min(sy);
                    by1 = by1.max(sy);
                    bz = bz.min(d);
                }
            }
        }
    }
    let (cx, half) = ((bx0 + bx1) / 2.0, (bx1 - bx0) * 0.32);
    for &(p, b) in flashes {
        let q = to_model(p);
        let Some((sx, sy, z)) = cam.project(q, w as f32, h as f32) else { continue };
        if z > bz && (sx - cx).abs() < half && sy > by0 && sy < by1 {
            continue;
        }
        if sx < -40.0 || sy < -40.0 || sx > w as f32 + 40.0 || sy > h as f32 + 40.0 {
            continue;
        }
        lift += b * 0.02;
        let r = (h as f32 * 0.16 * (500.0 / z.max(80.0))).clamp(10.0, h as f32 * 0.3);
        let (x0, x1) = ((sx - r).max(0.0) as usize, ((sx + r) as usize).min(w.saturating_sub(1)));
        let (y0, y1) = ((sy - r).max(0.0) as usize, ((sy + r) as usize).min(h.saturating_sub(1)));
        if sx + r < 0.0 || sy + r < 0.0 || x0 > x1 || y0 > y1 {
            continue;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (dx, dy) = ((x as f32 - sx).abs(), (y as f32 - sy).abs());
                let d = (dx * dx + dy * dy).sqrt() / r;
                if d >= 1.0 {
                    continue;
                }
                // soft bloom, hot core and a four-point star
                let star = ((1.0 - dx.min(dy) / 2.2).max(0.0) * (1.0 - d)).powf(1.5) * 0.9;
                let a = b * ((1.0 - d).powf(2.6) * 0.95 + if d < 0.1 { 1.0 } else { 0.0 } + star);
                let i = (y * w + x) * 4;
                for c in 0..3 {
                    let v = rgba[i + c] as f32 + a * (255.0 - rgba[i + c] as f32 * 0.4);
                    rgba[i + c] = v.min(255.0) as u8;
                }
            }
        }
    }
    let lift = lift.min(0.12);
    if lift > 0.005 {
        for px in rgba.chunks_exact_mut(4) {
            for c in 0..3 {
                px[c] = (px[c] as f32 + (255.0 - px[c] as f32) * lift) as u8;
            }
        }
    }
}

/// The walking pose at show time t, eased in from the standing (fitting) pose of `base` over
/// u = 0..1, so the arms come down through the air rather than through the garment.
pub fn eased_pose(base: &Measurements, t: f32, u: f32) -> Measurements {
    let walk = pose_at(base, t);
    let b = u.clamp(0.0, 1.0) as f64;
    let b = b * b * (3.0 - 2.0 * b);
    let mut m = walk;
    let s = base;
    let mix = |a: f64, w: f64| a + (w - a) * b;
    m.arm_angle = mix(s.arm_angle, walk.arm_angle);
    m.elbow_bend = mix(s.elbow_bend, walk.elbow_bend);
    m.leg_spread = mix(s.leg_spread, walk.leg_spread);
    m.stride = mix(s.stride, walk.stride);
    m.arm_swing = mix(s.arm_swing, walk.arm_swing);
    m.knee_l = mix(s.knee_l, walk.knee_l);
    m.knee_r = mix(s.knee_r, walk.knee_r);
    m
}

/// The posed body for time t.
pub fn body_at(base: &Measurements, t: f32) -> Body {
    Body::new(pose_at(base, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_is_continuous_and_closed() {
        let n = 2000;
        let len = cycle_len();
        let mut prev = model_at(0.0);
        for k in 1..=n {
            let t = len * k as f32 / n as f32;
            let s = model_at(t);
            assert!((s.along - prev.along).abs() < SPEED * len / n as f32 * 1.01 + 1e-3, "no jumps along the runway at {t}");
            let dh = (s.heading - prev.heading).rem_euclid(std::f32::consts::TAU);
            assert!(dh < 0.2 || dh > std::f32::consts::TAU - 0.2, "no heading jumps at {t}");
            assert!(s.along >= -1e-3 && s.along <= RUNWAY + 1e-3);
            prev = s;
        }
        // one full loop later the model is back where it started
        let (a, b) = (model_at(0.3), model_at(0.3 + len));
        assert!((a.along - b.along).abs() < 1e-2);
    }

    #[test]
    fn camera_films_from_the_audience_and_keeps_the_model_in_frame() {
        let len = cycle_len();
        for k in 0..400 {
            let t = len * 2.0 * k as f32 / 400.0;
            let cam = camera_at(t);
            // the eye sits at one of the seats (back in world space)
            let s = model_at(t);
            let (sh, ch) = s.heading.sin_cos();
            let e = cam.eye();
            let (x, z) = (e[0] + s.sway, e[2]);
            let world = [x * ch + z * sh, e[1] + s.bob, -x * sh + z * ch + s.along];
            let near_seat = (0..CAMERA_SEATS.len()).any(|k| {
                let q = seat_eye(k);
                (q[0] - world[0]).abs() < 2.0 && (q[1] - world[1]).abs() < 2.0 && (q[2] - world[2]).abs() < 2.0
            });
            assert!(near_seat, "camera at a seat at t={t}: {world:?}");
            // some part of the model (feet to head) is on screen, near the middle horizontally
            let on = (0..=10).any(|i| {
                cam.project([0.0, i as f32 * 17.0, 0.0], 800.0, 450.0).map_or(false, |(sx, sy, _)| sx > 200.0 && sx < 600.0 && sy > 0.0 && sy < 450.0)
            });
            assert!(on, "model in frame at t={t}");
        }
    }

    #[test]
    fn walking_body_stays_sane_and_flashes_fire() {
        let base = Measurements::default();
        let v = Venue::new();
        let mut any_flash = false;
        for k in 0..120 {
            let t = k as f32 * 0.25;
            let b = body_at(&base, t);
            // feet stay near the floor, head stays up
            let lowest = b.caps.iter().map(|c| c.a[1].min(c.b[1]) - c.ra.max(c.rb)).fold(f32::MAX, f32::min);
            assert!(lowest > -12.0 && lowest < 8.0, "feet near the floor at {t}: {lowest}");
            any_flash |= !flashes_at(&v, t).is_empty();
        }
        assert!(any_flash);
        assert!(v.meshes.iter().map(|m| m.2.len()).sum::<usize>() > 2000, "a full house");
    }
}

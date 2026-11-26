//! Parametric mannequin: a smooth lofted torso plus tapered capsules for neck/shoulders,
//! arms, legs, hands, feet and head. The same shapes are used for rendering and collision.

use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurements {
    pub height: f64,
    pub bust: f64,
    pub waist: f64,
    pub hip: f64,
    pub shoulder: f64,
    /// Arm angle from the body, degrees from vertical.
    pub arm_angle: f64,
    /// Elbow bend, degrees (forearms swing forward).
    pub elbow_bend: f64,
    /// Legs rotated outward from the hips, degrees.
    pub leg_spread: f64,
    /// Walking stride: left leg forward, right leg back, degrees.
    pub stride: f64,
    /// Arm swing for walking: left arm forward, right arm back, degrees.
    pub arm_swing: f64,
    /// Knee bends (shin swings back), degrees: left, right.
    pub knee_l: f64,
    pub knee_r: f64,
    /// Bending forward at the hips, degrees (the torso tips, the legs stay).
    pub lean: f64,
    /// Sitting, 0..1: the thighs come up level, the knees bend, the body comes down onto a
    /// stool (which appears, and the cloth rests on).
    pub sit: f64,
}

/// A named pose: arm angle, elbow bend, leg spread and stride (degrees).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub name: &'static str,
    pub arm_angle: f64,
    pub elbow_bend: f64,
    pub leg_spread: f64,
    pub stride: f64,
}

pub const POSES: [Pose; 7] = [
    Pose { name: "A-pose", arm_angle: 52.0, elbow_bend: 0.0, leg_spread: 0.0, stride: 0.0 },
    Pose { name: "T-pose", arm_angle: 84.0, elbow_bend: 0.0, leg_spread: 0.0, stride: 0.0 },
    Pose { name: "Relaxed", arm_angle: 33.0, elbow_bend: 12.0, leg_spread: 0.0, stride: 0.0 },
    Pose { name: "Walking", arm_angle: 34.0, elbow_bend: 25.0, leg_spread: 0.0, stride: 20.0 },
    Pose { name: "Wide stance", arm_angle: 55.0, elbow_bend: 0.0, leg_spread: 11.0, stride: 0.0 },
    Pose { name: "Elbows bent", arm_angle: 62.0, elbow_bend: 70.0, leg_spread: 3.0, stride: 0.0 },
    Pose { name: "Arms down", arm_angle: 14.0, elbow_bend: 6.0, leg_spread: 0.0, stride: 0.0 },
];

impl Measurements {
    pub fn set_pose(&mut self, p: &Pose) {
        self.arm_angle = p.arm_angle;
        self.elbow_bend = p.elbow_bend;
        self.leg_spread = p.leg_spread;
        self.stride = p.stride;
        self.arm_swing = 0.0;
        self.knee_l = 0.0;
        self.knee_r = 0.0;
        self.lean = 0.0;
        self.sit = 0.0;
    }
    /// Name of the preset pose these values match, if any.
    pub fn pose_name(&self) -> Option<&'static str> {
        POSES.iter().find(|p| (p.arm_angle - self.arm_angle).abs() < 0.01 && (p.elbow_bend - self.elbow_bend).abs() < 0.01 && (p.leg_spread - self.leg_spread).abs() < 0.01 && (p.stride - self.stride).abs() < 0.01).map(|p| p.name)
    }
}

pub const SIZE_NAMES: [&str; 5] = ["XS", "S", "M", "L", "XL"];

pub fn size_preset(name: &str) -> Measurements {
    let (height, bust, waist, hip, shoulder) = match name {
        "XS" => (162.0, 80.0, 62.0, 88.0, 36.5),
        "S" => (165.0, 84.0, 66.0, 92.0, 37.5),
        "L" => (170.0, 98.0, 80.0, 106.0, 40.5),
        "XL" => (172.0, 108.0, 92.0, 116.0, 42.0),
        _ => (168.0, 90.0, 72.0, 98.0, 39.0),
    };
    Measurements { height, bust, waist, hip, shoulder, arm_angle: 52.0, elbow_bend: 0.0, leg_spread: 0.0, stride: 0.0, arm_swing: 0.0, knee_l: 0.0, knee_r: 0.0, lean: 0.0, sit: 0.0 }
}

impl Default for Measurements {
    fn default() -> Self {
        size_preset("M")
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Part {
    Shoulder,
    Arm,
    Hand,
    Leg,
    Foot,
    Head,
    /// Not the body: a stool to sit on.
    Prop,
}

#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub ra: f32,
    pub rb: f32,
    pub part: Part,
    /// AABB (min, max) including radius, for fast rejection.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

impl Capsule {
    fn new(a: [f64; 3], b: [f64; 3], ra: f64, rb: f64, part: Part) -> Capsule {
        let r = ra.max(rb) as f32 + 1.0;
        let a = [a[0] as f32, a[1] as f32, a[2] as f32];
        let b = [b[0] as f32, b[1] as f32, b[2] as f32];
        let lo = [a[0].min(b[0]) - r, a[1].min(b[1]) - r, a[2].min(b[2]) - r];
        let hi = [a[0].max(b[0]) + r, a[1].max(b[1]) + r, a[2].max(b[2]) + r];
        Capsule { a, b, ra: ra as f32, rb: rb as f32, part, lo, hi }
    }

    /// Part way (u = 0..1) from this capsule to `o` (the same limb segment in a later pose).
    pub fn lerp(&self, o: &Capsule, u: f32) -> Capsule {
        let l = |x: f32, y: f32| x + (y - x) * u;
        let l3 = |x: [f32; 3], y: [f32; 3]| [l(x[0], y[0]), l(x[1], y[1]), l(x[2], y[2])];
        Capsule { a: l3(self.a, o.a), b: l3(self.b, o.b), ra: l(self.ra, o.ra), rb: l(self.rb, o.rb), part: o.part, lo: l3(self.lo, o.lo), hi: l3(self.hi, o.hi) }
    }
}

/// The head is its capsule scaled about its middle by this (narrower, taller, a little
/// shallower): drawn and collided that way.
pub const HEAD_SCALE: [f32; 3] = [0.82, 1.12, 0.92];

/// Key heights (cm above the floor).
#[derive(Clone, Copy, Debug)]
pub struct Levels {
    pub ankle: f64,
    pub knee: f64,
    pub crotch: f64,
    pub hip: f64,
    pub highhip: f64,
    pub waist: f64,
    pub underbust: f64,
    pub bust: f64,
    pub armpit: f64,
    pub chest: f64,
    pub shoulder: f64,
    pub neck: f64,
    pub chin: f64,
    pub head: f64,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub m: Measurements,
    pub h: f64,
    pub theta: f64,
    pub s2: f64,
    pub y: Levels,
    pub y0: f64,
    pub y1: f64,
    pub step: f64,
    pub rx: Vec<f32>,
    pub rz: Vec<f32>,
    pub cz: Vec<f32>,
    pub caps: Vec<Capsule>,
    pub arm_c: f64,
    pub hip_e: [f64; 2],
    pub waist_e: [f64; 2],
    pub bust_e: [f64; 2],
}

/// Ellipse semi-axes (a, a*k) for a given circumference.
pub fn ellipse_for(c: f64, k: f64) -> [f64; 2] {
    let a = c / (TAU * ((1.0 + k * k) / 2.0).sqrt());
    [a, a * k]
}

impl Body {
    pub fn new(m: Measurements) -> Body {
        let h = m.height;
        let th = m.arm_angle.to_radians();
        let s2 = m.shoulder / 2.0;
        let y = Levels {
            ankle: 0.039 * h,
            knee: 0.285 * h,
            crotch: 0.47 * h,
            hip: 0.525 * h,
            highhip: 0.575 * h,
            waist: 0.625 * h,
            underbust: 0.69 * h,
            bust: 0.72 * h,
            armpit: 0.745 * h,
            chest: 0.778 * h,
            shoulder: 0.818 * h,
            neck: 0.85 * h,
            chin: 0.872 * h,
            head: 0.935 * h,
        };
        let hip_e = ellipse_for(m.hip, 0.74);
        let waist_e = ellipse_for(m.waist, 0.76);
        let bust_e = ellipse_for(m.bust, 0.72);
        let e = |c: f64, k: f64| ellipse_for(c, k);
        let sec: Vec<[f64; 4]> = vec![
            // the seat narrows front-to-back into the crotch, so nothing sticks out between the legs
            { let q = e(m.hip * 0.82, 0.62); [y.crotch + 0.5, q[0], q[1], -0.8] },
            [y.hip, hip_e[0], hip_e[1], -1.2],
            { let q = e((m.hip + m.waist) / 2.0 + 1.0, 0.75); [y.highhip, q[0], q[1], -0.6] },
            [y.waist, waist_e[0], waist_e[1], 0.0],
            { let q = e((m.waist + 5.0).max(m.bust - 11.0), 0.74); [y.underbust, q[0], q[1], 0.4] },
            [y.bust, bust_e[0], bust_e[1], 1.4],
            { let q = e(m.bust - 3.0, 0.7); [y.armpit, q[0], q[1], 0.6] },
            [y.chest, (s2 - 3.2).max(11.0), bust_e[1] * 0.8, 0.0],
            [y.shoulder - 3.5, (s2 - 5.0).max(10.0), 7.2, -0.3],
            [y.shoulder + 0.5, 7.0, 6.2, -0.5],
            [y.neck, 5.7, 5.6, -0.3],
            [y.chin, 5.4, 5.6, 0.2],
        ];
        // bending forward at the hips: everything above them tips forward about the hip line
        // (heights shorten, the centre moves forward), sections stay level
        let pivot = y.hip;
        let (sl, cl) = m.lean.to_radians().sin_cos();
        let bend = |p: [f64; 3]| -> [f64; 3] {
            if m.lean.abs() < 1e-6 || p[1] <= pivot {
                return p;
            }
            let d = p[1] - pivot;
            [p[0], pivot + d * cl, p[2] + d * sl]
        };
        let sec: Vec<[f64; 4]> = sec
            .into_iter()
            .map(|s| {
                let q = bend([0.0, s[0], s[3]]);
                // a tipped body cuts a longer section front to back
                let rz = if s[0] > pivot { s[2] / cl.max(0.5) } else { s[2] };
                [q[1], s[1], rz, q[2]]
            })
            .collect();
        let y0 = sec[0][0];
        let y1 = sec[sec.len() - 1][0];
        let step = 0.5;
        let n = ((y1 - y0) / step).ceil() as usize + 1;
        let cr = |p0: f64, p1: f64, p2: f64, p3: f64, t: f64| {
            0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t * t * t)
        };
        let (mut rx, mut rz, mut cz) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for k in 0..n {
            let yy = (y0 + k as f64 * step).min(y1);
            let mut s = 0;
            while s < sec.len() - 2 && sec[s + 1][0] < yy {
                s += 1;
            }
            let t = (yy - sec[s][0]) / (sec[s + 1][0] - sec[s][0]);
            let g = |j: isize, c: usize| sec[j.clamp(0, sec.len() as isize - 1) as usize][c];
            let si = s as isize;
            rx.push(cr(g(si - 1, 1), g(si, 1), g(si + 1, 1), g(si + 2, 1), t).max(2.0) as f32);
            rz.push(cr(g(si - 1, 2), g(si, 2), g(si + 1, 2), g(si + 2, 2), t).max(2.0) as f32);
            cz.push(cr(g(si - 1, 3), g(si, 3), g(si + 1, 3), g(si + 2, 3), t) as f32);
        }
        let arm_c = 0.31 * m.bust + 1.5;
        let arm_r = arm_c / TAU;
        let mut caps = Vec::new();
        for s in [-1.0, 1.0] {
            let j = bend([s * (s2 - 4.5), y.shoulder - 4.6, 0.0]);
            caps.push(Capsule::new(bend([s * 6.5, y.shoulder - 3.8, -0.4]), j, 4.4, arm_r * 1.02, Part::Shoulder));
            // arm swing (walking): rotate the arm forward/back about the shoulder, left arm forward
            let sw = if s < 0.0 { m.arm_swing } else { -m.arm_swing }.to_radians();
            let d0 = [s * th.sin(), -th.cos(), 0.0];
            let dir = [d0[0], d0[1] * sw.cos(), -d0[1] * sw.sin()];
            let el = [j[0] + dir[0] * 0.172 * h, j[1] + dir[1] * 0.172 * h, j[2] + dir[2] * 0.172 * h];
            caps.push(Capsule::new(j, el, arm_r, arm_r * 0.78, Part::Arm));
            // elbow bend swings the forearm forward (+z)
            let (sb, cb) = m.elbow_bend.to_radians().sin_cos();
            let fdir = [dir[0] * cb, dir[1] * cb, dir[2] * cb + sb];
            let w = [el[0] + fdir[0] * 0.15 * h, el[1] + fdir[1] * 0.15 * h, el[2] + fdir[2] * 0.15 * h + 0.5];
            caps.push(Capsule::new(el, w, arm_r * 0.76, arm_r * 0.55, Part::Arm));
            caps.push(Capsule::new(w, [w[0] + fdir[0] * 8.0, w[1] + fdir[1] * 8.0, w[2] + fdir[2] * 8.0 + 0.5], arm_r * 0.62, arm_r * 0.5, Part::Hand));
            let thigh_r = 0.56 * m.hip / TAU;
            // a little gap between the thighs, so trouser legs have room to hang between them
            let hj = [s * (hip_e[0] * 0.47).max(thigh_r + 1.3), y.crotch + 5.0, -0.5];
            // legs swing about the hip joint: outward (spread) and forward/back (stride, left leg forward)
            let spread = s * m.leg_spread.to_radians();
            // sitting brings both thighs up toward level
            let sit = m.sit.clamp(0.0, 1.0) * 84.0;
            let stride = (if s < 0.0 { m.stride } else { -m.stride } + sit).to_radians();
            let rot = |p: [f64; 3]| -> [f64; 3] {
                let (dx, dy, dz) = (p[0] - hj[0], p[1] - hj[1], p[2] - hj[2]);
                // about z (spread): y down rotates toward ±x
                let (ss, cs) = spread.sin_cos();
                let (x1, y1) = (dx * cs - dy * ss, dx * ss + dy * cs);
                // about x (stride): y down rotates toward +z for a forward leg
                let (st, ct) = stride.sin_cos();
                let (y2, z2) = (y1 * ct + dz * st, -y1 * st + dz * ct);
                [hj[0] + x1, hj[1] + y2, hj[2] + z2]
            };
            let kn = rot([s * hip_e[0] * 0.33, y.knee, 0.6]);
            let an0 = rot([s * hip_e[0] * 0.3, y.ankle, -1.0]);
            // knee bend swings the shin back about the knee (in the leg's own plane)
            let kb = (if s < 0.0 { m.knee_l } else { m.knee_r } - sit).to_radians();
            let an = if kb.abs() < 1e-6 {
                an0
            } else {
                let (dy, dz) = (an0[1] - kn[1], an0[2] - kn[2]);
                let (sk, ck) = kb.sin_cos();
                [an0[0], kn[1] + dy * ck + dz * sk, kn[2] - dy * sk + dz * ck]
            };
            caps.push(Capsule::new(hj, kn, thigh_r, 5.2, Part::Leg));
            caps.push(Capsule::new(kn, an, 5.3, 3.3, Part::Leg));
            caps.push(Capsule::new(an, [an[0] + s * 1.2, (an[1] - y.ankle + 2.4).max(2.4), an[2] + 14.0], 3.2, 2.9, Part::Foot));
        }
        let head_r = 0.057 * h;
        caps.push(Capsule::new(bend([0.0, y.head - 1.5, 0.6]), bend([0.0, y.head + 1.5, 0.6]), head_r, head_r, Part::Head));
        let mut body = Body { m, h, theta: th, s2, y, y0, y1, step, rx, rz, cz, caps, arm_c, hip_e, waist_e, bust_e };
        if m.sit > 1e-3 {
            body.sit_down();
        }
        body
    }

    /// Sitting: bring the whole body down until the feet are back on the floor, and put a
    /// stool under the seat.
    fn sit_down(&mut self) {
        let feet: Vec<f32> = self.caps.iter().filter(|c| matches!(c.part, Part::Foot)).map(|c| c.a[1]).collect();
        let ankle = feet.iter().copied().fold(f32::INFINITY, f32::min);
        let drop = (ankle - self.y.ankle as f32).max(0.0);
        let d64 = drop as f64;
        for c in &mut self.caps {
            for v in [&mut c.a, &mut c.b, &mut c.lo, &mut c.hi] {
                v[1] -= drop;
            }
        }
        self.y0 -= d64;
        self.y1 -= d64;
        let y = &mut self.y;
        for v in [&mut y.knee, &mut y.crotch, &mut y.hip, &mut y.highhip, &mut y.waist, &mut y.underbust, &mut y.bust, &mut y.armpit, &mut y.chest, &mut y.shoulder, &mut y.neck, &mut y.chin, &mut y.head] {
            *v -= d64;
        }
        // the stool: a round seat just under the hips, on three legs
        let k = self.m.sit.clamp(0.0, 1.0);
        let seat = (self.y.crotch - 2.0) * k + (self.y.crotch - 40.0) * (1.0 - k);
        let r = (self.hip_e[0] * 1.2).max(16.0);
        let seat_y = seat - 3.0;
        for a in 0..4 {
            let t = a as f64 / 4.0 * std::f64::consts::PI;
            let (s, c) = t.sin_cos();
            self.caps.push(Capsule::new([-r * c, seat_y, -3.0 - r * s * 0.8], [r * c, seat_y, -3.0 + r * s * 0.8], 2.6, 2.6, Part::Prop));
        }
        for a in 0..3 {
            let t = a as f64 / 3.0 * std::f64::consts::TAU + 0.5;
            let (s, c) = t.sin_cos();
            let top = [r * 0.7 * c, seat_y - 1.0, -3.0 + r * 0.7 * s];
            self.caps.push(Capsule::new(top, [r * 0.85 * c, 1.0, -3.0 + r * 0.85 * s], 1.4, 1.4, Part::Prop));
        }
    }

    /// Torso cross-section (rx, rz, cz) at height y.
    #[inline]
    pub fn torso_at(&self, y: f32) -> (f32, f32, f32) {
        let n = self.rx.len();
        let f = ((y - self.y0 as f32) / self.step as f32).clamp(0.0, n as f32 - 1.001);
        let i = f as usize;
        let t = f - i as f32;
        (
            self.rx[i] + (self.rx[i + 1] - self.rx[i]) * t,
            self.rz[i] + (self.rz[i + 1] - self.rz[i]) * t,
            self.cz[i] + (self.cz[i + 1] - self.cz[i]) * t,
        )
    }

    /// Normalised elliptical radius of point (x, y, z) relative to the torso inflated by `th`.
    #[inline]
    pub fn torso_r(&self, x: f32, y: f32, z: f32, th: f32) -> f32 {
        let (rx, rz, cz) = self.torso_at(y);
        let u = x / (rx + th);
        let v = (z - cz) / (rz + th);
        (u * u + v * v).sqrt()
    }

    /// Triangle mesh of the mannequin for rendering: (positions, normals, triangles).
    pub fn mesh(&self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let mut pos = Vec::new();
        let mut tris = Vec::new();
        let seg = 48;
        let mut ys = Vec::new();
        let mut yy = self.y0;
        while yy <= self.y1 + 0.01 {
            ys.push(yy);
            yy += 1.0;
        }
        for &y in &ys {
            let (rx, rz, cz) = self.torso_at(y as f32);
            for i in 0..seg {
                let a = i as f32 / seg as f32 * std::f32::consts::TAU;
                pos.push([a.sin() * rx, y as f32, cz + a.cos() * rz]);
            }
        }
        for r in 0..ys.len() - 1 {
            for i in 0..seg {
                let a = (r * seg + i) as u32;
                let b = (r * seg + (i + 1) % seg) as u32;
                let s = seg as u32;
                tris.push([a, b, a + s]);
                tris.push([b, b + s, a + s]);
            }
        }
        let bottom = pos.len() as u32;
        let (_, _, cz0) = self.torso_at(self.y0 as f32);
        pos.push([0.0, self.y0 as f32 - 1.5, cz0]);
        for i in 0..seg {
            tris.push([bottom, ((i + 1) % seg) as u32, i as u32]);
        }
        let top = pos.len() as u32;
        let (_, _, cz1) = self.torso_at(self.y1 as f32);
        pos.push([0.0, self.y1 as f32 + 0.8, cz1]);
        let last = ((ys.len() - 1) * seg) as u32;
        for i in 0..seg {
            tris.push([top, last + i as u32, last + ((i + 1) % seg) as u32]);
        }
        for c in &self.caps {
            add_capsule(&mut pos, &mut tris, c);
        }
        let normals = vertex_normals(&pos, &tris);
        (pos, normals, tris)
    }
}

fn add_capsule(pos: &mut Vec<[f32; 3]>, tris: &mut Vec<[u32; 3]>, c: &Capsule) {
    use crate::geom::*;
    let ax = sub3(c.b, c.a);
    let l = len3(ax).max(1e-4);
    let d = if len3(ax) < 1e-4 { [0.0, 1.0, 0.0] } else { scale3(ax, 1.0 / l) };
    let t = if d[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let u = norm3(cross3(d, t));
    let v = cross3(d, u);
    let head = matches!(c.part, Part::Head);
    let segs = 28usize;
    let hemi = 8usize;
    let mut rings: Vec<(f32, f32)> = Vec::new();
    for k in 0..=hemi {
        let ang = -std::f32::consts::FRAC_PI_2 + k as f32 / hemi as f32 * std::f32::consts::FRAC_PI_2;
        rings.push((ang.sin() * c.ra, ang.cos() * c.ra));
    }
    for k in 0..=hemi {
        let ang = k as f32 / hemi as f32 * std::f32::consts::FRAC_PI_2;
        rings.push((l + ang.sin() * c.rb, ang.cos() * c.rb));
    }
    let base = pos.len() as u32;
    let mid = scale3(add3(c.a, c.b), 0.5);
    for &(h, r) in &rings {
        for i in 0..segs {
            let an = i as f32 / segs as f32 * std::f32::consts::TAU;
            let (ca, sa) = (an.cos() * r.max(1e-4), an.sin() * r.max(1e-4));
            let mut p = [
                c.a[0] + d[0] * h + u[0] * ca + v[0] * sa,
                c.a[1] + d[1] * h + u[1] * ca + v[1] * sa,
                c.a[2] + d[2] * h + u[2] * ca + v[2] * sa,
            ];
            if head {
                p = [mid[0] + (p[0] - mid[0]) * HEAD_SCALE[0], mid[1] + (p[1] - mid[1]) * HEAD_SCALE[1], mid[2] + (p[2] - mid[2]) * HEAD_SCALE[2]];
            }
            pos.push(p);
        }
    }
    let s = segs as u32;
    for r in 0..rings.len() as u32 - 1 {
        for i in 0..s {
            let p = base + r * s + i;
            let q = base + r * s + (i + 1) % s;
            tris.push([p, q, p + s]);
            tris.push([q, q + s, p + s]);
        }
    }
}

/// Area-weighted vertex normals.
pub fn vertex_normals(pos: &[[f32; 3]], tris: &[[u32; 3]]) -> Vec<[f32; 3]> {
    use crate::geom::*;
    let mut n = vec![[0.0f32; 3]; pos.len()];
    for t in tris {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let f = cross3(sub3(b, a), sub3(c, a));
        for &i in t {
            let m = &mut n[i as usize];
            m[0] += f[0];
            m[1] += f[1];
            m[2] += f[2];
        }
    }
    n.iter().map(|&v| norm3(v)).collect()
}

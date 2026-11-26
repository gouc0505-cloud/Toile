//! Multithreaded software renderer: deferred triangle rasterisation with perspective-correct
//! attributes, a shadow map from the key light, per-pixel procedural fabric prints, and
//! optional supersampling. Output is RGBA8.

use crate::fabric::Print;
use crate::geom::*;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: V3,
    /// Orbit angle around the vertical axis (0 = looking at the front of the body).
    pub theta: f32,
    /// Polar angle from +y.
    pub phi: f32,
    pub dist: f32,
    /// Vertical field of view, radians.
    pub fov_y: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: [0.0, 95.0, 0.0], theta: 0.35, phi: 1.38, dist: 380.0, fov_y: 0.62 }
    }
}

impl Camera {
    pub fn eye(&self) -> V3 {
        let (s, c) = (self.phi.sin(), self.phi.cos());
        [self.target[0] + self.dist * s * self.theta.sin(), self.target[1] + self.dist * c, self.target[2] + self.dist * s * self.theta.cos()]
    }
    /// (right, up, forward)
    pub fn basis(&self) -> (V3, V3, V3) {
        let fwd = norm3(sub3(self.target, self.eye()));
        // looking straight down (or up) the vertical: take "right" from the orbit angle instead
        let right = if fwd[1].abs() > 0.9999 { [self.theta.cos(), 0.0, -self.theta.sin()] } else { norm3(cross3(fwd, [0.0, 1.0, 0.0])) };
        let up = cross3(right, fwd);
        (right, up, fwd)
    }
    fn focal(&self, h: f32) -> f32 {
        h * 0.5 / (self.fov_y * 0.5).tan()
    }
    /// Screen position (pixels) and view depth of a world point.
    pub fn project(&self, p: V3, w: f32, h: f32) -> Option<(f32, f32, f32)> {
        let (r, u, f) = self.basis();
        let d = sub3(p, self.eye());
        let z = dot3(d, f);
        if z < 1.0 {
            return None;
        }
        let fl = self.focal(h);
        Some((w * 0.5 + fl * dot3(d, r) / z, h * 0.5 - fl * dot3(d, u) / z, z))
    }
    /// World-space ray through a pixel.
    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> (V3, V3) {
        let (r, u, f) = self.basis();
        let fl = self.focal(h);
        let dir = norm3(add3(add3(f, scale3(r, (x - w * 0.5) / fl)), scale3(u, -(y - h * 0.5) / fl)));
        (self.eye(), dir)
    }
    /// Pan the target in the view plane by a pixel delta.
    pub fn pan(&mut self, dx: f32, dy: f32, h: f32) {
        let (r, u, _) = self.basis();
        let k = self.dist / self.focal(h);
        self.target = add3(self.target, add3(scale3(r, -dx * k), scale3(u, dy * k)));
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Shade {
    Form,
    Floor,
    Fabric { color: [f32; 3], print: Print, tile: f32, sheen: f32 },
    Strain,
    Wire { color: [f32; 3] },
}

pub struct DrawMesh<'a> {
    pub pos: &'a [V3],
    pub nrm: &'a [V3],
    pub uv: Option<&'a [[f32; 2]]>,
    pub scalar: Option<&'a [f32]>,
    pub tris: &'a [[u32; 3]],
    pub shade: Shade,
    pub two_sided: bool,
    pub cast_shadow: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub bg_top: [u8; 3],
    pub bg_bottom: [u8; 3],
    pub floor: [u8; 3],
    pub form: [u8; 3],
    /// Leave the background out (alpha 0): for layering a render over something else.
    pub transparent: bool,
}
impl Default for Theme {
    fn default() -> Self {
        Theme { bg_top: [24, 38, 33], bg_bottom: [14, 22, 19], floor: [34, 48, 42], form: [146, 152, 147], transparent: false }
    }
}

pub fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
pub fn rgb_lin(c: [u8; 3]) -> [f32; 3] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2])]
}
fn linear_to_srgb8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// Strain colour ramp (0 → relaxed blue, 15%+ → red), returns linear RGB.
pub fn strain_color(e: f32) -> [f32; 3] {
    const R: [(f32, [f32; 3]); 5] = [(0.0, [0.30, 0.44, 0.62]), (0.02, [0.25, 0.62, 0.56]), (0.05, [0.89, 0.77, 0.26]), (0.10, [0.90, 0.49, 0.18]), (0.15, [0.82, 0.18, 0.23])];
    let c = if e <= 0.0 {
        R[0].1
    } else {
        let mut c = R[4].1;
        for i in 1..5 {
            if e < R[i].0 {
                let t = (e - R[i - 1].0) / (R[i].0 - R[i - 1].0);
                c = [R[i - 1].1[0] + (R[i].1[0] - R[i - 1].1[0]) * t, R[i - 1].1[1] + (R[i].1[1] - R[i - 1].1[1]) * t, R[i - 1].1[2] + (R[i].1[2] - R[i - 1].1[2]) * t];
                break;
            }
        }
        c
    };
    [c[0] * c[0], c[1] * c[1], c[2] * c[2]]
}

#[inline]
fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
fn vnoise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash2(xi, yi) + (hash2(xi + 1, yi) - hash2(xi, yi)) * sx;
    let b = hash2(xi, yi + 1) + (hash2(xi + 1, yi + 1) - hash2(xi, yi + 1)) * sx;
    a + (b - a) * sy
}
#[inline]
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Antialiased square wave: 1 inside [a, b] of a unit period, filtered by width `fw`.
fn band(x: f32, a: f32, b: f32, fw: f32) -> f32 {
    let f = x - x.floor();
    let w = fw.max(1e-4);
    let inside = smooth(a - w, a + w, f) - smooth(b - w, b + w, f);
    // fade to average when the band is much finer than a pixel
    let avg = b - a;
    let k = smooth(0.25, 0.6, fw);
    inside * (1.0 - k) + avg * k
}

/// Fabric albedo at pattern coordinates (u, v) in cm; `fw` is the pixel footprint in cm.
pub fn fabric_albedo(color: [f32; 3], print: Print, tile: f32, u: f32, v: f32, fw: f32) -> [f32; 3] {
    let white = [0.86, 0.85, 0.82];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let mul = |a: [f32; 3], k: f32| [a[0] * k, a[1] * k, a[2] * k];
    let fine = 1.0 - smooth(0.04, 0.12, fw); // visibility of thread-scale detail
    let weave = || ((u * 52.0).sin() * (v * 52.0).sin()) * 0.05 * fine;
    match print {
        Print::Muslin => {
            let slub = (vnoise(u * 0.6, v * 9.0) - 0.5) * 0.16 * (1.0 - smooth(0.2, 0.6, fw));
            let fleck = if hash2((u * 3.0).floor() as i32, (v * 3.0).floor() as i32) > 0.985 { -0.18 * fine } else { 0.0 };
            mul(color, 1.0 + weave() + slub + fleck)
        }
        Print::Solid => mul(color, 1.0 + weave() * 0.6 + (vnoise(u * 0.4, v * 0.4) - 0.5) * 0.04),
        Print::Gingham => {
            let rel = fw / tile;
            let a = band(u / tile, 0.0, 0.5, rel);
            let b = band(v / tile, 0.0, 0.5, rel);
            let tone = a * b * 1.0 + (a + b - 2.0 * a * b) * 0.5;
            mul(mix(white, color, tone), 1.0 + weave())
        }
        Print::Stripe => {
            let s = band(v / tile, 0.1, 0.46, fw / tile);
            mul(mix(white, color, s), 1.0 + weave())
        }
        Print::Twill => {
            let s = band((u + v) / tile, 0.0, 0.42, fw / tile);
            let base = mix(color, mul(color, 1.45), s * 0.6);
            let streak = (vnoise(u * 0.15, v * 3.0) - 0.5) * 0.18 * (1.0 - smooth(0.3, 0.8, fw));
            mul(base, 1.0 + streak)
        }
        Print::Slub => {
            let s1 = (vnoise(u * 0.5, v * 7.0) - 0.5) * 0.22;
            let s2 = (vnoise(u * 7.0, v * 0.5) - 0.5) * 0.16;
            mul(color, 1.0 + (s1 + s2) * (1.0 - smooth(0.25, 0.7, fw)) + weave())
        }
    }
}

struct Tri {
    sx: [f32; 3],
    sy: [f32; 3],
    iz: [f32; 3],
    mesh: u32,
    v: [u32; 3],
    front: bool,
    area: f32,
}

pub struct Renderer {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    gid: Vec<u32>,
    gb: Vec<[f32; 2]>,
    gz: Vec<f32>,
    hdr: Vec<[f32; 3]>,
    shadow: Vec<f32>,
    shadow_static: Vec<f32>,
    shadow_static_key: u64,
    srgb_lut: Vec<u8>,
    shadow_res: usize,
    pub threads: usize,
    /// Last frame's timings in ms: shadow, setup, raster, shade, resolve.
    pub timings: [f32; 5],
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer::new()
    }
}

impl Renderer {
    pub fn new() -> Renderer {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
        Renderer { width: 0, height: 0, rgba: vec![], gid: vec![], gb: vec![], gz: vec![], hdr: vec![], shadow: vec![], shadow_static: vec![], shadow_static_key: 0, srgb_lut: srgb_lut(), shadow_res: 1024, threads, timings: [0.0; 5] }
    }

    /// Render the scene at `w`×`h`, supersampled `ss`×. Returns RGBA8 pixels (`w*h*4`).
    pub fn render(&mut self, cam: &Camera, meshes: &[DrawMesh], theme: &Theme, w: usize, h: usize, ss: usize) -> &[u8] {
        let ss = ss.clamp(1, 3);
        let (iw, ih) = (w * ss, h * ss);
        let np = iw * ih;
        self.width = w;
        self.height = h;
        if self.gid.len() != np {
            self.gid = vec![u32::MAX; np];
            self.gb = vec![[0.0; 2]; np];
            self.gz = vec![0.0; np];
            self.hdr = vec![[0.0; 3]; np];
        }
        self.gid.iter_mut().for_each(|v| *v = u32::MAX);
        self.gz.iter_mut().for_each(|v| *v = 0.0);

        let (right, up, fwd) = cam.basis();
        let eye = cam.eye();
        let fl = cam.focal(ih as f32);
        // studio lights fixed in the world (front-right key, left fill, back rim), so the
        // mannequin's shadow can be cached while the camera orbits
        let key = norm3([0.55, 1.0, 0.8]);
        let fill = norm3([-0.85, 0.3, 0.45]);
        let back_l = norm3([-0.2, 0.55, -1.0]);
        let _ = (right, up);

        let mut tick = std::time::Instant::now();
        let mut lap = |i: usize, t: &mut [f32; 5]| {
            t[i] = tick.elapsed().as_secs_f32() * 1000.0;
            tick = std::time::Instant::now();
        };
        let mut tm = [0.0f32; 5];
        // ---------- shadow map (orthographic from key light) ----------
        let lz = scale3(key, -1.0);
        let lx = norm3(cross3(lz, [0.0, 1.0, 0.0]));
        let ly = cross3(lx, lz);
        // bounds come from the static meshes (the mannequin) plus a margin for the garment,
        // so the static part of the shadow map can be reused frame after frame
        let is_static = |m: &DrawMesh| matches!(m.shade, Shade::Form);
        let mut sig: u64 = 0xcbf29ce484222325;
        let (mut mn, mut mx) = ([f32::MAX; 2], [f32::MIN; 2]);
        let any_static = meshes.iter().any(|m| m.cast_shadow && is_static(m));
        for m in meshes.iter().filter(|m| m.cast_shadow && (is_static(m) || !any_static)) {
            for p in m.pos {
                let (a, b) = (dot3(*p, lx), dot3(*p, ly));
                mn = [mn[0].min(a), mn[1].min(b)];
                mx = [mx[0].max(a), mx[1].max(b)];
            }
            if is_static(m) {
                for v in [m.pos.len() as u64, m.pos.first().map_or(0, |p| p[1].to_bits() as u64), m.pos.get(m.pos.len() / 2).map_or(0, |p| (p[0].to_bits() as u64) << 32 | p[2].to_bits() as u64)] {
                    sig = (sig ^ v).wrapping_mul(0x100000001b3);
                }
            }
        }
        let sres = self.shadow_res;
        let pad = if any_static { 25.0 } else { 4.0 };
        let (sx0, sy0) = (mn[0] - pad, mn[1] - pad);
        let sscale = (sres as f32 - 1.0) / ((mx[0] - mn[0]).max(mx[1] - mn[1]) + 2.0 * pad).max(1.0);
        let to_shadow = |p: V3| -> (f32, f32, f32) { ((dot3(p, lx) - sx0) * sscale, (dot3(p, ly) - sy0) * sscale, dot3(p, lz)) };
        if mn[0] < mx[0] {
            if !any_static || self.shadow_static_key != sig || self.shadow_static.len() != sres * sres {
                self.shadow_static = vec![f32::MAX; sres * sres];
                for m in meshes.iter().filter(|m| m.cast_shadow && is_static(m)) {
                    for t in m.tris {
                        let a = to_shadow(m.pos[t[0] as usize]);
                        let b = to_shadow(m.pos[t[1] as usize]);
                        let c = to_shadow(m.pos[t[2] as usize]);
                        raster_depth(&mut self.shadow_static, sres, a, b, c);
                    }
                }
                self.shadow_static_key = if any_static { sig } else { 0 };
            }
            if self.shadow.len() != sres * sres {
                self.shadow = vec![0.0; sres * sres];
            }
            self.shadow.copy_from_slice(&self.shadow_static);
            for m in meshes.iter().filter(|m| m.cast_shadow && !is_static(m)) {
                for t in m.tris {
                    let a = to_shadow(m.pos[t[0] as usize]);
                    let b = to_shadow(m.pos[t[1] as usize]);
                    let c = to_shadow(m.pos[t[2] as usize]);
                    raster_depth(&mut self.shadow, sres, a, b, c);
                }
            }
        } else {
            self.shadow = vec![f32::MAX; sres * sres];
        }

        lap(0, &mut tm);
        // ---------- triangle setup ----------
        let mut tris: Vec<Tri> = Vec::new();
        let mut proj: Vec<Vec<(f32, f32, f32)>> = Vec::with_capacity(meshes.len());
        for m in meshes {
            proj.push(
                m.pos
                    .iter()
                    .map(|p| {
                        let d = sub3(*p, eye);
                        let z = dot3(d, fwd);
                        (iw as f32 * 0.5 + fl * dot3(d, right) / z, ih as f32 * 0.5 - fl * dot3(d, up) / z, z)
                    })
                    .collect(),
            );
        }
        for (mi, m) in meshes.iter().enumerate() {
            let pr = &proj[mi];
            for t in m.tris {
                let (a, b, c) = (pr[t[0] as usize], pr[t[1] as usize], pr[t[2] as usize]);
                if a.2 < 2.0 || b.2 < 2.0 || c.2 < 2.0 {
                    continue;
                }
                let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
                if area.abs() < 1e-6 {
                    continue;
                }
                // screen y points down, so counter-clockwise in world appears with negative area
                let front = area < 0.0;
                if !front && !m.two_sided {
                    continue;
                }
                let minx = a.0.min(b.0).min(c.0);
                let maxx = a.0.max(b.0).max(c.0);
                let miny = a.1.min(b.1).min(c.1);
                let maxy = a.1.max(b.1).max(c.1);
                if maxx < 0.0 || maxy < 0.0 || minx >= iw as f32 || miny >= ih as f32 {
                    continue;
                }
                tris.push(Tri { sx: [a.0, b.0, c.0], sy: [a.1, b.1, c.1], iz: [1.0 / a.2, 1.0 / b.2, 1.0 / c.2], mesh: mi as u32, v: *t, front, area });
            }
        }

        lap(1, &mut tm);
        // ---------- rasterise into G-buffer, banded across threads ----------
        let threads = self.threads.min(ih.max(1));
        let rows_per = ih.div_ceil(threads);
        {
            let tris = &tris;
            std::thread::scope(|sc| {
                let mut gid = self.gid.as_mut_slice();
                let mut gb = self.gb.as_mut_slice();
                let mut gz = self.gz.as_mut_slice();
                for band_i in 0..threads {
                    let y0 = band_i * rows_per;
                    if y0 >= ih {
                        break;
                    }
                    let y1 = (y0 + rows_per).min(ih);
                    let n = (y1 - y0) * iw;
                    let (a, rest) = std::mem::take(&mut gid).split_at_mut(n);
                    gid = rest;
                    let (b, rest) = std::mem::take(&mut gb).split_at_mut(n);
                    gb = rest;
                    let (c, rest) = std::mem::take(&mut gz).split_at_mut(n);
                    gz = rest;
                    sc.spawn(move || raster_band(tris, a, b, c, iw, y0, y1));
                }
            });
        }

        lap(2, &mut tm);
        // ---------- shade ----------
        let sky = [0.62f32, 0.68, 0.74];
        let ground = [0.24f32, 0.22, 0.2];
        let bgt = rgb_lin(theme.bg_top);
        let bgb = rgb_lin(theme.bg_bottom);
        let form = rgb_lin(theme.form);
        let floor_c = rgb_lin(theme.floor);
        let shadow = &self.shadow;
        let tris = &tris;
        let shade_px = |idx: usize, x: usize, y: usize, gid: u32, bary: [f32; 2]| -> [f32; 3] {
            if gid == u32::MAX {
                let t = y as f32 / ih as f32;
                let vig = 1.0 - 0.25 * (((x as f32 / iw as f32) - 0.5).powi(2) * 2.0);
                return [(bgt[0] + (bgb[0] - bgt[0]) * t) * vig, (bgt[1] + (bgb[1] - bgt[1]) * t) * vig, (bgt[2] + (bgb[2] - bgt[2]) * t) * vig];
            }
            let _ = idx;
            let tr = &tris[gid as usize];
            let m = &meshes[tr.mesh as usize];
            let b = [1.0 - bary[0] - bary[1], bary[0], bary[1]];
            let wz = [b[0] * tr.iz[0], b[1] * tr.iz[1], b[2] * tr.iz[2]];
            let sw = wz[0] + wz[1] + wz[2];
            let pw = [wz[0] / sw, wz[1] / sw, wz[2] / sw];
            let vi = [tr.v[0] as usize, tr.v[1] as usize, tr.v[2] as usize];
            let lerp3 = |a: &[V3]| -> V3 {
                [
                    a[vi[0]][0] * pw[0] + a[vi[1]][0] * pw[1] + a[vi[2]][0] * pw[2],
                    a[vi[0]][1] * pw[0] + a[vi[1]][1] * pw[1] + a[vi[2]][1] * pw[2],
                    a[vi[0]][2] * pw[0] + a[vi[1]][2] * pw[1] + a[vi[2]][2] * pw[2],
                ]
            };
            let p = lerp3(m.pos);
            let mut n = norm3(lerp3(m.nrm));
            let view = norm3(sub3(eye, p));
            let mut back = false;
            if !tr.front {
                n = scale3(n, -1.0);
                back = true;
            }
            if dot3(n, view) < 0.0 && m.two_sided {
                n = scale3(n, -1.0);
            }
            let zview = 1.0 / sw;
            let fw = zview / fl; // cm per pixel
            let (albedo, rim_k, spec_k) = match m.shade {
                Shade::Form => (form, 0.25, 0.08),
                Shade::Floor => {
                    let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
                    let k = 1.0 - smooth(40.0, 82.0, r) * 0.5;
                    ([floor_c[0] * k, floor_c[1] * k, floor_c[2] * k], 0.0, 0.0)
                }
                Shade::Fabric { color, print, tile, sheen } => {
                    let uv = m.uv.map(|uv| {
                        [uv[vi[0]][0] * pw[0] + uv[vi[1]][0] * pw[1] + uv[vi[2]][0] * pw[2], uv[vi[0]][1] * pw[0] + uv[vi[1]][1] * pw[1] + uv[vi[2]][1] * pw[2]]
                    });
                    let [u, v] = uv.unwrap_or([0.0, 0.0]);
                    (fabric_albedo(color, print, tile, u, v, fw), 0.35 + sheen * 0.3, sheen)
                }
                Shade::Strain => {
                    let s = m.scalar.map(|s| s[vi[0]] * pw[0] + s[vi[1]] * pw[1] + s[vi[2]] * pw[2]).unwrap_or(0.0);
                    (strain_color(s), 0.2, 0.05)
                }
                Shade::Wire { color } => {
                    // screen-space distance to the nearest edge
                    let d = [b[0] * tr.area.abs() / edge_len(tr, 1, 2), b[1] * tr.area.abs() / edge_len(tr, 2, 0), b[2] * tr.area.abs() / edge_len(tr, 0, 1)];
                    let e = d[0].min(d[1]).min(d[2]);
                    let line = 1.0 - smooth(0.4 * ss as f32, 1.4 * ss as f32, e);
                    let base = [color[0] * 0.35, color[1] * 0.35, color[2] * 0.35];
                    ([base[0] + (color[0] * 1.6 - base[0]) * line, base[1] + (color[1] * 1.6 - base[1]) * line, base[2] + (color[2] * 1.6 - base[2]) * line], 0.0, 0.0)
                }
            };
            // shadow: 2x2 percentage-closer filter
            let (sx, sy, sz) = to_shadow(p);
            let mut lit = 0.0;
            for (ox, oy) in [(-0.5f32, -0.5f32), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                let (xx, yy) = ((sx + ox) as isize, (sy + oy) as isize);
                if xx < 0 || yy < 0 || xx >= sres as isize || yy >= sres as isize || sz <= shadow[yy as usize * sres + xx as usize] + 0.9 {
                    lit += 0.25;
                }
            }
            let ndl = dot3(n, key).max(0.0);
            let ndf = dot3(n, fill).max(0.0);
            let ndb = dot3(n, back_l).max(0.0);
            let hemi_t = 0.5 + 0.5 * n[1];
            let amb = [ground[0] + (sky[0] - ground[0]) * hemi_t, ground[1] + (sky[1] - ground[1]) * hemi_t, ground[2] + (sky[2] - ground[2]) * hemi_t];
            let ndv = dot3(n, view).max(0.0);
            let rim = (1.0 - ndv).powi(3) * rim_k;
            let half = norm3(add3(key, view));
            let spec = if spec_k > 0.06 && lit > 0.0 { dot3(n, half).max(0.0).powf(30.0 + 90.0 * spec_k) * spec_k * lit } else { 0.0 };
            let keyc = [1.0, 0.96, 0.9];
            let fillc = [0.55, 0.62, 0.75];
            let mut c = [0.0f32; 3];
            for k in 0..3 {
                c[k] = albedo[k] * (amb[k] * 0.42 + keyc[k] * ndl * lit * 1.05 + fillc[k] * ndf * 0.28 + 0.22 * ndb) + rim * 0.6 + spec * 0.8;
            }
            if back {
                c = scale3(c, 0.72);
            }
            c
        };
        {
            let shade_px = &shade_px;
            let gid = &self.gid;
            let gb = &self.gb;
            std::thread::scope(|sc| {
                for (bi, chunk) in self.hdr.chunks_mut(rows_per * iw).enumerate() {
                    sc.spawn(move || {
                        let start = bi * rows_per * iw;
                        for (k, out) in chunk.iter_mut().enumerate() {
                            let idx = start + k;
                            *out = shade_px(idx, idx % iw, idx / iw, gid[idx], gb[idx]);
                        }
                    });
                }
            });
        }

        lap(3, &mut tm);
        // ---------- resolve: box-filter supersamples, tone map, sRGB ----------
        if self.rgba.len() != w * h * 4 {
            self.rgba = vec![0; w * h * 4];
        }
        let inv = 1.0 / (ss * ss) as f32;
        {
            let hdr = &self.hdr;
            let lut = &self.srgb_lut;
            let gidr = &self.gid;
            let clear = theme.transparent;
            let rows = h.div_ceil(threads.max(1));
            std::thread::scope(|sc| {
                for (bi, chunk) in self.rgba.chunks_mut(rows * w * 4).enumerate() {
                    sc.spawn(move || {
                        let y0 = bi * rows;
                        for (k, px) in chunk.chunks_mut(4).enumerate() {
                            let (x, y) = (k % w, y0 + k / w);
                            let mut acc = [0.0f32; 3];
                            let mut fg = 0usize;
                            for sy in 0..ss {
                                let at = (y * ss + sy) * iw + x * ss;
                                for (j, c) in hdr[at..at + ss].iter().enumerate() {
                                    // a see-through background leaves its samples out
                                    if clear && gidr[at + j] == u32::MAX {
                                        continue;
                                    }
                                    fg += 1;
                                    acc[0] += c[0];
                                    acc[1] += c[1];
                                    acc[2] += c[2];
                                }
                            }
                            let inv = if clear { 1.0 / fg.max(1) as f32 } else { inv };
                            // the table holds the filmic curve and sRGB encoding for HDR values 0..4
                            for k in 0..3 {
                                px[k] = lut[((acc[k] * inv).clamp(0.0, 4.0) * (4095.0 / 4.0)) as usize];
                            }
                            px[3] = if clear { (255 * fg / (ss * ss)) as u8 } else { 255 };
                        }
                    });
                }
            });
        }
        lap(4, &mut tm);
        self.timings = tm;
        &self.rgba
    }
}

fn srgb_lut() -> Vec<u8> {
    (0..4096)
        .map(|i| {
            let v = i as f32 / 4095.0 * 4.0 * 1.1;
            linear_to_srgb8(v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14))
        })
        .collect()
}

fn edge_len(t: &Tri, a: usize, b: usize) -> f32 {
    ((t.sx[a] - t.sx[b]).powi(2) + (t.sy[a] - t.sy[b]).powi(2)).sqrt().max(1e-4)
}

fn raster_band(tris: &[Tri], gid: &mut [u32], gb: &mut [[f32; 2]], gz: &mut [f32], w: usize, y0: usize, y1: usize) {
    for (ti, t) in tris.iter().enumerate() {
        let miny = t.sy[0].min(t.sy[1]).min(t.sy[2]).floor().max(y0 as f32) as isize;
        let maxy = t.sy[0].max(t.sy[1]).max(t.sy[2]).ceil().min(y1 as f32 - 1.0) as isize;
        if miny > maxy {
            continue;
        }
        let minx = t.sx[0].min(t.sx[1]).min(t.sx[2]).floor().max(0.0) as isize;
        let maxx = t.sx[0].max(t.sx[1]).max(t.sx[2]).ceil().min(w as f32 - 1.0) as isize;
        let (x0, y0f, x1, y1f, x2, y2f) = (t.sx[0], t.sy[0], t.sx[1], t.sy[1], t.sx[2], t.sy[2]);
        let area = t.area;
        let inv_area = 1.0 / area;
        for py in miny..=maxy {
            let fy = py as f32 + 0.5;
            let row = (py as usize - y0) * w;
            for px in minx..=maxx {
                let fx = px as f32 + 0.5;
                let w0 = (x2 - x1) * (fy - y1f) - (y2f - y1f) * (fx - x1);
                let w1 = (x0 - x2) * (fy - y2f) - (y0f - y2f) * (fx - x2);
                let w2 = (x1 - x0) * (fy - y0f) - (y1f - y0f) * (fx - x0);
                let inside = if area > 0.0 { w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 } else { w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0 };
                if !inside {
                    continue;
                }
                let (b0, b1, b2) = (w0 * inv_area, w1 * inv_area, w2 * inv_area);
                let iz = b0 * t.iz[0] + b1 * t.iz[1] + b2 * t.iz[2];
                let k = row + px as usize;
                if iz > gz[k] {
                    gz[k] = iz;
                    gid[k] = ti as u32;
                    gb[k] = [b1, b2];
                }
            }
        }
    }
}

fn raster_depth(buf: &mut [f32], res: usize, a: (f32, f32, f32), b: (f32, f32, f32), c: (f32, f32, f32)) {
    let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
    if area.abs() < 1e-8 {
        return;
    }
    let minx = a.0.min(b.0).min(c.0).floor().max(0.0) as isize;
    let maxx = a.0.max(b.0).max(c.0).ceil().min(res as f32 - 1.0) as isize;
    let miny = a.1.min(b.1).min(c.1).floor().max(0.0) as isize;
    let maxy = a.1.max(b.1).max(c.1).ceil().min(res as f32 - 1.0) as isize;
    for py in miny..=maxy {
        for px in minx..=maxx {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let w0 = ((c.0 - b.0) * (fy - b.1) - (c.1 - b.1) * (fx - b.0)) / area;
            let w1 = ((a.0 - c.0) * (fy - c.1) - (a.1 - c.1) * (fx - c.0)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let z = w0 * a.2 + w1 * b.2 + w2 * c.2;
            let k = py as usize * res + px as usize;
            if z < buf[k] {
                buf[k] = z;
            }
        }
    }
}

/// A flat disc on the floor, for the studio platform.
pub fn floor_mesh(radius: f32, segs: usize) -> (Vec<V3>, Vec<V3>, Vec<[u32; 3]>) {
    let mut pos = vec![[0.0, 0.0, 0.0]];
    for i in 0..segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        pos.push([a.cos() * radius, 0.0, a.sin() * radius]);
    }
    let nrm = vec![[0.0, 1.0, 0.0]; pos.len()];
    let tris = (0..segs as u32).map(|i| [0, 1 + (i + 1) % segs as u32, 1 + i]).collect();
    (pos, nrm, tris)
}

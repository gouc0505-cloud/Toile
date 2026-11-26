//! A reference image on the table (a photo or scan of a pattern to trace over). It lives with
//! the project, embedded in the .toile file as the original image file (base64), and is shown
//! only on the table, under the pieces.

use crate::geom::V2;
use crate::json::Json;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct RefImage {
    /// File name it came from.
    pub name: String,
    /// The image file as it was imported (PNG, JPEG…).
    pub data: Arc<Vec<u8>>,
    /// Size in pixels once decoded (set by whoever decodes it).
    pub px: [usize; 2],
    /// Centre on the table (cm).
    pub center: V2,
    /// Width on the table (cm); the height follows the picture's proportions.
    pub width: f64,
    /// Turn, in degrees (counter-clockwise on the table).
    pub rot: f64,
    pub opacity: f32,
    pub visible: bool,
    /// Locked: it can't be moved, resized or turned by accident.
    pub locked: bool,
}

impl RefImage {
    pub fn new(name: &str, data: Vec<u8>, px: [usize; 2], center: V2, width: f64) -> RefImage {
        RefImage { name: name.into(), data: Arc::new(data), px, center, width, rot: 0.0, opacity: 0.5, visible: true, locked: false }
    }

    /// Height on the table (cm).
    pub fn height(&self) -> f64 {
        if self.px[0] == 0 { self.width } else { self.width * self.px[1] as f64 / self.px[0] as f64 }
    }

    /// The picture's own axes on the table: (right, up), unit vectors.
    fn axes(&self) -> (V2, V2) {
        let (s, c) = self.rot.to_radians().sin_cos();
        ([c, s], [-s, c])
    }

    /// Table position of a point given in picture coordinates u, v ∈ [0, 1] (u right, v down
    /// from the top-left corner, like the image's pixels).
    pub fn at(&self, u: f64, v: f64) -> V2 {
        let (r, up) = self.axes();
        let (x, y) = ((u - 0.5) * self.width, (0.5 - v) * self.height());
        [self.center[0] + r[0] * x + up[0] * y, self.center[1] + r[1] * x + up[1] * y]
    }

    /// Picture coordinates (u, v) of a table point (outside [0, 1] when it's off the picture).
    pub fn uv(&self, q: V2) -> V2 {
        let (r, up) = self.axes();
        let d = [q[0] - self.center[0], q[1] - self.center[1]];
        let x = d[0] * r[0] + d[1] * r[1];
        let y = d[0] * up[0] + d[1] * up[1];
        [x / self.width + 0.5, 0.5 - y / self.height()]
    }

    /// Corners on the table: top-left, top-right, bottom-right, bottom-left.
    pub fn corners(&self) -> [V2; 4] {
        [self.at(0.0, 0.0), self.at(1.0, 0.0), self.at(1.0, 1.0), self.at(0.0, 1.0)]
    }

    pub fn contains(&self, q: V2) -> bool {
        let p = self.uv(q);
        (0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1])
    }

    /// Scale about table point `fixed` (which stays put).
    pub fn scale_about(&mut self, fixed: V2, f: f64) {
        if !(f > 0.0) || !f.is_finite() {
            return;
        }
        self.width *= f;
        self.center = [fixed[0] + (self.center[0] - fixed[0]) * f, fixed[1] + (self.center[1] - fixed[1]) * f];
    }

    /// Turn by `deg` degrees about table point `pivot`.
    pub fn rotate_about(&mut self, pivot: V2, deg: f64) {
        let (s, c) = deg.to_radians().sin_cos();
        let d = [self.center[0] - pivot[0], self.center[1] - pivot[1]];
        self.center = [pivot[0] + d[0] * c - d[1] * s, pivot[1] + d[0] * s + d[1] * c];
        self.rot = (self.rot + deg).rem_euclid(360.0);
    }

    /// Calibrate: two table points the user clicked on the picture are really `real` cm apart.
    /// The picture scales about the first point.
    pub fn calibrate(&mut self, a: V2, b: V2, real: f64) -> Result<(), &'static str> {
        let d = (b[0] - a[0]).hypot(b[1] - a[1]);
        if d < 1e-6 {
            return Err("Pick two different points on the picture.");
        }
        if !(real > 0.0) {
            return Err("Enter a distance greater than zero.");
        }
        self.scale_about(a, real / d);
        Ok(())
    }

    /// Changes whenever anything saved about the picture changes (for unsaved-changes checks).
    pub fn fingerprint(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        let mut mix = |x: u64| h = (h ^ x).wrapping_mul(0x100000001b3);
        mix(self.data.len() as u64);
        // a sample of the bytes is enough to tell pictures apart
        for b in self.data.iter().step_by((self.data.len() / 512).max(1)) {
            mix(*b as u64);
        }
        for v in [self.center[0], self.center[1], self.width, self.rot, self.opacity as f64] {
            mix(v.to_bits());
        }
        mix(self.visible as u64 | (self.locked as u64) << 1);
        h
    }

    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("name".into(), Json::Str(self.name.clone())),
            ("center".into(), Json::Arr(vec![Json::Num(self.center[0]), Json::Num(self.center[1])])),
            ("width".into(), Json::Num(self.width)),
            ("rotDeg".into(), Json::Num(self.rot)),
            ("opacity".into(), Json::Num(self.opacity as f64)),
            ("visible".into(), Json::Bool(self.visible)),
            ("locked".into(), Json::Bool(self.locked)),
            ("px".into(), Json::Arr(vec![Json::Num(self.px[0] as f64), Json::Num(self.px[1] as f64)])),
            ("data".into(), Json::Str(base64_encode(&self.data))),
        ])
    }

    pub fn from_json(v: &Json) -> Option<RefImage> {
        let data = base64_decode(v.get("data")?.as_str()?)?;
        let num = |k: &str| v.get(k).and_then(|x| x.as_f64());
        let c = v.get("center")?.as_arr()?;
        let px = v.get("px").and_then(|x| x.as_arr()).map(|a| [a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as usize, a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as usize]).unwrap_or([0, 0]);
        Some(RefImage {
            name: v.get("name").and_then(|x| x.as_str()).unwrap_or("reference").to_string(),
            data: Arc::new(data),
            px,
            center: [c.first()?.as_f64()?, c.get(1)?.as_f64()?],
            width: num("width").filter(|w| *w > 0.0).unwrap_or(50.0),
            rot: num("rotDeg").unwrap_or(0.0),
            opacity: num("opacity").unwrap_or(0.5).clamp(0.0, 1.0) as f32,
            visible: !matches!(v.get("visible"), Some(Json::Bool(false))),
            locked: matches!(v.get("locked"), Some(Json::Bool(true))),
        })
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut val = [255u8; 256];
    for (i, c) in B64.iter().enumerate() {
        val[*c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        let v = val[c as usize];
        if v == 255 {
            return None;
        }
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Shrink RGBA pixels so the longer side is at most `max` (box filter), for the GPU.
pub fn downscale(w: usize, h: usize, px: &[u8], max: usize) -> (usize, usize, Vec<u8>) {
    if w <= max && h <= max {
        return (w, h, px.to_vec());
    }
    let f = w.max(h) as f64 / max as f64;
    let (nw, nh) = (((w as f64 / f).round() as usize).max(1), ((h as f64 / f).round() as usize).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut s = [0u32; 4];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * w + xx) * 4;
                    for k in 0..4 {
                        s[k] += px[i + k] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (y * nw + x) * 4;
            for k in 0..4 {
                out[o + k] = (s[k] / n) as u8;
            }
        }
    }
    (nw, nh, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for n in 0..40usize {
            let d: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&d)).unwrap(), d);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert!(base64_decode("@@@").is_none());
    }

    #[test]
    fn picture_maps_turns_scales_and_calibrates() {
        let mut im = RefImage::new("p.png", vec![1, 2, 3], [200, 100], [10.0, 20.0], 40.0);
        assert!((im.height() - 20.0).abs() < 1e-9);
        let tl = im.at(0.0, 0.0);
        assert!((tl[0] + 10.0).abs() < 1e-9 && (tl[1] - 30.0).abs() < 1e-9, "{tl:?}");
        let q = im.at(0.3, 0.8);
        let back = im.uv(q);
        assert!((back[0] - 0.3).abs() < 1e-9 && (back[1] - 0.8).abs() < 1e-9);
        im.rotate_about(im.center, 90.0);
        let tl = im.at(0.0, 0.0);
        assert!((tl[0] - 0.0).abs() < 1e-9 && (tl[1] - 0.0).abs() < 1e-9, "{tl:?}");
        let q = im.at(0.7, 0.2);
        let back = im.uv(q);
        assert!((back[0] - 0.7).abs() < 1e-9 && (back[1] - 0.2).abs() < 1e-9);
        assert!(im.contains(im.center) && !im.contains([100.0, 100.0]));
        // two points 10 cm apart on the table are really 25 cm apart: the picture grows 2.5×
        // about the first, which stays put
        let (a, b) = (im.at(0.25, 0.5), im.at(0.5, 0.5));
        let d = (b[0] - a[0]).hypot(b[1] - a[1]);
        im.calibrate(a, b, d * 2.5).unwrap();
        assert!((im.width - 100.0).abs() < 1e-9);
        let a2 = im.at(0.25, 0.5);
        assert!((a2[0] - a[0]).abs() < 1e-9 && (a2[1] - a[1]).abs() < 1e-9);
        let back = RefImage::from_json(&im.to_json()).unwrap();
        assert_eq!(*back.data, *im.data);
        assert!((back.width - im.width).abs() < 1e-3 && (back.rot - im.rot).abs() < 1e-3);
    }

    #[test]
    fn downscale_keeps_the_average() {
        let px: Vec<u8> = (0..8 * 4 * 4).map(|i| if (i / 4) % 2 == 0 { 0 } else { 200 }).collect();
        let (w, h, out) = downscale(8, 4, &px, 4);
        assert_eq!((w, h), (4, 2));
        assert!(out.iter().all(|&v| v == 100));
    }
}

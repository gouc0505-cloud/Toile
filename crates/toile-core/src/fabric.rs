//! Fabric presets and their mapping to solver parameters.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Print {
    Muslin,
    Solid,
    Gingham,
    Stripe,
    Twill,
    Slub,
}
pub const PRINTS: [Print; 6] = [Print::Muslin, Print::Solid, Print::Gingham, Print::Stripe, Print::Twill, Print::Slub];
impl Print {
    pub fn label(self) -> &'static str {
        match self {
            Print::Muslin => "Muslin",
            Print::Solid => "Plain",
            Print::Gingham => "Check",
            Print::Stripe => "Stripe",
            Print::Twill => "Twill",
            Print::Slub => "Slub",
        }
    }
}

/// The visible surface of the fabric (no physics): used per piece to override the garment fabric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: [u8; 3],
    pub print: Print,
    /// 0 (matte) .. 1 (lustrous)
    pub sheen: f32,
}

impl Print {
    pub fn from_label(s: &str) -> Option<Print> {
        PRINTS.iter().copied().find(|p| p.label().eq_ignore_ascii_case(s))
    }
    /// Size of one print repeat in cm.
    pub fn tile_cm(self) -> f32 {
        match self {
            Print::Muslin | Print::Solid => 4.0,
            Print::Gingham => 2.4,
            Print::Stripe => 3.0,
            Print::Twill => 1.2,
            Print::Slub => 6.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fabric {
    pub label: String,
    /// g/m²
    pub weight: f64,
    /// 0 (rigid woven) .. 100 (very stretchy knit)
    pub stretch: f64,
    /// 0 (fluid) .. 100 (crisp) .. 130 (stiff: canvas, felt, leather)
    pub bend: f64,
    /// 0..1
    pub friction: f64,
    pub color: [u8; 3],
    pub print: Print,
    /// 0 (matte) .. 1 (lustrous)
    pub sheen: f32,
}

fn f(label: &str, weight: f64, stretch: f64, bend: f64, friction: f64, color: [u8; 3], print: Print, sheen: f32) -> Fabric {
    Fabric { label: label.into(), weight, stretch, bend, friction, color, print, sheen }
}

pub fn presets() -> Vec<Fabric> {
    vec![
        f("Calico muslin", 140.0, 12.0, 45.0, 0.45, [233, 223, 201], Print::Muslin, 0.05),
        f("Cotton jersey", 165.0, 70.0, 22.0, 0.5, [63, 95, 138], Print::Stripe, 0.08),
        f("Cotton poplin", 115.0, 8.0, 40.0, 0.4, [200, 74, 74], Print::Gingham, 0.1),
        f("Silk charmeuse", 75.0, 15.0, 6.0, 0.12, [184, 135, 90], Print::Solid, 0.75),
        f("Washed linen", 185.0, 6.0, 62.0, 0.55, [124, 143, 106], Print::Slub, 0.04),
        f("12 oz denim", 405.0, 3.0, 88.0, 0.6, [47, 74, 110], Print::Twill, 0.06),
        // more fluid
        f("Silk chiffon", 45.0, 10.0, 1.0, 0.25, [226, 180, 190], Print::Solid, 0.35),
        f("Rayon challis", 120.0, 12.0, 8.0, 0.35, [92, 70, 120], Print::Slub, 0.18),
        f("Rib knit", 220.0, 95.0, 30.0, 0.55, [70, 72, 78], Print::Twill, 0.05),
        // stiffer (bending stiffness above 100: firmer than any woven above)
        f("Neoprene scuba", 320.0, 55.0, 98.0, 0.5, [36, 38, 44], Print::Solid, 0.15),
        f("Cotton canvas", 340.0, 2.0, 105.0, 0.6, [196, 170, 120], Print::Twill, 0.04),
        f("Wool felt", 380.0, 4.0, 115.0, 0.7, [150, 48, 48], Print::Solid, 0.02),
        f("Faux leather", 480.0, 3.0, 125.0, 0.35, [74, 46, 33], Print::Solid, 0.55),
    ]
}

/// Solver parameters derived from a fabric.
#[derive(Clone, Copy, Debug)]
pub struct FabricParams {
    /// grams per cm²
    pub mass: f32,
    pub c_stretch: f32,
    pub c_bend: f32,
    pub friction: f32,
}

impl Fabric {
    pub fn params(&self) -> FabricParams {
        FabricParams {
            mass: (self.weight * 1e-4) as f32,
            c_stretch: 10f64.powf(-6.8 + 2.0 * self.stretch / 100.0) as f32,
            c_bend: 10f64.powf(-0.6 - 4.2 * self.bend / 100.0) as f32,
            friction: self.friction as f32,
        }
    }
    pub fn look(&self) -> Look {
        Look { color: self.color, print: self.print, sheen: self.sheen }
    }
    /// Size of one print repeat in cm.
    pub fn tile_cm(&self) -> f32 {
        match self.print {
            Print::Muslin | Print::Solid => 4.0,
            Print::Gingham => 2.4,
            Print::Stripe => 3.0,
            Print::Twill => 1.2,
            Print::Slub => 6.0,
        }
    }
}

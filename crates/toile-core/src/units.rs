//! Display units. Everything is stored in centimetres; this module only formats and parses.
//! Imperial lengths are shown in inches rounded to the nearest 1/16", as fractions (12 3/8").

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}

pub const CM_PER_IN: f64 = 2.54;

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Inches as a mixed fraction to the nearest 1/16 (e.g. `12 3/8"`, `-1/16"`, `0"`).
pub fn fmt_inches(inches: f64) -> String {
    let sixteenths = (inches * 16.0).round() as i64;
    let neg = sixteenths < 0;
    let s = sixteenths.abs();
    let (whole, frac) = (s / 16, s % 16);
    let sign = if neg { "-" } else { "" };
    if frac == 0 {
        return format!("{sign}{whole}\"");
    }
    let g = gcd(frac, 16);
    let (n, d) = (frac / g, 16 / g);
    if whole == 0 {
        format!("{sign}{n}/{d}\"")
    } else {
        format!("{sign}{whole} {n}/{d}\"")
    }
}

impl Units {
    pub fn is_imperial(self) -> bool {
        self == Units::Imperial
    }
    pub fn label(self) -> &'static str {
        match self {
            Units::Metric => "cm",
            Units::Imperial => "in",
        }
    }
    /// A length given in cm, with its unit (`12.5 cm` or `4 15/16"`).
    pub fn len(self, cm: f64) -> String {
        match self {
            Units::Metric => format!("{cm:.1} cm"),
            Units::Imperial => fmt_inches(cm / CM_PER_IN),
        }
    }
    /// A signed length difference (`+1.5 cm`, `+5/8"`).
    pub fn delta(self, cm: f64) -> String {
        let s = self.len(cm);
        if cm >= 0.0 && !s.starts_with('-') {
            format!("+{s}")
        } else {
            s
        }
    }
    /// Bare number in the display unit without suffix (for compact tables).
    pub fn num(self, cm: f64) -> String {
        match self {
            Units::Metric => format!("{cm:.1}"),
            Units::Imperial => fmt_inches(cm / CM_PER_IN).trim_end_matches('"').to_string(),
        }
    }
    pub fn area(self, cm2: f64) -> String {
        match self {
            Units::Metric => format!("{cm2:.0} cm²"),
            Units::Imperial => format!("{:.0} in²", cm2 / (CM_PER_IN * CM_PER_IN)),
        }
    }
    /// Parse user input in the display unit back to cm. Accepts `12`, `12.5`, `12 3/8`, `3/8`,
    /// with or without a trailing `"`, `in` or `cm`.
    pub fn parse(self, s: &str) -> Option<f64> {
        let t = s.trim().trim_end_matches('"').trim_end_matches("in").trim_end_matches("cm").trim();
        let v = parse_mixed(t)?;
        Some(match self {
            Units::Metric => v,
            Units::Imperial => v * CM_PER_IN,
        })
    }
    /// Snap step for dragging points (fine, with Shift = coarse), in cm.
    pub fn snap_steps(self) -> (f64, f64) {
        match self {
            Units::Metric => (0.1, 0.5),
            Units::Imperial => (CM_PER_IN / 16.0, CM_PER_IN / 4.0),
        }
    }
    /// Grid snap for drawing, in cm.
    pub fn draw_snap(self) -> f64 {
        match self {
            Units::Metric => 0.5,
            Units::Imperial => CM_PER_IN / 8.0,
        }
    }
    /// Table grid line spacings (fine, medium, major) in cm.
    pub fn grid(self) -> [f64; 3] {
        match self {
            Units::Metric => [1.0, 5.0, 10.0],
            Units::Imperial => [CM_PER_IN / 4.0, CM_PER_IN, CM_PER_IN * 6.0],
        }
    }
    /// Value of a grid label at `cm`.
    pub fn grid_label(self, cm: f64) -> String {
        match self {
            Units::Metric => format!("{cm:.0}"),
            Units::Imperial => format!("{:.0}\"", cm / CM_PER_IN),
        }
    }
    /// Spacing between grid labels (cm), given pixels per cm.
    pub fn label_step(self, px_per_cm: f64) -> f64 {
        match self {
            Units::Metric => {
                if 10.0 * px_per_cm >= 34.0 {
                    10.0
                } else {
                    50.0
                }
            }
            Units::Imperial => {
                if 6.0 * CM_PER_IN * px_per_cm >= 40.0 {
                    6.0 * CM_PER_IN
                } else {
                    24.0 * CM_PER_IN
                }
            }
        }
    }
}

fn parse_mixed(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.trim()),
        None => (false, t),
    };
    let mut total = 0.0;
    for part in t.split_whitespace() {
        total += match part.split_once('/') {
            Some((n, d)) => {
                let d: f64 = d.trim().parse().ok()?;
                if d == 0.0 {
                    return None;
                }
                n.trim().parse::<f64>().ok()? / d
            }
            None => part.parse::<f64>().ok()?,
        };
    }
    Some(if neg { -total } else { total })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions() {
        assert_eq!(fmt_inches(12.375), "12 3/8\"");
        assert_eq!(fmt_inches(0.0625), "1/16\"");
        assert_eq!(fmt_inches(3.0), "3\"");
        assert_eq!(fmt_inches(-0.5), "-1/2\"");
        assert_eq!(Units::Imperial.len(2.54 * 4.9375), "4 15/16\"");
        let back = Units::Imperial.parse("12 3/8\"").unwrap();
        assert!((back - 12.375 * 2.54).abs() < 1e-9);
        assert_eq!(Units::Metric.parse("12.5 cm"), Some(12.5));
        assert_eq!(Units::Imperial.delta(2.54 * 0.625), "+5/8\"");
    }
}

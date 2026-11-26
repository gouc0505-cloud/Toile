//! Pattern JSON import/export, SVG import and OBJ export.

use crate::body::{Body, Measurements};
use crate::geom::*;
use crate::json::Json;
use crate::pattern::*;
use crate::sim::Cloth;

// ---------------------------------------------------------------- JSON

pub fn pattern_to_json(pat: &Pattern, m: &Measurements) -> String {
    let v2 = |p: V2| Json::Arr(vec![Json::Num(p[0]), Json::Num(p[1])]);
    let pieces = pat
        .pieces
        .iter()
        .map(|p| {
            Json::Obj(vec![
                ("id".into(), Json::Num(p.id as f64)),
                ("name".into(), Json::Str(p.name.clone())),
                ("side".into(), Json::Str(p.side.label().into())),
                ("garment".into(), Json::Str(p.garment.clone())),
                ("corners".into(), Json::Arr(p.corners.iter().map(|&c| v2(c)).collect())),
                ("ctrls".into(), Json::Arr(p.ctrls.iter().map(|c| c.map_or(Json::Null, v2)).collect())),
                ("edgeNames".into(), Json::Arr(p.edge_names.iter().map(|s| Json::Str(s.clone())).collect())),
                ("layout".into(), v2(p.layout)),
                ("place".into(), v2(p.place)),
                ("wrap".into(), Json::Str(p.wrap.key().into())),
                ("sym".into(), Json::Arr(vec![Json::Bool(p.sym[0]), Json::Bool(p.sym[1])])),
                ("lift".into(), Json::Num(p.lift)),
                ("construction".into(), Json::Bool(p.construction)),
                ("twin".into(), p.twin.map_or(Json::Null, |(t, r)| Json::Arr(vec![Json::Num(t as f64), Json::Num(r as f64)]))),
                (
                    "holes".into(),
                    Json::Arr(
                        p.holes
                            .iter()
                            .map(|h| Json::Obj(vec![("corners".into(), Json::Arr(h.corners.iter().map(|&c| v2(c)).collect())), ("ctrls".into(), Json::Arr(h.ctrls.iter().map(|c| c.map_or(Json::Null, v2)).collect()))]))
                            .collect(),
                    ),
                ),
                (
                    "look".into(),
                    match p.look {
                        None => Json::Null,
                        Some(l) => Json::Obj(vec![
                            ("color".into(), Json::Arr(l.color.iter().map(|&c| Json::Num(c as f64)).collect())),
                            ("print".into(), Json::Str(l.print.label().into())),
                            ("sheen".into(), Json::Num(l.sheen as f64)),
                        ]),
                    },
                ),
            ])
        })
        .collect();
    let seams = pat
        .seams
        .iter()
        .map(|s| {
            Json::Obj(vec![
                ("id".into(), Json::Num(s.id as f64)),
                ("a".into(), Json::Arr(vec![Json::Num(s.a.0 as f64), Json::Num(s.a.1 as f64)])),
                ("b".into(), Json::Arr(vec![Json::Num(s.b.0 as f64), Json::Num(s.b.1 as f64)])),
            ])
        })
        .collect();
    let constraints = pat
        .constraints
        .iter()
        .map(|c| {
            let mut o = vec![
                ("id".into(), Json::Num(c.id as f64)),
                ("kind".into(), Json::Str(c.kind.label().into())),
                ("a".into(), Json::Arr(vec![Json::Num(c.a.0 as f64), Json::Num(c.a.1 as f64)])),
                ("b".into(), Json::Arr(vec![Json::Num(c.b.0 as f64), Json::Num(c.b.1 as f64)])),
                ("value".into(), c.value.map_or(Json::Null, Json::Num)),
            ];
            if let Some(e) = pat.expr_of(c.id) {
                o.push(("formula".into(), Json::Str(e.expr.clone())));
                if e.stretch {
                    o.push(("stretch".into(), Json::Bool(true)));
                }
            }
            Json::Obj(o)
        })
        .collect();
    let lines = pat
        .lines
        .iter()
        .map(|l| {
            let end = |a: &crate::pattern::Anchor| match a {
                crate::pattern::Anchor::Vertex(p, c) => Json::Obj(vec![
                    ("piece".into(), Json::Num(*p as f64)),
                    ("corner".into(), Json::Num(*c as f64)),
                    ("at".into(), pat.point_pos((*p, *c)).map_or(Json::Null, v2)),
                ]),
                crate::pattern::Anchor::Free(q) => Json::Obj(vec![("at".into(), v2(*q))]),
            };
            {
                let mut o = vec![("id".into(), Json::Num(l.id as f64)), ("a".into(), end(&l.ends[0])), ("b".into(), end(&l.ends[1]))];
                if let Some(bd) = l.bend {
                    o.push(("bend".into(), v2(bd)));
                }
                Json::Obj(o)
            }
        })
        .collect();
    let body = Json::Obj(vec![
        ("height".into(), Json::Num(m.height)),
        ("bust".into(), Json::Num(m.bust)),
        ("waist".into(), Json::Num(m.waist)),
        ("hip".into(), Json::Num(m.hip)),
        ("shoulder".into(), Json::Num(m.shoulder)),
        ("armAngle".into(), Json::Num(m.arm_angle)),
        ("elbowBend".into(), Json::Num(m.elbow_bend)),
        ("legSpread".into(), Json::Num(m.leg_spread)),
        ("stride".into(), Json::Num(m.stride)),
    ]);
    let pr = &pat.print;
    let print = Json::Obj(vec![
        ("paper".into(), Json::Str(pr.page.paper.label().into())),
        ("landscape".into(), Json::Bool(pr.page.landscape)),
        ("marginMm".into(), Json::Num(pr.page.margin_mm)),
        ("allowanceCm".into(), Json::Num(pr.allowance_cm)),
        (
            "items".into(),
            Json::Arr(
                pr.items
                    .iter()
                    .map(|(id, it)| Json::Obj(vec![("id".into(), Json::Num(*id as f64)), ("pos".into(), v2(it.pos)), ("rotDeg".into(), Json::Num(it.rot))]))
                    .collect(),
            ),
        ),
        ("hidden".into(), Json::Arr(pr.hidden.iter().map(|id| Json::Num(*id as f64)).collect())),
    ]);
    Json::Obj(vec![
        ("format".into(), Json::Str("toile-pattern".into())),
        ("version".into(), Json::Num(1.0)),
        // back pieces are stored as they lie on the table, seen from outside (from behind)
        ("backs".into(), Json::Str("outside".into())),
        ("units".into(), Json::Str("cm".into())),
        ("body".into(), body),
        ("pieces".into(), Json::Arr(pieces)),
        ("seams".into(), Json::Arr(seams)),
        ("constraints".into(), Json::Arr(constraints)),
        ("lines".into(), Json::Arr(lines)),
        (
            "variables".into(),
            Json::Arr(
                pat.vars
                    .iter()
                    .map(|v| {
                        Json::Obj(vec![
                            ("name".into(), Json::Str(v.name.clone())),
                            ("label".into(), Json::Str(v.label.clone())),
                            ("group".into(), v.group.clone().map_or(Json::Null, Json::Str)),
                            ("value".into(), Json::Num(v.value)),
                            ("min".into(), Json::Num(v.min)),
                            ("max".into(), Json::Num(v.max)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("print".into(), print),
    ])
    .to_string_pretty()
}

/// Everything in a Toile project file (`.toile`): the pattern (with its print layout,
/// constraints and construction lines), the body and pose, the fabric, the simulation mesh
/// spacing and the display units.
pub struct Project {
    pub pattern: Pattern,
    pub body: Option<Measurements>,
    pub fabric: Option<crate::fabric::Fabric>,
    pub spacing: Option<f64>,
    pub units: Option<crate::units::Units>,
    /// Reference pictures on the table (bottom one first).
    pub references: Vec<crate::refimage::RefImage>,
}

pub fn project_to_json(pat: &Pattern, m: &Measurements, fabric: &crate::fabric::Fabric, spacing: f64, units: crate::units::Units, references: &[crate::refimage::RefImage]) -> String {
    let mut v = Json::parse(&pattern_to_json(pat, m)).expect("own output parses");
    let f = fabric;
    let proj = Json::Obj(vec![
        ("spacing".into(), Json::Num(spacing)),
        ("units".into(), Json::Str(units.label().into())),
        (
            "fabric".into(),
            Json::Obj(vec![
                ("label".into(), Json::Str(f.label.clone())),
                ("weight".into(), Json::Num(f.weight)),
                ("stretch".into(), Json::Num(f.stretch)),
                ("bend".into(), Json::Num(f.bend)),
                ("friction".into(), Json::Num(f.friction)),
                ("color".into(), Json::Arr(f.color.iter().map(|&c| Json::Num(c as f64)).collect())),
                ("print".into(), Json::Str(f.print.label().into())),
                ("sheen".into(), Json::Num(f.sheen as f64)),
            ]),
        ),
    ]);
    if let Json::Obj(fields) = &mut v {
        for (k, val) in fields.iter_mut() {
            if k == "format" {
                *val = Json::Str("toile-project".into());
            }
        }
        fields.push(("project".into(), proj));
        if !references.is_empty() {
            fields.push(("references".into(), Json::Arr(references.iter().map(|r| r.to_json()).collect())));
        }
    }
    v.to_string_pretty()
}

/// Read a project file. Plain pattern JSON (older saves, the web version) also loads: the
/// project-only parts are then `None`.
pub fn project_from_json(text: &str) -> Result<Project, String> {
    let (pattern, body) = pattern_from_json(text)?;
    let v = Json::parse(text)?;
    let pr = v.get("project");
    let fabric = pr.and_then(|p| p.get("fabric")).map(|f| {
        let mut fab = crate::fabric::presets()[0].clone();
        let g = |k: &str| f.get(k).and_then(|x| x.as_f64());
        if let Some(l) = f.get("label").and_then(|x| x.as_str()) {
            fab.label = l.to_string();
        }
        fab.weight = g("weight").unwrap_or(fab.weight);
        fab.stretch = g("stretch").unwrap_or(fab.stretch);
        fab.bend = g("bend").unwrap_or(fab.bend);
        fab.friction = g("friction").unwrap_or(fab.friction);
        fab.sheen = g("sheen").map(|x| x as f32).unwrap_or(fab.sheen);
        if let Some(c) = f.get("color").and_then(|x| x.as_arr()) {
            let c: Vec<f64> = c.iter().filter_map(|x| x.as_f64()).collect();
            if c.len() == 3 {
                fab.color = [c[0] as u8, c[1] as u8, c[2] as u8];
            }
        }
        if let Some(p) = f.get("print").and_then(|x| x.as_str()).and_then(crate::fabric::Print::from_label) {
            fab.print = p;
        }
        fab
    });
    let spacing = pr.and_then(|p| p.get("spacing")).and_then(|x| x.as_f64());
    let units = pr.and_then(|p| p.get("units")).and_then(|x| x.as_str()).map(|u| if u == "in" { crate::units::Units::Imperial } else { crate::units::Units::Metric });
    // one picture (`reference`, earlier saves) or several
    let mut references: Vec<crate::refimage::RefImage> = v.get("references").and_then(|a| a.as_arr()).unwrap_or(&[]).iter().filter_map(crate::refimage::RefImage::from_json).collect();
    references.extend(v.get("reference").and_then(crate::refimage::RefImage::from_json));
    Ok(Project { pattern, body, fabric, spacing, units, references })
}

/// Parse a Toile pattern JSON (also accepts files saved by the web version).
pub fn pattern_from_json(text: &str) -> Result<(Pattern, Option<Measurements>), String> {
    let v = Json::parse(text)?;
    let arr = v.get("pieces").and_then(|p| p.as_arr()).ok_or("That JSON has no \"pieces\" list.")?;
    let mut pat = Pattern::default();
    for (i, p) in arr.iter().enumerate() {
        let corners: Vec<V2> = p.get("corners").and_then(|c| c.as_arr()).ok_or("A piece has no corners.")?.iter().filter_map(|c| c.v2()).collect();
        let ctrls: Vec<Option<V2>> = p.get("ctrls").and_then(|c| c.as_arr()).map(|a| a.iter().map(|c| c.v2()).collect()).unwrap_or_default();
        if corners.len() < 3 || ctrls.len() != corners.len() {
            return Err("Each piece needs at least 3 corners and one ctrl entry per corner.".into());
        }
        let id = p.get("id").and_then(|x| x.as_f64()).map(|x| x as u32).unwrap_or(10_000 + i as u32);
        let mut piece = Piece::new(
            id,
            p.get("name").and_then(|x| x.as_str()).unwrap_or("Piece"),
            p.get("garment").and_then(|x| x.as_str()).unwrap_or("import"),
            if p.get("side").and_then(|x| x.as_str()) == Some("back") { Side::Back } else { Side::Front },
            corners,
            ctrls,
        );
        if let Some(names) = p.get("edgeNames").and_then(|x| x.as_arr()) {
            if names.len() == piece.n() {
                piece.edge_names = names.iter().map(|s| s.as_str().unwrap_or("Edge").to_string()).collect();
            }
        }
        piece.layout = p.get("layout").and_then(|x| x.v2()).unwrap_or([0.0, 0.0]);
        piece.place = p.get("place").and_then(|x| x.v2()).unwrap_or([0.0, 0.0]);
        piece.wrap = crate::pattern::Wrap::from_key(p.get("wrap").and_then(|x| x.as_str()).unwrap_or("torso"));
        piece.construction = matches!(p.get("construction"), Some(Json::Bool(true)));
        for h in p.get("holes").and_then(|x| x.as_arr()).unwrap_or(&[]) {
            let corners: Vec<V2> = h.get("corners").and_then(|c| c.as_arr()).map(|a| a.iter().filter_map(|c| c.v2()).collect()).unwrap_or_default();
            let ctrls: Vec<Option<V2>> = h.get("ctrls").and_then(|c| c.as_arr()).map(|a| a.iter().map(|c| c.v2()).collect()).unwrap_or_default();
            if corners.len() >= 3 && ctrls.len() == corners.len() {
                piece.holes.push(crate::pattern::Hole { corners, ctrls });
            }
        }
        piece.sym = match p.get("sym").and_then(|x| x.as_arr()) {
            Some(a) if a.len() == 2 => [matches!(a[0], Json::Bool(true)), matches!(a[1], Json::Bool(true))],
            // older files: pieces that are symmetric keep it
            _ => [piece.symmetry_axis().is_some(), false],
        };
        piece.lift = p.get("lift").and_then(|x| x.as_f64()).unwrap_or(0.0);
        piece.twin = p.get("twin").and_then(|x| x.v2()).map(|v| (v[0] as u32, v[1] as usize));
        if let Some(l) = p.get("look").filter(|l| !matches!(l, Json::Null)) {
            let col: Vec<f64> = l.get("color").and_then(|c| c.as_arr()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
            if col.len() == 3 {
                piece.look = Some(crate::fabric::Look {
                    color: [col[0] as u8, col[1] as u8, col[2] as u8],
                    print: l.get("print").and_then(|x| x.as_str()).and_then(crate::fabric::Print::from_label).unwrap_or(crate::fabric::Print::Solid),
                    sheen: l.get("sheen").and_then(|x| x.as_f64()).unwrap_or(0.1) as f32,
                });
            }
        }
        pat.pieces.push(piece);
    }
    for s in v.get("seams").and_then(|s| s.as_arr()).unwrap_or(&[]) {
        let pair = |k: &str| -> Option<(u32, usize)> {
            let a = s.get(k)?.as_arr()?;
            Some((a.first()?.as_f64()? as u32, a.get(1)?.as_f64()? as usize))
        };
        if let (Some(a), Some(b)) = (pair("a"), pair("b")) {
            let ok = |e: (u32, usize)| pat.piece(e.0).map_or(false, |p| e.1 < p.n());
            if ok(a) && ok(b) {
                let id = s.get("id").and_then(|x| x.as_f64()).unwrap_or(0.0) as u32;
                pat.seams.push(Seam { id, a, b });
            }
        }
    }
    for l in v.get("lines").and_then(|s| s.as_arr()).unwrap_or(&[]) {
        let end = |k: &str| -> Option<crate::pattern::Anchor> {
            let e = l.get(k)?;
            match (e.get("piece").and_then(|x| x.as_f64()), e.get("corner").and_then(|x| x.as_f64()), e.get("at").and_then(|x| x.v2())) {
                (Some(p), Some(c), _) if pat.piece(p as u32).map_or(false, |q| (c as usize) < q.n()) => Some(crate::pattern::Anchor::Vertex(p as u32, c as usize)),
                (_, _, Some(q)) => Some(crate::pattern::Anchor::Free(q)),
                _ => None,
            }
        };
        if let (Some(a), Some(b)) = (end("a"), end("b")) {
            let id = l.get("id").and_then(|x| x.as_f64()).map(|x| x as u32).unwrap_or(0);
            pat.lines.push(crate::pattern::ConstructionLine { id, ends: [a, b], bend: l.get("bend").and_then(|x| x.v2()) });
        }
    }
    for i in 0..pat.lines.len() {
        if pat.lines[i].id == 0 {
            pat.bump_ids();
            pat.lines[i].id = pat.new_id();
        }
    }
    for c in v.get("constraints").and_then(|s| s.as_arr()).unwrap_or(&[]) {
        let pair = |k: &str| -> Option<(u32, usize)> {
            let a = c.get(k)?.as_arr()?;
            Some((a.first()?.as_f64()? as u32, a.get(1)?.as_f64()? as usize))
        };
        let Some(kind) = c.get("kind").and_then(|x| x.as_str()).and_then(crate::pattern::ConstraintKind::from_label) else { continue };
        if let (Some(a), Some(b)) = (pair("a"), pair("b")) {
            // a midpoint reference names its edge
            let ok = |e: (u32, usize)| {
                let i = if crate::pattern::is_mid(e) { e.1 - crate::pattern::MID } else { e.1 };
                pat.piece(e.0).map_or(false, |p| i < p.n()) || (pat.is_line(e.0) && i < 2)
            };
            if ok(a) && ok(b) {
                let mut id = c.get("id").and_then(|x| x.as_f64()).unwrap_or(0.0) as u32;
                let value = c.get("value").and_then(|x| x.as_f64());
                if let Some(f) = c.get("formula").and_then(|x| x.as_str()) {
                    if id == 0 {
                        pat.bump_ids();
                        id = pat.new_id();
                    }
                    let stretch = matches!(c.get("stretch"), Some(Json::Bool(true)));
                    pat.exprs.push(crate::pattern::DimExpr { id, expr: f.to_string(), stretch });
                }
                pat.constraints.push(crate::pattern::Constraint { id, kind, a, b, value });
            }
        }
    }
    for x in v.get("variables").and_then(|s| s.as_arr()).unwrap_or(&[]) {
        let (Some(name), Some(value)) = (x.get("name").and_then(|n| n.as_str()), x.get("value").and_then(|n| n.as_f64())) else { continue };
        if !crate::expr::valid_name(name) || pat.vars.iter().any(|v| v.name == name) {
            continue;
        }
        let num = |k: &str, d: f64| x.get(k).and_then(|n| n.as_f64()).unwrap_or(d);
        pat.vars.push(crate::pattern::Variable {
            name: name.to_string(),
            label: x.get("label").and_then(|n| n.as_str()).unwrap_or(name).to_string(),
            group: x.get("group").and_then(|n| n.as_str()).map(String::from),
            value,
            min: num("min", 0.0).min(value),
            max: num("max", value * 2.0).max(value),
        });
    }
    if let Some(pr) = v.get("print") {
        let lay = &mut pat.print;
        if let Some(p) = pr.get("paper").and_then(|x| x.as_str()) {
            lay.page.paper = crate::print::Paper::from_label(p);
        }
        lay.page.landscape = matches!(pr.get("landscape"), Some(Json::Bool(true)));
        lay.page.margin_mm = pr.get("marginMm").and_then(|x| x.as_f64()).unwrap_or(10.0);
        lay.allowance_cm = pr.get("allowanceCm").and_then(|x| x.as_f64()).unwrap_or(1.0);
        for it in pr.get("items").and_then(|x| x.as_arr()).unwrap_or(&[]) {
            if let (Some(id), Some(pos)) = (it.get("id").and_then(|x| x.as_f64()), it.get("pos").and_then(|x| x.v2())) {
                // rotDeg (degrees); older files stored quarter turns as rot
                let rot = match it.get("rotDeg").and_then(|x| x.as_f64()) {
                    Some(d) => crate::print::norm_deg(d),
                    None => (it.get("rot").and_then(|x| x.as_f64()).unwrap_or(0.0).round() as i64).rem_euclid(4) as f64 * 90.0,
                };
                lay.items.insert(id as u32, crate::print::PrintItem { pos, rot });
            }
        }
        for h in pr.get("hidden").and_then(|x| x.as_arr()).unwrap_or(&[]) {
            if let Some(id) = h.as_f64() {
                lay.hidden.insert(id as u32);
            }
        }
    }
    pat.bump_ids();
    for i in 0..pat.seams.len() {
        if pat.seams[i].id == 0 {
            pat.seams[i].id = pat.new_id();
        }
    }
    for i in 0..pat.constraints.len() {
        if pat.constraints[i].id == 0 {
            pat.constraints[i].id = pat.new_id();
        }
    }
    let body = v.get("body").map(|b| {
        let g = |k: &str, d: f64| b.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
        let d = Measurements::default();
        Measurements {
            height: g("height", d.height),
            bust: g("bust", d.bust),
            waist: g("waist", d.waist),
            hip: g("hip", d.hip),
            shoulder: g("shoulder", d.shoulder),
            arm_angle: g("armAngle", d.arm_angle),
            elbow_bend: g("elbowBend", 0.0),
            leg_spread: g("legSpread", 0.0),
            stride: g("stride", 0.0),
            arm_swing: 0.0,
            knee_l: 0.0,
            knee_r: 0.0,
            lean: 0.0,
            sit: 0.0,
        }
    });
    let mut pat = pat;
    pat.check_twins();
    // older files (and the web version) drew back pieces as seen from the front
    if v.get("backs").and_then(|x| x.as_str()) != Some("outside") {
        pat.backs_to_outside_view();
    }
    Ok((pat, body))
}

// ---------------------------------------------------------------- SVG

type M = [f64; 6]; // a b c d e f
fn mmul(m: M, n: M) -> M {
    [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]]
}
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
fn apply(m: M, p: V2) -> V2 {
    [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
}

fn numbers(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'-' || c == b'+' || c == b'.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut dot = c == b'.';
            while i < b.len() {
                let d = b[i];
                if d.is_ascii_digit() {
                    i += 1;
                } else if d == b'.' && !dot {
                    dot = true;
                    i += 1;
                } else if (d == b'e' || d == b'E') && i + 1 < b.len() {
                    i += 1;
                    if b[i] == b'-' || b[i] == b'+' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if let Ok(v) = s[start..i].parse() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_transform(s: &str) -> M {
    let mut m = ID;
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else { break };
        let args = numbers(&rest[open + 1..open + close]);
        let t = match (name, args.as_slice()) {
            ("matrix", [a, b, c, d, e, f, ..]) => [*a, *b, *c, *d, *e, *f],
            ("translate", [x]) => [1.0, 0.0, 0.0, 1.0, *x, 0.0],
            ("translate", [x, y, ..]) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            ("scale", [s]) => [*s, 0.0, 0.0, *s, 0.0, 0.0],
            ("scale", [x, y, ..]) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            ("rotate", [a, rest @ ..]) => {
                let (s, c) = a.to_radians().sin_cos();
                let r = [c, s, -s, c, 0.0, 0.0];
                if let [cx, cy, ..] = rest {
                    mmul(mmul([1.0, 0.0, 0.0, 1.0, *cx, *cy], r), [1.0, 0.0, 0.0, 1.0, -cx, -cy])
                } else {
                    r
                }
            }
            ("skewX", [a, ..]) => [1.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", [a, ..]) => [1.0, a.to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => ID,
        };
        m = mmul(m, t);
        rest = &rest[open + close + 1..];
    }
    m
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let mut search = 0;
    while let Some(i) = tag[search..].find(key) {
        let i = search + i;
        let before_ok = i == 0 || tag.as_bytes()[i - 1].is_ascii_whitespace();
        let after = tag[i + key.len()..].trim_start();
        if before_ok && after.starts_with('=') {
            let v = after[1..].trim_start();
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let end = v[1..].find(q)?;
                return Some(v[1..1 + end].to_string());
            }
        }
        search = i + key.len();
    }
    None
}

/// Flatten an SVG path `d` into closed/open subpaths of points.
pub fn path_points(d: &str) -> Vec<Vec<V2>> {
    let mut subs: Vec<Vec<V2>> = Vec::new();
    let mut cur: Vec<V2> = Vec::new();
    let mut p = [0.0, 0.0];
    let mut start = [0.0, 0.0];
    let mut last_ctrl: Option<V2> = None;
    let mut last_cmd = b' ';
    // tokenise into (command, args)
    let bytes = d.as_bytes();
    let mut cmds: Vec<(u8, Vec<f64>)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphabetic() && c != b'e' && c != b'E' {
            let s = i + 1;
            let mut j = s;
            while j < bytes.len() && !(bytes[j].is_ascii_alphabetic() && bytes[j] != b'e' && bytes[j] != b'E') {
                j += 1;
            }
            cmds.push((c, arc_aware_numbers(&d[s..j], c)));
            i = j;
        } else {
            i += 1;
        }
    }
    let seg = 20;
    for (c, args) in cmds {
        let rel = c.is_ascii_lowercase();
        let up = c.to_ascii_uppercase();
        let off = |p: V2, rel: bool| if rel { p } else { [0.0, 0.0] };
        let arity = match up {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'C' => 6,
            b'S' | b'Q' => 4,
            b'A' => 7,
            _ => 0,
        };
        if up == b'Z' {
            if !cur.is_empty() {
                subs.push(std::mem::take(&mut cur));
            }
            p = start;
            last_ctrl = None;
            last_cmd = b'Z';
            continue;
        }
        if arity == 0 {
            continue;
        }
        let mut k = 0;
        let mut first = true;
        while k + arity <= args.len() {
            let a = &args[k..k + arity];
            let o = off(p, rel);
            let mut cmd = up;
            if up == b'M' && !first {
                cmd = b'L';
            }
            if cur.is_empty() && cmd != b'M' {
                cur.push(p);
            }
            match cmd {
                b'M' => {
                    if cur.len() > 1 {
                        subs.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                    p = [a[0] + o[0], a[1] + o[1]];
                    start = p;
                    cur.push(p);
                    last_ctrl = None;
                }
                b'L' => {
                    p = [a[0] + o[0], a[1] + o[1]];
                    cur.push(p);
                    last_ctrl = None;
                }
                b'H' => {
                    p = [a[0] + if rel { p[0] } else { 0.0 }, p[1]];
                    cur.push(p);
                    last_ctrl = None;
                }
                b'V' => {
                    p = [p[0], a[0] + if rel { p[1] } else { 0.0 }];
                    cur.push(p);
                    last_ctrl = None;
                }
                b'C' | b'S' => {
                    let (c1, c2, e) = if cmd == b'C' {
                        ([a[0] + o[0], a[1] + o[1]], [a[2] + o[0], a[3] + o[1]], [a[4] + o[0], a[5] + o[1]])
                    } else {
                        let r = match last_ctrl {
                            Some(lc) if matches!(last_cmd, b'C' | b'S') => [2.0 * p[0] - lc[0], 2.0 * p[1] - lc[1]],
                            _ => p,
                        };
                        (r, [a[0] + o[0], a[1] + o[1]], [a[2] + o[0], a[3] + o[1]])
                    };
                    for s in 1..=seg {
                        let t = s as f64 / seg as f64;
                        let u = 1.0 - t;
                        cur.push([
                            u * u * u * p[0] + 3.0 * u * u * t * c1[0] + 3.0 * u * t * t * c2[0] + t * t * t * e[0],
                            u * u * u * p[1] + 3.0 * u * u * t * c1[1] + 3.0 * u * t * t * c2[1] + t * t * t * e[1],
                        ]);
                    }
                    last_ctrl = Some(c2);
                    p = e;
                }
                b'Q' | b'T' => {
                    let (c1, e) = if cmd == b'Q' {
                        ([a[0] + o[0], a[1] + o[1]], [a[2] + o[0], a[3] + o[1]])
                    } else {
                        let r = match last_ctrl {
                            Some(lc) if matches!(last_cmd, b'Q' | b'T') => [2.0 * p[0] - lc[0], 2.0 * p[1] - lc[1]],
                            _ => p,
                        };
                        (r, [a[0] + o[0], a[1] + o[1]])
                    };
                    for s in 1..=seg {
                        cur.push(quad(p, c1, e, s as f64 / seg as f64));
                    }
                    last_ctrl = Some(c1);
                    p = e;
                }
                b'A' => {
                    let e = [a[5] + o[0], a[6] + o[1]];
                    cur.extend(arc_points(p, a[0], a[1], a[2], a[3] != 0.0, a[4] != 0.0, e, seg * 2));
                    p = e;
                    last_ctrl = None;
                }
                _ => {}
            }
            last_cmd = cmd;
            first = false;
            k += arity;
        }
    }
    if cur.len() > 1 {
        subs.push(cur);
    }
    subs
}

/// Arc flags may be written without separators ("a5 5 0 011 10 10"); split them out.
fn arc_aware_numbers(s: &str, cmd: u8) -> Vec<f64> {
    if cmd != b'a' && cmd != b'A' {
        return numbers(s);
    }
    let mut out = Vec::new();
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch == ',' || ch.is_whitespace() {
            if !cur.is_empty() {
                toks.push(std::mem::take(&mut cur));
            }
        } else if ch == '-' && !cur.is_empty() && !cur.ends_with('e') && !cur.ends_with('E') {
            toks.push(std::mem::take(&mut cur));
            cur.push(ch);
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    let mut idx = 0;
    for t in toks {
        let mut t = t.as_str();
        loop {
            let slot = idx % 7;
            if (slot == 3 || slot == 4) && t.len() > 1 && (t.starts_with('0') || t.starts_with('1')) {
                out.push(if t.starts_with('1') { 1.0 } else { 0.0 });
                t = &t[1..];
                idx += 1;
                continue;
            }
            if let Ok(v) = t.parse::<f64>() {
                out.push(v);
                idx += 1;
            }
            break;
        }
    }
    out
}

fn arc_points(p0: V2, rx: f64, ry: f64, rot: f64, large: bool, sweep: bool, p1: V2, n: usize) -> Vec<V2> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-9 || ry < 1e-9 {
        return vec![p1];
    }
    let (s, c) = rot.to_radians().sin_cos();
    let dx = (p0[0] - p1[0]) / 2.0;
    let dy = (p0[1] - p1[1]) / 2.0;
    let x1 = c * dx + s * dy;
    let y1 = -s * dx + c * dy;
    let lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let cxp = co * rx * y1 / ry;
    let cyp = -co * ry * x1 / rx;
    let cx = c * cxp - s * cyp + (p0[0] + p1[0]) / 2.0;
    let cy = s * cxp + c * cyp + (p0[1] + p1[1]) / 2.0;
    let ang = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        a
    };
    let t1 = ang(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = ang((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !sweep && dt > 0.0 {
        dt -= std::f64::consts::TAU;
    } else if sweep && dt < 0.0 {
        dt += std::f64::consts::TAU;
    }
    (1..=n)
        .map(|k| {
            let t = t1 + dt * k as f64 / n as f64;
            let (st, ct) = t.sin_cos();
            [cx + c * rx * ct - s * ry * st, cy + s * rx * ct + c * ry * st]
        })
        .collect()
}

/// Turn a sampled closed outline into a pattern piece with detected corners and fitted curves.
pub fn piece_from_points(points: &[V2], id: u32, name: &str, top_y: f64) -> Option<Piece> {
    let mut p: Vec<V2> = Vec::new();
    for &q in points {
        if p.last().map_or(true, |l| dist(*l, q) > 0.05) {
            p.push(q);
        }
    }
    if p.len() > 2 && dist(p[0], *p.last().unwrap()) < 0.1 {
        p.pop();
    }
    // even spacing so corner detection behaves the same for every source
    let total: f64 = {
        let mut closed = p.clone();
        closed.push(p[0]);
        poly_len(&closed)
    };
    if p.len() < 3 || total < 12.0 {
        return None;
    }
    let mut closed = p.clone();
    closed.push(p[0]);
    let mut p = resample(&closed, 0.4);
    p.pop();
    if poly_area(&p) < 0.0 {
        p.reverse();
    }
    let n = p.len();
    if n < 6 {
        return None;
    }
    let m = 3;
    let ang: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b, c) = (p[(i + n - m) % n], p[i], p[(i + m) % n]);
            let u = [b[0] - a[0], b[1] - a[1]];
            let v = [c[0] - b[0], c[1] - b[1]];
            ((u[0] * v[0] + u[1] * v[1]) / ((u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-9))).clamp(-1.0, 1.0).acos()
        })
        .collect();
    let mut cs: Vec<usize> = Vec::new();
    for i in 0..n {
        if ang[i] < 0.85 {
            continue;
        }
        let is_max = (1..=m).all(|k| ang[(i + k) % n] <= ang[i] && ang[(i + n - k) % n] <= ang[i]);
        if is_max && !cs.iter().any(|&j| (j as isize - i as isize).unsigned_abs() <= m) {
            cs.push(i);
        }
    }
    if cs.len() < 3 {
        cs = vec![0, n / 4, n / 2, 3 * n / 4];
    }
    cs.sort_unstable();
    let mut corners = Vec::new();
    let mut ctrls = Vec::new();
    fn add_edge(seg: &[V2], depth: usize, corners: &mut Vec<V2>, ctrls: &mut Vec<Option<V2>>) {
        let (a, b) = (seg[0], *seg.last().unwrap());
        let (mut md, mut mi) = (0.0, 0);
        for (k, q) in seg.iter().enumerate().skip(1).take(seg.len().saturating_sub(2)) {
            let d = seg_dist(*q, a, b);
            if d > md {
                md = d;
                mi = k;
            }
        }
        if md < 0.25 || seg.len() < 4 {
            corners.push(a);
            ctrls.push(None);
            return;
        }
        let mid = seg[(seg.len() - 1) / 2];
        let c = [2.0 * mid[0] - (a[0] + b[0]) / 2.0, 2.0 * mid[1] - (a[1] + b[1]) / 2.0];
        let mut err: f64 = 0.0;
        for (k, q) in seg.iter().enumerate().step_by(2) {
            let t = k as f64 / (seg.len() - 1) as f64;
            err = err.max(dist(quad(a, c, b, t), *q));
        }
        if err > 0.6 && depth < 4 && mi > 1 && mi + 2 < seg.len() {
            add_edge(&seg[..=mi], depth + 1, corners, ctrls);
            add_edge(&seg[mi..], depth + 1, corners, ctrls);
            return;
        }
        corners.push(a);
        ctrls.push(Some(c));
    }
    for k in 0..cs.len() {
        let (i0, i1) = (cs[k], cs[(k + 1) % cs.len()]);
        let mut seg = Vec::new();
        let mut i = i0;
        loop {
            seg.push(p[i]);
            if i == i1 && seg.len() > 1 {
                break;
            }
            i = (i + 1) % n;
        }
        add_edge(&seg, 0, &mut corners, &mut ctrls);
    }
    let bb = bbox(&corners);
    let cx = (bb[0] + bb[2]) / 2.0;
    let dy = top_y - bb[3];
    let side = if name.to_lowercase().contains("back") { Side::Back } else { Side::Front };
    Some(Piece::new(
        id,
        name,
        "import",
        side,
        corners.iter().map(|c| [c[0] - cx, c[1] + dy]).collect(),
        ctrls.iter().map(|c| c.map(|c| [c[0] - cx, c[1] + dy])).collect(),
    ))
}

/// Import closed outlines from SVG text as pieces (ids taken from `pat`, not yet added to it).
/// Pieces are placed with their top at shoulder height; sides alternate front/back unless the
/// element id says otherwise.
pub fn import_svg(text: &str, pat: &mut Pattern, body: &Body) -> Result<Vec<Piece>, String> {
    let svg_start = text.find("<svg").ok_or("That file is not a readable SVG.")?;
    let svg_tag_end = text[svg_start..].find('>').ok_or("That file is not a readable SVG.")? + svg_start;
    let svg_tag = &text[svg_start..svg_tag_end];
    let vb = attr(svg_tag, "viewBox").map(|v| numbers(&v)).unwrap_or_default();
    let unit_cm = |u: &str| match u {
        "mm" => 0.1,
        "cm" => 1.0,
        "in" => 2.54,
        "pt" => 2.54 / 72.0,
        _ => 2.54 / 96.0,
    };
    let k = match attr(svg_tag, "width") {
        Some(w) => {
            let num: String = w.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let unit: String = w.chars().skip_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().trim().to_string();
            let wv: f64 = num.parse().unwrap_or(0.0);
            if vb.len() == 4 && vb[2] > 0.0 && wv > 0.0 { wv * unit_cm(&unit) / vb[2] } else { unit_cm(&unit) }
        }
        None => 2.54 / 96.0,
    };
    let top_y = (body.y.shoulder + 2.0).round();
    let mut stack: Vec<M> = vec![ID];
    let mut out = Vec::new();
    let mut idx = 0;
    let mut pos = svg_tag_end;
    while let Some(lt) = text[pos..].find('<') {
        let s = pos + lt;
        let Some(gt) = text[s..].find('>') else { break };
        let tag = &text[s + 1..s + gt];
        pos = s + gt + 1;
        if tag.starts_with('/') {
            if tag[1..].trim_start().starts_with('g') && stack.len() > 1 {
                stack.pop();
            }
            continue;
        }
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == ':').collect();
        let self_close = tag.trim_end().ends_with('/');
        let local = attr(tag, "transform").map(|t| parse_transform(&t)).unwrap_or(ID);
        let m = mmul(*stack.last().unwrap(), local);
        if name == "g" {
            if !self_close {
                stack.push(m);
            }
            continue;
        }
        let f = |k: &str| attr(tag, k).and_then(|v| numbers(&v).first().copied()).unwrap_or(0.0);
        let subpaths: Vec<Vec<V2>> = match name.as_str() {
            "path" => attr(tag, "d").map(|d| path_points(&d)).unwrap_or_default(),
            "polygon" | "polyline" => {
                let n = numbers(&attr(tag, "points").unwrap_or_default());
                vec![n.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]).collect()]
            }
            "rect" => {
                let (x, y, w, h) = (f("x"), f("y"), f("width"), f("height"));
                vec![vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]]
            }
            "circle" | "ellipse" => {
                let (cx, cy) = (f("cx"), f("cy"));
                let (rx, ry) = if name == "circle" { (f("r"), f("r")) } else { (f("rx"), f("ry")) };
                vec![(0..96).map(|i| {
                    let a = i as f64 / 96.0 * std::f64::consts::TAU;
                    [cx + rx * a.cos(), cy + ry * a.sin()]
                }).collect()]
            }
            _ => continue,
        };
        let label = attr(tag, "id").or_else(|| attr(tag, "inkscape:label")).map(|s| s.replace(['-', '_'], " "));
        for sp in subpaths {
            let pts: Vec<V2> = sp.iter().map(|&q| {
                let t = apply(m, q);
                [t[0] * k, -t[1] * k]
            }).collect();
            let nm = label.clone().unwrap_or_else(|| format!("Imported {}", idx + 1));
            let id = pat.new_id();
            if let Some(mut piece) = piece_from_points(&pts, id, &nm, top_y) {
                if !nm.to_lowercase().contains("front") && !nm.to_lowercase().contains("back") {
                    piece.side = if idx % 2 == 1 { Side::Back } else { Side::Front };
                }
                out.push(piece);
                idx += 1;
            }
        }
    }
    if out.is_empty() {
        return Err("No closed outlines longer than 12 cm were found in that SVG.".into());
    }
    Ok(out)
}

/// Lay imported pieces out to the right of what is already on the table.
pub fn place_imported(pat: &Pattern, pieces: &mut [Piece]) {
    let bb = pat.table_bbox();
    let mut x = bb.map_or(0.0, |b| b[2] + 10.0);
    let top = bb.map_or(150.0, |b| b[3]);
    for p in pieces.iter_mut() {
        let b = bbox(&p.outline(12));
        p.layout = [x - b[0], top - b[3]];
        x += b[2] - b[0] + 8.0;
    }
}

pub const SAMPLE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200mm" height="700mm" viewBox="0 0 1200 700">
<path id="Shell top front" d="M 175,20 Q 260,170 345,20 L 420,45 Q 432,160 522,205 L 532,640 L -12,640 L -2,205 Q 88,160 100,45 Z"/>
<path id="Shell top back" transform="translate(620,0)" d="M 175,20 Q 260,75 345,20 L 420,45 Q 432,160 522,205 L 532,640 L -12,640 L -2,205 Q 88,160 100,45 Z"/>
</svg>"#;

// ---------------------------------------------------------------- OBJ

/// Export the draped garment as Wavefront OBJ (positions, pattern UVs in cm, normals).
pub fn cloth_to_obj(cloth: &Cloth) -> String {
    use std::fmt::Write;
    let mut s = String::from("# Toile draped garment\n# units: cm, UVs: pattern coordinates in cm\n");
    let nrm = cloth.normals();
    for p in &cloth.pos {
        let _ = writeln!(s, "v {:.4} {:.4} {:.4}", p[0], p[1], p[2]);
    }
    for n in &nrm {
        let _ = writeln!(s, "vn {:.4} {:.4} {:.4}", n[0], n[1], n[2]);
    }
    let mut vt_base = 1;
    for rp in &cloth.topo.pieces {
        for uv in &rp.uv {
            let _ = writeln!(s, "vt {:.4} {:.4}", uv[0], uv[1]);
        }
        let _ = writeln!(s, "g piece_{}", rp.piece_id);
        for t in &rp.tris {
            let v = [rp.map[t[0] as usize] + 1, rp.map[t[1] as usize] + 1, rp.map[t[2] as usize] + 1];
            if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
                continue;
            }
            let vt = [t[0] as usize + vt_base, t[1] as usize + vt_base, t[2] as usize + vt_base];
            let _ = writeln!(s, "f {}/{}/{} {}/{}/{} {}/{}/{}", v[0], vt[0], v[0], v[1], vt[1], v[1], v[2], vt[2], v[2]);
        }
        vt_base += rp.uv.len();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_svg_imports_two_pieces() {
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        let ps = import_svg(SAMPLE_SVG, &mut pat, &body).unwrap();
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0].side, Side::Front);
        assert_eq!(ps[1].side, Side::Back);
        let bb = bbox(&ps[0].outline(12));
        assert!(((bb[2] - bb[0]) - 54.4).abs() < 1.0, "width {}", bb[2] - bb[0]);
        assert!(ps[0].n() >= 7 && ps[0].n() <= 10, "corners {}", ps[0].n());
    }
    #[test]
    fn tshirt_draft_and_wrap_roundtrip() {
        use crate::pattern::Wrap;
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::draft::Garment::Tshirt, &body, crate::draft::Garment::Tshirt.defaults(), false);
        assert_eq!(pat.pieces.len(), 6, "front, back, two sleeves, two neckband halves");
        let f = &pat.pieces[0];
        let sl = pat.pieces.iter().find(|p| p.wrap == Wrap::ArmR).expect("right sleeve");
        assert!(pat.pieces.iter().any(|p| p.wrap == Wrap::ArmL));
        // sleeve cap matches the armhole within a little ease
        let d = sl.edge_len(0) - f.edge_len(2);
        assert!(d > -0.5 && d < 1.5, "cap vs armhole {d}");
        assert!(f.symmetry_axis().is_some() && sl.symmetry_axis().is_some());
        // every seam pairs edges of similar length (neckband is cut 12% short on purpose)
        for s in &pat.seams {
            let (la, lb) = (pat.piece(s.a.0).unwrap().edge_len(s.a.1), pat.piece(s.b.0).unwrap().edge_len(s.b.1));
            assert!((la - lb).abs() / la.max(lb) < 0.2, "seam {:?}/{:?}: {la} vs {lb}", s.a, s.b);
        }
        let s = pattern_to_json(&pat, &body.m);
        let (p2, _) = pattern_from_json(&s).unwrap();
        assert_eq!(p2.pieces.iter().filter(|p| p.wrap != Wrap::Torso).count(), 2);
        assert_eq!(p2.pieces.iter().filter(|p| p.twin.is_some()).count(), 2, "sleeves stay paired");
        // it sews up and welds
        let mut c = crate::sim::Cloth::new(&p2, &body, &crate::fabric::presets()[0], 3.0);
        for _ in 0..240 {
            c.step(1.0 / 60.0);
        }
        assert!(c.welded, "seams closed");
        assert!(c.pos.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn jeans_draft_sews_on_the_legs() {
        use crate::pattern::Wrap;
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::draft::Garment::Jeans, &body, crate::draft::Garment::Jeans.defaults(), false);
        assert_eq!(pat.pieces.len(), 6, "four leg panels and two waistband halves");
        assert_eq!(pat.pieces.iter().filter(|p| p.wrap.is_leg()).count(), 4);
        assert_eq!(pat.pieces.iter().filter(|p| p.twin.is_some()).count(), 4, "left and right panels are mirrored pairs");
        assert!(pat.pieces.iter().any(|p| p.wrap == Wrap::LegL) && pat.pieces.iter().any(|p| p.wrap == Wrap::LegR));
        for s in &pat.seams {
            let (la, lb) = (pat.piece(s.a.0).unwrap().edge_len(s.a.1), pat.piece(s.b.0).unwrap().edge_len(s.b.1));
            assert!((la - lb).abs() / la.max(lb) < 0.15, "seam {:?}/{:?}: {la} vs {lb}", s.a, s.b);
        }
        let (p2, _) = pattern_from_json(&pattern_to_json(&pat, &body.m)).unwrap();
        assert_eq!(p2.pieces.iter().filter(|p| p.wrap.is_leg()).count(), 4);
        let mut c = crate::sim::Cloth::new(&p2, &body, &crate::fabric::presets()[5], 3.0);
        for _ in 0..300 {
            c.step(1.0 / 60.0);
        }
        assert!(c.welded, "seams closed");
        // it stays up: the waistband is still around the waist, not round the ankles
        let top = c.pos.iter().fold(f32::NEG_INFINITY, |m, p| m.max(p[1]));
        assert!(top as f64 > body.y.hip, "top at {top}");
    }

    #[test]
    fn json_roundtrip() {
        let body = Body::new(Measurements::default());
        let mut pat = Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::draft::Garment::Tee, &body, crate::draft::Garment::Tee.defaults(), false);
        pat.constraints.clear();
        pat.exprs.clear();
        pat.vars.clear();
        let s = pattern_to_json(&pat, &body.m);
        let (p2, m) = pattern_from_json(&s).unwrap();
        assert_eq!(p2.pieces.len(), 2);
        assert_eq!(p2.seams.len(), pat.seams.len());
        assert_eq!(m.unwrap().bust, body.m.bust);
        // print layout survives a save/load
        let mut pat3 = pat.clone();
        pat3.print.page.paper = crate::print::Paper::A4;
        pat3.print.arrange(&pat3.clone());
        let (p4, _) = pattern_from_json(&pattern_to_json(&pat3, &body.m)).unwrap();
        assert_eq!(p4.print.page.paper, crate::print::Paper::A4);
        assert_eq!(p4.print.items.len(), 2);
        // looks, constraints, hidden pieces and free rotation survive too
        let (f, bk) = (pat3.pieces[0].id, pat3.pieces[1].id);
        pat3.pieces[0].look = Some(crate::fabric::Look { color: [10, 20, 30], print: crate::fabric::Print::Gingham, sheen: 0.4 });
        pat3.add_constraint(crate::pattern::ConstraintKind::Equal, (f, 0), (bk, 0)).unwrap();
        pat3.print.hidden.insert(bk);
        pat3.print.items.get_mut(&f).unwrap().rot = 33.5;
        let (p5, _) = pattern_from_json(&pattern_to_json(&pat3, &body.m)).unwrap();
        assert_eq!(p5.pieces[0].look, pat3.pieces[0].look);
        assert_eq!(p5.pieces[1].look, None);
        assert_eq!(p5.constraints, pat3.constraints);
        assert!(p5.print.hidden.contains(&bk));
        assert!((p5.print.items[&f].rot - 33.5).abs() < 1e-9);
        // project files add lines, constraint values, fabric, spacing and units
        let l = pat3.add_line(crate::pattern::Anchor::Vertex(f, 1), crate::pattern::Anchor::Free([3.0, 4.0]));
        pat3.add_constraint_value(crate::pattern::ConstraintKind::Length, (l, 0), (l, 0), Some(9.0)).unwrap();
        let mut fab = crate::fabric::presets()[3].clone();
        fab.color = [1, 2, 3];
        let text = project_to_json(&pat3, &body.m, &fab, 1.9, crate::units::Units::Imperial, &[]);
        let pj = project_from_json(&text).unwrap();
        assert_eq!(pj.pattern.lines.len(), 1);
        assert_eq!(pj.pattern.lines[0].ends[0], pat3.lines[0].ends[0]);
        match (pj.pattern.lines[0].ends[1], pat3.lines[0].ends[1]) {
            (crate::pattern::Anchor::Free(x), crate::pattern::Anchor::Free(y)) => assert!((x[0] - y[0]).abs() < 1e-3 && (x[1] - y[1]).abs() < 1e-3),
            other => panic!("{other:?}"),
        }
        assert_eq!(pj.pattern.constraints, pat3.constraints);
        assert_eq!(pj.fabric.as_ref().map(|f| f.color), Some([1, 2, 3]));
        assert_eq!(pj.fabric.as_ref().map(|f| f.label.clone()), Some(fab.label.clone()));
        assert_eq!(pj.spacing, Some(1.9));
        assert_eq!(pj.units, Some(crate::units::Units::Imperial));
        assert!(text.contains("\"toile-project\""));
    }
    #[test]
    fn arcs_and_relative_commands() {
        let s = path_points("m10 10 h20 v20 a10 10 0 01-20 0z");
        assert_eq!(s.len(), 1);
        assert!(s[0].len() > 10);
    }

    #[test]
    fn variables_and_formulas_round_trip() {
        let b = crate::Body::new(crate::Measurements::default());
        let mut pat = crate::Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::Garment::Tshirt, &b, crate::Garment::Tshirt.defaults(), false);
        pat.vars.push(crate::pattern::Variable { name: "ease".into(), label: "ease".into(), group: None, value: 4.0, min: 0.0, max: 20.0 });
        let text = pattern_to_json(&pat, &b.m);
        let (back, _) = pattern_from_json(&text).unwrap();
        assert_eq!(back.vars, pat.vars);
        assert_eq!(back.exprs, pat.exprs);
        assert!(back.exprs.iter().any(|e| e.stretch && e.expr == "tshirt.length"));
    }

    #[test]
    fn older_files_turn_back_pieces_to_the_outside_view() {
        let b = crate::Body::new(crate::Measurements::default());
        let mut pat = crate::Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::Garment::Jeans, &b, crate::Garment::Jeans.defaults(), false);
        let text = pattern_to_json(&pat, &b.m);
        // as saved now: unchanged
        let (same, _) = pattern_from_json(&text).unwrap();
        for (p, q) in pat.pieces.iter().zip(&same.pieces) {
            assert_eq!(p.corners.len(), q.corners.len());
            assert!(p.corners.iter().zip(&q.corners).all(|(a, c)| (a[0] - c[0]).abs() < 1e-3 && (a[1] - c[1]).abs() < 1e-3));
        }
        // an old file: its back pieces come in mirrored, seams following their edges
        let old = text.replace("\"backs\": \"outside\",", "");
        assert_ne!(old, text);
        let (conv, _) = pattern_from_json(&old).unwrap();
        for (p, q) in pat.pieces.iter().zip(&conv.pieces) {
            if p.side == crate::Side::Back && p.wrap.is_leg() {
                let n = p.n();
                assert!((0..n).all(|k| (q.corners[k][0] + p.corners[(n - k) % n][0]).abs() < 1e-3), "{}", p.name);
            }
        }
        for (s, t) in pat.seams.iter().zip(&conv.seams) {
            let (pa, qa) = (pat.piece(s.a.0).unwrap(), conv.piece(t.a.0).unwrap());
            assert_eq!(pa.edge_names[s.a.1], qa.edge_names[t.a.1]);
        }
        assert!(conv.pieces.iter().filter(|p| p.twin.is_some()).count() == pat.pieces.iter().filter(|p| p.twin.is_some()).count());
    }

    #[test]
    fn duplicating_as_the_other_side_makes_a_mirrored_pair() {
        let mut pat = crate::Pattern::default();
        let id = pat.new_id();
        let p = crate::Piece::new(id, "Yoke front", "g", crate::Side::Front, vec![[0.0, 0.0], [10.0, 0.0], [14.0, 8.0], [0.0, 6.0]], vec![None; 4]);
        pat.pieces.push(p);
        let c = pat.duplicate_opposite(id).unwrap();
        let q = pat.piece(c).unwrap();
        assert_eq!(q.side, crate::Side::Back);
        assert_eq!(q.name, "Yoke back");
        assert!(q.twin.is_some() && pat.piece(id).unwrap().twin.is_some());
        // shape edits on one show on the other, mirrored
        pat.piece_mut(id).unwrap().corners[2] = [16.0, 9.0];
        assert!(pat.sync_twin_from(id));
        let q = pat.piece(c).unwrap();
        assert!(q.corners.iter().any(|k| (k[0] + 16.0).abs() < 1e-9 && (k[1] - 9.0).abs() < 1e-9));
    }

    #[test]
    fn construction_shapes_are_guides() {
        let b = crate::Body::new(crate::Measurements::default());
        let mut pat = crate::Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::Garment::Tshirt, &b, crate::Garment::Tshirt.defaults(), false);
        let n = pat.pieces.len();
        let id = pat.new_id();
        let mut g = crate::Piece::new(id, "Guide", "", crate::Side::Front, vec![[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]], vec![None; 4]);
        g.construction = true;
        g.layout = [200.0, 0.0];
        pat.pieces.push(g);
        // it saves and loads as a guide
        let (back, _) = pattern_from_json(&pattern_to_json(&pat, &b.m)).unwrap();
        assert!(back.piece(id).unwrap().construction);
        // it can't be sewn, isn't printed, isn't simulated
        assert!(pat.add_seam((id, 0), (pat.pieces[0].id, 0)).is_err());
        pat.print.arrange(&pat.clone());
        assert!(pat.print.item(id).is_none());
        let cl = crate::sim::Cloth::new(&pat, &b, &crate::fabric::presets()[1], 3.0);
        assert_eq!(cl.topo.pieces.len(), n);
    }

    #[test]
    fn holes_save_load_and_drape() {
        let b = crate::Body::new(crate::Measurements::default());
        let mut pat = crate::Pattern::default();
        crate::draft::apply_draft(&mut pat, crate::Garment::Tshirt, &b, crate::Garment::Tshirt.defaults(), false);
        let f = pat.pieces[0].clone();
        let bb = crate::geom::bbox(&f.outline(8));
        let c = [(bb[0] + bb[2]) / 2.0 + f.layout[0], (bb[1] + bb[3]) / 2.0 + f.layout[1]];
        // a hole wholly off the pieces is refused; one inside is cut
        assert!(pat.add_hole(crate::pattern::Hole::circle([-500.0, -500.0], 4.0)).is_err());
        let (pid, k) = pat.add_hole(crate::pattern::Hole::circle(c, 4.0)).unwrap();
        assert_eq!((pid, k), (f.id, 0));
        // one across the hem makes a notch
        let a0 = pat.piece(f.id).unwrap().area();
        let (pid2, k2) = pat.add_hole(crate::pattern::Hole::circle([c[0], bb[1] + f.layout[1]], 3.0)).unwrap();
        assert_eq!((pid2, k2), (f.id, 1));
        let a1 = pat.piece(f.id).unwrap().area();
        assert!(a1 < a0 && a0 - a1 < std::f64::consts::PI * 9.0 * 0.9, "{a0} {a1}");
        let (back, _) = pattern_from_json(&pattern_to_json(&pat, &b.m)).unwrap();
        assert_eq!(back.pieces[0].holes.len(), 2);
        assert!(back.pieces[0].holes[0].corners.iter().zip(&pat.pieces[0].holes[0].corners).all(|(a, c)| (a[0] - c[0]).abs() < 1e-3 && (a[1] - c[1]).abs() < 1e-3));
        let mut cl = crate::sim::Cloth::new(&pat, &b, &crate::fabric::presets()[1], 3.0);
        for _ in 0..200 {
            cl.step(1.0 / 60.0);
        }
        assert!(cl.welded && cl.pos.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}

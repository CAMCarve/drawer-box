//! The 3D model. The parts as cut: the outlines extruded down the material's thickness from its
//! top (Z 0, each part's inside face), the dados, the bottom's grooves (or rabbets) and the front's
//! holes cut to their depths. Then, with the drawer assembled, a copy of each part turned into its
//! place beside the layout, so a run shows whether the joints close: one `inspect.clearance` call
//! over the pairs says which overlap and which of those that should meet don't. Nothing here calls
//! SolidCraft: `steps` lists the commands.
//!
//! Assembled, X runs across the drawer's width, Y from its front to its back, Z up from its
//! bottom edge. A part on the sheet is (u along, v up, w down its thickness, 0 to −t) from its
//! lower-left corner `at`.

use crate::bottom::Fit;
use crate::drawer::{Part, Plan, Spec};
use crate::routing::{DADOS, GROOVES, HOLES};
use serde_json::{Value, json};

/// Every model feature's name starts with this, so a re-run removes it with the sketches.
pub const FEATURE: &str = "DB_Model";

/// A part's body: "DB Left side", "DB Front"…
pub fn body(p: &Part) -> String {
    format!("DB {}", p.name)
}

/// A part's assembled copy: "DB Assembled Left side"…
pub fn assembled(p: &Part) -> String {
    format!("DB Assembled {}", p.name)
}

/// The bodies the parts make, as drawn.
pub fn body_names(plan: &Plan) -> Vec<String> {
    plan.parts.iter().map(body).collect()
}

type M = [[f64; 4]; 3];

/// Part `p`'s place in the assembled drawer: the rotation from the sheet's (u, v, w) and where
/// its corner (u, v, w all 0) goes. Each part's inside face looks into the drawer; the left side's
/// front end is its near end on the sheet and the right side's its far end, as the grooves are cut.
fn placement(s: &Spec, p: &Part) -> ([[f64; 3]; 3], [f64; 3]) {
    let (w, d, t, sb) = (s.width, s.depth, s.thickness, s.joint.setback());
    // The front and back sit the dado setback in from the sides' ends, centred across.
    let fx = (w - p.length) / 2.0;
    match p.name {
        "Left side" => ([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [t, 0.0, 0.0]),
        "Right side" => ([[0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [w - t, d, 0.0]),
        "Front" => ([[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]], [fx + p.length, sb + t, 0.0]),
        "Back" => {
            // A slid-in bottom's back stands on it.
            let z0 = if s.bottom.fit == Fit::SlideIn { s.bottom.top(s.bottom_thickness) } else { 0.0 };
            ([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], [fx, d - sb - t, z0])
        }
        _ => {
            // The bottom lies flat, its top at its groove's top (the rabbet's, or for a slid-in
            // bottom, running from the front's groove, play/2 off its floor, to the back's outside).
            let fy = match s.bottom.fit {
                Fit::SlideIn => sb + t - s.bottom.depth + s.bottom.play / 2.0,
                _ => (d - p.width) / 2.0,
            };
            ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [fx, fy, s.bottom.top(s.bottom_thickness)])
        }
    }
}

/// The rigid move (3 × 4, row-major) that takes part `p`, where it lies on the sheet, to its place
/// in the drawer assembled at `at`.
pub fn assembly_matrix(s: &Spec, p: &Part, at: [f64; 3]) -> M {
    let (r, c) = placement(s, p);
    let mut m = [[0.0; 4]; 3];
    for row in 0..3 {
        m[row][..3].copy_from_slice(&r[row]);
        m[row][3] = c[row] + at[row] - (r[row][0] * p.at[0] + r[row][1] * p.at[1]);
    }
    m
}

/// Where the assembled drawer goes: right of the layout, level with its first row.
pub fn assembly_origin(s: &Spec, plan: &Plan) -> [f64; 3] {
    let right = plan.parts.iter().map(|p| p.at[0] + p.length).fold(f64::MIN, f64::max);
    let bottom = plan.parts.iter().filter(|p| p.on_job).map(|p| p.at[1]).fold(f64::MAX, f64::min);
    [right + (2.0 * s.gap).max(50.0), bottom, 0.0]
}

/// The pairs that must meet, assembled: each side with the front and the back, and the bottom with
/// every part that holds it (for a slid-in bottom, the back standing on it too).
pub fn mating(plan: &Plan) -> Vec<(String, String)> {
    let named = |n: &str| plan.parts.iter().find(|p| p.name == n).map(assembled);
    let mut v = Vec::new();
    for side in ["Left side", "Right side"] {
        for cross in ["Front", "Back"] {
            v.extend(named(side).zip(named(cross)));
        }
    }
    for p in ["Left side", "Right side", "Front", "Back"] {
        v.extend(named("Bottom").zip(named(p)));
    }
    v
}

/// Every pair of the assembled parts: the check's overlaps look at them all.
pub fn all_pairs(plan: &Plan) -> Vec<(String, String)> {
    let names: Vec<String> = plan.parts.iter().map(assembled).collect();
    let mut v = Vec::new();
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            v.push((a.clone(), b.clone()));
        }
    }
    v
}

/// The model's commands, in order: the parts, the pockets cut into them, then the assembled copies.
pub fn steps(s: &Spec, plan: &Plan, assemble: bool) -> Vec<(String, Value)> {
    let name = |what: &str| format!("{FEATURE} {what}");
    let on: Vec<String> = plan.parts.iter().filter(|p| p.on_job).map(body).collect();
    let bodies = body_names(plan);
    let mut v: Vec<(String, Value)> = vec![(
        "solid.extrude".into(),
        json!({ "name": name("Parts"), "sketch": crate::routing::PARTS, "distance": s.thickness, "direction": "negative", "operation": "new_body", "body_names": on }),
    )];
    if let Some(b) = plan.parts.iter().find(|p| !p.on_job) {
        v.push((
            "solid.extrude".into(),
            json!({ "name": name("Bottom"), "sketch": crate::routing::BOTTOM, "distance": s.bottom_thickness, "direction": "negative", "operation": "new_body", "body_names": [body(b)] }),
        ));
    }
    let mut cut = |what: &str, sketch: &str, depth: f64| {
        v.push((
            "solid.extrude".into(),
            json!({ "name": name(what), "sketch": sketch, "distance": depth, "direction": "negative", "operation": "cut", "participants": bodies }),
        ));
    };
    if let crate::joints::Joint::Dado { depth, .. } = s.joint {
        cut("Dados", DADOS, depth);
    }
    if !plan.grooves.is_empty() {
        cut("Grooves", GROOVES, s.bottom.depth);
    }
    if !plan.holes.is_empty() {
        cut("Holes", HOLES, s.thickness);
    }
    if assemble {
        let at = assembly_origin(s, plan);
        for p in &plan.parts {
            v.push((
                "solid.move".into(),
                json!({ "name": name(&format!("Assembled {}", p.name)), "bodies": [body(p)], "copy": true, "matrix": assembly_matrix(s, p, at), "body_name": assembled(p) }),
            ));
        }
    }
    v
}

/// The most host calls the model makes: the parts, a bottom on its own sheet, three pocket cuts,
/// five assembled copies and the check.
pub const MAX_CALLS: usize = 1 + 1 + 3 + 5 + 1;

/// The check's parameters: every pair, with contact (0) reported as near.
pub fn check_params(plan: &Plan) -> Value {
    let pairs: Vec<[String; 2]> = all_pairs(plan).into_iter().map(|(a, b)| [a, b]).collect();
    json!({ "pairs": pairs, "clearance": CONTACT })
}

/// Closer than this, two parts meet.
pub const CONTACT: f64 = 0.01;

/// What the check says, for the reply: the pairs that overlap (with the volume they share) and
/// the mating pairs that don't meet.
pub fn read_check(plan: &Plan, check: &Value) -> (Vec<Value>, Vec<Value>) {
    let overlaps: Vec<Value> = check["overlaps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| {
            let v = o["volume_mm3"].as_f64().unwrap_or(0.0);
            json!({ "a": o["a"], "b": o["b"], "volume_mm3": (v * 10.0).round() / 10.0 })
        })
        .collect();
    let near: Vec<(String, String)> =
        check["near"].as_array().into_iter().flatten().filter_map(|n| Some((n["a"].as_str()?.to_string(), n["b"].as_str()?.to_string()))).collect();
    let overlapping = |a: &str, b: &str| overlaps.iter().any(|o| (o["a"] == a && o["b"] == b) || (o["a"] == b && o["b"] == a));
    let gaps = mating(plan)
        .into_iter()
        .filter(|(a, b)| !near.iter().any(|(x, y)| (x == a && y == b) || (x == b && y == a)) && !overlapping(a, b))
        .map(|(a, b)| json!({ "a": a, "b": b }))
        .collect();
    (overlaps, gaps)
}

/// The warnings the check's findings make.
pub fn check_warnings(overlaps: &[Value], gaps: &[Value]) -> Vec<String> {
    let name = |v: &Value| v.as_str().unwrap_or("?").trim_start_matches("DB Assembled ").to_lowercase();
    let mut out: Vec<String> = overlaps
        .iter()
        .map(|o| {
            format!("assembled, the {} and the {} overlap ({} mm³): that joint doesn't close as drawn", name(&o["a"]), name(&o["b"]), o["volume_mm3"])
        })
        .collect();
    out.extend(gaps.iter().map(|g| format!("assembled, the {} and the {} don't meet: that joint is loose as drawn", name(&g["a"]), name(&g["b"]))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawer::plan;

    /// A part's outline, moved into the drawer: its box (low, high corners), with the part's
    /// thickness down from its face.
    fn placed_box(s: &Spec, p: &Part) -> ([f64; 3], [f64; 3]) {
        let m = assembly_matrix(s, p, [0.0; 3]);
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for q in &p.outline {
            for z in [0.0, -p.thick] {
                let pt = [q[0], q[1], z];
                for r in 0..3 {
                    let v = m[r][0] * pt[0] + m[r][1] * pt[1] + m[r][2] * pt[2] + m[r][3];
                    lo[r] = lo[r].min(v);
                    hi[r] = hi[r].max(v);
                }
            }
        }
        (lo, hi)
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    fn spec(v: Value) -> Spec {
        Spec::from_form(&v).unwrap()
    }

    /// Ray-cast point-in-polygon.
    fn in_poly(poly: &[[f64; 2]], x: f64, y: f64) -> bool {
        let mut inside = false;
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + n - 1) % n]);
            if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
        }
        inside
    }

    /// Whether part `p`, assembled, holds the world point `q`: its prism, less the dados, grooves
    /// and holes cut into it.
    fn holds(s: &Spec, pl: &Plan, p: &Part, q: [f64; 3]) -> bool {
        let m = assembly_matrix(s, p, [0.0; 3]);
        let d = [q[0] - m[0][3], q[1] - m[1][3], q[2] - m[2][3]];
        // The rotation's inverse is its transpose.
        let [x, y, z] = [0, 1, 2].map(|c| m[0][c] * d[0] + m[1][c] * d[1] + m[2][c] * d[2]);
        let (lo, hi) = p
            .outline
            .iter()
            .fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), q| ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])]));
        if z > 0.0 || z < -p.thick || x < lo[0] || x > hi[0] || y < lo[1] || y > hi[1] || !in_poly(&p.outline, x, y) {
            return false;
        }
        if let crate::joints::Joint::Dado { depth, .. } = s.joint
            && z > -depth
            && pl.dados.iter().any(|c| in_poly(c, x, y))
        {
            return false;
        }
        if z > -s.bottom.depth && pl.grooves.iter().any(|c| in_poly(c, x, y)) {
            return false;
        }
        !pl.holes.iter().any(|h| (h.at[0] - x).hypot(h.at[1] - y) < h.diameter / 2.0)
    }

    /// Points through each of the four corner joints, assembled, that are in the wrong number of
    /// parts: where the walls should be, exactly one; elsewhere, none. Left out, as cut on purpose:
    /// the bottom's groove band, below a raised or notched back at the back corners.
    fn corner_faults(s: &Spec, pl: &Plan) -> Vec<String> {
        let (w, d, h, t, sb) = (s.width, s.depth, s.height, s.thickness, s.joint.setback());
        let band = (s.bottom.height - 0.2, s.bottom.height + s.bottom_thickness + 0.2);
        let back = pl.parts.iter().find(|p| p.name == "Back").unwrap();
        let back_z = placement(s, back).1[2] + back.notch.map_or(0.0, |n| n.1) + 0.2;
        let mut out = Vec::new();
        let (step, levels) = (0.53, 47);
        let span = |lo: f64, len: f64| (0..).map(move |i| lo + 0.137 + i as f64 * step).take_while(move |v| *v < lo + len);
        for (xs, ys, at_back) in [(0.0, 0.0, false), (w - 2.0 * t, 0.0, false), (0.0, d - sb - 2.0 * t, true), (w - 2.0 * t, d - sb - 2.0 * t, true)]
        {
            for k in 0..levels {
                let z = 0.093 + (h - 0.2) * k as f64 / (levels - 1) as f64;
                if z > band.0 && z < band.1 || at_back && z < back_z {
                    continue;
                }
                for x in span(xs, 2.0 * t) {
                    for y in span(ys, sb + 2.0 * t) {
                        let side = x < t || x > w - t;
                        let cross = (y > sb && y < sb + t) || (y > d - sb - t && y < d - sb);
                        let want = usize::from(side || cross);
                        let got = pl.parts.iter().filter(|p| holds(s, pl, p, [x, y, z])).count();
                        if got != want {
                            out.push(format!("({x:.2}, {y:.2}, {z:.2}) in {got} parts, wants {want}"));
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_corner_joint_closes_with_no_gap_and_no_overlap() {
        let mut checked = 0;
        for joint in ["dado", "box", "butt"] {
            for blind in [false, true] {
                if blind && joint != "dado" {
                    continue;
                }
                for fit in ["groove", "slide_in", "rabbet"] {
                    for slide in ["none", "blum_563h"] {
                        for fingers in ["3", "4", "5"] {
                            if fingers != "5" && joint != "box" {
                                continue;
                            }
                            let form = json!({"units": "mm", "joint": joint, "dado_blind": blind, "bottom_fit": fit, "slide": slide, "fingers": fingers,
                                "width": "400", "height": "150", "depth": "457", "thickness": "15", "bottom_thickness": "15", "corner_relief": false});
                            let Ok(s) = Spec::from_form(&form) else { continue };
                            let pl = plan(&s, [0.0, 0.0]);
                            let faults = corner_faults(&s, &pl);
                            assert!(faults.is_empty(), "{form}: {} faults, first {:?}", faults.len(), &faults[..faults.len().min(3)]);
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert!(checked >= 20, "{checked}");
    }

    #[test]
    fn the_corner_check_finds_a_short_tongue_a_short_finger_and_a_wide_drawer() {
        for joint in ["dado", "box", "butt"] {
            let form = json!({"units": "mm", "joint": joint, "width": "400", "height": "150", "depth": "457", "thickness": "15", "bottom_thickness": "15", "corner_relief": false});
            let s = Spec::from_form(&form).unwrap();
            // The front's left end (its far end on the sheet, as it is turned) 1 mm short.
            let mut pl = plan(&s, [0.0, 0.0]);
            let front = pl.parts.iter_mut().find(|p| p.name == "Front").unwrap();
            let far = front.outline.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
            for q in front.outline.iter_mut().filter(|q| (q[0] - far).abs() < 1e-9) {
                q[0] -= 1.0;
            }
            assert!(!corner_faults(&s, &pl).is_empty(), "{joint}: a short front end");
            // The sides 1 mm apart from where they go: a drawer 2 mm wide.
            let mut wide = Spec::from_form(&form).unwrap();
            wide.width += 2.0;
            let pl = plan(&s, [0.0, 0.0]);
            assert!(!corner_faults(&wide, &pl).is_empty(), "{joint}: the sides out by 1 mm");
        }
    }

    #[test]
    fn the_rotations_are_rigid() {
        let s = spec(json!({}));
        for p in &plan(&s, [0.0, 0.0]).parts {
            let (r, _) = placement(&s, p);
            let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1]) - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
                + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
            assert!((det - 1.0).abs() < 1e-12, "{}: no mirror", p.name);
        }
    }

    #[test]
    fn a_dado_drawer_assembles_with_each_part_in_its_place() {
        let s = spec(
            json!({"units": "mm", "width": "400", "height": "150", "depth": "500", "thickness": "12", "bottom_thickness": "12", "corner_relief": false}),
        );
        let pl = plan(&s, [30.0, 40.0]);
        let (t, sb, dd) = (
            12.0,
            s.joint.setback(),
            match s.joint {
                crate::joints::Joint::Dado { depth, .. } => depth,
                _ => unreachable!(),
            },
        );
        let get = |n: &str| pl.parts.iter().find(|p| p.name == n).unwrap();
        assert!(near(placed_box(&s, get("Left side")).0, [0.0, 0.0, 0.0]) && near(placed_box(&s, get("Left side")).1, [t, 500.0, 150.0]));
        assert!(near(placed_box(&s, get("Right side")).0, [400.0 - t, 0.0, 0.0]) && near(placed_box(&s, get("Right side")).1, [400.0, 500.0, 150.0]));
        // The front's tongues reach the dados' floors: the dado's depth into each side.
        let f = placed_box(&s, get("Front"));
        assert!(near(f.0, [t - dd, sb, 0.0]) && near(f.1, [400.0 - t + dd, sb + t, 150.0]), "{f:?}");
        let b = placed_box(&s, get("Back"));
        assert!(near(b.0, [t - dd, 500.0 - sb - t, 0.0]) && near(b.1, [400.0 - t + dd, 500.0 - sb, 150.0]), "{b:?}");
        // The bottom sits in its groove, its play shared each side.
        let bo = placed_box(&s, get("Bottom"));
        let (gd, gh, play) = (s.bottom.depth, s.bottom.height, s.bottom.play);
        assert!(near(bo.0, [t - gd + play / 2.0, sb + t - gd + play / 2.0, gh]), "{bo:?}");
        assert!(near(bo.1, [400.0 - t + gd - play / 2.0, 500.0 - sb - t + gd - play / 2.0, gh + 12.0]), "{bo:?}");
    }

    #[test]
    fn a_slid_in_bottom_runs_out_under_the_back_which_stands_on_it() {
        let s = spec(
            json!({"units": "mm", "width": "400", "height": "150", "depth": "500", "thickness": "12", "bottom_thickness": "12", "bottom_fit": "slide_in", "corner_relief": false}),
        );
        let pl = plan(&s, [0.0, 0.0]);
        let get = |n: &str| pl.parts.iter().find(|p| p.name == n).unwrap();
        let top = s.bottom.top(12.0);
        let (bo, back) = (placed_box(&s, get("Bottom")), placed_box(&s, get("Back")));
        assert!((bo.1[2] - top).abs() < 1e-6 && (back.0[2] - top).abs() < 1e-6, "the back stands on the bottom");
        assert!((bo.1[1] - (500.0 - s.joint.setback())).abs() < 1e-6, "the bottom reaches the back's outside face: {bo:?}");
        assert!((back.1[2] - 150.0).abs() < 1e-6);
    }

    #[test]
    fn box_and_butt_fronts_span_as_their_joints_make_them() {
        for (joint, x0) in [("box", 0.0), ("butt", 12.0)] {
            let s = spec(
                json!({"units": "mm", "joint": joint, "width": "400", "height": "150", "depth": "500", "thickness": "12", "bottom_thickness": "12"}),
            );
            let pl = plan(&s, [0.0, 0.0]);
            let f = placed_box(&s, pl.parts.iter().find(|p| p.name == "Front").unwrap());
            assert!(
                (f.0[0] - x0).abs() < 1e-6 && (f.1[0] - (400.0 - x0)).abs() < 1e-6 && f.0[1].abs() < 1e-6 && (f.1[1] - 12.0).abs() < 1e-6,
                "{joint}: {f:?}"
            );
        }
    }

    #[test]
    fn the_checks_findings_are_read_and_said() {
        let s = spec(json!({}));
        let pl = plan(&s, [0.0, 0.0]);
        assert_eq!(mating(&pl).len(), 8);
        assert_eq!(all_pairs(&pl).len(), 10);
        // All in contact but the bottom and the back; the front overlaps the left side.
        let mut near: Vec<Value> = mating(&pl).into_iter().map(|(a, b)| json!({"a": a, "b": b, "distance_mm": 0.0})).collect();
        near.retain(|n| !(n["a"] == "DB Assembled Bottom" && n["b"] == "DB Assembled Back"));
        let check = json!({"near": near, "overlaps": [{"a": "DB Assembled Left side", "b": "DB Assembled Front", "volume_mm3": 12.34}]});
        let (o, g) = read_check(&pl, &check);
        assert_eq!(o, vec![json!({"a": "DB Assembled Left side", "b": "DB Assembled Front", "volume_mm3": 12.3})]);
        assert_eq!(g, vec![json!({"a": "DB Assembled Bottom", "b": "DB Assembled Back"})]);
        let w = check_warnings(&o, &g);
        assert_eq!(w[0], "assembled, the left side and the front overlap (12.3 mm³): that joint doesn't close as drawn");
        assert_eq!(w[1], "assembled, the bottom and the back don't meet: that joint is loose as drawn");
        // The host lists a pair in either order.
        let flipped: Vec<Value> = mating(&pl).into_iter().map(|(a, b)| json!({"a": b, "b": a, "distance_mm": 0.0})).collect();
        assert_eq!(read_check(&pl, &json!({"near": flipped, "overlaps": []})), (vec![], vec![]));
    }

    #[test]
    fn the_steps_build_the_parts_then_assemble_them() {
        let s = spec(json!({"pull": "knob", "front_style": "integral"}));
        let pl = plan(&s, [0.0, 0.0]);
        let st = steps(&s, &pl, true);
        let names: Vec<&str> = st.iter().map(|(_, p)| p["name"].as_str().unwrap()).collect();
        assert_eq!(&names[..5], ["DB_Model Parts", "DB_Model Bottom", "DB_Model Dados", "DB_Model Grooves", "DB_Model Holes"]);
        assert_eq!(st.len(), 10);
        assert!(st.len() < MAX_CALLS, "the check is the last call");
        assert_eq!(st[0].1["body_names"], json!(["DB Left side", "DB Right side", "DB Front", "DB Back"]), "the on-job parts, as drawn");
        assert_eq!(steps(&s, &pl, false).len(), 5);
    }
}

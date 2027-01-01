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

    type P2 = [f64; 2];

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

    /// The model as `steps` builds it: each body's thickness, each cut's sketch and depth, and each
    /// part's move into the drawer. The sweep reads the model from here, not from the spec, so a
    /// mistake in `steps` is found.
    struct Built {
        thick: std::collections::HashMap<String, f64>,
        cuts: Vec<(String, f64)>,
        moves: std::collections::HashMap<String, M>,
    }

    fn built(s: &Spec, pl: &Plan) -> Built {
        let mut b = Built { thick: Default::default(), cuts: Vec::new(), moves: Default::default() };
        for (cmd, p) in steps(s, pl, true) {
            match (cmd.as_str(), p["operation"].as_str()) {
                ("solid.extrude", Some("new_body")) => {
                    for n in p["body_names"].as_array().unwrap() {
                        b.thick.insert(n.as_str().unwrap().to_string(), p["distance"].as_f64().unwrap());
                    }
                }
                ("solid.extrude", Some("cut")) => b.cuts.push((p["sketch"].as_str().unwrap().to_string(), p["distance"].as_f64().unwrap())),
                ("solid.move", _) => {
                    let m: M = serde_json::from_value(p["matrix"].clone()).unwrap();
                    b.moves.insert(p["bodies"][0].as_str().unwrap().to_string(), m);
                }
                _ => {}
            }
        }
        b
    }

    /// A world point in a part's sheet coordinates, through a move.
    fn to_sheet(m: &M, q: [f64; 3]) -> [f64; 3] {
        let d = [q[0] - m[0][3], q[1] - m[1][3], q[2] - m[2][3]];
        // The rotation's inverse is its transpose.
        [0, 1, 2].map(|c| m[0][c] * d[0] + m[1][c] * d[1] + m[2][c] * d[2])
    }

    fn in_sketch(pl: &Plan, sketch: &str, x: f64, y: f64) -> bool {
        match sketch {
            DADOS => pl.dados.iter().any(|c| in_poly(c, x, y)),
            GROOVES => pl.grooves.iter().any(|c| in_poly(c, x, y)),
            HOLES => pl.holes.iter().any(|h| (h.at[0] - x).hypot(h.at[1] - y) < h.diameter / 2.0),
            _ => false,
        }
    }

    /// Whether part `p` of the model as built holds the world point `q`: its prism, its thickness
    /// as extruded, moved as the model moves it, less every cut at the depth the model cuts it.
    fn holds(pl: &Plan, b: &Built, p: &Part, q: [f64; 3]) -> bool {
        let [x, y, z] = to_sheet(&b.moves[&body(p)], q);
        let (lo, hi) = p
            .outline
            .iter()
            .fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), q| ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])]));
        if z > 0.0 || z < -b.thick[&body(p)] || x < lo[0] || x > hi[0] || y < lo[1] || y > hi[1] || !in_poly(&p.outline, x, y) {
            return false;
        }
        !b.cuts.iter().any(|(sketch, depth)| z > -depth && in_sketch(pl, sketch, x, y))
    }

    /// Whether the drawer as designed has wood at `q`, from the spec's own sizes alone:
    /// - the sides' walls and the front's and back's (a slid-in bottom's back standing on it, the
    ///   slide's notches out of the back's ends);
    /// - less the dados, `dado_depth` into the sides at their setback, a part's thickness wide, up
    ///   to their stop, where nothing fills them;
    /// - less the grooves (or rabbets): `groove_depth` into each holding part's inside face, over the
    ///   bottom's thickness from the groove's height, starting where the facing part's inside face is,
    ///   less the groove's depth and the bit's run-past (a slid-in bottom's side grooves running out
    ///   the back, the back none);
    /// - and the bottom, in its grooves, its play shared.
    ///
    /// At a corner each point has one holder: the side, but in a dado the front's or back's tongue,
    /// and in a box joint the part whose finger band it is (the sides the first, third…). Only the
    /// holder's own groove leaves it empty. `ideal` is the plan drawn without corner relief: only
    /// the back's notch is read from it.
    fn wants(s: &Spec, ideal: &Plan, q: [f64; 3]) -> bool {
        let (w, d, h, t, sb) = (s.width, s.depth, s.height, s.thickness, s.joint.setback());
        let [x, y, z] = q;
        if z < 0.0 || z > h {
            return false;
        }
        let (gd, gh, bt, play, past) = (s.bottom.depth, s.bottom.height, s.bottom_thickness, s.bottom.play, s.run_past());
        let slid = s.bottom.fit == Fit::SlideIn;
        let back_z = if slid { s.bottom.top(bt) } else { 0.0 };
        let (in_front, in_back) = (y > sb && y < sb + t, y > d - sb - t && y < d - sb);
        let (left, right) = (x < t, x > w - t);
        // The dados as designed.
        let dadoed = match s.joint {
            crate::joints::Joint::Dado { depth, stop, .. } => {
                let top = stop.map_or(f64::MAX, |st| h - st);
                ((left && x > t - depth) || (right && x < w - t + depth)) && (in_front || in_back) && z < top
            }
            _ => false,
        };
        let side_ok = (left || right) && y > 0.0 && y < d && !dadoed;
        let back = ideal.parts.iter().find(|p| p.name == "Back").unwrap();
        let notched = back.notch.is_some_and(|(n, nh)| {
            let fx = (w - back.length) / 2.0;
            (x < fx + n || x > fx + back.length - n) && z < back_z + nh
        });
        let cross_ok = x > 0.0 && x < w && (in_front || (in_back && z > back_z && !notched));
        // The grooves as designed: each starts where the facing part's inside face is, less the
        // groove's depth and the run-past.
        let band = z > gh && z < gh + bt;
        let (ys, xs) = (sb + t - gd - past, t - gd - past);
        let side_groove = band && ((left && x > t - gd) || (right && x < w - t + gd)) && y > ys && (slid || y < d - ys);
        let cross_groove = band
            && x > xs
            && x < w - xs
            && ((y < d / 2.0 && y > sb + t - gd && y < sb + t) || (!slid && y > d / 2.0 && y > d - sb - t && y < d - sb - t + gd));
        let cross_band = match s.joint {
            crate::joints::Joint::Box { count } => (left || right) && (in_front || in_back) && (z / (h / count as f64)).floor() as u32 % 2 == 1,
            _ => false,
        };
        let walls = if side_ok && !cross_band {
            !side_groove
        } else if cross_ok {
            !cross_groove
        } else {
            false
        };
        // The bottom, as designed.
        let (bx0, bx1) = (t - gd + play / 2.0, w - t + gd - play / 2.0);
        let by0 = sb + t - gd + play / 2.0;
        let by1 = if slid { d - sb } else { d - sb - t + gd - play / 2.0 };
        let bottom = x > bx0 && x < bx1 && y > by0 && y < by1 && z > gh && z < gh + bt;
        walls || bottom
    }

    /// Whether the world point is in one of the dogbones corner relief cuts, as `relieve` places
    /// them: a disc of the dogbone's radius centred its distance along the corner's bisector, at
    /// each inside corner of a part's outline (through the part) and at a stopped dado's two stop
    /// corners (down its depth). Corners drawn without relief, as `ideal` has them.
    fn relieved(s: &Spec, ideal: &Plan, q: [f64; 3]) -> bool {
        if !s.relief {
            return false;
        }
        let (r, at) = crate::geom::dogbone(s.bit / 2.0);
        let in_disc = |poly: &[[f64; 2]], i: usize, u: f64, v: f64| {
            let n = poly.len();
            let (a, c, b) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let unit = |p: [f64; 2]| {
                let l = p[0].hypot(p[1]);
                [p[0] / l, p[1] / l]
            };
            let (d1, d2) = (unit([a[0] - c[0], a[1] - c[1]]), unit([b[0] - c[0], b[1] - c[1]]));
            let bis = unit([d1[0] + d2[0], d1[1] + d2[1]]);
            let centre = [c[0] + at * bis[0], c[1] + at * bis[1]];
            (centre[0] - u).hypot(centre[1] - v) < r + 1e-6
        };
        let dd = match s.joint {
            crate::joints::Joint::Dado { depth, stop: Some(_), .. } => Some(depth),
            _ => None,
        };
        ideal.parts.iter().any(|p| {
            let [u, v, z] = to_sheet(&assembly_matrix(s, p, [0.0; 3]), q);
            if z > 0.0 || z < -p.thick {
                return false;
            }
            let outline = crate::geom::inside_corners(&p.outline).iter().enumerate().any(|(i, &inside)| inside && in_disc(&p.outline, i, u, v));
            // A stopped dado's stop corners are its third and fourth.
            let dado = dd.is_some_and(|dd| z > -dd && ideal.dados.iter().any(|c| [2, 3].iter().any(|&i| in_disc(c, i, u, v))));
            outline || dado
        })
    }

    /// The heights the sweep samples: evenly up the box, and either side of every edge the parts'
    /// outlines, the grooves and the notches have, so a fault between two levels is found.
    fn levels(s: &Spec, ideal: &Plan) -> Vec<f64> {
        let h = s.height;
        let mut z: Vec<f64> = (0..47).map(|k| 0.093 + (h - 0.2) * k as f64 / 46.0).collect();
        let mut edges = vec![s.bottom.height, s.bottom.height + s.bottom_thickness, s.bottom.top(s.bottom_thickness)];
        for p in ideal.parts.iter().filter(|p| p.name != "Bottom") {
            let z0 = placement(s, p).1[2];
            edges.extend(p.outline.iter().map(|q| q[1] - p.at[1] + z0));
            edges.extend(p.notch.map(|(_, nh)| z0 + nh));
        }
        for d in &ideal.dados {
            edges.extend(d.iter().map(|q| q[1] - ideal.parts[0].at[1]));
        }
        for e in edges {
            z.extend([e - 0.15, e + 0.15].into_iter().filter(|v| *v > 0.0 && *v < h));
        }
        z.sort_by(f64::total_cmp);
        z.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        z
    }

    /// Points through each of the four corner joints of the model as built that are in the wrong
    /// number of parts (the corners only: the front's holes and finger pull, away from them, are
    /// the host check's and the unit tests' of `front.rs`): where the drawer as designed has wood, exactly one (a dogbone's void
    /// excused); elsewhere, none.
    fn corner_faults(s: &Spec, pl: &Plan, b: &Built) -> Vec<String> {
        let mut flat = s.clone();
        flat.relief = false;
        let ideal = plan(&flat, [0.0, 0.0]);
        let (w, d, t, sb) = (s.width, s.depth, s.thickness, s.joint.setback());
        // Finer than the 1 mm faults the sweep must find.
        let step = 0.75;
        let span = |lo: f64, len: f64| (0..).map(move |i| lo + 0.137 + i as f64 * step).take_while(move |v| *v < lo + len);
        // The model's moves place the drawer beside the layout.
        let o = assembly_origin(s, pl);
        let mut out = Vec::new();
        for z in levels(s, &ideal) {
            for (xs, ys) in [(0.0, 0.0), (w - 2.0 * t, 0.0), (0.0, d - sb - 2.0 * t), (w - 2.0 * t, d - sb - 2.0 * t)] {
                for x in span(xs, 2.0 * t) {
                    for y in span(ys, sb + 2.0 * t) {
                        let q = [x, y, z];
                        let want = usize::from(wants(s, &ideal, q));
                        let got = pl.parts.iter().filter(|p| holds(pl, b, p, [x + o[0], y + o[1], z + o[2]])).count();
                        if got != want && !(got == 0 && relieved(s, &ideal, q)) {
                            out.push(format!("({x:.2}, {y:.2}, {z:.2}) in {got} parts, wants {want}"));
                        }
                    }
                }
            }
        }
        out
    }

    fn sweep(form: &Value) -> (usize, Vec<String>) {
        let s = Spec::from_form(form).unwrap();
        let pl = plan(&s, [0.0, 0.0]);
        let f = corner_faults(&s, &pl, &built(&s, &pl));
        (1, f)
    }

    #[test]
    fn every_corner_joint_closes_with_no_gap_and_no_overlap() {
        let mut checked = 0;
        // Two sizes: 15 mm parts with the bottom on the job; the inch defaults, the bottom on its
        // own sheet, with other dado sizes.
        let sizes = [
            json!({"units": "mm", "width": "400", "height": "150", "depth": "457", "thickness": "15", "bottom_thickness": "15"}),
            json!({"dado_depth": "3/16", "dado_setback": "3/8"}),
        ];
        for size in &sizes {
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
                                for relief in [false, true] {
                                    let mut form = size.clone();
                                    for (k, v) in [
                                        ("joint", json!(joint)),
                                        ("dado_blind", json!(blind)),
                                        ("bottom_fit", json!(fit)),
                                        ("slide", json!(slide)),
                                        ("fingers", json!(fingers)),
                                        ("corner_relief", json!(relief)),
                                    ] {
                                        form[k] = v;
                                    }
                                    if Spec::from_form(&form).is_err() {
                                        continue;
                                    }
                                    let (n, faults) = sweep(&form);
                                    assert!(faults.is_empty(), "{form}: {} faults, first {:?}", faults.len(), &faults[..faults.len().min(3)]);
                                    checked += n;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked >= 80, "{checked}");
    }

    /// The outline with a notch 1 mm into its end at `far`: on the end's edge that crosses `band`,
    /// over that band; or, with none, over the middle fifth of the end's longest edge.
    fn notch_end(outline: &[[f64; 2]], far: f64, band: (f64, f64)) -> Vec<[f64; 2]> {
        let n = outline.len();
        let edges: Vec<usize> = (0..n).filter(|&i| (outline[i][0] - far).abs() < 1e-9 && (outline[(i + 1) % n][0] - far).abs() < 1e-9).collect();
        let span = |i: usize| (outline[i][1].min(outline[(i + 1) % n][1]), outline[i][1].max(outline[(i + 1) % n][1]));
        let (i, lo, hi) = edges.iter().find(|&&i| span(i).0 < band.0 && span(i).1 > band.1).map(|&i| (i, band.0, band.1)).unwrap_or_else(|| {
            let i = *edges.iter().max_by(|&&a, &&b| (span(a).1 - span(a).0).total_cmp(&(span(b).1 - span(b).0))).unwrap();
            let (a, b) = span(i);
            (i, a + 0.4 * (b - a), a + 0.6 * (b - a))
        });
        let up = outline[(i + 1) % n][1] > outline[i][1];
        let (first, second) = if up { (lo, hi) } else { (hi, lo) };
        let mut out = outline[..=i].to_vec();
        out.extend([[far, first], [far - 1.0, first], [far - 1.0, second], [far, second]]);
        out.extend_from_slice(&outline[i + 1..]);
        out
    }

    #[test]
    fn the_corner_check_finds_short_ends_wide_drawers_and_deep_cuts() {
        for joint in ["dado", "box", "butt"] {
            for relief in [false, true] {
                let form = json!({"units": "mm", "joint": joint, "width": "400", "height": "150", "depth": "457", "thickness": "15", "bottom_thickness": "15", "corner_relief": relief});
                let s = Spec::from_form(&form).unwrap();
                // The front's far end 1 mm short, all the way up; then only over part of one of its
                // end's edges (the one across the bottom's groove where there is one).
                for whole in [true, false] {
                    let mut pl = plan(&s, [0.0, 0.0]);
                    let b = built(&s, &pl);
                    let front = pl.parts.iter_mut().find(|p| p.name == "Front").unwrap();
                    let far = front.outline.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
                    front.outline = if whole {
                        front.outline.iter().map(|q| if (q[0] - far).abs() < 1e-9 { [q[0] - 1.0, q[1]] } else { *q }).collect()
                    } else {
                        let band = (front.at[1] + s.bottom.height, front.at[1] + s.bottom.height + s.bottom_thickness);
                        notch_end(&front.outline, far, band)
                    };
                    assert!(!corner_faults(&s, &pl, &b).is_empty(), "{joint}, relief {relief}: a short front end (all the way up: {whole})");
                }
                // The sides 1 mm out: a drawer 2 mm wide.
                let mut wide = s.clone();
                wide.width += 2.0;
                let pl = plan(&s, [0.0, 0.0]);
                let b = built(&wide, &pl);
                let mut faults = corner_faults(&s, &pl, &b);
                assert!(!faults.is_empty(), "{joint}, relief {relief}: the sides 1 mm out");
                // The model's cuts 1 mm deeper than designed, a change in `steps` only.
                let mut deep = built(&s, &pl);
                for c in &mut deep.cuts {
                    c.1 += 1.0;
                }
                faults = corner_faults(&s, &pl, &deep);
                assert!(!faults.is_empty(), "{joint}, relief {relief}: cuts 1 mm deep");
            }
        }
    }

    #[test]
    fn the_corner_check_finds_loose_dados_and_grooves() {
        let base = json!({"units": "mm", "width": "400", "height": "150", "depth": "457", "thickness": "15", "bottom_thickness": "15"});
        let with = |kv: &[(&str, Value)]| {
            let mut f = base.clone();
            for (k, v) in kv {
                f[*k] = v.clone();
            }
            Spec::from_form(&f).unwrap()
        };
        let top_of = |poly: &[[f64; 2]]| poly.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
        let far_of = |poly: &[[f64; 2]]| poly.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
        let mut faults = Vec::new();
        for relief in [false, true] {
            // A dado drawn 1 mm wide.
            let s = with(&[("corner_relief", json!(relief))]);
            let mut pl = plan(&s, [0.0, 0.0]);
            for d in &mut pl.dados {
                let far = far_of(d);
                d.iter_mut().filter(|q| (q[0] - far).abs() < 1e-9).for_each(|q| q[0] += 1.0);
            }
            faults.push(("a dado 1 mm wide", relief, corner_faults(&s, &pl, &built(&s, &pl)).is_empty()));
            // The grooves 1 mm taller than the bottom.
            let mut pl = plan(&s, [0.0, 0.0]);
            for g in &mut pl.grooves {
                let top = top_of(g);
                g.iter_mut().filter(|q| (q[1] - top).abs() < 1e-9).for_each(|q| q[1] += 1.0);
            }
            faults.push(("grooves 1 mm tall", relief, corner_faults(&s, &pl, &built(&s, &pl)).is_empty()));
            // The sides' grooves 5 mm longer each end, into the sides' wood at a butt joint (with
            // dados, they would only cut where the dado has already taken the side away).
            let s = with(&[("corner_relief", json!(relief)), ("joint", json!("butt"))]);
            let mut pl = plan(&s, [0.0, 0.0]);
            let sides: Vec<P2> = pl.parts.iter().filter(|p| p.name.ends_with("side")).map(|p| [p.at[1], p.at[1] + p.width]).collect();
            for g in pl.grooves.iter_mut().filter(|g| sides.iter().any(|[y0, y1]| g.iter().all(|q| q[1] >= *y0 - 5.0 && q[1] <= *y1))) {
                let (lo, hi) = (g.iter().map(|q| q[0]).fold(f64::MAX, f64::min), far_of(g));
                for q in g.iter_mut() {
                    q[0] += if (q[0] - lo).abs() < 1e-9 {
                        -5.0
                    } else if (q[0] - hi).abs() < 1e-9 {
                        5.0
                    } else {
                        0.0
                    };
                }
            }
            faults.push(("side grooves 5 mm long", relief, corner_faults(&s, &pl, &built(&s, &pl)).is_empty()));
            // A stopped dado 1 mm taller than its stop.
            let s = with(&[("corner_relief", json!(relief)), ("dado_blind", json!(true))]);
            let mut pl = plan(&s, [0.0, 0.0]);
            for d in &mut pl.dados {
                let top = top_of(d);
                d.iter_mut().filter(|q| q[1] > top - s.bit).for_each(|q| q[1] += 1.0);
            }
            faults.push(("a stopped dado 1 mm tall", relief, corner_faults(&s, &pl, &built(&s, &pl)).is_empty()));
        }
        let missed: Vec<_> = faults.iter().filter(|f| f.2).collect();
        assert!(missed.is_empty(), "missed: {missed:?}");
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

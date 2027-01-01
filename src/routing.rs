//! The routing toolpaths the run asks for, made by the design's own routing commands over the
//! sketches the run draws, so each is a toolpath like one made from its own form: drawn, timed and
//! editable from the Routing tab. In cutting order: the bottom's grooves and the dados pocketed,
//! the front's holes drilled, then the parts cut free by a profile with tabs (the slides' notches
//! are in the back's outline, so the profile cuts them). A bottom on its own sheet gets its own
//! profile, written turned off. Nothing here calls SolidCraft, so it is unit-tested natively.
//!
//! Every pocket is one toolpath with one tool (CAMCarve/routing#205): this plugin has no roughing.

use crate::bad;
use crate::bottom::Fit;
use crate::craft::plugin::types::PluginError;
use crate::drawer::{INCH, Plan, Spec};
use crate::own_bits::OwnBit;
use serde_json::{Value, json};

/// Every toolpath this plugin makes is named starting with this: a re-run replaces them all.
pub const PREFIX: &str = "DB - ";

/// The sketches the toolpaths cut, as the run draws them.
pub const PARTS: &str = "DB_Parts";
pub const DADOS: &str = "DB_Dados";
pub const GROOVES: &str = "DB_Grooves";
pub const BOTTOM: &str = "DB_Bottom";
pub const HOLES: &str = "DB_Holes";
/// The part labels' strokes on the job's material, and the bottom's on its own sheet.
pub const LABELS: &str = "DB_Labels";
pub const BOTTOM_LABEL: &str = "DB_BottomLabel";

/// The bits the run owns, under names it owns: the end mill for a Cutting tool of None, and the
/// drills for the front's holes. Added when the design does not have them, set to the form's
/// sizes when it does; the Routing tab owns the cutting data beside them.
pub const MILL: &str = "DB_EndMill";
pub const SCREW_DRILL: &str = "DB_ScrewDrill";
pub const PULL_DRILL: &str = "DB_PullDrill";

/// The tool kinds the pockets and the profile cut with.
pub const MILLS: &[&str] = &["end_mill", "bull_nose"];

/// Each Tool field of the dialog, with the tool kinds its operations take.
/// The tool kinds that can engrave the part labels: cutters that leave a readable line.
pub const ENGRAVE: &[&str] = &["v_bit", "ball_nose", "tapered_ball_nose"];

pub const TOOL_FIELDS: [(&str, &[&str]); 2] = [("cut_tool", MILLS), ("engrave_tool", ENGRAVE)];

/// Holding tabs on the profile, as Lightbox Frame's: 8 mm long, 3 mm thick, one every 150 mm.
const TAB_LENGTH: f64 = 8.0;
const TAB_THICKNESS: f64 = 3.0;
const TAB_SPACING: f64 = 150.0;

/// How far a drill goes past the part's underside, so its point clears the hole.
pub const DRILL_PAST: f64 = 1.0;

/// How far a hole's diameter may be from its drill's and be drilled by it: the drill's diameter
/// filter. Two hole sizes closer than twice this are one size, drilled once.
const SIZE_TOLERANCE: f64 = 0.01;

/// One of the design's tools, as the run sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignTool {
    pub id: String,
    pub name: String,
    /// The kind in the routing commands' words: end_mill, bull_nose…
    pub kind: String,
    /// mm.
    pub diameter: f64,
    /// Its numbers on the machines the design names.
    pub numbers: Vec<u32>,
    /// A V-bit's or tapered ball nose's included angle, degrees; 0 when it has none.
    pub angle_deg: f64,
    /// A V-bit's flat tip, or a tapered ball nose's ball, as diameters: mm, 0 when none.
    pub tip_diameter: f64,
}

/// How wide `t` cuts at `depth`: a V-bit its tip and its sides' spread, a ball nose its ball's
/// chord, a tapered ball nose its ball then its taper; never wider than the tool. A tool with no
/// angle given counts at its full diameter.
pub fn cut_width(t: &DesignTool, depth: f64) -> f64 {
    let ball = |r: f64, d: f64| if d >= r { 2.0 * r } else { 2.0 * (r * r - (r - d) * (r - d)).max(0.0).sqrt() };
    let spread = |d: f64| 2.0 * d * (t.angle_deg.to_radians() / 2.0).tan();
    let w = match t.kind.as_str() {
        "v_bit" if t.angle_deg > 0.0 => t.tip_diameter + spread(depth),
        "ball_nose" => ball(t.diameter / 2.0, depth),
        "tapered_ball_nose" if t.angle_deg > 0.0 && t.tip_diameter > 0.0 => {
            let r = t.tip_diameter / 2.0;
            ball(r, depth) + spread((depth - r).max(0.0))
        }
        _ => t.diameter,
    };
    if t.diameter > 0.0 { w.min(t.diameter) } else { w }
}

/// The design's tools, as `routing.list` holds them (empty when the design has none).
/// The run's own bits are left out: they follow the form's sizes, so picking one would freeze them.
pub fn design_tools(list: &Value) -> Vec<DesignTool> {
    list["tools"]
        .as_array()
        .map(|ts| {
            ts.iter()
                .filter(|t| !t["name"].as_str().is_some_and(is_own))
                .map(|t| DesignTool {
                    id: t["id"].as_str().unwrap_or_default().to_string(),
                    name: t["name"].as_str().unwrap_or_default().to_string(),
                    kind: t["kind"].as_str().unwrap_or_default().to_string(),
                    diameter: t["diameter"].as_f64().unwrap_or_default(),
                    numbers: t["numbers"]
                        .as_array()
                        .map(|ns| ns.iter().filter_map(|n| n["number"].as_u64()).map(|n| n as u32).collect())
                        .unwrap_or_default(),
                    angle_deg: t["angle_deg"].as_f64().unwrap_or_default(),
                    // A tapered ball nose's tip is given as its radius.
                    tip_diameter: t["tip_diameter"]
                        .as_f64()
                        .filter(|d| *d > 0.0)
                        .or_else(|| t["tip_radius"].as_f64().map(|r| 2.0 * r))
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A bit the run owns: named `DB_…`.
pub fn is_own(name: &str) -> bool {
    name.starts_with(crate::PREFIX)
}

/// The Cutting tool field's pick: None for the form's own bit ("none", or "auto" before the dialog
/// has filled in its default).
pub fn tool_key(p: &Value) -> Option<String> {
    crate::form::text(p, "cut_tool").filter(|t| !["none", "auto"].iter().any(|n| t.eq_ignore_ascii_case(n))).map(String::from)
}

/// The design tool `key` picks — by name, then id, then its number on a machine — checked to be
/// an end mill. None: the form's bit.
pub fn picked<'a>(tools: &'a [DesignTool], key: Option<&str>) -> Result<Option<&'a DesignTool>, PluginError> {
    pick(tools, key, "cut_tool", MILLS, "the pockets and the profile need an end mill")
}

/// The Engraving tool field's pick, with the labels on and toolpaths made: required, since the
/// labels' toolpath must name one (as Lightbox Frame's owner ruled, 2026-12-16).
pub fn engrave_tool<'a>(s: &Spec, tools: &'a [DesignTool], p: &Value) -> Result<Option<&'a DesignTool>, PluginError> {
    if s.labels.is_none() {
        return Ok(None);
    }
    let key = p["engrave_tool"].as_str().map(str::trim).filter(|k| !k.is_empty() && *k != "none" && *k != "auto");
    pick(tools, key, "engrave_tool", ENGRAVE, "the part labels need a V-bit or ball nose")?
        .map(Some)
        .ok_or_else(|| bad("engrave_tool", "Part labels: pick an engraving tool for the labels — a V-bit or ball nose from the Tool Database"))
}

fn pick<'a>(tools: &'a [DesignTool], key: Option<&str>, field: &str, kinds: &[&str], need: &str) -> Result<Option<&'a DesignTool>, PluginError> {
    let Some(key) = key else { return Ok(None) };
    let t = tools
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(key))
        .or_else(|| tools.iter().find(|t| t.id == key))
        .or_else(|| tools.iter().find(|t| t.numbers.iter().any(|n| format!("T{n}").eq_ignore_ascii_case(key))))
        .ok_or_else(|| {
            let have: Vec<String> = tools.iter().filter(|t| kinds.contains(&t.kind.as_str())).map(|t| t.name.clone()).collect();
            let have = if have.is_empty() { "none of the design's tools can".to_string() } else { format!("these can: {}", have.join(", ")) };
            bad(field, format!("there's no tool {key} in the design; {have}"))
        })?;
    if !kinds.contains(&t.kind.as_str()) {
        return Err(bad(field, format!("{} is a {}: {need}", t.name, t.kind.replace('_', " "))));
    }
    if t.diameter <= 0.0 && kinds == MILLS {
        return Err(bad(field, format!("{} has no diameter in the design", t.name)));
    }
    Ok(Some(t))
}

/// The form with a picked tool's diameter in place of the Joint bit's, so the joints, dogbones
/// and grooves are sized for the bit that cuts them.
pub fn with_tool(p: &Value, tool: Option<&DesignTool>) -> Value {
    let mut p = p.clone();
    if let Some(t) = tool {
        p["joint_bit"] = json!(format!("{} mm", t.diameter));
    }
    p
}

/// The hole sizes the front is drilled with, each with its drill's name and the toolpath's: the
/// screws' and the pull's, one drill when they are the same size.
pub fn drills(s: &Spec) -> Vec<(&'static str, &'static str, f64)> {
    let screw = s.front.screws.map(|sc| sc.diameter);
    let pull = matches!(s.front.pull, crate::front::Pull::Knob | crate::front::Pull::Handle { .. }).then_some(s.front.pull_diameter);
    match (screw, pull) {
        // Within both filters' width, a drill's filter would take the other's holes too.
        (Some(a), Some(b)) if (a - b).abs() <= 2.0 * SIZE_TOLERANCE + 1e-9 => vec![(SCREW_DRILL, "Front Holes", (a + b) / 2.0)],
        (a, b) => a.map(|d| (SCREW_DRILL, "Screw Holes", d)).into_iter().chain(b.map(|d| (PULL_DRILL, "Pull Holes", d))).collect(),
    }
}

/// The bits the run owns for this form: the end mill, unless a design tool was picked, and the
/// drills.
pub fn own_bits(s: &Spec, tool: Option<&DesignTool>) -> Vec<OwnBit> {
    let bit = |name: &str, kind: &str, diameter| OwnBit { name: name.into(), kind: kind.into(), diameter, angle_deg: None };
    let mut out = Vec::new();
    if tool.is_none() {
        out.push(bit(MILL, "end_mill", s.bit));
    }
    out.extend(drills(s).into_iter().map(|(name, _, d)| bit(name, "drill", d)));
    out
}

/// The tools a run cuts with, by name: the end mill's, the drills', then the engraving tool's.
pub fn used(s: &Spec, tool: Option<&DesignTool>, engrave: Option<&DesignTool>) -> Vec<String> {
    let mut out = vec![tool.map_or_else(|| MILL.to_string(), |t| t.name.clone())];
    out.extend(drills(s).into_iter().map(|(name, ..)| name.to_string()));
    out.extend(engrave.map(|t| t.name.clone()));
    out
}

/// "DB - Dados (0.25 in deep)": the depth in the form's units.
pub fn depth_name(name: &str, depth: f64, inches: bool) -> String {
    let trim = |v: String| v.trim_end_matches('0').trim_end_matches('.').to_string();
    let d = if inches { format!("{} in", trim(format!("{:.4}", depth / INCH))) } else { format!("{} mm", trim(format!("{depth:.2}"))) };
    format!("{PREFIX}{name} ({d} deep)")
}

/// One toolpath the run asks for: the command that makes it, its name, the sketch it cuts (every
/// closed shape in it: a drill's diameter filter picks its own holes), its parameters less
/// `sources`, whether it is written turned off, and whether it follows the sketch's open curves
/// (the labels' strokes) rather than its closed shapes.
#[derive(Debug)]
pub struct Cut {
    pub command: &'static str,
    pub name: String,
    pub sketch: &'static str,
    pub params: Value,
    pub off: bool,
    pub curves: bool,
}

/// The sketch's recorded curve ids, as a toolpath's source: the lines the label engrave follows.
pub fn picked_curves(sketch: u64, curves: &[String]) -> Value {
    json!([{ "type": "curves", "sketch": sketch, "curves": curves }])
}

/// Every closed profile of a sketch, as a toolpath's source.
pub fn all_profiles(sketch: u64) -> Value {
    json!([{ "type": "profiles", "sketch": sketch, "loops": [] }])
}

fn pocket(name: String, sketch: &'static str, depth: f64, tool: &str) -> Cut {
    let params =
        json!({ "name": name.clone(), "tool": tool, "depth": depth, "style": "offset", "allowance": 0.0, "final_pass": 0.0, "ramp_angle_deg": 0.0 });
    Cut { command: "routing.toolpath.pocket", name, sketch, params, off: false, curves: false }
}

fn profile(name: String, sketch: &'static str, depth: f64, tool: &str, off: bool) -> Cut {
    let mut params = json!({
        "name": name.clone(), "tool": tool, "depth": depth, "side": "outside", "direction": "climb",
        "allowance": 0.0, "final_pass": 0.0, "ramp_angle_deg": 0.0,
    });
    // Tabs need some board under them: none on stock thinner than twice their thickness.
    if depth > 2.0 * TAB_THICKNESS {
        params["tab_spacing"] = json!(TAB_SPACING);
        params["tab_length"] = json!(TAB_LENGTH);
        params["tab_thickness"] = json!(TAB_THICKNESS);
    } else {
        params["tabs"] = json!(0);
    }
    Cut { command: "routing.toolpath.profile", name, sketch, params, off, curves: false }
}

/// The run's toolpaths, in cutting order, cut with `tool` (a picked design tool's name, or the
/// run's own end mill's).
pub fn cuts(s: &Spec, plan: &Plan, tool: &str, engrave: Option<&str>) -> Vec<Cut> {
    let mut v = Vec::new();
    if !plan.grooves.is_empty() {
        let what = if s.bottom.fit == Fit::Rabbet { "Bottom Rabbets" } else { "Bottom Grooves" };
        v.push(pocket(depth_name(what, s.bottom.depth, s.inches), GROOVES, s.bottom.depth, tool));
    }
    if let crate::joints::Joint::Dado { depth, .. } = s.joint {
        v.push(pocket(depth_name("Dados", depth, s.inches), DADOS, depth, tool));
    }
    if !plan.holes.is_empty() {
        let depth = s.thickness + DRILL_PAST;
        for (drill, what, d) in drills(s) {
            let name = depth_name(what, depth, s.inches);
            let params = json!({ "name": name.clone(), "tool": drill, "depth": depth, "peck": 2.0, "full_retract": true,
                "min_diameter": d - SIZE_TOLERANCE, "max_diameter": d + SIZE_TOLERANCE });
            v.push(Cut { command: "routing.toolpath.drill", name, sketch: HOLES, params, off: false, curves: false });
        }
    }
    // The labels, engraved before the parts are cut free, with the picked engraving tool: never
    // the cutting bit. `engrave_tool` refuses labels without one, so it is always there with them.
    if let (Some((_, depth)), Some(e)) = (s.labels, engrave) {
        for (what, sketch, have, off) in
            [("Part Labels Engrave", LABELS, &plan.labels, false), ("Bottom Label Engrave (own sheet)", BOTTOM_LABEL, &plan.bottom_label, true)]
        {
            if !have.is_empty() {
                let name = depth_name(what, depth, s.inches);
                let params = json!({ "name": name.clone(), "tool": e, "depth": depth, "fill": "none" });
                v.push(Cut { command: "routing.toolpath.quick_engrave", name, sketch, params, off, curves: true });
            }
        }
    }
    v.push(profile(depth_name("Parts Profile", s.thickness, s.inches), PARTS, s.thickness, tool, false));
    if plan.parts.iter().any(|p| !p.on_job) {
        v.push(profile(depth_name("Bottom Profile (own sheet)", s.bottom_thickness, s.inches), BOTTOM, s.bottom_thickness, tool, true));
    }
    v
}

/// What the run checks of the bit against what it cuts, before anything is drawn: the grooves
/// pocketed must be wider than it. The field named is the one that sets the bit.
pub fn check(s: &Spec, tool: Option<&DesignTool>) -> Result<(), PluginError> {
    let field = if tool.is_some() { "cut_tool" } else { "joint_bit" };
    if s.bottom.fit != Fit::Rabbet && s.bottom_thickness <= s.bit + 1e-9 {
        return Err(bad(
            field,
            format!(
                "the bottom's grooves are {} wide, the bottom's thickness: the {} bit that pockets them must be narrower",
                s.show(s.bottom_thickness),
                s.show(s.bit)
            ),
        ));
    }
    Ok(())
}

/// What the run says when the bit that cuts the parts out is wider than the gap between them: it
/// cuts into the next part. The gap is the form's, so it is said, never changed.
pub fn gap_warning(s: &Spec) -> Option<String> {
    (s.gap < s.bit - 1e-9).then(|| {
        format!(
            "the gap between the parts ({}) is narrower than the {} bit that cuts them out: it cuts into the next part. Make the gap at least {}",
            s.show(s.gap),
            s.show(s.bit),
            s.show(s.bit)
        )
    })
}

/// What the run says of its toolpaths: the drills going past the material on purpose, and the
/// bottom's profile on its own sheet.
pub fn notes(s: &Spec, plan: &Plan) -> Vec<String> {
    let mut out = Vec::new();
    if !plan.holes.is_empty() {
        out.push(format!(
            "the holes are drilled {} past the parts' underside so the drill's point clears them: G-code export warns that they cut into the bed. Cut on a spoilboard",
            s.show(DRILL_PAST)
        ));
    }
    out.extend(bottom_note(s, plan));
    out
}

fn bottom_note(s: &Spec, plan: &Plan) -> Option<String> {
    plan.parts.iter().any(|p| !p.on_job).then(|| {
        format!(
            "the bottom's profile is written turned off, {} deep, off the job's material: cut the bottom from its own {} sheet, with a job of that thickness",
            s.show(s.bottom_thickness),
            s.show(s.bottom_thickness)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawer::plan;

    fn spec(p: Value) -> Spec {
        Spec::from_form(&p).unwrap()
    }

    fn names(p: Value) -> Vec<String> {
        let s = spec(p);
        cuts(&s, &plan(&s, [0.0, 0.0]), MILL, None).iter().map(|c| c.name.clone()).collect()
    }

    fn shop() -> Vec<DesignTool> {
        let t = |name: &str, kind: &str, diameter, n: u32| DesignTool {
            id: format!("id-{name}"),
            name: name.into(),
            kind: kind.into(),
            diameter,
            numbers: vec![n],
            angle_deg: 0.0,
            tip_diameter: 0.0,
        };
        vec![t("1/4 in end mill", "end_mill", 6.35, 2), t("60 deg V-bit", "v_bit", 12.7, 5), t("1/8 in end mill", "end_mill", 3.175, 1)]
    }

    #[test]
    fn the_defaults_pocket_drill_then_cut_free() {
        assert_eq!(
            names(json!({})),
            [
                "DB - Bottom Grooves (0.25 in deep)",
                "DB - Dados (0.25 in deep)",
                "DB - Screw Holes (0.5394 in deep)",
                "DB - Parts Profile (0.5 in deep)",
                "DB - Bottom Profile (own sheet) (0.25 in deep)"
            ]
        );
        let s = spec(json!({}));
        let c = cuts(&s, &plan(&s, [0.0, 0.0]), MILL, None);
        assert!(c[4].off && c.iter().take(4).all(|c| !c.off), "only the own sheet's profile is off");
        assert_eq!(c[3].params["tab_spacing"], 150.0);
        assert_eq!(c[4].params["tab_spacing"], 150.0, "6.35 mm is just more than twice the tabs' 3 mm");
        let thin = spec(json!({"units": "mm", "bottom_thickness": "5"}));
        assert_eq!(cuts(&thin, &plan(&thin, [0.0, 0.0]), MILL, None).last().unwrap().params["tabs"], 0, "a 5 mm bottom is too thin for tabs");
        assert_eq!(c[2].params["tool"], SCREW_DRILL);
    }

    #[test]
    fn butt_corners_have_no_dados_and_a_rabbet_is_named() {
        let n = names(json!({"joint": "butt", "bottom_fit": "rabbet", "bottom_thickness": "12.7", "front_style": "integral", "units": "mm"}));
        assert_eq!(n, ["DB - Bottom Rabbets (6.35 mm deep)", "DB - Parts Profile (12.7 mm deep)"]);
    }

    #[test]
    fn screw_and_pull_holes_of_two_sizes_take_two_drills() {
        let s = spec(
            json!({"units": "mm", "width": "400", "height": "150", "thickness": "15", "pull": "handle", "pull_diameter": "5", "screw_diameter": "4"}),
        );
        assert_eq!(drills(&s), vec![(SCREW_DRILL, "Screw Holes", 4.0), (PULL_DRILL, "Pull Holes", 5.0)]);
        let c = cuts(&s, &plan(&s, [0.0, 0.0]), MILL, None);
        let pull = c.iter().find(|c| c.name.starts_with("DB - Pull Holes")).unwrap();
        assert_eq!(pull.params["tool"], PULL_DRILL);
        assert!(
            (pull.params["min_diameter"].as_f64().unwrap() - 4.99).abs() < 1e-9
                && (pull.params["max_diameter"].as_f64().unwrap() - 5.01).abs() < 1e-9
        );
        assert!((pull.params["depth"].as_f64().unwrap() - 16.0).abs() < 1e-9, "through, and 1 mm past");
        let bits: Vec<String> = own_bits(&s, None).into_iter().map(|b| format!("{} {} {}", b.name, b.kind, b.diameter)).collect();
        assert_eq!(bits, ["DB_EndMill end_mill 3.175", "DB_ScrewDrill drill 4", "DB_PullDrill drill 5"]);
        let integral = spec(json!({"front_style": "integral", "pull": "knob"}));
        assert_eq!(drills(&integral), vec![(PULL_DRILL, "Pull Holes", 4.7625)]);
        assert!(drills(&spec(json!({"front_style": "integral"}))).is_empty());
    }

    #[test]
    fn hole_sizes_within_the_filters_are_drilled_once() {
        let close = spec(
            json!({"units": "mm", "width": "400", "height": "150", "thickness": "15", "pull": "knob", "pull_diameter": "4.765", "screw_diameter": "4.7625"}),
        );
        let one = drills(&close);
        assert!(one.len() == 1 && (one[0].2 - 4.76375).abs() < 1e-9, "{one:?}");
        let c = cuts(&close, &plan(&close, [0.0, 0.0]), MILL, None);
        let d = c.iter().find(|c| c.command == "routing.toolpath.drill").unwrap();
        let (lo, hi) = (d.params["min_diameter"].as_f64().unwrap(), d.params["max_diameter"].as_f64().unwrap());
        assert!(lo <= 4.7625 && hi >= 4.765, "one drill takes both");
        // Further apart, the two filters don't meet.
        let apart = spec(
            json!({"units": "mm", "width": "400", "height": "150", "thickness": "15", "pull": "knob", "pull_diameter": "4.7835", "screw_diameter": "4.7625"}),
        );
        let c = cuts(&apart, &plan(&apart, [0.0, 0.0]), MILL, None);
        let f: Vec<(f64, f64)> = c
            .iter()
            .filter(|c| c.command == "routing.toolpath.drill")
            .map(|c| (c.params["min_diameter"].as_f64().unwrap(), c.params["max_diameter"].as_f64().unwrap()))
            .collect();
        assert_eq!(f.len(), 2);
        assert!(f[0].1 < f[1].0, "{f:?}");
    }

    #[test]
    fn labels_are_engraved_with_the_picked_tool_before_the_parts_are_cut_free() {
        let list = json!({"tools": [{"id": "v", "name": "60 deg V-bit", "kind": "v_bit", "diameter": 12.7, "numbers": [{"machine": "", "number": 5}]},
            {"id": "e", "name": "1/4 in end mill", "kind": "end_mill", "diameter": 6.35, "numbers": [{"machine": "", "number": 2}]}]});
        let tools = design_tools(&list);
        let p = json!({"labels_enable": true, "engrave_tool": "T5"});
        let s = spec(p.clone());
        let e = engrave_tool(&s, &tools, &p).unwrap().unwrap();
        assert_eq!(e.name, "60 deg V-bit");
        let c = cuts(&s, &plan(&s, [0.0, 0.0]), MILL, Some(&e.name));
        let n: Vec<&str> = c.iter().map(|c| c.name.as_str()).collect();
        let at = |w: &str| n.iter().position(|x| x.contains(w)).unwrap();
        assert!(at("Screw Holes") < at("Part Labels Engrave") && at("Part Labels Engrave") < at("Parts Profile"), "{n:?}");
        let lab = &c[at("Part Labels Engrave")];
        assert!(lab.curves && !lab.off && lab.params["tool"] == "60 deg V-bit" && lab.params["depth"] == 0.79375);
        assert!(c[at("Bottom Label Engrave (own sheet)")].off, "the own sheet's label goes with its profile, turned off");
        assert_eq!(used(&s, None, Some(e)).last().unwrap(), "60 deg V-bit");
        // None picked, or an end mill: refused on the field.
        for bad_pick in [json!({"labels_enable": true}), json!({"labels_enable": true, "engrave_tool": "T2"})] {
            let err = engrave_tool(&spec(bad_pick.clone()), &tools, &bad_pick).unwrap_err();
            assert!(matches!(err, PluginError::InvalidInput(ref f) if f.field == "engrave_tool"), "{err}");
        }
        // Labels off: no tool needed, and no engrave.
        let off = spec(json!({}));
        assert!(engrave_tool(&off, &tools, &json!({})).unwrap().is_none());
        assert!(!cuts(&off, &plan(&off, [0.0, 0.0]), MILL, None).iter().any(|c| c.curves));
    }

    #[test]
    fn engraving_tools_cut_as_wide_as_their_shape_at_the_depth() {
        let t = |kind: &str, diameter, angle_deg, tip_diameter| DesignTool {
            id: String::new(),
            name: String::new(),
            kind: kind.into(),
            diameter,
            numbers: vec![],
            angle_deg,
            tip_diameter,
        };
        // A 60 degree V-bit 1 mm deep: 2 tan 30 = 1.1547.
        assert!((cut_width(&t("v_bit", 12.7, 60.0, 0.0), 1.0) - 1.1547).abs() < 1e-4);
        assert!((cut_width(&t("v_bit", 12.7, 60.0, 0.5), 1.0) - 1.6547).abs() < 1e-4);
        assert_eq!(cut_width(&t("v_bit", 3.0, 90.0, 0.0), 5.0), 3.0, "never wider than the tool");
        // A 1/4 in ball nose 1/32 in deep: 2 sqrt(3.175² − 2.381²) = 4.2.
        assert!((cut_width(&t("ball_nose", 6.35, 0.0, 0.0), 0.79375) - 4.2).abs() < 0.01);
        assert_eq!(cut_width(&t("ball_nose", 6.35, 0.0, 0.0), 4.0), 6.35);
        // A tapered ball nose with a 1 mm ball, 10 degrees, 2 mm deep: the ball, then the taper.
        let w = cut_width(&t("tapered_ball_nose", 6.35, 10.0, 1.0), 2.0);
        assert!((w - (1.0 + 2.0 * 1.5 * 5f64.to_radians().tan())).abs() < 1e-9, "{w}");
        assert_eq!(cut_width(&t("v_bit", 6.35, 0.0, 0.0), 1.0), 6.35, "no angle: the full diameter");
    }

    #[test]
    fn the_runs_own_bits_are_not_design_tools() {
        let list = json!({"tools": [{"id": "a", "name": "DB_EndMill", "kind": "end_mill", "diameter": 3.175, "numbers": []},
            {"id": "b", "name": "1/4 in end mill", "kind": "end_mill", "diameter": 6.35, "numbers": []}]});
        assert_eq!(design_tools(&list).iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["1/4 in end mill"]);
    }

    #[test]
    fn a_picked_tool_is_checked_and_sizes_the_joints() {
        let shop = shop();
        let t = picked(&shop, Some("T2")).unwrap().unwrap();
        assert_eq!(t.name, "1/4 in end mill");
        let s = spec(with_tool(&json!({"bottom_thickness": "1/2"}), Some(t)));
        assert!((s.bit - 6.35).abs() < 1e-9);
        assert!(own_bits(&s, Some(t)).iter().all(|b| b.kind == "drill"), "the design's mill is used as it is");
        assert_eq!(used(&s, Some(t), None)[0], "1/4 in end mill");
        let e = picked(&shop, Some("60 deg V-bit")).err().unwrap();
        assert!(format!("{e:?}").contains("need an end mill"), "{e:?}");
        let e = picked(&shop, Some("T9")).err().unwrap();
        assert!(format!("{e:?}").contains("1/4 in end mill, 1/8 in end mill"), "{e:?}");
        assert_eq!(picked(&shop, None).unwrap(), None);
        assert_eq!(tool_key(&json!({"cut_tool": "auto"})), None);
        assert_eq!(tool_key(&json!({"cut_tool": "T2"})).as_deref(), Some("T2"));
    }

    #[test]
    fn a_groove_no_wider_than_the_bit_is_refused() {
        let shop = shop();
        let t = picked(&shop, Some("T2")).unwrap();
        let s = spec(with_tool(&json!({}), t));
        let e = check(&s, t).err().unwrap();
        assert!(format!("{e:?}").contains("cut_tool") && format!("{e:?}").contains("narrower"), "{e:?}");
        assert!(check(&spec(json!({})), None).is_ok(), "the 1/8 in default fits a 1/4 in groove");
        assert!(check(&spec(with_tool(&json!({"bottom_fit": "rabbet"}), t)), t).is_ok(), "a rabbet runs out under the parts");
    }

    #[test]
    fn a_gap_narrower_than_the_bit_is_said() {
        assert!(gap_warning(&spec(json!({"gap": "1/16"}))).unwrap().contains("Make the gap at least 0.125 in"));
        assert!(gap_warning(&spec(json!({}))).is_none());
    }

    #[test]
    fn depths_are_named_in_the_forms_units() {
        assert_eq!(depth_name("Dados", 6.35, true), "DB - Dados (0.25 in deep)");
        assert_eq!(depth_name("Dados", 4.7625, true), "DB - Dados (0.1875 in deep)");
        assert_eq!(depth_name("Dados", 25.4, true), "DB - Dados (1 in deep)");
        assert_eq!(depth_name("Dados", 6.0, false), "DB - Dados (6 mm deep)");
        assert_eq!(depth_name("Dados", 6.35, false), "DB - Dados (6.35 mm deep)");
    }
}

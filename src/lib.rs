//! SolidCraft's "CAMCarve Drawer Box" plugin: a dialog of a drawer box's sizes that draws its
//! parts laid flat as sketches on the job's material, sized from the box or from its opening,
//! lists them as a cut list, and writes their toolpaths into the design's routing job. Every
//! sketch it draws is named `DB_…`, every toolpath `DB - …`; a re-run deletes the last run's first.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo))]

wit_bindgen::generate!({ world: "drawerbox", path: "wit/plugin.wit" });

use craft::plugin::commands;
use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use serde_json::{Value, json};
use std::cell::Cell;

mod bottom;
mod drawer;
mod font;
mod form;
mod front;
mod geom;
mod job;
mod joints;
mod materials;
mod model;
mod own_bits;
mod routing;
mod slides;
mod starters;
mod suggest;
mod tools;

use materials::Material;
use own_bits::BitPlan;
use routing::{BOTTOM, DADOS, GROOVES, HOLES, PARTS};
use std::collections::HashMap;

struct Plugin;

/// Each dialog field's default, written with the manifest by tools/manifest.py.
const DEFAULTS: &str = include_str!("defaults.json");

const ENTRY: &str = "drawer-box";

/// Every sketch and feature this plugin makes starts with this.
const PREFIX: &str = "DB_";

fn bad(field: &str, reason: impl Into<String>) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.into() })
}

thread_local! {
    /// Host commands this run has made so far.
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// The most host commands a run makes.
const CALL_BUDGET: usize = 250;

fn run(cmd: &str, params: &Value) -> Result<Value, PluginError> {
    if CALLS.get() >= CALL_BUDGET {
        return Err(PluginError::LimitExceeded(format!("this run has made {CALL_BUDGET} host commands")));
    }
    CALLS.set(CALLS.get() + 1);
    let reply = commands::run(cmd, &params.to_string())?;
    serde_json::from_str(&reply)
        .map_err(|e| PluginError::CommandFailed(CommandFailure { command: cmd.into(), reason: format!("reply is not JSON: {e}") }))
}

/// The last run's sketches and features, newest first: named `DB_…`, or a toolpath's drawing,
/// named after its toolpath, `DB - … toolpath`.
fn last_run() -> Result<Vec<String>, PluginError> {
    let doc = run("document.inspect", &json!({ "timeline": "summary", "bodies": false }))?;
    Ok(doc["timeline"]
        .as_array()
        .map(|tl| {
            tl.iter()
                .rev()
                .filter_map(|f| f["name"].as_str())
                .filter(|n| n.starts_with(PREFIX) || n.starts_with(routing::PREFIX))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default())
}

/// A sketch of open strokes (the labels), with the curve ids its lines made: the engrave follows them.
fn draw_strokes(name: &str, strokes: &[Vec<geom::P>]) -> Result<(u64, Vec<String>), PluginError> {
    run("sketch.create", &json!({ "plane": "XY", "name": name }))?;
    let mut curves = Vec::new();
    for points in strokes {
        let made = run("sketch.line", &json!({ "points": points, "closed": false }))?;
        curves.extend(made["created"]["curves"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)));
    }
    Ok((finish()?, curves))
}

/// A sketch of closed outlines on the material's top; its id.
fn draw<'a>(name: &str, outlines: impl Iterator<Item = &'a Vec<geom::P>>) -> Result<u64, PluginError> {
    run("sketch.create", &json!({ "plane": "XY", "name": name }))?;
    for points in outlines {
        run("sketch.line", &json!({ "points": points, "closed": true }))?;
    }
    finish()
}

fn finish() -> Result<u64, PluginError> {
    let done = run("sketch.finish", &json!({}))?;
    done["sketch"].as_u64().ok_or_else(|| bad("sketch.finish", "its reply has no sketch id"))
}

/// The job's machine, as `routing.list` gives it; empty when it names none.
fn machine_of(list: &Value) -> &str {
    list["machine_name"].as_str().map(str::trim).unwrap_or_default()
}

/// The host calls drawing takes: a create and a finish a sketch, one a shape.
fn draw_calls(plan: &drawer::Plan) -> usize {
    let sketch = |n: usize| if n == 0 { 0 } else { 2 + n };
    let on = plan.parts.iter().filter(|p| p.on_job).count();
    sketch(on)
        + sketch(plan.parts.len() - on)
        + sketch(plan.dados.len())
        + sketch(plan.grooves.len())
        + sketch(plan.holes.len())
        + sketch(plan.labels.len())
        + sketch(plan.bottom_label.len())
}

/// The toolpath phase: the bits the run owns added or set to the form's sizes, the toolpaths
/// written over the drawn sketches in cutting order (the own sheet's profile turned off), then
/// computed all in one wait. A toolpath that fails to compute is said, not fatal: the drawing
/// stands. Returns the toolpath names made.
fn toolpath_phase(
    bits: &BitPlan,
    cuts: &[routing::Cut],
    drawn: &HashMap<&str, u64>,
    strokes: &HashMap<&str, Vec<String>>,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, PluginError> {
    for (cmd, params) in &bits.calls {
        run(cmd, params)?;
    }
    let mut made = Vec::new();
    for c in cuts {
        let Some(&id) = drawn.get(c.sketch) else { continue };
        let mut params = c.params.clone();
        params["sources"] = if c.curves {
            match strokes.get(c.sketch) {
                Some(curves) if !curves.is_empty() => routing::picked_curves(id, curves),
                _ => continue,
            }
        } else {
            routing::all_profiles(id)
        };
        run(c.command, &params)?;
        if c.off {
            run("routing.toolpath.enable", &json!({ "toolpath": c.name, "enabled": false }))?;
        }
        made.push(c.name.clone());
    }
    let regen = run("routing.toolpath.regenerate", &json!({ "wait": true }))?;
    if regen["running"].as_bool().unwrap_or(false) {
        warnings.push("a regeneration was already under way: the toolpaths are computed when it finishes".into());
    }
    for why in ["failed", "skipped"] {
        for e in regen[why].as_array().into_iter().flatten() {
            let name = e["name"].as_str().unwrap_or("a toolpath");
            let why = e["why"].as_str().unwrap_or("no reason given");
            warnings.push(format!("the toolpath {name} was not computed ({why})"));
        }
    }
    warnings.extend(materials::cutting_warnings(&run("routing.list", &json!({}))?, |n| made.iter().any(|m| m == n)));
    Ok(made)
}

/// Build the 3D model over the drawn sketches, and check the assembled drawer's joints. A step
/// SolidCraft refuses stops the model with a warning: the drawings and toolpaths don't need it.
fn build_model(s: &drawer::Spec, plan: &drawer::Plan, assemble: bool, warnings: &mut Vec<String>) -> Result<Value, PluginError> {
    // The bodies made so far: a stopped model leaves them in the design, uncut.
    let mut made: Vec<Value> = Vec::new();
    for (cmd, params) in model::steps(s, plan, assemble) {
        match run(&cmd, &params) {
            Ok(_) => {
                if params["operation"] == "new_body" {
                    made.extend(params["body_names"].as_array().into_iter().flatten().cloned());
                }
            }
            Err(PluginError::CommandFailed(f)) => {
                let what = params["name"].as_str().unwrap_or(&cmd).trim_start_matches(model::FEATURE).trim().to_lowercase();
                warnings.push(format!("the 3D model stopped at the {what}: {}", f.reason));
                return Ok(json!({ "bodies": made }));
            }
            Err(e) => return Err(e),
        }
    }
    let mut out = json!({ "bodies": model::body_names(plan) });
    if assemble {
        // A check SolidCraft refuses is said, not fatal: the model and the toolpaths stand.
        let check = match run("inspect.clearance", &model::check_params(plan)) {
            Ok(c) => c,
            Err(PluginError::CommandFailed(f)) => {
                warnings.push(format!("the assembled drawer's joints were not checked: {}", f.reason));
                return Ok(out);
            }
            Err(e) => return Err(e),
        };
        let (overlaps, gaps) = model::read_check(plan, &check);
        warnings.extend(model::check_warnings(&overlaps, &gaps));
        out["assembled"] = json!(plan.parts.iter().map(model::assembled).collect::<Vec<_>>());
        out["overlaps"] = json!(overlaps);
        out["gaps"] = json!(gaps);
    }
    Ok(out)
}

fn build(p: &Value) -> Result<Value, PluginError> {
    // A starter's sizes over the form's, as the dialog shows them held.
    let p = &starters::with_starter(p);
    let starter_notes = starters::differences(p);
    let toolpaths = form::flag(p, "create_toolpaths", true)?;
    let modelled = form::flag(p, "create_model", true)?;
    let assemble = modelled && form::flag(p, "model_assembled", true)?;
    // The design's routing job, read once (it never fails: a design with no job lists nothing):
    // its tools are what a Tool field picks, and this plugin's toolpaths from the last run are
    // removed by name. A picked tool sizes the joints, so it is read before the form.
    // Read with toolpaths off too: the last run's toolpaths go with its sketches either way.
    let list = run("routing.list", &json!({}))?;
    let designs = routing::design_tools(&list);
    let key = routing::tool_key(p).filter(|_| toolpaths);
    let tool = routing::picked(&designs, key.as_deref())?;
    // The suggested sizes, for the form as entered; with Apply suggested sizes on, the form takes
    // them (each named in the reply), up to three rounds as one change can lead to another.
    let entered = routing::with_tool(p, tool);
    let first = drawer::Spec::from_form(&entered)?;
    let suggestions: Vec<Value> = suggest::all(&first, toolpaths).iter().map(|g| g.to_json(&first)).collect();
    let mut form = entered;
    let mut applied = Vec::new();
    if form::flag(p, "apply_suggestions", false)? {
        for _ in 0..3 {
            let now = drawer::Spec::from_form(&form)?;
            let list = suggest::all(&now, toolpaths);
            if list.is_empty() {
                break;
            }
            applied.extend(list.iter().map(|g| g.applied(&now)));
            form = suggest::apply(&form, &list);
        }
    }
    let mut spec = drawer::Spec::from_form(&form)?;
    if toolpaths {
        routing::check(&spec, tool)?;
    }
    // The engraving tool, before the labels are placed: they keep clear by its cut's width.
    let engrave = if toolpaths { routing::engrave_tool(&spec, &designs, p)? } else { None };
    if let (Some(t), Some((_, depth))) = (engrave, spec.labels) {
        spec.engrave_width = routing::cut_width(t, depth);
    }
    // The design's job, which the parts are laid out on: read before they are.
    let held = run("routing.job_setup", &json!({}))?;
    let corner = job::corner(&held);
    let plan = drawer::plan(&spec, corner);
    let parts = &plan.parts;
    if let Some(why) = &plan.label_fault {
        return Err(bad("label_height", why.clone()));
    }
    let need = drawer::material_size(&spec, parts, corner);
    let (mut warnings, slide) = spec.slide.check(&spec);
    warnings.splice(0..0, starter_notes);
    warnings.extend(spec.notch_warning());
    warnings.extend(drawer::relief_warning(&plan));
    // With toolpaths, the profile's bit needs the wider gap: that warning says it (below).
    if !(toolpaths && routing::gap_warning(&spec).is_some()) {
        warnings.extend(spec.gap_warning());
    }
    warnings.extend(spec.finger_notch_warning());
    warnings.extend(spec.recess_warning());
    warnings.extend(spec.groove_warning());
    warnings.extend(spec.open_dado_warning());
    warnings.extend(spec.front.warning());
    warnings.extend(job::warnings(&spec, need, &held));
    let cut_with = tool.map_or_else(|| routing::MILL.to_string(), |t| t.name.clone());
    let cuts = if toolpaths { routing::cuts(&spec, &plan, &cut_with, engrave.map(|t| t.name.as_str())) } else { Vec::new() };
    let stale: Vec<String> = list["toolpaths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["name"].as_str())
        .filter(|n| n.starts_with(routing::PREFIX))
        .map(String::from)
        .collect();
    let last = last_run()?;
    // The material the toolpaths cut, and the bits the run owns with their speeds and feeds.
    let database = if toolpaths { run("routing.material.list", &json!({}))? } else { Value::Null };
    let job_material = Material::of_job(&list, &database);
    let changed = if toolpaths { materials::picked(p, &job_material, &database) } else { None };
    let own = routing::own_bits(&spec, tool);
    let used = routing::used(&spec, tool, engrave);
    let bits = if toolpaths {
        let library = run("routing.library.list", &own_bits::starter_library())?;
        own_bits::plan_bits(&own, &list, &library, changed.as_ref().unwrap_or(&job_material), machine_of(&list))
    } else {
        BitPlan::default()
    };
    // Everything the run will ask of SolidCraft, counted before it changes anything.
    let needed = CALLS.get()
        + stale.len()
        + last.len()
        + 1
        + draw_calls(&plan)
        + if modelled { model::MAX_CALLS } else { 0 }
        + if toolpaths { bits.calls.len() + cuts.len() + cuts.iter().filter(|c| c.off).count() + 2 } else { 0 };
    if needed > CALL_BUDGET {
        // The labels are blamed only when the drawer fits without them.
        let label_calls = usize::from(!plan.labels.is_empty()) * (2 + plan.labels.len())
            + usize::from(!plan.bottom_label.is_empty()) * (2 + plan.bottom_label.len())
            + cuts.iter().filter(|c| c.curves).map(|c| 1 + usize::from(c.off)).sum::<usize>();
        let model_calls = if modelled { model::MAX_CALLS } else { 0 };
        let (field, fix) = if needed - label_calls <= CALL_BUDGET {
            ("labels_enable", "turn the part labels off")
        } else if needed - model_calls <= CALL_BUDGET {
            ("create_model", "turn the 3D model off")
        } else {
            ("screw_count", "use fewer holes")
        };
        return Err(bad(field, format!("this drawer takes {needed} host commands, more than a run can make ({CALL_BUDGET}): {fix}")));
    }
    if toolpaths {
        warnings.extend(routing::gap_warning(&spec));
        if let Some(to) = &changed {
            warnings.extend(materials::change_warning(&job_material, to, &list, |n| n.starts_with(routing::PREFIX)));
        }
        warnings.extend(BitPlan::lines(&bits.warnings, &used));
    }
    for name in &stale {
        run("routing.toolpath.delete", &json!({ "toolpath": name }))?;
    }
    for name in &last {
        run("timeline.delete", &json!({ "feature": name }))?;
    }
    let mut setup = job::setup_call(&spec, need, &held);
    if let Some(to) = &changed {
        setup.get_or_insert_with(|| json!({}))["material_name"] = json!(to.name);
    }
    if let Some(call) = &setup {
        run("routing.job_setup", call)?;
    }
    let mut drawn = HashMap::new();
    drawn.insert(PARTS, draw(PARTS, parts.iter().filter(|p| p.on_job).map(|p| &p.outline))?);
    if !plan.dados.is_empty() {
        drawn.insert(DADOS, draw(DADOS, plan.dados.iter())?);
    }
    if !plan.grooves.is_empty() {
        drawn.insert(GROOVES, draw(GROOVES, plan.grooves.iter())?);
    }
    if !plan.holes.is_empty() {
        run("sketch.create", &json!({ "plane": "XY", "name": HOLES }))?;
        for h in &plan.holes {
            run("sketch.circle.center", &json!({ "center": h.at, "radius": h.diameter / 2.0 }))?;
        }
        drawn.insert(HOLES, finish()?);
    }
    if parts.iter().any(|p| !p.on_job) {
        drawn.insert(BOTTOM, draw(BOTTOM, parts.iter().filter(|p| !p.on_job).map(|p| &p.outline))?);
    }
    let mut strokes = HashMap::new();
    for (name, have) in [(routing::LABELS, &plan.labels), (routing::BOTTOM_LABEL, &plan.bottom_label)] {
        if !have.is_empty() {
            let (id, curves) = draw_strokes(name, have)?;
            drawn.insert(name, id);
            strokes.insert(name, curves);
        }
    }
    let model = if modelled { build_model(&spec, &plan, assemble, &mut warnings)? } else { json!({ "bodies": [] }) };
    let made = if toolpaths { toolpath_phase(&bits, &cuts, &drawn, &strokes, &mut warnings)? } else { Vec::new() };
    let [w, h, d] = [spec.width, spec.height, spec.depth].map(|v| spec.show(v));
    let mut out = json!({
        "box": { "width": w, "height": h, "depth": d },
        "opening": spec.opening.map(|o| json!({ "width": spec.show(o[0]), "height": spec.show(o[1]), "depth": spec.show(o[2]) })),
        "slide": slide,
        "joint": spec.joint.describe(|v| spec.show(v)),
        "bottom": spec.bottom.describe(|v| spec.show(v)),
        "front": spec.front.describe(|v| spec.show(v)),
        "front_holes": spec.front_holes().iter().map(|h| json!({ "along": spec.show(h.at[0]), "up": spec.show(h.at[1]), "diameter": spec.show(h.diameter) })).collect::<Vec<_>>(),
        "cut_list": drawer::cut_list(&spec, parts),
        "toolpaths": made,
        "bodies": model["bodies"],
        "starter": starters::picked(p).map(|s| s.title),
        "suggestions": suggestions,
        "applied": applied,
    });
    for k in ["assembled", "overlaps", "gaps"] {
        if let Some(v) = model.get(k) {
            out[k] = v.clone();
        }
    }
    if toolpaths {
        let material = changed.as_ref().unwrap_or(&job_material);
        out["cut_with"] = json!(used);
        out["speeds_and_feeds"] = json!(BitPlan::lines(&bits.copied, &used));
        out["material"] = json!(material.is_named().then_some(&material.name));
        out["toolpath_notes"] = json!(routing::notes(&spec, &plan));
    }
    out["warnings"] = json!(warnings);
    Ok(out)
}

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let p: Value =
            if params.trim().is_empty() { json!({}) } else { serde_json::from_str(&params).map_err(|e| bad("params", format!("not JSON: {e}")))? };
        if !p.is_object() {
            return Err(bad("params", "must be a JSON object"));
        }
        match entry.as_str() {
            ENTRY => build(&p).map(|v| v.to_string()),
            other => Err(PluginError::Unsupported(format!("unknown entry {other}"))),
        }
    }
}

impl exports::craft::plugin::dialog_provider::Guest for Plugin {
    /// The length fields' defaults in the units picked, so switching Units converts those still
    /// at their default; the picked slide's clearances; and the Cutting tool and Material fields,
    /// from the design's routing job. It only reads the design.
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        if entry != ENTRY {
            return Ok("{}".into());
        }
        let entered: Value = serde_json::from_str(&values).unwrap_or_else(|_| json!({}));
        // The rest of the hook reads the form as a picked starter fills it in.
        let mut values = starters::held(&entered);
        let inches = form::text(&values, "units").unwrap_or("in") != "mm";
        let defaults: Value = serde_json::from_str(DEFAULTS).unwrap_or_default();
        let mut out = form::length_defaults(&defaults, inches);
        slides::hook_defaults(&values, &mut out);
        starters::patches(&entered, &mut out);
        // The Tool field and the material, from the design's routing job. The hook runs as a read
        // entry: `routing.list` never fails, and the fields stay as the manifest has them when it
        // cannot be read.
        let read = |cmd: &str| run(cmd, &json!({})).unwrap_or_default();
        if let Ok(list) = run("routing.list", &json!({})) {
            let default = tools::default_mill(&values, &list);
            if let Some(name) = &default {
                values["cut_tool"] = json!(name);
            }
            let database = read("routing.material.list");
            let job = Material::of_job(&list, &database);
            let material = materials::picked(&values, &job, &database).unwrap_or_else(|| job.clone());
            let machine = machine_of(&list);
            if let Value::Object(tool_fields) = tools::fields(&values, &list, &material, machine) {
                out.extend(tool_fields);
            }
            if let (Some(name), Some(Value::Object(field))) = (default, out.get_mut("cut_tool")) {
                field.insert("value".into(), json!(name));
            }
            // The bits a run of the form as it stands would cut with; none while a field can't be read.
            let designs = routing::design_tools(&list);
            let (used, own) = routing::picked(&designs, routing::tool_key(&values).as_deref())
                .and_then(|t| {
                    drawer::Spec::from_form(&routing::with_tool(&values, t)).map(|s| {
                        let engrave = routing::engrave_tool(&s, &designs, &values).ok().flatten();
                        (routing::used(&s, t, engrave), routing::own_bits(&s, t))
                    })
                })
                .unwrap_or_default();
            let library = if own.is_empty() { Value::Null } else { run("routing.library.list", &own_bits::starter_library()).unwrap_or_default() };
            let lacking = own_bits::plan_bits(&own, &list, &library, &material, machine).lacking_of(used, &own, &list, &material, machine);
            out.insert("material".into(), materials::field(&job, &material, &lacking, &database));
        }
        Ok(Value::Object(out).to_string())
    }
}

export!(Plugin);

//! SolidCraft's "CAMCarve Drawer Box" plugin: a dialog of a drawer box's sizes that draws its
//! parts laid flat as sketches on the job's material, sized from the box or from its opening, and
//! lists them as a cut list. Every sketch it draws is named `DB_…`; a
//! re-run deletes the last run's first.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo))]

wit_bindgen::generate!({ world: "drawerbox", path: "wit/plugin.wit" });

use craft::plugin::commands;
use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use serde_json::{Value, json};
use std::cell::Cell;

mod bottom;
mod drawer;
mod form;
mod front;
mod geom;
mod job;
mod joints;
mod slides;

struct Plugin;

/// Each dialog field's default, written with the manifest by tools/manifest.py.
const DEFAULTS: &str = include_str!("defaults.json");

const ENTRY: &str = "drawer-box";

/// Every sketch and feature this plugin makes starts with this.
const PREFIX: &str = "DB_";
const PARTS: &str = "DB_Parts";
const DADOS: &str = "DB_Dados";
const GROOVES: &str = "DB_Grooves";
const BOTTOM: &str = "DB_Bottom";
const HOLES: &str = "DB_Holes";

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

/// Delete the last run's sketches and features, newest first.
fn cleanup() -> Result<(), PluginError> {
    let doc = run("document.inspect", &json!({ "timeline": "summary", "bodies": false }))?;
    if let Some(tl) = doc["timeline"].as_array() {
        for f in tl.iter().rev() {
            if f["name"].as_str().is_some_and(|n| n.starts_with(PREFIX)) {
                run("timeline.delete", &json!({ "feature": f["name"] }))?;
            }
        }
    }
    Ok(())
}

/// A sketch of closed outlines on the material's top.
fn draw<'a>(name: &str, outlines: impl Iterator<Item = &'a Vec<geom::P>>) -> Result<(), PluginError> {
    run("sketch.create", &json!({ "plane": "XY", "name": name }))?;
    for points in outlines {
        run("sketch.line", &json!({ "points": points, "closed": true }))?;
    }
    run("sketch.finish", &json!({}))?;
    Ok(())
}

fn build(p: &Value) -> Result<Value, PluginError> {
    let spec = drawer::Spec::from_form(p)?;
    // The design's job, which the parts are laid out on: read before they are.
    let held = run("routing.job_setup", &json!({}))?;
    let corner = job::corner(&held);
    let plan = drawer::plan(&spec, corner);
    let parts = &plan.parts;
    let need = drawer::material_size(&spec, parts, corner);
    let (mut warnings, slide) = spec.slide.check(&spec);
    warnings.extend(spec.notch_warning());
    warnings.extend(drawer::relief_warning(&plan));
    warnings.extend(spec.gap_warning());
    warnings.extend(spec.finger_notch_warning());
    warnings.extend(spec.recess_warning());
    warnings.extend(spec.groove_warning());
    warnings.extend(spec.open_dado_warning());
    warnings.extend(spec.front.warning());
    warnings.extend(job::warnings(&spec, need, &held));
    cleanup()?;
    if let Some(call) = job::setup_call(&spec, need, &held) {
        run("routing.job_setup", &call)?;
    }
    draw(PARTS, parts.iter().filter(|p| p.on_job).map(|p| &p.outline))?;
    if !plan.dados.is_empty() {
        draw(DADOS, plan.dados.iter())?;
    }
    if !plan.grooves.is_empty() {
        draw(GROOVES, plan.grooves.iter())?;
    }
    if !plan.holes.is_empty() {
        run("sketch.create", &json!({ "plane": "XY", "name": HOLES }))?;
        for h in &plan.holes {
            run("sketch.circle.center", &json!({ "center": h.at, "radius": h.diameter / 2.0 }))?;
        }
        run("sketch.finish", &json!({}))?;
    }
    if parts.iter().any(|p| !p.on_job) {
        draw(BOTTOM, parts.iter().filter(|p| !p.on_job).map(|p| &p.outline))?;
    }
    let [w, h, d] = [spec.width, spec.height, spec.depth].map(|v| spec.show(v));
    Ok(json!({
        "box": { "width": w, "height": h, "depth": d },
        "opening": spec.opening.map(|o| json!({ "width": spec.show(o[0]), "height": spec.show(o[1]), "depth": spec.show(o[2]) })),
        "slide": slide,
        "joint": spec.joint.describe(|v| spec.show(v)),
        "bottom": spec.bottom.describe(|v| spec.show(v)),
        "front": spec.front.describe(|v| spec.show(v)),
        "front_holes": spec.front_holes().iter().map(|h| json!({ "along": spec.show(h.at[0]), "up": spec.show(h.at[1]), "diameter": spec.show(h.diameter) })).collect::<Vec<_>>(),
        "cut_list": drawer::cut_list(&spec, parts),
        "warnings": warnings,
    }))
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
    /// at their default, and the picked slide's clearances. It only reads the form.
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        if entry != ENTRY {
            return Ok("{}".into());
        }
        let values: Value = serde_json::from_str(&values).unwrap_or_else(|_| json!({}));
        let inches = form::text(&values, "units").unwrap_or("in") != "mm";
        let defaults: Value = serde_json::from_str(DEFAULTS).unwrap_or_default();
        let mut out = form::length_defaults(&defaults, inches);
        slides::hook_defaults(&values, &mut out);
        Ok(Value::Object(out).to_string())
    }
}

export!(Plugin);

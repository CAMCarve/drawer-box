//! The design's routing job, as the drawer needs it: its material's corner, where the parts are
//! laid out from, its size, which only grows, and its thickness. Nothing here calls SolidCraft.

use crate::drawer::Spec;
use serde_json::{Value, json};

/// The design's job as a `routing.job_setup` read gives it, or None when it has none.
fn held_job(held: &Value) -> Option<&Value> {
    held.get("job").filter(|j| !j.is_null())
}

/// The corner of the design's job, where the parts are laid out from; the origin when it has none.
pub fn corner(held: &Value) -> [f64; 2] {
    let job = &held["job"];
    [job["x"].as_f64().unwrap_or(0.0), job["y"].as_f64().unwrap_or(0.0)]
}

/// The Job Setup write, or None when the design's job needs none. A design with no job gets one at
/// the origin with the size the parts need and the sides' thickness. A design that has one keeps
/// its corner, thickness and size: every other toolpath in it is placed by them. Its material only
/// grows, when the parts don't fit on it. [`warnings`] says what differed.
pub fn setup_call(s: &Spec, need: (f64, f64), held: &Value) -> Option<Value> {
    let (w, h) = need;
    let Some(job) = held_job(held) else {
        return Some(json!({ "width": w, "height": h, "thickness": s.thickness, "x": 0.0, "y": 0.0 }));
    };
    let (hw, hh) = (job["width"].as_f64().unwrap_or(0.0), job["height"].as_f64().unwrap_or(0.0));
    (w > hw + 1e-9 || h > hh + 1e-9).then(|| json!({ "width": w.max(hw), "height": h.max(hh) }))
}

/// What the run says when the design's job is not what the drawer would have set.
pub fn warnings(s: &Spec, need: (f64, f64), held: &Value) -> Vec<String> {
    let Some(job) = held_job(held) else { return Vec::new() };
    let u = |v: f64| s.show(v);
    let mut out = Vec::new();
    let [x, y] = corner(held);
    if x != 0.0 || y != 0.0 {
        out.push(format!("the design's job has its corner at {}, {}: the run keeps it and lays the parts out from there", u(x), u(y)));
    }
    let stock = job["thickness"].as_f64().unwrap_or(s.thickness);
    if (stock - s.thickness).abs() > 1e-6 {
        out.push(format!(
            "the design's job has {} thick material and the sides are {} thick: the run changes neither. Make the two the same",
            u(stock),
            u(s.thickness)
        ));
    }
    let (hw, hh) = (job["width"].as_f64().unwrap_or(0.0), job["height"].as_f64().unwrap_or(0.0));
    let (w, h) = need;
    if w > hw + 1e-9 || h > hh + 1e-9 {
        out.push(format!("the job's material grows to hold the parts: {} x {} becomes {} x {}", u(hw), u(hh), u(w.max(hw)), u(h.max(hh))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec::from_form(&json!({"units": "mm", "thickness": "12"})).unwrap()
    }

    #[test]
    fn a_design_without_a_job_gets_one_at_the_origin() {
        let call = setup_call(&spec(), (900.0, 800.0), &json!({"job": null})).unwrap();
        assert_eq!(call, json!({"width": 900.0, "height": 800.0, "thickness": 12.0, "x": 0.0, "y": 0.0}));
        assert!(warnings(&spec(), (900.0, 800.0), &json!({})).is_empty());
    }

    #[test]
    fn a_held_job_only_grows_and_keeps_its_corner_and_thickness() {
        let held = json!({"job": {"width": 1000.0, "height": 500.0, "thickness": 18.0, "x": 10.0, "y": 0.0}});
        assert_eq!(setup_call(&spec(), (900.0, 800.0), &held), Some(json!({"width": 1000.0, "height": 800.0})));
        assert_eq!(setup_call(&spec(), (900.0, 400.0), &held), None, "it fits: nothing to change");
        assert_eq!(corner(&held), [10.0, 0.0]);
        let said = warnings(&spec(), (900.0, 800.0), &held);
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said[0].contains("corner at 10 mm, 0 mm"));
        assert!(said[1].contains("18 mm thick material and the sides are 12 mm"));
        assert!(said[2].contains("1000 mm x 500 mm becomes 1000 mm x 800 mm"));
    }
}

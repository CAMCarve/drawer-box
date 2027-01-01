//! Suggested sizes: where the slide's sheet, the bottom's groove or the bit asks for another
//! size than the form has, the field that sets it, what it is, what it could be and why. The run
//! lists them, and changes the form's sizes to them only with **Apply suggested sizes** on, saying
//! each it changed: an entered size is never changed silently.

use crate::bottom::Fit;
use crate::drawer::Spec;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub field: &'static str,
    /// The size the form makes now, and the one suggested, mm.
    pub now: f64,
    pub to: f64,
    pub reason: String,
}

impl Suggestion {
    pub fn new(field: &'static str, now: f64, to: f64, reason: String) -> Suggestion {
        Suggestion { field, now, to, reason }
    }

    /// For the reply: the field, both sizes in the form's units, and why.
    pub fn to_json(&self, s: &Spec) -> Value {
        json!({ "field": self.field, "now": s.show(self.now), "suggested": s.show(self.to), "reason": self.reason })
    }

    /// What the reply says of a suggestion applied.
    pub fn applied(&self, s: &Spec) -> String {
        format!("{} changed from {} to {}: {}", self.field, s.show(self.now), s.show(self.to), self.reason)
    }
}

/// `v` rounded up to the form's units' step (1/32 in, or 0.5 mm), and past `v` when `strict`.
fn round_up(s: &Spec, v: f64, strict: bool) -> f64 {
    let step = if s.inches { 25.4 / 32.0 } else { 0.5 };
    let n = (v / step - 1e-9).ceil();
    let n = if strict && (n * step - v).abs() < 1e-9 { n + 1.0 } else { n };
    n * step
}

/// `v` rounded down to the form's units' step.
fn round_down(s: &Spec, v: f64) -> f64 {
    let step = if s.inches { 25.4 / 32.0 } else { 0.5 };
    (v / step + 1e-9).floor() * step
}

/// Every size the run would suggest for the form as `s` reads it. `toolpaths`: the parts are cut
/// out with the bit, so the gap must be as wide as it.
pub fn all(s: &Spec, toolpaths: bool) -> Vec<Suggestion> {
    let mut out = s.slide.suggestions(s);
    if let Some(recess) = s.slide.bottom_recess().filter(|_| s.bottom.fit != Fit::Rabbet)
        && (s.bottom.height - recess).abs() > 0.5
    {
        out.push(Suggestion::new(
            "groove_height",
            s.bottom.height,
            recess,
            format!("{} asks for the bottom {} up from the sides' bottom edge", s.slide.name(), s.show(recess)),
        ));
    }
    if s.groove_warning().is_some() {
        let most = round_down(s, s.thickness - s.run_past());
        if most > 0.0 {
            out.push(Suggestion::new("groove_depth", s.bottom.depth, most, "a groove this deep stops out of sight in the sides' ends".into()));
        }
    }
    let need = if toolpaths { s.bit.max(s.run_past() + 1e-6) } else { s.run_past() + 1e-6 };
    if s.gap < need - 1e-9 {
        let reason = if toolpaths && s.bit > s.run_past() {
            format!("the {} bit that cuts the parts out needs a gap at least its width", s.show(s.bit))
        } else {
            "the dados' and grooves' run-out needs a wider gap".to_string()
        };
        out.push(Suggestion::new("gap", s.gap, round_up(s, need, !toolpaths || s.bit <= s.run_past()), reason));
    }
    out
}

/// The form with each suggestion's size in its field, in the form's units.
pub fn apply(p: &Value, s: &Spec, list: &[Suggestion]) -> Value {
    let mut p = p.clone();
    for g in list {
        p[g.field] = json!(s.show(g.to));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(v: Value) -> Spec {
        Spec::from_form(&v).unwrap()
    }

    #[test]
    fn a_blum_box_of_no_blum_length_is_offered_the_nearest_shorter() {
        let s = spec(json!({"units": "mm", "slide": "blum_563h", "depth": "500", "thickness": "15"}));
        let g = all(&s, false);
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!((g[0].field, g[0].to), ("depth", 457.0));
        assert_eq!(s.depth, 500.0, "the entered size stands");
    }

    #[test]
    fn a_blum_opening_is_offered_its_clearances() {
        // 21 in opening: the 21 in runner needs 22 7/16 in of cabinet, so the 18 in one.
        let s = spec(
            json!({"slide": "blum_563h", "size_by": "opening", "width": "18", "height": "6", "depth": "21", "thickness": "1/2", "side_clearance": "1/2", "top_clearance": "0", "back_clearance": "1"}),
        );
        let g = all(&s, false);
        let get = |f: &str| g.iter().find(|x| x.field == f).map(|x| x.to);
        assert_eq!(get("side_clearance"), Some(21.0 - 12.7));
        assert_eq!(get("top_clearance"), Some(21.0 - s.clearances[2]));
        let back = get("back_clearance").unwrap();
        assert!((21.0 * 25.4 - back - 457.0).abs() < 1e-9, "{back}");
        // Applied, the form has none left.
        let applied = apply(
            &json!({"slide": "blum_563h", "size_by": "opening", "width": "18", "height": "6", "depth": "21", "thickness": "1/2", "side_clearance": "1/2", "top_clearance": "0", "back_clearance": "1"}),
            &s,
            &g,
        );
        assert!(all(&spec(applied), false).is_empty());
    }

    #[test]
    fn the_groove_the_gap_and_accuride_are_offered_theirs() {
        let s = spec(json!({"slide": "blum_563h", "depth": "18", "groove_height": "1/4"}));
        assert_eq!(all(&s, false).iter().map(|g| (g.field, g.to)).collect::<Vec<_>>(), vec![("groove_height", 13.0)]);
        let s = spec(json!({"gap": "1/16"}));
        let g = all(&s, true);
        assert_eq!((g[0].field, g[0].to), ("gap", 3.175), "the 1/8 in bit's width");
        assert!(all(&spec(json!({})), true).is_empty(), "the defaults need nothing");
        let s = spec(json!({"slide": "accuride_3832e", "size_by": "opening", "width": "17", "height": "7", "depth": "22", "side_clearance": "1"}));
        assert_eq!(all(&s, false).iter().map(|g| (g.field, g.to)).collect::<Vec<_>>(), vec![("side_clearance", 12.7)]);
    }
}

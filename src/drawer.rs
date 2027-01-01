//! The drawer box: its sizes read from the form, and its parts laid flat on the material. Nothing
//! here calls SolidCraft, so it is unit-tested natively (`cargo test`).

use crate::craft::plugin::types::PluginError;
use crate::{bad, form};
use serde_json::Value;

/// Lengths are in mm throughout.
pub struct Spec {
    /// Inches (the form's units) or millimetres, for what the reply says.
    pub inches: bool,
    /// The box's outside width (side to side), height and depth (front to back).
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    /// The sides', front's and back's thickness.
    pub thickness: f64,
    pub bottom_thickness: f64,
    /// Space between the parts laid out.
    pub gap: f64,
}

/// A length read from the form: above zero, or refused with the field's name.
fn positive(p: &Value, key: &str, default_mm: f64, k: f64) -> Result<f64, PluginError> {
    let v = form::length_mm(p, key, default_mm, k)?;
    if v > 0.0 { Ok(v) } else { Err(bad(key, "must be more than 0")) }
}

impl Spec {
    pub fn from_form(p: &Value) -> Result<Spec, PluginError> {
        let inches = form::one_of(p, "units", "in", &["in", "mm"])? == "in";
        let k = if inches { 25.4 } else { 1.0 };
        let s = Spec {
            inches,
            width: positive(p, "width", 16.0 * 25.4, k)?,
            height: positive(p, "height", 6.0 * 25.4, k)?,
            depth: positive(p, "depth", 21.0 * 25.4, k)?,
            thickness: positive(p, "thickness", 12.7, k)?,
            bottom_thickness: positive(p, "bottom_thickness", 6.35, k)?,
            gap: form::length_mm(p, "gap", 12.7, k)?,
        };
        if s.gap < 0.0 {
            return Err(bad("gap", "can't be less than 0"));
        }
        // The front, back and bottom sit between the sides, the bottom between the front and back.
        for (key, across) in [("width", s.width), ("depth", s.depth)] {
            if across <= 2.0 * s.thickness {
                return Err(bad(
                    key,
                    format!(
                        "the box is {} across, no more than its two {} thick sides: make it bigger, or the sides thinner",
                        s.show(across),
                        s.show(s.thickness)
                    ),
                ));
            }
        }
        Ok(s)
    }

    /// A length as the reply says it: in the form's units.
    pub fn show(&self, mm: f64) -> String {
        if self.inches { format!("{} in", trim(mm / 25.4, 4)) } else { format!("{} mm", trim(mm, 2)) }
    }
}

fn trim(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// One part, laid flat: its name, its corner on the material and its size along X and Y. Its
/// length (the grain's way) runs along X.
pub struct Part {
    pub name: &'static str,
    pub at: [f64; 2],
    pub length: f64,
    pub width: f64,
    /// Its thickness.
    pub thick: f64,
}

impl Part {
    /// The part's outline, counter-clockwise from its corner.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        let [x, y] = self.at;
        vec![[x, y], [x + self.length, y], [x + self.length, y + self.width], [x, y + self.width]]
    }
}

/// The parts, with plain butt corners for now (the joints come in #4): the sides the box's full
/// depth, the front and back between them, the bottom between all four. Laid side by side along
/// X from `corner`, each `gap` from the last.
pub fn parts(s: &Spec, corner: [f64; 2]) -> Vec<Part> {
    let between = s.width - 2.0 * s.thickness;
    let sizes = [
        ("Left side", s.depth, s.height, s.thickness),
        ("Right side", s.depth, s.height, s.thickness),
        ("Front", between, s.height, s.thickness),
        ("Back", between, s.height, s.thickness),
        ("Bottom", between, s.depth - 2.0 * s.thickness, s.bottom_thickness),
    ];
    let mut x = corner[0];
    sizes
        .into_iter()
        .map(|(name, length, width, thick)| {
            let p = Part { name, at: [x, corner[1]], length, width, thick };
            x += length + s.gap;
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_parts_of_a_box_in_inches() {
        let s = Spec::from_form(&json!({})).unwrap();
        let p = parts(&s, [0.0, 0.0]);
        let names: Vec<_> = p.iter().map(|p| p.name).collect();
        assert_eq!(names, ["Left side", "Right side", "Front", "Back", "Bottom"]);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(p[0].length, 533.4) && near(p[0].width, 152.4));
        assert!(near(p[2].length, 15.0 * 25.4), "the front sits between the sides");
        assert!(near(p[4].width, 20.0 * 25.4) && near(p[4].thick, 6.35));
        // Side by side, a gap apart.
        assert!(near(p[1].at[0], 533.4 + 12.7));
        assert!(near(p[4].at[0] - (p[3].at[0] + p[3].length), 12.7));
    }

    /// An empty form reads as the manifest's defaults.
    #[test]
    fn an_empty_form_is_the_manifests_defaults() {
        let given: Value = serde_json::from_str(crate::DEFAULTS).unwrap();
        let (a, b) = (Spec::from_form(&json!({})).unwrap(), Spec::from_form(&given).unwrap());
        for (x, y) in [
            (a.width, b.width),
            (a.height, b.height),
            (a.depth, b.depth),
            (a.thickness, b.thickness),
            (a.bottom_thickness, b.bottom_thickness),
            (a.gap, b.gap),
        ] {
            assert!((x - y).abs() < 1e-9, "{x} against {y}");
        }
        assert_eq!(a.inches, b.inches);
    }

    #[test]
    fn sizes_in_mm_and_their_own_units() {
        let s = Spec::from_form(&json!({"units": "mm", "width": "400", "thickness": "1/2 in"})).unwrap();
        assert!((s.width - 400.0).abs() < 1e-9 && (s.thickness - 12.7).abs() < 1e-9);
        assert_eq!(s.show(12.7), "12.7 mm");
    }

    #[test]
    fn a_box_no_wider_than_its_sides_is_refused() {
        assert!(Spec::from_form(&json!({"width": "1"})).is_err());
        assert!(Spec::from_form(&json!({"depth": "1"})).is_err());
        assert!(Spec::from_form(&json!({"height": "0"})).is_err());
        assert!(Spec::from_form(&json!({"gap": "-1"})).is_err());
        assert!(Spec::from_form(&json!({"units": "furlongs"})).is_err());
    }
}

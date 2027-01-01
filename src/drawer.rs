//! The drawer box: its sizes read from the form (the box's own, or an opening's less its
//! clearances), its parts laid flat on the material, and the cut list. Nothing here calls
//! SolidCraft, so it is unit-tested natively (`cargo test`).

use crate::craft::plugin::types::PluginError;
use crate::{bad, form};
use serde_json::{Value, json};

/// Lengths are in mm throughout.
pub struct Spec {
    /// Inches (the form's units) or millimetres, for what the reply says.
    pub inches: bool,
    /// The box's outside width (side to side), height and depth (front to back).
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    /// Sized from an opening: its width, height and depth, which the box is worked from.
    pub opening: Option<[f64; 3]>,
    /// The sides', front's and back's thickness.
    pub thickness: f64,
    pub bottom_thickness: f64,
    /// Space between the parts laid out, and round them to the material's edge.
    pub gap: f64,
}

/// A length read from the form: above zero, or refused with the field's name.
fn positive(p: &Value, key: &str, default_mm: f64, k: f64) -> Result<f64, PluginError> {
    let v = form::length_mm(p, key, default_mm, k)?;
    if v > 0.0 { Ok(v) } else { Err(bad(key, "must be more than 0")) }
}

/// A length read from the form that may be 0 but not less.
fn at_least_0(p: &Value, key: &str, default_mm: f64, k: f64) -> Result<f64, PluginError> {
    let v = form::length_mm(p, key, default_mm, k)?;
    if v >= 0.0 { Ok(v) } else { Err(bad(key, "can't be less than 0")) }
}

impl Spec {
    pub fn from_form(p: &Value) -> Result<Spec, PluginError> {
        let inches = form::one_of(p, "units", "in", &["in", "mm"])? == "in";
        let k = if inches { 25.4 } else { 1.0 };
        let by_opening = form::one_of(p, "size_by", "box", &["box", "opening"])? == "opening";
        let (w, h, d) = (positive(p, "width", 16.0 * 25.4, k)?, positive(p, "height", 6.0 * 25.4, k)?, positive(p, "depth", 21.0 * 25.4, k)?);
        let mut s = Spec {
            inches,
            width: w,
            height: h,
            depth: d,
            opening: None,
            thickness: positive(p, "thickness", 12.7, k)?,
            bottom_thickness: positive(p, "bottom_thickness", 6.35, k)?,
            gap: at_least_0(p, "gap", 12.7, k)?,
        };
        if by_opening {
            let side = at_least_0(p, "side_clearance", 12.7, k)?;
            let (top, bottom) = (at_least_0(p, "top_clearance", 12.7, k)?, at_least_0(p, "bottom_clearance", 0.0, k)?);
            let back = at_least_0(p, "back_clearance", 25.4, k)?;
            s.opening = Some([w, h, d]);
            s.width = w - 2.0 * side;
            s.height = h - top - bottom;
            s.depth = d - back;
            for (key, left, what) in [
                ("width", s.width, "two side clearances"),
                ("height", s.height, "the top and bottom clearances"),
                ("depth", s.depth, "the back clearance"),
            ] {
                if left <= 0.0 {
                    return Err(bad(
                        key,
                        format!(
                            "the opening's {key} ({}) leaves no room for the box after {what}",
                            s.show(if key == "width" {
                                w
                            } else if key == "height" {
                                h
                            } else {
                                d
                            })
                        ),
                    ));
                }
            }
        }
        // The front and back sit between the sides, the bottom between all four.
        for (key, across, parts) in [("width", s.width, "two sides"), ("depth", s.depth, "front and back")] {
            if across <= 2.0 * s.thickness {
                return Err(bad(
                    key,
                    format!(
                        "the box's {key} is {}, no more than its {parts} ({} thick each): make it bigger, or the parts thinner",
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

    /// The parts, with plain butt corners for now (the joints come in #4): the sides the box's
    /// full depth, the front and back between them, the bottom between all four.
    fn sizes(&self) -> [(&'static str, f64, f64, f64); 5] {
        let between = self.width - 2.0 * self.thickness;
        let t = self.thickness;
        [
            ("Left side", self.depth, self.height, t),
            ("Right side", self.depth, self.height, t),
            ("Front", between, self.height, t),
            ("Back", between, self.height, t),
            ("Bottom", between, self.depth - 2.0 * t, self.bottom_thickness),
        ]
    }
}

fn trim(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// One part, laid flat: its name, its corner on the material and its size along X and Y. Its
/// length, the grain's way, runs along X.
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

/// The parts laid out in rows from `corner`, a gap in from it: the two sides, then the front and
/// back above them, then the bottom, each a gap from the next.
pub fn parts(s: &Spec, corner: [f64; 2]) -> Vec<Part> {
    let rows: [&[usize]; 3] = [&[0, 1], &[2, 3], &[4]];
    let sizes = s.sizes();
    let mut out = Vec::new();
    let mut y = corner[1] + s.gap;
    for row in rows {
        let mut x = corner[0] + s.gap;
        let mut tallest: f64 = 0.0;
        for &i in row {
            let (name, length, width, thick) = sizes[i];
            out.push(Part { name, at: [x, y], length, width, thick });
            x += length + s.gap;
            tallest = tallest.max(width);
        }
        y += tallest + s.gap;
    }
    out
}

/// The material the parts need, from the corner they are laid out from: their extent and a gap
/// beyond it.
pub fn material_size(s: &Spec, parts: &[Part], corner: [f64; 2]) -> (f64, f64) {
    let right = parts.iter().map(|p| p.at[0] + p.length).fold(corner[0], f64::max);
    let top = parts.iter().map(|p| p.at[1] + p.width).fold(corner[1], f64::max);
    (right + s.gap - corner[0], top + s.gap - corner[1])
}

/// The cut list: each kind of part once, with its count and finished size. The two sides are one
/// line.
pub fn cut_list(s: &Spec, parts: &[Part]) -> Vec<Value> {
    let mut out: Vec<(String, usize, &Part)> = Vec::new();
    for p in parts {
        let kind = if p.name.ends_with(" side") { "Side" } else { p.name };
        match out.iter_mut().find(|(k, _, _)| k == kind) {
            Some(line) => line.1 += 1,
            None => out.push((kind.to_string(), 1, p)),
        }
    }
    out.into_iter()
        .map(|(part, count, p)| json!({ "part": part, "count": count, "length": s.show(p.length), "width": s.show(p.width), "thickness": s.show(p.thick) }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_parts_of_a_box_in_inches() {
        let s = Spec::from_form(&json!({})).unwrap();
        let p = parts(&s, [0.0, 0.0]);
        let names: Vec<_> = p.iter().map(|p| p.name).collect();
        assert_eq!(names, ["Left side", "Right side", "Front", "Back", "Bottom"]);
        assert!(near(p[0].length, 533.4) && near(p[0].width, 152.4));
        assert!(near(p[2].length, 15.0 * 25.4), "the front sits between the sides");
        assert!(near(p[4].width, 20.0 * 25.4) && near(p[4].thick, 6.35));
        // In rows, a gap apart and a gap in from the corner.
        assert!(near(p[0].at[0], 12.7) && near(p[0].at[1], 12.7));
        assert!(near(p[1].at[0], 12.7 + 533.4 + 12.7) && near(p[1].at[1], 12.7));
        assert!(near(p[2].at[1], 12.7 + 152.4 + 12.7) && near(p[3].at[1], p[2].at[1]));
        assert!(near(p[4].at[1], 12.7 + 2.0 * (152.4 + 12.7)));
        // The grain, along each part's length, runs along X.
        assert!(p.iter().all(|p| p.length >= p.width || p.name == "Bottom"));
    }

    #[test]
    fn the_material_holds_the_layout_with_a_gap_round_it() {
        let s = Spec::from_form(&json!({})).unwrap();
        let p = parts(&s, [100.0, 50.0]);
        let (w, h) = material_size(&s, &p, [100.0, 50.0]);
        // Two sides and three gaps across; three rows and four gaps up.
        assert!(near(w, 2.0 * 533.4 + 3.0 * 12.7), "{w}");
        assert!(near(h, 2.0 * 152.4 + 508.0 + 4.0 * 12.7), "{h}");
    }

    #[test]
    fn a_box_from_its_opening() {
        let form = json!({"size_by": "opening", "width": "17", "height": "7", "depth": "22", "side_clearance": "1/2", "top_clearance": "3/4", "bottom_clearance": "1/4", "back_clearance": "1"});
        let s = Spec::from_form(&form).unwrap();
        assert!(near(s.width, 16.0 * 25.4) && near(s.height, 6.0 * 25.4) && near(s.depth, 21.0 * 25.4));
        assert!(s.opening.is_some());
        // The clearances are ignored when sized by the box.
        let b = Spec::from_form(&json!({"width": "17", "side_clearance": "1"})).unwrap();
        assert!(near(b.width, 17.0 * 25.4) && b.opening.is_none());
    }

    #[test]
    fn an_opening_too_small_for_its_clearances_is_refused() {
        let e = Spec::from_form(&json!({"size_by": "opening", "height": "1", "top_clearance": "1/2", "bottom_clearance": "1/2"})).err().unwrap();
        assert!(format!("{e:?}").contains("no room for the box"), "{e:?}");
        assert!(Spec::from_form(&json!({"size_by": "opening", "side_clearance": "-1"})).is_err());
    }

    #[test]
    fn the_cut_list_counts_the_sides_once() {
        let s = Spec::from_form(&json!({"units": "mm", "width": "400", "height": "120", "depth": "500", "thickness": "15", "bottom_thickness": "6"}))
            .unwrap();
        let list = cut_list(&s, &parts(&s, [0.0, 0.0]));
        assert_eq!(
            Value::Array(list),
            json!([
                {"part": "Side", "count": 2, "length": "500 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Front", "count": 1, "length": "370 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Back", "count": 1, "length": "370 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Bottom", "count": 1, "length": "370 mm", "width": "470 mm", "thickness": "6 mm"}
            ])
        );
    }

    /// An empty form reads as the manifest's defaults.
    #[test]
    fn an_empty_form_is_the_manifests_defaults() {
        let given: Value = serde_json::from_str(crate::DEFAULTS).unwrap();
        for size_by in ["box", "opening"] {
            let mut g = given.clone();
            g["size_by"] = json!(size_by);
            let (a, b) = (Spec::from_form(&json!({"size_by": size_by})).unwrap(), Spec::from_form(&g).unwrap());
            for (x, y) in [
                (a.width, b.width),
                (a.height, b.height),
                (a.depth, b.depth),
                (a.thickness, b.thickness),
                (a.bottom_thickness, b.bottom_thickness),
                (a.gap, b.gap),
            ] {
                assert!(near(x, y), "{size_by}: {x} against {y}");
            }
            assert_eq!(a.inches, b.inches);
        }
    }

    #[test]
    fn sizes_in_mm_and_their_own_units() {
        let s = Spec::from_form(&json!({"units": "mm", "width": "400", "thickness": "1/2 in"})).unwrap();
        assert!(near(s.width, 400.0) && near(s.thickness, 12.7));
        assert_eq!(s.show(12.7), "12.7 mm");
    }

    #[test]
    fn a_box_no_wider_than_its_sides_is_refused() {
        let e = Spec::from_form(&json!({"width": "1"})).err().unwrap();
        assert!(format!("{e:?}").contains("two sides"), "{e:?}");
        let e = Spec::from_form(&json!({"depth": "1"})).err().unwrap();
        assert!(format!("{e:?}").contains("front and back"), "{e:?}");
        assert!(Spec::from_form(&json!({"height": "0"})).is_err());
        assert!(Spec::from_form(&json!({"gap": "-1"})).is_err());
        assert!(Spec::from_form(&json!({"units": "furlongs"})).is_err());
        assert!(Spec::from_form(&json!({"size_by": "guess"})).is_err());
    }
}

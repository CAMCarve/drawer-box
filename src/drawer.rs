//! The drawer box: its sizes read from the form (the box's own, or an opening's less its
//! clearances), its parts laid flat on the material, and the cut list. Nothing here calls
//! SolidCraft, so it is unit-tested natively (`cargo test`).

use crate::craft::plugin::types::PluginError;
use crate::slides::Slide;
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
    /// The slides the drawer runs on.
    pub slide: Slide,
    /// The slide's notch at each of the back's bottom corners, from the box's outside face: its
    /// length and height, as the form gives them (the slide's to start with).
    pub notch: Option<(f64, f64)>,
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
        let slide = Slide::from_id(&form::one_of(p, "slide", "none", &Slide::IDS)?);
        let (w, h, d) = (positive(p, "width", 16.0 * 25.4, k)?, positive(p, "height", 6.0 * 25.4, k)?, positive(p, "depth", 21.0 * 25.4, k)?);
        let mut s = Spec {
            inches,
            width: w,
            height: h,
            depth: d,
            opening: None,
            thickness: positive(p, "thickness", 12.7, k)?,
            bottom_thickness: positive(p, "bottom_thickness", 6.35, k)?,
            slide,
            notch: match slide.back_notch() {
                Some((l, h)) => Some((positive(p, "notch_length", l, k)?, positive(p, "notch_height", h, k)?)),
                None => None,
            },
            gap: at_least_0(p, "gap", 12.7, k)?,
        };
        if by_opening {
            // A clearance left out is the slide's, as the form fills it in, else the form's own.
            let [side, top, bottom, back] = ["side_clearance", "top_clearance", "bottom_clearance", "back_clearance"]
                .into_iter()
                .zip(slide.clearances(s.thickness, d))
                .zip([12.7, 12.7, 0.0, 25.4])
                .map(|((key, filled), own)| {
                    let default = filled.as_deref().and_then(form::parse_amount).map_or(own, |(v, unit)| v * unit.unwrap_or(k));
                    at_least_0(p, key, default, k)
                })
                .collect::<Result<Vec<_>, _>>()?[..]
            else {
                return Err(bad("size_by", "the clearances could not be read"));
            };
            s.opening = Some([w, h, d]);
            s.width = w - 2.0 * side;
            s.height = h - top - bottom;
            s.depth = d - back;
            for (key, entered, left, what) in [
                ("width", w, s.width, "two side clearances"),
                ("height", h, s.height, "the top and bottom clearances"),
                ("depth", d, s.depth, "the back clearance"),
            ] {
                if left <= 0.0 {
                    return Err(bad(key, format!("the opening's {key} ({}) leaves no room for the box after {what}", s.show(entered))));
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

    /// The back's notch for the slide: the slide's notch runs from the box's outside face, and the
    /// back's ends sit a side's thickness in from it. None when the slide has none, or the sides
    /// already cover it.
    ///
    /// TODO(#4): the back's ends move with the corner joint.
    fn back_notch(&self) -> Option<(f64, f64)> {
        let (from_outside, height) = self.notch?;
        let n = from_outside - self.thickness;
        (n > 0.0 && self.notch_fits(n, height)).then_some((n, height))
    }

    /// Both notches fit in the back with some of its bottom edge left between them, and below its
    /// top.
    fn notch_fits(&self, n: f64, height: f64) -> bool {
        2.0 * n < self.width - 2.0 * self.thickness - 1e-9 && height < self.height - 1e-9
    }

    /// What the run says when the back is too small for the slide's notches, which are then left
    /// off.
    pub fn notch_warning(&self) -> Option<String> {
        let (from_outside, height) = self.notch?;
        let n = from_outside - self.thickness;
        (n > 0.0 && !self.notch_fits(n, height)).then(|| {
            format!(
                "the back ({} long, {} high) is too small for the slide's notches, {} long by {} high at each bottom corner: they are left off",
                self.show(self.width - 2.0 * self.thickness),
                self.show(self.height),
                self.show(n),
                self.show(height)
            )
        })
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
    /// A notch at each end of its bottom edge (the edge along X at its corner): its length from
    /// the end and its height. The back's, for undermount slides.
    pub notch: Option<(f64, f64)>,
}

impl Part {
    /// The part's outline, counter-clockwise, with its notches.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        let [x, y] = self.at;
        let (l, w) = (self.length, self.width);
        match self.notch {
            Some((n, h)) => {
                vec![[x + n, y], [x + l - n, y], [x + l - n, y + h], [x + l, y + h], [x + l, y + w], [x, y + w], [x, y + h], [x + n, y + h]]
            }
            None => vec![[x, y], [x + l, y], [x + l, y + w], [x, y + w]],
        }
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
            out.push(Part { name, at: [x, y], length, width, thick, notch: (name == "Back").then(|| s.back_notch()).flatten() });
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
        .map(|(part, count, p)| {
            let mut line =
                json!({ "part": part, "count": count, "length": s.show(p.length), "width": s.show(p.width), "thickness": s.show(p.thick) });
            if let Some((n, h)) = p.notch {
                line["notes"] = json!(format!("notched {} long by {} high at each bottom corner, for the slides", s.show(n), s.show(h)));
            }
            if let Some(recess) = s.slide.bottom_recess().filter(|_| p.name == "Bottom") {
                line["notes"] = json!(format!("fitted {} up from the sides' bottom edge, for the slides", s.show(recess)));
            }
            line
        })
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
    fn clearances_left_out_are_the_slides() {
        let form =
            json!({"units": "mm", "size_by": "opening", "slide": "blum_563h", "width": "500", "height": "150", "depth": "560", "thickness": "16"});
        let s = Spec::from_form(&form).unwrap();
        assert!(near(s.width, 490.0) && near(s.height, 129.0) && near(s.depth, 533.0), "{} {} {}", s.width, s.height, s.depth);
        let mut typed = form.clone();
        typed["top_clearance"] = json!("20");
        assert!(near(Spec::from_form(&typed).unwrap().height, 116.0), "a typed clearance wins");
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

#[cfg(test)]
mod notch_tests {
    use super::*;

    #[test]
    fn an_undermount_slide_notches_the_backs_bottom_corners() {
        let s = Spec::from_form(&json!({"units": "mm", "slide": "blum_563h", "width": "400", "height": "120", "depth": "457", "thickness": "15"}))
            .unwrap();
        let p = parts(&s, [0.0, 0.0]);
        let back = &p[3];
        assert_eq!(back.name, "Back");
        // 35 from the box's outside face; the back's end is 15 in from it.
        assert_eq!(back.notch, Some((20.0, 13.0)));
        let [x, y] = back.at;
        let o = back.outline();
        assert_eq!(o.len(), 8);
        assert_eq!(o[0], [x + 20.0, y]);
        assert_eq!(o[2], [x + 370.0 - 20.0, y + 13.0]);
        assert!(p.iter().filter(|p| p.name != "Back").all(|p| p.notch.is_none() && p.outline().len() == 4));
        let list = cut_list(&s, &p);
        assert_eq!(list[2]["notes"], "notched 20 mm long by 13 mm high at each bottom corner, for the slides");
        assert_eq!(list[3]["notes"], "fitted 13 mm up from the sides' bottom edge, for the slides");
        // The notch fields, when given, win over the sheet's.
        let typed = Spec::from_form(
            &json!({"units": "mm", "slide": "blum_563h", "width": "400", "thickness": "15", "notch_length": "40", "notch_height": "14"}),
        )
        .unwrap();
        assert_eq!(parts(&typed, [0.0, 0.0])[3].notch, Some((25.0, 14.0)));
        let plain = Spec::from_form(&json!({"slide": "accuride_3832e"})).unwrap();
        assert!(parts(&plain, [0.0, 0.0]).iter().all(|p| p.notch.is_none()));
    }
}

#[cfg(test)]
mod notch_guard_tests {
    use super::*;

    #[test]
    fn a_back_too_small_for_the_notches_goes_without_them_and_says_so() {
        // 60 wide with 15 mm sides: a 30 mm back, less than the two 20 mm notches.
        let narrow = Spec::from_form(&json!({"units": "mm", "slide": "blum_563h", "width": "60", "height": "100", "thickness": "15"})).unwrap();
        assert!(parts(&narrow, [0.0, 0.0])[3].notch.is_none());
        assert!(narrow.notch_warning().unwrap().contains("too small for the slide's notches"));
        // As low as the notch is high.
        let low = Spec::from_form(&json!({"units": "mm", "slide": "blum_563h", "width": "400", "height": "13", "thickness": "15"})).unwrap();
        assert!(parts(&low, [0.0, 0.0])[3].notch.is_none() && low.notch_warning().is_some());
        let fine = Spec::from_form(&json!({"units": "mm", "slide": "blum_563h", "width": "400", "thickness": "15"})).unwrap();
        assert!(fine.notch_warning().is_none());
    }
}

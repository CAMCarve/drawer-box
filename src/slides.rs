//! The drawer slides the form offers, with the numbers from their makers' published sheets, and the
//! checks a box is held to for each. Lengths in mm. Nothing here calls SolidCraft.
//!
//! - Blum TANDEM plus BLUMOTION 563H, undermount: Blum, Inc. catalog (2017), pages 14 and 15,
//!   "TANDEM plus BLUMOTION 563H", Drawer and Cabinet Specifications. Blum's 2013 edition gives the
//!   box's height as the opening less 20 with a 6 mm top clearance; the 2017 figures (21 and 7) are
//!   used. Every other number agrees.
//! - Accuride 3832E, side-mount: Accuride International, 3832E/3834E Quick Reference (2016,
//!   3700-9464(1107)-MK097-R10-0616).

use crate::drawer::Spec;
use crate::form;
use crate::suggest::Suggestion;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slide {
    /// No slide: the clearances are entered by hand and nothing is checked.
    None,
    Blum563H,
    Accuride3832E,
}

/// Blum 563H: the drawer lengths it comes for, each with the inside cabinet depth it needs at
/// least (with rear attachment), the runner's part number and the length in inches as the sheet
/// gives it.
const BLUM_LENGTHS: [(f64, f64, &str, u32); 5] = [
    (229.0, 266.0, "563H2290B10", 9),
    (305.0, 328.0, "563H3050B", 12),
    (381.0, 404.0, "563H3810B", 15),
    (457.0, 480.0, "563H4570B", 18),
    (533.0, 557.0, "563H5330B", 21),
];
/// Blum 563H: the inside width is the opening's less this.
const BLUM_INSIDE: f64 = 42.0;
/// Blum 563H: the drawer sides' thickness, least and most. The sheet gives 13 (1/2"): a 1/2 in
/// side, 12.7 mm, is taken as its least.
const BLUM_SIDES: (f64, f64) = (12.7, 16.0);
/// Blum 563H: the bottom's recess from the sides' bottom edge.
const BLUM_RECESS: f64 = 13.0;
/// Blum 563H: the box's height is at most the opening's less this; its clearance under it, and
/// the least above it.
const BLUM_HEIGHT: f64 = 21.0;
const BLUM_BOTTOM_CLEARANCE: f64 = 14.0;
const BLUM_TOP_CLEARANCE: f64 = 7.0;
/// Blum 563H: the notch at each of the back's bottom corners, from the box's outside face (its
/// least length), and its height.
const BLUM_NOTCH: (f64, f64) = (35.0, 13.0);
/// Blum 563H's locking devices: the least inside width.
const BLUM_LOCKING_WIDTH: f64 = 170.0;

/// Accuride 3832E: each side's space, least and most (1/2 in +1/32 in, -0).
const ACCURIDE_SIDE: (f64, f64) = (12.7, 13.5);
/// Accuride 3832E: the slide's height.
const ACCURIDE_HEIGHT: f64 = 45.7;
/// Accuride 3832E: the slides by their nominal length in inches, each with its length in mm.
const ACCURIDE_LENGTHS: [(u32, f64); 12] = [
    (6, 148.0),
    (8, 199.0),
    (10, 250.0),
    (12, 300.0),
    (14, 350.0),
    (16, 400.0),
    (18, 450.0),
    (20, 500.0),
    (22, 550.0),
    (24, 600.0),
    (26, 650.0),
    (28, 700.0),
];

/// Two lengths the same within this are the same size.
const SAME: f64 = 0.5;

impl Slide {
    pub const IDS: [&'static str; 3] = ["none", "blum_563h", "accuride_3832e"];

    pub fn from_id(id: &str) -> Slide {
        match id {
            "blum_563h" => Slide::Blum563H,
            "accuride_3832e" => Slide::Accuride3832E,
            _ => Slide::None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slide::None => "None",
            Slide::Blum563H => "Blum TANDEM plus BLUMOTION 563H",
            Slide::Accuride3832E => "Accuride 3832E",
        }
    }

    /// The clearance fields' values this slide fills in, as their text (in the maker's units, which
    /// win over the form's), for a box of `thickness` sides in an opening `depth` deep: the side,
    /// top, bottom and back clearances. None where the slide says nothing and the form's own
    /// default stands.
    pub fn clearances(self, thickness: f64, depth: f64) -> [Option<String>; 4] {
        match self {
            Slide::None => [None, None, None, None],
            Slide::Blum563H => {
                // The inside width is the opening's less 42: each side takes half of what is left
                // after the sides' thickness.
                let side = (BLUM_INSIDE / 2.0 - thickness).max(0.0);
                let back = blum_fit(depth).map(|(length, _, _, _)| mm(depth - length));
                [Some(mm(side)), Some(mm(BLUM_TOP_CLEARANCE)), Some(mm(BLUM_BOTTOM_CLEARANCE)), back]
            }
            Slide::Accuride3832E => [Some("1/2 in".into()), None, None, None],
        }
    }

    /// The bottom's recess the slide needs, up from the sides' bottom edge. Only undermount
    /// slides ask for one; #5 cuts the groove at it.
    pub fn bottom_recess(self) -> Option<f64> {
        (self == Slide::Blum563H).then_some(BLUM_RECESS)
    }

    /// The notch at each of the back's bottom corners: its length from the box's outside face,
    /// and its height, as the sheet gives them; the form's notch fields start on these. Only
    /// undermount slides have one.
    pub fn back_notch(self) -> Option<(f64, f64)> {
        (self == Slide::Blum563H).then_some(BLUM_NOTCH)
    }

    /// The sizes the slide's sheet asks for where the box breaks its rules, each with the field that
    /// sets it: the box's depth (or with the opening, the back clearance) to a length the slide
    /// comes in, and with the opening, the side and top clearances its sheet gives.
    pub fn suggestions(self, s: &Spec) -> Vec<Suggestion> {
        let u = |v: f64| s.show(v);
        let name = self.name();
        let mut out = Vec::new();
        match self {
            Slide::None => {}
            Slide::Blum563H => {
                let fitted = BLUM_LENGTHS.iter().find(|(l, _, _, _)| (s.depth - l).abs() <= SAME);
                match s.opening {
                    // The longest drawer the opening takes, with the back clearance that leaves: for a
                    // box of no Blum length, or of one whose runner needs a deeper opening.
                    Some([_, _, od]) => {
                        if (fitted.is_none() || fitted.is_some_and(|(_, need, _, _)| od < need - 1e-9))
                            && let Some((l, _, part, _)) = blum_fit(od)
                        {
                            out.push(Suggestion::new(
                                "back_clearance",
                                s.clearances[3],
                                od - l,
                                format!("{name}'s {part} runner takes a {} drawer in this opening; its depth less this leaves one", u(l)),
                            ));
                        }
                    }
                    None if fitted.is_none() => {
                        let shorter = BLUM_LENGTHS.iter().rev().find(|(l, _, _, _)| *l <= s.depth + SAME);
                        let (l, why) = match shorter {
                            Some(f) => (f.0, "the nearest at most this deep"),
                            None => (BLUM_LENGTHS[0].0, "the shortest"),
                        };
                        out.push(Suggestion::new("depth", s.depth, l, format!("{name} comes for drawers 229 to 533 mm (9 to 21 in) long: {why}")));
                    }
                    None => {}
                }
                if let Some([ow, oh, _]) = s.opening {
                    let inside = s.width - 2.0 * s.thickness;
                    if (inside - (ow - BLUM_INSIDE)).abs() > SAME {
                        out.push(Suggestion::new(
                            "side_clearance",
                            s.clearances[0],
                            BLUM_INSIDE / 2.0 - s.thickness,
                            format!("{name} needs the inside width to be the opening's less 42 mm (1 21/32 in)"),
                        ));
                    }
                    if s.height > oh - BLUM_HEIGHT + 1e-9 {
                        // At least the sheet's own top clearance.
                        let top = (BLUM_HEIGHT - s.clearances[2]).max(BLUM_TOP_CLEARANCE);
                        out.push(Suggestion::new(
                            "top_clearance",
                            s.clearances[1],
                            top,
                            format!("{name} takes a box at most the opening's height less 21 mm (13/16 in)"),
                        ));
                    }
                }
            }
            Slide::Accuride3832E => {
                if let Some([ow, _, _]) = s.opening {
                    let each = (ow - s.width) / 2.0;
                    let (least, most) = ACCURIDE_SIDE;
                    if each < least - 1e-9 || each > most + 1e-9 {
                        out.push(Suggestion::new(
                            "side_clearance",
                            s.clearances[0],
                            least,
                            format!("{name} needs 1/2 in (12.7 mm), up to 1/32 in more, each side of the box"),
                        ));
                    }
                }
            }
        }
        out
    }

    /// What the box breaks of the slide's rules, each said with the maker's number; and the slide
    /// the box takes, as the reply names it. Nothing is changed.
    pub fn check(self, s: &Spec) -> (Vec<String>, Option<String>) {
        let u = |v: f64| s.show(v);
        let name = self.name();
        let mut out = Vec::new();
        match self {
            Slide::None => (out, None),
            Slide::Blum563H => {
                let (least, most) = BLUM_SIDES;
                if s.thickness < least - 1e-9 || s.thickness > most + 1e-9 {
                    out.push(format!("{name} takes sides 13 to 16 mm (1/2 to 5/8 in) thick; these are {}", u(s.thickness)));
                }
                let inside = s.width - 2.0 * s.thickness;
                if inside < BLUM_LOCKING_WIDTH {
                    out.push(format!("{name}'s locking devices need an inside width of at least 170 mm (6 11/16 in); this box's is {}", u(inside)));
                }
                let fitted = BLUM_LENGTHS.iter().find(|(l, _, _, _)| (s.depth - l).abs() <= SAME);
                if fitted.is_none() {
                    out.push(format!(
                        "{name} comes for drawers 229, 305, 381, 457 or 533 mm (9, 12, 15, 18 or 21 in) long; this box is {} deep",
                        u(s.depth)
                    ));
                }
                if let Some([ow, oh, od]) = s.opening {
                    if (inside - (ow - BLUM_INSIDE)).abs() > SAME {
                        out.push(format!(
                            "{name} needs the inside width to be the opening's less 42 mm (1 21/32 in), {}; this box's is {}",
                            u(ow - BLUM_INSIDE),
                            u(inside)
                        ));
                    }
                    if s.height > oh - BLUM_HEIGHT + 1e-9 {
                        out.push(format!(
                            "{name} takes a box at most the opening's height less 21 mm (13/16 in), {}; this one is {}",
                            u(oh - BLUM_HEIGHT),
                            u(s.height)
                        ));
                    }
                    if let Some((l, need, part, _)) = fitted
                        && od < need - 1e-9
                    {
                        out.push(format!(
                            "{name}'s {part} runner for a {} drawer needs an opening at least {} deep; this one is {}",
                            u(*l),
                            u(*need),
                            u(od)
                        ));
                    }
                }
                let said = match fitted {
                    Some((l, _, part, inches)) => format!("{name}, {part} ({l} mm, {inches} in drawer)"),
                    None => name.to_string(),
                };
                (out, Some(said))
            }
            Slide::Accuride3832E => {
                if let Some([ow, _, _]) = s.opening {
                    let each = (ow - s.width) / 2.0;
                    let (least, most) = ACCURIDE_SIDE;
                    if each < least - 1e-9 || each > most + 1e-9 {
                        out.push(format!("{name} needs 1/2 in (12.7 mm), up to 1/32 in more, each side of the box; this box leaves {}", u(each)));
                    }
                }
                if s.height < ACCURIDE_HEIGHT - 1e-9 {
                    out.push(format!("{name} is 1.8 in (45.7 mm) high, more than this box's {}", u(s.height)));
                }
                let longest = ACCURIDE_LENGTHS.iter().rev().find(|(_, l)| *l <= s.depth + 1e-9);
                if longest.is_none() {
                    out.push(format!("{name}'s shortest slide is 148 mm (5.84 in) long, more than this box's depth of {}", u(s.depth)));
                }
                let said = match longest {
                    Some((inches, _)) => format!("{name}, 3832-E{inches} ({inches} in)"),
                    None => name.to_string(),
                };
                (out, Some(said))
            }
        }
    }
}

/// The dialog hook's defaults for the clearance fields of the slide the form has picked (see
/// [`Slide::clearances`]), over `out`'s: SolidCraft changes only the fields still showing their
/// default, so picking a slide fills in its numbers and leaves what the user typed.
pub fn hook_defaults(values: &Value, out: &mut Map<String, Value>) {
    let slide = Slide::from_id(form::text(values, "slide").unwrap_or("none"));
    if let Some(recess) = slide.bottom_recess() {
        out.insert("groove_height".into(), json!({ "default": mm(recess) }));
    }
    if let Some((length, height)) = slide.back_notch() {
        out.insert("notch_length".into(), json!({ "default": mm(length) }));
        out.insert("notch_height".into(), json!({ "default": mm(height) }));
    }
    let k = if form::text(values, "units").unwrap_or("in") == "mm" { 1.0 } else { 25.4 };
    let thickness = form::length_mm(values, "thickness", 12.7, k).unwrap_or(12.7);
    let depth = form::length_mm(values, "depth", 533.4, k).unwrap_or(533.4);
    let keys = ["side_clearance", "top_clearance", "bottom_clearance", "back_clearance"];
    for (key, text) in keys.into_iter().zip(slide.clearances(thickness, depth)) {
        if let Some(text) = text {
            out.insert(key.into(), json!({ "default": text }));
        }
    }
}

/// Blum 563H: the longest drawer length, its least cabinet depth and part, for an opening `depth`
/// deep.
pub fn blum_fit(depth: f64) -> Option<(f64, f64, &'static str, u32)> {
    BLUM_LENGTHS.iter().rev().find(|(_, need, _, _)| *need <= depth + 1e-9).copied()
}

fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    format!("{} mm", s.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(form: serde_json::Value) -> Spec {
        Spec::from_form(&form).unwrap()
    }

    #[test]
    fn blum_fills_in_its_clearances_from_the_sheet() {
        // 16 mm sides: 21 - 16 = 5 each side, so the outside width is the opening less 10, as the
        // sheet's table has it; 1/2 in sides: 8.3 each side, the opening less 16.6.
        let [side, top, bottom, back] = Slide::Blum563H.clearances(16.0, 560.0);
        assert_eq!(side.as_deref(), Some("5 mm"));
        assert_eq!((top.as_deref(), bottom.as_deref()), (Some("7 mm"), Some("14 mm")));
        assert_eq!(back.as_deref(), Some("27 mm"), "560 deep takes the 533 drawer (needs 557)");
        assert_eq!(Slide::Blum563H.clearances(12.7, 556.0)[0].as_deref(), Some("8.3 mm"));
        assert_eq!(Slide::Blum563H.clearances(12.7, 556.0)[3].as_deref(), Some("99 mm"), "556 deep takes the 457 drawer (needs 480)");
        assert_eq!(Slide::Blum563H.clearances(12.7, 200.0)[3], None, "too shallow for any: the form's own stands");
        assert_eq!(Slide::Accuride3832E.clearances(12.7, 500.0)[0].as_deref(), Some("1/2 in"));
        assert_eq!(Slide::None.clearances(12.7, 500.0), [None, None, None, None]);
    }

    #[test]
    fn a_blum_box_from_its_opening_with_the_filled_in_clearances_passes() {
        let s = spec(json!({"units": "mm", "size_by": "opening", "width": "500", "height": "150", "depth": "560", "thickness": "16",
            "side_clearance": "5", "top_clearance": "7", "bottom_clearance": "14", "back_clearance": "27"}));
        let (said, slide) = Slide::Blum563H.check(&s);
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(slide.as_deref(), Some("Blum TANDEM plus BLUMOTION 563H, 563H5330B (533 mm, 21 in drawer)"));
    }

    #[test]
    fn a_half_inch_side_is_blums_least() {
        let half = spec(json!({"units": "mm", "width": "400", "depth": "533", "thickness": "12.7"}));
        assert!(Slide::Blum563H.check(&half).0.is_empty());
        let thinner = spec(json!({"units": "mm", "width": "400", "depth": "533", "thickness": "12"}));
        assert_eq!(Slide::Blum563H.check(&thinner).0.len(), 1);
    }

    #[test]
    fn a_blum_box_breaking_each_rule_says_so() {
        let s = spec(json!({"units": "mm", "size_by": "opening", "width": "500", "height": "150", "depth": "540", "thickness": "18",
            "side_clearance": "10", "top_clearance": "0", "bottom_clearance": "0", "back_clearance": "7"}));
        let (said, _) = Slide::Blum563H.check(&s);
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said[0].contains("sides 13 to 16 mm") && said[0].contains("18 mm"));
        assert!(said[1].contains("opening's less 42 mm") && said[1].contains("458 mm; this box's is 444 mm"));
        assert!(said[2].contains("less 21 mm") && said[2].contains("129 mm; this one is 150 mm"));
        assert!(said[3].contains("563H5330B") && said[3].contains("at least 557 mm deep; this one is 540 mm"));
        let odd = spec(json!({"units": "mm", "width": "200", "depth": "500", "thickness": "16"}));
        let (said, slide) = Slide::Blum563H.check(&odd);
        assert!(said.iter().any(|w| w.contains("inside width of at least 170 mm")), "{said:?}");
        assert!(said.iter().any(|w| w.contains("9, 12, 15, 18 or 21 in") && w.contains("500 mm deep")), "{said:?}");
        assert_eq!(slide.as_deref(), Some("Blum TANDEM plus BLUMOTION 563H"));
    }

    #[test]
    fn accuride_names_the_longest_slide_and_checks_the_side_space() {
        let s = spec(json!({"size_by": "opening", "width": "17", "depth": "22", "side_clearance": "1/2", "back_clearance": "1"}));
        let (said, slide) = Slide::Accuride3832E.check(&s);
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(slide.as_deref(), Some("Accuride 3832E, 3832-E20 (20 in)"), "21 in deep: the 20 in slide is 19.69 in long");
        let tight = spec(json!({"size_by": "opening", "width": "17", "height": "1.5", "top_clearance": "0", "side_clearance": "3/8", "depth": "5"}));
        let (said, slide) = Slide::Accuride3832E.check(&tight);
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said[0].contains("1/2 in (12.7 mm)") && said[0].contains("0.375 in"));
        assert!(said[1].contains("1.8 in (45.7 mm) high"));
        assert!(said[2].contains("shortest slide"));
        assert_eq!(slide.as_deref(), Some("Accuride 3832E"));
    }

    #[test]
    fn the_hook_fills_in_the_picked_slides_clearances() {
        let mut out = Map::new();
        out.insert("top_clearance".into(), json!({"default": "1/2 in"}));
        hook_defaults(&json!({"slide": "blum_563h", "units": "in", "thickness": "5/8", "depth": "22"}), &mut out);
        assert_eq!(out["side_clearance"]["default"], "5.125 mm", "5/8 in sides: 21 - 15.875");
        assert_eq!(out["top_clearance"]["default"], "7 mm", "over the form's own");
        assert_eq!(out["bottom_clearance"]["default"], "14 mm");
        assert_eq!(out["back_clearance"]["default"], "25.8 mm", "558.8 deep takes the 533 drawer");
        let mut none = Map::new();
        hook_defaults(&json!({"slide": "none"}), &mut none);
        assert!(none.is_empty());
        let mut side = Map::new();
        hook_defaults(&json!({"slide": "accuride_3832e", "thickness": "bad"}), &mut side);
        assert_eq!(side.len(), 1);
        assert_eq!(side["side_clearance"]["default"], "1/2 in");
    }

    #[test]
    fn only_the_undermount_slide_notches_the_back() {
        assert_eq!(Slide::Blum563H.back_notch(), Some((35.0, 13.0)));
        assert_eq!(Slide::Blum563H.bottom_recess(), Some(13.0));
        assert_eq!(Slide::Accuride3832E.bottom_recess(), None);
        let mut out = Map::new();
        hook_defaults(&json!({"slide": "blum_563h"}), &mut out);
        assert_eq!((&out["notch_length"]["default"], &out["notch_height"]["default"]), (&json!("35 mm"), &json!("13 mm")));
        assert_eq!(out["groove_height"]["default"], "13 mm");
        assert_eq!(Slide::Accuride3832E.back_notch(), None);
        assert_eq!(Slide::None.back_notch(), None);
        assert_eq!(Slide::from_id("blum_563h"), Slide::Blum563H);
        assert_eq!(Slide::from_id("other"), Slide::None);
    }
}

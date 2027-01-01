//! The drawer's front: a box front with a false front screwed on later, or an integral front that
//! is the show face; and its pull, as holes drilled through or a finger-pull cutout at the top.
//! Nothing here calls SolidCraft.

use crate::craft::plugin::types::PluginError;
use crate::{bad, form};
use serde_json::Value;

/// How far a hole or the cutout keeps clear of the joints, the groove and the edges.
const CLEAR: f64 = 1.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    /// A box front: a false front is screwed on from inside, through its clearance holes.
    Box,
    /// The box's front is the drawer's show face.
    Integral,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pull {
    None,
    Knob,
    /// A two-hole handle, its holes this far apart centre to centre.
    Handle {
        spacing: f64,
    },
    /// A cutout down from the top edge, centred.
    Finger {
        width: f64,
        depth: f64,
    },
}

/// The false front's screws: rows of holes, `count` a row, `inset` in from the front's ends and
/// from its top and bottom (a single row is centred up the front).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screws {
    pub count: usize,
    pub rows: usize,
    pub diameter: f64,
    pub inset: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Front {
    pub style: Style,
    pub pull: Pull,
    pub pull_diameter: f64,
    /// The pull's holes below the front's top edge; None for centred up the front.
    pub pull_drop: Option<f64>,
    pub screws: Option<Screws>,
}

/// What the front is laid out against, in the front's own terms: its length, its height, how far
/// each end is hidden in the joint (in a side), how high the bottom's groove (or rabbet) reaches
/// up it, and the bit.
#[derive(Clone, Copy, Debug)]
pub struct On {
    pub length: f64,
    pub height: f64,
    pub hidden: f64,
    pub floor: f64,
    /// The bit the front's profile, and so its finger pull, is cut with.
    pub bit: f64,
}

/// What a hole is for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    Pull,
    Screw,
}

/// A hole drilled through: its centre on the front, from its bottom-left corner, and its diameter.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hole {
    pub at: [f64; 2],
    pub diameter: f64,
}

impl Front {
    pub const STYLES: [&'static str; 2] = ["box", "integral"];
    pub const PULLS: [&'static str; 4] = ["none", "knob", "handle", "finger"];

    /// The front from the form, in the form's units (`k` mm each), checked against where it goes.
    pub fn from_form(p: &Value, k: f64, on: &On, show: impl Fn(f64) -> String) -> Result<Front, PluginError> {
        let style = match form::one_of(p, "front_style", "box", &Front::STYLES)?.as_str() {
            "integral" => Style::Integral,
            _ => Style::Box,
        };
        let pull = match form::one_of(p, "pull", "none", &Front::PULLS)?.as_str() {
            "knob" => Pull::Knob,
            "handle" => Pull::Handle { spacing: form::length_mm(p, "pull_spacing", 76.2, k)? },
            "finger" => Pull::Finger { width: form::length_mm(p, "finger_width", 76.2, k)?, depth: form::length_mm(p, "finger_depth", 19.05, k)? },
            _ => Pull::None,
        };
        let pull_diameter = form::length_mm(p, "pull_diameter", 4.7625, k)?;
        let pull_drop = match form::one_of(p, "pull_at", "centre", &["centre", "top"])?.as_str() {
            "top" => Some(form::length_mm(p, "pull_drop", 38.1, k)?),
            _ => None,
        };
        let screws = match style {
            Style::Integral => None,
            Style::Box => Some(Screws {
                count: whole(p, "screw_count", 2.0, 1, 10)?,
                rows: whole(p, "screw_rows", 1.0, 1, 2)?,
                diameter: form::length_mm(p, "screw_diameter", 4.7625, k)?,
                inset: form::length_mm(p, "screw_inset", 38.1, k)?,
            }),
        };
        let front = Front { style, pull, pull_diameter, pull_drop, screws };
        front.check(on, show)?;
        Ok(front)
    }

    /// Refuses a front whose holes or cutout can't go where they are asked for. Each refusal names
    /// the field that moves the hole.
    fn check(&self, on: &On, show: impl Fn(f64) -> String) -> Result<(), PluginError> {
        let (left, right) = (on.hidden + CLEAR, on.length - on.hidden - CLEAR);
        let (low, high) = (on.floor + CLEAR, on.height - CLEAR);
        let face = || format!("the front's face, {} to {} along it and {} to {} up it", show(left), show(right), show(low), show(high));
        if let Some(s) = self.screws {
            if s.diameter <= 0.0 {
                return Err(bad("screw_diameter", "must be more than 0"));
            }
            if s.inset < 0.0 {
                return Err(bad("screw_inset", "must be 0 or more"));
            }
            if s.count > 1 && 2.0 * s.inset >= on.length - 1e-9 {
                return Err(bad(
                    "screw_inset",
                    format!("must be less than half the front's length ({}), with more than one screw a row", show(on.length / 2.0)),
                ));
            }
            if s.rows == 2 && 2.0 * s.inset >= on.height - 1e-9 {
                return Err(bad("screw_inset", format!("must be less than half the front's height ({}), with two rows", show(on.height / 2.0))));
            }
        }
        let mut cut = None;
        match self.pull {
            Pull::Handle { spacing } if spacing <= 0.0 => return Err(bad("pull_spacing", "must be more than 0")),
            Pull::Finger { width, depth } => {
                if width <= on.bit || depth <= 0.0 {
                    return Err(if width <= on.bit {
                        bad("finger_width", format!("must be wider than the cutting bit ({}), which the front's profile is cut with", show(on.bit)))
                    } else {
                        bad("finger_depth", "must be more than 0")
                    });
                }
                if on.length / 2.0 - width / 2.0 < left - 1e-9 {
                    return Err(bad("finger_width", format!("the cutout must fit between the joints: {}", face())));
                }
                if on.height - depth < low - 1e-9 {
                    return Err(bad("finger_depth", format!("the cutout must stop above the bottom's groove: {}", face())));
                }
                // The cutout and the room kept round it.
                cut = Some((on.length / 2.0 - width / 2.0 - CLEAR, on.length / 2.0 + width / 2.0 + CLEAR, on.height - depth - CLEAR));
            }
            _ => {}
        }
        if !matches!(self.pull, Pull::None | Pull::Finger { .. }) && self.pull_diameter <= 0.0 {
            return Err(bad("pull_diameter", "must be more than 0"));
        }
        let holes = self.placed(on);
        for (i, &(h, from)) in holes.iter().enumerate() {
            let r = h.diameter / 2.0;
            let [x, y] = h.at;
            let at = format!("a hole {} across at {}, {}", show(h.diameter), show(x), show(y));
            let along = match from {
                From::Pull if matches!(self.pull, Pull::Handle { .. }) => "pull_spacing",
                From::Pull => "pull",
                From::Screw => "screw_inset",
            };
            let up = match from {
                From::Pull if self.pull_drop.is_some() => "pull_drop",
                From::Pull => "pull_at",
                From::Screw => {
                    if self.screws.is_some_and(|s| s.rows == 2) {
                        "screw_inset"
                    } else {
                        "screw_diameter"
                    }
                }
            };
            if x - r < left - 1e-9 || x + r > right + 1e-9 {
                return Err(bad(along, format!("{at} falls off {}", face())));
            }
            if y - r < low - 1e-9 || y + r > high + 1e-9 {
                return Err(bad(up, format!("{at} falls off {}", face())));
            }
            if let Some((_, _, under)) = cut.filter(|&(a, b, under)| x + r > a && x - r < b && y + r > under + 1e-9) {
                return Err(bad(up, format!("{at} meets the finger pull's cutout, which reaches down to {}", show(under + CLEAR))));
            }
            for &(g, was) in &holes[..i] {
                let apart = ((g.at[0] - x).powi(2) + (g.at[1] - y).powi(2)).sqrt();
                if apart < r + g.diameter / 2.0 + CLEAR {
                    let field = match (was, from) {
                        (From::Screw, From::Screw) if (g.at[1] - y).abs() < 1e-9 => "screw_count",
                        (From::Screw, From::Screw) => "screw_inset",
                        (From::Pull, From::Pull) => "pull_spacing",
                        _ if self.pull_drop.is_some() => "pull_drop",
                        _ if self.screws.is_some_and(|s| s.count == 1 && s.rows == 1) => "pull_at",
                        _ => "screw_inset",
                    };
                    return Err(bad(
                        field,
                        format!("the holes at {}, {} and {}, {} meet: space them further apart", show(g.at[0]), show(g.at[1]), show(x), show(y)),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Every hole drilled through the front: the pull's first, then the false front's screws.
    pub fn holes(&self, on: &On) -> Vec<Hole> {
        self.placed(on).into_iter().map(|(h, _)| h).collect()
    }

    /// The holes, each with what it is for. A pull centred up the front is at half its height; a
    /// single row of screws is centred on the face above the bottom's groove, out of its way.
    fn placed(&self, on: &On) -> Vec<(Hole, From)> {
        let mut out = Vec::new();
        let y = self.pull_drop.map_or(on.height / 2.0, |d| on.height - d);
        let mid = on.length / 2.0;
        let pull = |x: f64| (Hole { at: [x, y], diameter: self.pull_diameter }, From::Pull);
        match self.pull {
            Pull::Knob => out.push(pull(mid)),
            Pull::Handle { spacing } => out.extend([pull(mid - spacing / 2.0), pull(mid + spacing / 2.0)]),
            _ => {}
        }
        if let Some(s) = self.screws {
            let ys = if s.rows == 1 { vec![on.floor + (on.height - on.floor) / 2.0] } else { vec![s.inset, on.height - s.inset] };
            let (x0, x1) = (s.inset, on.length - s.inset);
            for y in ys {
                for i in 0..s.count {
                    let x = if s.count == 1 { mid } else { x0 + (x1 - x0) * i as f64 / (s.count - 1) as f64 };
                    out.push((Hole { at: [x, y], diameter: s.diameter }, From::Screw));
                }
            }
        }
        out
    }

    /// What the run says of a finger pull on a box front: the false front covers it.
    pub fn warning(&self) -> Option<String> {
        (self.style == Style::Box && self.cutout().is_some())
            .then(|| "the finger pull is cut in the box front, which the false front covers: cut the false front to match".to_string())
    }

    /// The finger pull's cutout: its width and depth, centred at the top.
    pub fn cutout(&self) -> Option<(f64, f64)> {
        match self.pull {
            Pull::Finger { width, depth } => Some((width, depth)),
            _ => None,
        }
    }

    /// What the reply says of the front.
    pub fn describe(&self, show: impl Fn(f64) -> String) -> String {
        let style = match (self.style, self.screws) {
            (Style::Box, Some(s)) => {
                format!(
                    "a box front for a false front, screwed on through {} holes {} across, in {}",
                    s.count * s.rows,
                    show(s.diameter),
                    if s.rows == 1 { "one row" } else { "two rows" }
                )
            }
            _ => "an integral front: the box's front is the show face".to_string(),
        };
        let pull = match self.pull {
            Pull::None => String::new(),
            Pull::Knob => format!("; a knob, its hole {} across", show(self.pull_diameter)),
            Pull::Handle { spacing } => format!("; a handle, two holes {} across, {} apart", show(self.pull_diameter), show(spacing)),
            Pull::Finger { width, depth } => format!("; a finger pull cut {} wide and {} deep from the top", show(width), show(depth)),
        };
        style + &pull
    }
}

/// A whole-number field between `lo` and `hi`.
fn whole(p: &Value, key: &str, default: f64, lo: usize, hi: usize) -> Result<usize, PluginError> {
    let v = form::num(p, key, default)?;
    if v.fract() != 0.0 || v < lo as f64 || v > hi as f64 {
        return Err(bad(key, format!("must be a whole number from {lo} to {hi}")));
    }
    Ok(v as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn show(v: f64) -> String {
        format!("{v} mm")
    }

    // A front 400 long, 120 high, its ends 6 into the sides, the bottom's groove 20 up.
    const ON: On = On { length: 400.0, height: 120.0, hidden: 6.0, floor: 20.0, bit: 6.0 };

    fn front(p: Value) -> Result<Front, PluginError> {
        Front::from_form(&p, 1.0, &ON, show)
    }

    fn at(f: &Front) -> Vec<[f64; 2]> {
        f.holes(&ON).iter().map(|h| h.at).collect()
    }

    #[test]
    fn a_box_front_has_its_screw_holes_in_two_rows() {
        let f = front(json!({"screw_count": "3", "screw_rows": "2", "screw_inset": "30", "screw_diameter": "4"})).unwrap();
        assert_eq!(at(&f), vec![[30.0, 30.0], [200.0, 30.0], [370.0, 30.0], [30.0, 90.0], [200.0, 90.0], [370.0, 90.0]]);
        let one = front(json!({"screw_count": "1", "screw_diameter": "4"})).unwrap();
        assert_eq!(at(&one), vec![[200.0, 70.0]], "centred, above the groove");
        assert!(f.describe(show).contains("6 holes 4 mm across, in two rows"));
    }

    #[test]
    fn the_lower_row_is_where_it_is_asked_for_or_refused() {
        let f = front(json!({"screw_rows": "2", "screw_inset": "25", "screw_diameter": "4"})).unwrap();
        assert_eq!(at(&f)[0], [25.0, 25.0]);
        let e = front(json!({"screw_rows": "2", "screw_inset": "10", "screw_diameter": "4"})).err().unwrap();
        assert!(format!("{e:?}").contains("screw_inset") && format!("{e:?}").contains("falls off"), "in the groove: {e:?}");
    }

    #[test]
    fn an_inset_past_half_the_front_is_refused() {
        let e = front(json!({"screw_inset": "200"})).err().unwrap();
        assert!(format!("{e:?}").contains("half the front's length"), "{e:?}");
        assert!(front(json!({"screw_inset": "200", "screw_count": "1"})).is_ok(), "one screw is centred");
        let e = front(json!({"screw_rows": "2", "screw_inset": "60"})).err().unwrap();
        assert!(format!("{e:?}").contains("half the front's height"), "{e:?}");
    }

    #[test]
    fn an_integral_front_has_only_its_pull() {
        let f = front(json!({"front_style": "integral", "pull": "knob", "pull_diameter": "5"})).unwrap();
        assert_eq!(f.holes(&ON), vec![Hole { at: [200.0, 60.0], diameter: 5.0 }], "centred on the front");
        let h = front(json!({"front_style": "integral", "pull": "handle", "pull_spacing": "96", "pull_at": "top", "pull_drop": "30"})).unwrap();
        assert_eq!(at(&h), vec![[152.0, 90.0], [248.0, 90.0]]);
        assert!(h.describe(show).starts_with("an integral front"));
    }

    #[test]
    fn a_finger_pull_is_cut_from_the_top() {
        let f = front(json!({"front_style": "integral", "pull": "finger", "finger_width": "80", "finger_depth": "25"})).unwrap();
        assert_eq!(f.cutout(), Some((80.0, 25.0)));
        assert!(f.holes(&ON).is_empty());
        assert!(front(json!({"front_style": "integral", "pull": "finger", "finger_depth": "100"})).is_err(), "down into the groove");
        assert!(front(json!({"front_style": "integral", "pull": "finger", "finger_width": "390"})).is_err(), "into the joints");
        // A box front's upper screws must keep out of the cutout, but only where it is.
        let e = front(json!({"pull": "finger", "finger_depth": "40", "screw_rows": "2", "screw_count": "3", "screw_inset": "30"})).err().unwrap();
        assert!(format!("{e:?}").contains("screw_inset") && format!("{e:?}").contains("cutout"), "{e:?}");
        let beside = front(json!({"pull": "finger", "finger_depth": "40", "screw_rows": "2", "screw_inset": "30"})).unwrap();
        assert_eq!(at(&beside)[3], [370.0, 90.0], "well along from the cutout");
        assert!(beside.warning().unwrap().contains("false front"));
        assert!(front(json!({"front_style": "integral", "pull": "finger"})).unwrap().warning().is_none());
        assert!(front(json!({"front_style": "integral", "pull": "finger", "finger_width": "6"})).is_err(), "no wider than the bit");
    }

    #[test]
    fn holes_off_the_face_or_meeting_are_refused() {
        for (p, field) in [
            (json!({"screw_inset": "5"}), "screw_inset"),
            (json!({"screw_count": "11"}), "screw_count"),
            (json!({"screw_rows": "3"}), "screw_rows"),
            (json!({"screw_diameter": "0"}), "screw_diameter"),
            (json!({"screw_count": "10", "screw_diameter": "40", "screw_inset": "30"}), "screw_count"),
            (json!({"pull": "handle", "pull_spacing": "500"}), "pull_spacing"),
            (json!({"pull": "handle", "pull_spacing": "2"}), "pull_spacing"),
            (json!({"pull": "knob", "screw_count": "1", "pull_at": "top", "pull_drop": "50"}), "pull_drop"),
            (json!({"pull": "handle", "pull_spacing": "0"}), "pull_spacing"),
            (json!({"pull": "knob", "pull_at": "top", "pull_drop": "0"}), "pull_drop"),
            (json!({"pull": "knob", "screw_count": "1", "screw_diameter": "20"}), "pull_at"),
        ] {
            let e = front(p.clone()).err().unwrap_or_else(|| panic!("{p} was taken"));
            assert!(format!("{e:?}").contains(field), "{p}: {e:?}");
        }
    }
}

#[cfg(test)]
mod on_tests {
    use crate::drawer::Spec;
    use serde_json::json;

    fn holes(extra: serde_json::Value) -> Result<Vec<[f64; 2]>, String> {
        let mut f = json!({"units": "mm", "width": "400", "height": "150", "depth": "450", "thickness": "15", "joint_bit": "6",
            "groove_height": "10", "bottom_thickness": "6", "screw_count": "2", "screw_diameter": "4"});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        Spec::from_form(&f).map(|s| s.front_holes().iter().map(|h| h.at).collect()).map_err(|e| format!("{e:?}"))
    }

    #[test]
    fn the_front_is_laid_out_on_its_joint() {
        // Dados 6 deep: the front is 382 long, 6 of each end in a side.
        assert_eq!(holes(json!({"joint": "dado", "dado_depth": "6", "screw_inset": "10"})).unwrap(), vec![[10.0, 83.0], [372.0, 83.0]]);
        assert!(holes(json!({"joint": "dado", "dado_depth": "6", "screw_inset": "8"})).unwrap_err().contains("falls off"), "in the dado");
        // A box joint's front runs to the corners: 15 of each end is in the sides' fingers.
        assert_eq!(holes(json!({"joint": "box", "screw_inset": "20"})).unwrap(), vec![[20.0, 83.0], [380.0, 83.0]]);
        assert!(holes(json!({"joint": "box", "screw_inset": "17"})).unwrap_err().contains("falls off"));
        // A rabbet's floor is the bottom's thickness: one row centred on 6 to 150.
        assert_eq!(holes(json!({"joint": "butt", "bottom_fit": "rabbet", "screw_inset": "30"})).unwrap(), vec![[30.0, 78.0], [340.0, 78.0]]);
    }
}

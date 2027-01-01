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
/// each end is hidden in the joint (in a side), and how high the bottom's groove (or rabbet) reaches
/// up it.
#[derive(Clone, Copy, Debug)]
pub struct On {
    pub length: f64,
    pub height: f64,
    pub hidden: f64,
    pub floor: f64,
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

    /// Refuses a front whose holes or cutout can't go where they are asked for.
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
        }
        match self.pull {
            Pull::Handle { spacing } if spacing <= 0.0 => return Err(bad("pull_spacing", "must be more than 0")),
            Pull::Finger { width, depth } => {
                if width <= 0.0 || depth <= 0.0 {
                    return Err(bad(if width <= 0.0 { "finger_width" } else { "finger_depth" }, "must be more than 0"));
                }
                if on.length / 2.0 - width / 2.0 < left - 1e-9 {
                    return Err(bad("finger_width", format!("the cutout must fit between the joints: {}", face())));
                }
                if on.height - depth < low - 1e-9 {
                    return Err(bad("finger_depth", format!("the cutout must stop above the bottom's groove: {}", face())));
                }
            }
            _ => {}
        }
        if !matches!(self.pull, Pull::None | Pull::Finger { .. }) && self.pull_diameter <= 0.0 {
            return Err(bad("pull_diameter", "must be more than 0"));
        }
        // Each hole within the face, below a finger pull's cutout, and clear of the others.
        let top = match self.pull {
            Pull::Finger { depth, .. } => on.height - depth - CLEAR,
            _ => high,
        };
        let holes = self.holes(on);
        for (i, h) in holes.iter().enumerate() {
            let r = h.diameter / 2.0;
            let field = if i < self.pull_holes(on).len() { "pull" } else { "screw_inset" };
            let [x, y] = h.at;
            if x - r < left - 1e-9 || x + r > right + 1e-9 || y - r < low - 1e-9 || y + r > top + 1e-9 {
                return Err(bad(field, format!("a hole {} across at {}, {} falls off {}", show(h.diameter), show(x), show(y), face())));
            }
            for g in &holes[..i] {
                let apart = ((g.at[0] - x).powi(2) + (g.at[1] - y).powi(2)).sqrt();
                if apart < r + g.diameter / 2.0 + CLEAR {
                    return Err(bad(field, format!("two holes meet at {}, {}: space them further apart", show(x), show(y))));
                }
            }
        }
        Ok(())
    }

    /// The pull's holes, centred along the front.
    fn pull_holes(&self, on: &On) -> Vec<Hole> {
        let y = self.pull_drop.map_or(on.floor + (on.height - on.floor) / 2.0, |d| on.height - d);
        let mid = on.length / 2.0;
        let hole = |x: f64| Hole { at: [x, y], diameter: self.pull_diameter };
        match self.pull {
            Pull::Knob => vec![hole(mid)],
            Pull::Handle { spacing } => vec![hole(mid - spacing / 2.0), hole(mid + spacing / 2.0)],
            _ => vec![],
        }
    }

    /// Every hole drilled through the front: the pull's first, then the false front's screws.
    pub fn holes(&self, on: &On) -> Vec<Hole> {
        let mut out = self.pull_holes(on);
        if let Some(s) = self.screws {
            let ys: Vec<f64> = if s.rows == 1 {
                vec![on.floor + (on.height - on.floor) / 2.0]
            } else {
                vec![s.inset.max(on.floor + CLEAR + s.diameter / 2.0), on.height - s.inset]
            };
            let (x0, x1) = (s.inset, on.length - s.inset);
            for y in ys {
                for i in 0..s.count {
                    let x = if s.count == 1 { on.length / 2.0 } else { x0 + (x1 - x0) * i as f64 / (s.count - 1) as f64 };
                    out.push(Hole { at: [x, y], diameter: s.diameter });
                }
            }
        }
        out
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
                format!("a box front for a false front, screwed on through {} holes {} across", s.count * s.rows, show(s.diameter))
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
    const ON: On = On { length: 400.0, height: 120.0, hidden: 6.0, floor: 20.0 };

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
        assert!(f.describe(show).contains("6 holes 4 mm across"));
    }

    #[test]
    fn the_lower_row_keeps_above_the_groove() {
        let f = front(json!({"screw_rows": "2", "screw_inset": "10", "screw_diameter": "4"})).unwrap();
        assert_eq!(at(&f)[0], [10.0, 23.0], "20 + 1 clear + the radius");
    }

    #[test]
    fn an_integral_front_has_only_its_pull() {
        let f = front(json!({"front_style": "integral", "pull": "knob", "pull_diameter": "5"})).unwrap();
        assert_eq!(f.holes(&ON), vec![Hole { at: [200.0, 70.0], diameter: 5.0 }]);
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
        // A box front's upper screws must stay below the cutout.
        let e = front(json!({"pull": "finger", "finger_depth": "40", "screw_rows": "2", "screw_inset": "30"})).err().unwrap();
        assert!(format!("{e:?}").contains("screw_inset"), "{e:?}");
    }

    #[test]
    fn holes_off_the_face_or_meeting_are_refused() {
        for (p, field) in [
            (json!({"screw_inset": "5"}), "screw_inset"),
            (json!({"screw_count": "11"}), "screw_count"),
            (json!({"screw_rows": "3"}), "screw_rows"),
            (json!({"screw_diameter": "0"}), "screw_diameter"),
            (json!({"pull": "handle", "pull_spacing": "500"}), "pull"),
            (json!({"pull": "knob", "screw_rows": "1", "screw_count": "1"}), "screw_inset"),
            (json!({"pull": "handle", "pull_spacing": "0"}), "pull_spacing"),
            (json!({"pull": "knob", "pull_at": "top", "pull_drop": "0"}), "pull"),
        ] {
            let e = front(p.clone()).err().unwrap_or_else(|| panic!("{p} was taken"));
            assert!(format!("{e:?}").contains(field), "{p}: {e:?}");
        }
    }
}

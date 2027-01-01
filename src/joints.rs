//! The corners: how the front and back meet the sides. Each part's two ends are described as
//! bands up its height, each set in from the part's end by some amount (a finger's root, a blind
//! dado's shoulder, a slide's notch), and its outline is drawn from them. Nothing here calls
//! SolidCraft.

use crate::craft::plugin::types::PluginError;
use crate::geom::{dogbone, relief_reach};
use crate::{bad, form};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Joint {
    /// The front and back between the sides, screwed or glued.
    Butt,
    /// The front and back sit in dados in the sides: `depth` into the sides, `setback` from the
    /// sides' ends, stopped `stop` short of the top (blind) or running through.
    Dado { depth: f64, setback: f64, stop: Option<f64> },
    /// Interlocking fingers: the height in `count` equal bands, the sides holding the first, third…
    /// (the bottom and, with an odd count, the top), the front and back the others.
    Box { count: u32 },
}

/// What the joint is read against: the parts' thickness `t`, the box's height `h` and depth,
/// the joints' end mill `bit`, and whether corners get dogbones.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub t: f64,
    pub h: f64,
    pub depth: f64,
    pub bit: f64,
    pub relief: bool,
}

/// A band of a part's end: from `y0` to `y1` up the part, its end set in by `inset` from the
/// part's end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Band {
    pub y0: f64,
    pub y1: f64,
    pub inset: f64,
}

impl Joint {
    pub const IDS: [&'static str; 3] = ["dado", "box", "butt"];

    /// The joint from the form, for the box's `box_sizes`. Refused with the field and the reason when it cannot
    /// be cut.
    pub fn from_form(p: &Value, k: f64, box_sizes: &Sizes, show: impl Fn(f64) -> String) -> Result<Joint, PluginError> {
        let Sizes { t, h, depth, bit, relief } = *box_sizes;
        match form::one_of(p, "joint", "dado", &Joint::IDS)?.as_str() {
            "butt" => Ok(Joint::Butt),
            "box" => {
                let n = form::num(p, "fingers", 5.0)?;
                if n.fract() != 0.0 || !(2.0..=50.0).contains(&n) {
                    return Err(bad("fingers", "must be a whole number from 2 to 50"));
                }
                let count = n as u32;
                let width = h / n;
                if width <= bit {
                    return Err(bad(
                        "fingers",
                        format!("each finger would be {}, no wider than the {} bit: use fewer fingers", show(width), show(bit)),
                    ));
                }
                let (r, at) = dogbone(bit / 2.0);
                let need = 2.0 * relief_reach(r, at);
                if relief && width < need {
                    return Err(bad(
                        "fingers",
                        format!(
                            "each finger would be {}, too narrow for dogbones with this bit (at least {}): use fewer fingers, or turn Dogbone corner relief off",
                            show(width),
                            show(need)
                        ),
                    ));
                }
                Ok(Joint::Box { count })
            }
            _ => {
                let d = form::length_mm(p, "dado_depth", 6.35, k)?;
                if d <= 0.0 || d >= t {
                    return Err(bad("dado_depth", format!("must be more than 0 and less than the sides' thickness ({})", show(t))));
                }
                let setback = form::length_mm(p, "dado_setback", 6.35, k)?;
                if setback < 0.0 {
                    return Err(bad("dado_setback", "can't be less than 0"));
                }
                if 2.0 * (setback + t) >= depth {
                    return Err(bad(
                        "dado_setback",
                        format!("the two dados, {} wide and {} in from each end, don't fit in sides {} long", show(t), show(setback), show(depth)),
                    ));
                }
                if t <= bit {
                    return Err(bad(
                        "thickness",
                        format!("the dados are as wide as the front and back ({}): they must be wider than the {} bit", show(t), show(bit)),
                    ));
                }
                let stop = if form::flag(p, "dado_blind", false)? {
                    let stop = form::length_mm(p, "blind_stop", 12.7, k)?;
                    if stop <= 0.0 || stop >= h {
                        return Err(bad("blind_stop", format!("must be more than 0 and less than the box's height ({})", show(h))));
                    }
                    Some(stop)
                } else {
                    None
                };
                Ok(Joint::Dado { depth: d, setback, stop })
            }
        }
    }

    /// The front's and back's length, for a box `w` wide with sides `t` thick: between the sides,
    /// into their dados, or to the corner for fingers.
    pub fn cross_length(self, w: f64, t: f64) -> f64 {
        match self {
            Joint::Butt => w - 2.0 * t,
            Joint::Dado { depth, .. } => w - 2.0 * t + 2.0 * depth,
            Joint::Box { .. } => w,
        }
    }

    /// How far the front's and back's ends are in from the box's outside face.
    pub fn cross_end_in(self, t: f64) -> f64 {
        match self {
            Joint::Butt => t,
            Joint::Dado { depth, .. } => t - depth,
            Joint::Box { .. } => 0.0,
        }
    }

    /// How far the front's and back's outside faces are in from the sides' ends.
    pub fn setback(self) -> f64 {
        match self {
            Joint::Dado { setback, .. } => setback,
            _ => 0.0,
        }
    }

    /// The sides' ends, for a box `h` high with parts `t` thick.
    pub fn side_end(self, h: f64, t: f64) -> Vec<Band> {
        match self {
            Joint::Box { count } => fingers(h, count, t, false),
            _ => vec![Band { y0: 0.0, y1: h, inset: 0.0 }],
        }
    }

    /// The front's and back's ends.
    pub fn cross_end(self, h: f64, t: f64) -> Vec<Band> {
        match self {
            Joint::Box { count } => fingers(h, count, t, true),
            Joint::Dado { depth, stop: Some(stop), .. } => {
                // The shoulder above the dado's stopped end covers it.
                vec![Band { y0: 0.0, y1: h - stop, inset: 0.0 }, Band { y0: h - stop, y1: h, inset: depth }]
            }
            _ => vec![Band { y0: 0.0, y1: h, inset: 0.0 }],
        }
    }

    /// What the reply says of the joint.
    pub fn describe(self, show: impl Fn(f64) -> String) -> String {
        match self {
            Joint::Butt => "butt: the front and back between the sides".into(),
            Joint::Dado { depth, setback, stop } => {
                let run = match stop {
                    Some(s) => format!("stopped {} short of the top", show(s)),
                    None => "through".into(),
                };
                format!("dado: the front and back in dados {} deep, set {} from the sides' ends, {run}", show(depth), show(setback))
            }
            Joint::Box { count } => format!("box joint: {count} fingers up each corner"),
        }
    }
}

/// A finger-jointed end: `count` equal bands up `h`, every other one set in by `t`. The sides keep
/// the first band (`cross` false); the front and back set it in.
fn fingers(h: f64, count: u32, t: f64, cross: bool) -> Vec<Band> {
    let w = h / count as f64;
    (0..count)
        .map(|i| {
            let sides_own = i % 2 == 0;
            let y1 = if i + 1 == count { h } else { w * (i + 1) as f64 };
            Band { y0: w * i as f64, y1, inset: if sides_own == cross { t } else { 0.0 } }
        })
        .collect()
}

/// `bands` with a notch at their bottom: up to `height`, set in at least `n`.
pub fn notched(bands: &[Band], n: f64, height: f64) -> Vec<Band> {
    let mut out = Vec::new();
    for b in bands {
        if b.y1 <= height {
            out.push(Band { inset: b.inset.max(n), ..*b });
        } else if b.y0 >= height {
            out.push(*b);
        } else {
            out.push(Band { y1: height, inset: b.inset.max(n), ..*b });
            out.push(Band { y0: height, ..*b });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn show(v: f64) -> String {
        format!("{v} mm")
    }

    fn sizes(t: f64, relief: bool) -> Sizes {
        Sizes { t, h: 100.0, depth: 400.0, bit: 6.0, relief }
    }

    fn joint(p: Value) -> Result<Joint, PluginError> {
        Joint::from_form(&p, 1.0, &sizes(12.0, true), show)
    }

    #[test]
    fn the_joints_read_from_the_form() {
        assert_eq!(joint(json!({})).unwrap(), Joint::Dado { depth: 6.35, setback: 6.35, stop: None });
        assert_eq!(joint(json!({"dado_blind": true, "blind_stop": "10"})).unwrap(), Joint::Dado { depth: 6.35, setback: 6.35, stop: Some(10.0) });
        assert_eq!(joint(json!({"joint": "box", "fingers": "5"})).unwrap(), Joint::Box { count: 5 });
        assert_eq!(joint(json!({"joint": "butt"})).unwrap(), Joint::Butt);
    }

    #[test]
    fn joints_that_cannot_be_cut_are_refused() {
        for (p, field) in [
            (json!({"dado_depth": "12"}), "dado_depth"),
            (json!({"dado_setback": "-1"}), "dado_setback"),
            (json!({"dado_setback": "190"}), "dado_setback"),
            (json!({"dado_blind": true, "blind_stop": "100"}), "blind_stop"),
            (json!({"joint": "box", "fingers": "2.5"}), "fingers"),
            (json!({"joint": "box", "fingers": "17"}), "fingers"),
            (json!({"joint": "box", "fingers": "12"}), "fingers"),
        ] {
            let e = joint(p.clone()).err().unwrap_or_else(|| panic!("{p} was taken"));
            assert!(format!("{e:?}").contains(field), "{p}: {e:?}");
        }
        // 12 fingers in 100: 8.3 each, wider than the bit but too narrow for its dogbones; fine without.
        assert!(Joint::from_form(&json!({"joint": "box", "fingers": "12"}), 1.0, &sizes(12.0, false), show).is_ok());
        // The dado no wider than the bit.
        assert!(Joint::from_form(&json!({}), 1.0, &sizes(6.0, true), show).is_err());
    }

    #[test]
    fn the_front_and_back_reach_into_the_joint() {
        let d = Joint::Dado { depth: 6.0, setback: 5.0, stop: None };
        assert_eq!(
            (Joint::Butt.cross_length(400.0, 12.0), d.cross_length(400.0, 12.0), Joint::Box { count: 5 }.cross_length(400.0, 12.0)),
            (376.0, 388.0, 400.0)
        );
        assert_eq!((Joint::Butt.cross_end_in(12.0), d.cross_end_in(12.0), Joint::Box { count: 5 }.cross_end_in(12.0)), (12.0, 6.0, 0.0));
    }

    #[test]
    fn fingers_alternate_between_the_sides_and_the_front() {
        let j = Joint::Box { count: 5 };
        let side = j.side_end(100.0, 12.0);
        let cross = j.cross_end(100.0, 12.0);
        assert_eq!(side.iter().map(|b| b.inset).collect::<Vec<_>>(), [0.0, 12.0, 0.0, 12.0, 0.0]);
        assert_eq!(cross.iter().map(|b| b.inset).collect::<Vec<_>>(), [12.0, 0.0, 12.0, 0.0, 12.0]);
        assert_eq!((side[4].y0, side[4].y1), (80.0, 100.0));
    }

    #[test]
    fn a_blind_dados_shoulder_and_a_slides_notch() {
        let j = Joint::Dado { depth: 6.0, setback: 5.0, stop: Some(10.0) };
        assert_eq!(j.cross_end(100.0, 12.0), [Band { y0: 0.0, y1: 90.0, inset: 0.0 }, Band { y0: 90.0, y1: 100.0, inset: 6.0 }]);
        let n = notched(&j.cross_end(100.0, 12.0), 29.0, 13.0);
        assert_eq!(n, [Band { y0: 0.0, y1: 13.0, inset: 29.0 }, Band { y0: 13.0, y1: 90.0, inset: 0.0 }, Band { y0: 90.0, y1: 100.0, inset: 6.0 }]);
        // A finger deeper than the notch keeps its depth.
        let f = notched(&Joint::Box { count: 5 }.cross_end(100.0, 40.0), 35.0, 13.0);
        assert_eq!(f[0], Band { y0: 0.0, y1: 13.0, inset: 40.0 });
    }
}

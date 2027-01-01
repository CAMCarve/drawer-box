//! The drawer's bottom: how it is held, and the groove or rabbet it sits in. Nothing here calls
//! SolidCraft.

use crate::craft::plugin::types::PluginError;
use crate::{bad, form};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// In a groove round all four parts.
    Groove,
    /// In grooves in the sides and front; the back stops on top of the bottom, which slides in
    /// under it from the back and is screwed up into it.
    SlideIn,
    /// In a rabbet round the bottom edges of all four parts, screwed up into it.
    Rabbet,
}

/// The bottom's fit and its groove (or rabbet): how deep into the parts, how high its lower face
/// is above their bottom edge (0 for a rabbet), and the play the bottom is made smaller by, in
/// total across each way it sits in grooves.
/// What the bottom is read against: the parts' thickness `t`, the box's height `h`, the bottom's
/// thickness `bt`, whether the corners are box-jointed, and the slide's bottom recess, which a
/// groove's height starts on when the form leaves it out.
#[derive(Clone, Copy, Debug)]
pub struct Of {
    pub t: f64,
    pub h: f64,
    pub bt: f64,
    pub box_joint: bool,
    pub recess: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bottom {
    pub fit: Fit,
    pub depth: f64,
    pub height: f64,
    pub play: f64,
}

impl Bottom {
    pub const IDS: [&'static str; 3] = ["groove", "slide_in", "rabbet"];

    /// The bottom from the form, for the box's `of` sizes.
    pub fn from_form(p: &Value, k: f64, of: &Of, show: impl Fn(f64) -> String) -> Result<Bottom, PluginError> {
        let Of { t, h, bt, box_joint, recess } = *of;
        let fit = match form::one_of(p, "bottom_fit", "groove", &Bottom::IDS)?.as_str() {
            "slide_in" => Fit::SlideIn,
            "rabbet" => Fit::Rabbet,
            _ => Fit::Groove,
        };
        if fit == Fit::SlideIn && box_joint {
            return Err(bad(
                "bottom_fit",
                "a slid-in bottom needs the back to stop above it, which would leave the box joint's corners open below: pick In a groove, or another joint",
            ));
        }
        let depth = form::length_mm(p, "groove_depth", 6.35, k)?;
        if depth <= 0.0 || depth >= t {
            return Err(bad("groove_depth", format!("must be more than 0 and less than the parts' thickness ({})", show(t))));
        }
        let height = if fit == Fit::Rabbet {
            0.0
        } else {
            let v = form::length_mm(p, "groove_height", recess.unwrap_or(12.7), k)?;
            if v <= 0.0 {
                return Err(bad("groove_height", "must be more than 0: at 0, pick In a rabbet"));
            }
            v
        };
        if height + bt >= h - 1e-9 {
            return Err(if fit == Fit::Rabbet {
                bad("bottom_thickness", format!("a bottom {} thick doesn't fit in a box {} high", show(bt), show(h)))
            } else {
                bad("groove_height", format!("the bottom's groove, {} up and {} wide, doesn't fit in a box {} high", show(height), show(bt), show(h)))
            });
        }
        let play = form::length_mm(p, "bottom_play", 1.5875, k)?;
        if play < 0.0 || play >= 2.0 * depth {
            return Err(bad("bottom_play", format!("must be 0 or more and less than twice the groove's depth ({})", show(2.0 * depth))));
        }
        Ok(Bottom { fit, depth, height, play })
    }

    /// The top of the bottom, above the parts' bottom edge: where a slid-in bottom's back stands.
    pub fn top(self, bt: f64) -> f64 {
        self.height + bt
    }

    /// What the reply says of the bottom.
    pub fn describe(self, show: impl Fn(f64) -> String) -> String {
        match self.fit {
            Fit::Groove => format!("in a groove {} deep, {} up, round all four parts", show(self.depth), show(self.height)),
            Fit::SlideIn => format!(
                "slid in under the back: grooves {} deep, {} up, in the sides and front; the back stands on the bottom",
                show(self.depth),
                show(self.height)
            ),
            Fit::Rabbet => format!("in a rabbet {} deep round the bottom edges, screwed up into it", show(self.depth)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn show(v: f64) -> String {
        format!("{v} mm")
    }

    fn of(box_joint: bool, recess: Option<f64>) -> Of {
        Of { t: 12.0, h: 100.0, bt: 6.0, box_joint, recess }
    }

    fn bottom(p: Value) -> Result<Bottom, PluginError> {
        Bottom::from_form(&p, 1.0, &of(false, None), show)
    }

    #[test]
    fn the_bottom_reads_from_the_form() {
        assert_eq!(bottom(json!({})).unwrap(), Bottom { fit: Fit::Groove, depth: 6.35, height: 12.7, play: 1.5875 });
        assert_eq!(bottom(json!({"bottom_fit": "rabbet", "groove_depth": "6", "groove_height": "40"})).unwrap().height, 0.0);
        let blum = Bottom::from_form(&json!({}), 1.0, &of(false, Some(13.0)), show).unwrap();
        assert_eq!(blum.height, 13.0, "the slide's recess when the form leaves it out");
        assert_eq!(bottom(json!({"bottom_fit": "slide_in"})).unwrap().top(6.0), 18.7);
    }

    #[test]
    fn a_bottom_that_cannot_fit_is_refused() {
        for (p, field) in [
            (json!({"groove_depth": "12"}), "groove_depth"),
            (json!({"groove_height": "0"}), "groove_height"),
            (json!({"groove_height": "94"}), "groove_height"),
            (json!({"bottom_play": "-1"}), "bottom_play"),
            (json!({"bottom_play": "13"}), "bottom_play"),
        ] {
            let e = bottom(p.clone()).err().unwrap_or_else(|| panic!("{p} was taken"));
            assert!(format!("{e:?}").contains(field), "{p}: {e:?}");
        }
        let e = Bottom::from_form(&json!({"bottom_fit": "slide_in"}), 1.0, &of(true, None), show).err().unwrap();
        assert!(format!("{e:?}").contains("box joint"), "{e:?}");
    }
}

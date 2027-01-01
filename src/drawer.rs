//! The drawer box: its sizes read from the form (the box's own, or an opening's less its
//! clearances), its parts laid flat on the material, and the cut list. Nothing here calls
//! SolidCraft, so it is unit-tested natively (`cargo test`).

use crate::bottom::{self, Bottom, Fit};
use crate::craft::plugin::types::PluginError;
use crate::font;
use crate::front::{self, Front, Hole, Style};
use crate::geom::{P, RUN_PAST, dogbone, inside_corners, polygon, relieve};
use crate::joints::{Band, Joint, Sizes, notched};
use crate::slides::Slide;
use crate::{bad, form};
use serde_json::{Value, json};

/// Millimetres an inch.
pub const INCH: f64 = 25.4;

/// Lengths are in mm throughout.
#[derive(Clone)]
pub struct Spec {
    /// Inches (the form's units) or millimetres, for what the reply says.
    pub inches: bool,
    /// The box's outside width (side to side), height and depth (front to back).
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    /// Sized from an opening: its width, height and depth, which the box is worked from.
    pub opening: Option<[f64; 3]>,
    /// With the opening: its side, top, bottom and back clearances, as read.
    pub clearances: [f64; 4],
    /// The sides', front's and back's thickness.
    pub thickness: f64,
    pub bottom_thickness: f64,
    /// The slides the drawer runs on.
    pub slide: Slide,
    /// The slide's notch at each of the back's bottom corners, from the box's outside face: its
    /// length and height, as the form gives them (the slide's to start with).
    pub notch: Option<(f64, f64)>,
    /// How the front and back meet the sides.
    pub joint: Joint,
    /// How the bottom is held.
    pub bottom: Bottom,
    /// The front's style and pull.
    pub front: Front,
    /// Each part's name engraved on its inside face: the text's height and the engraving's depth.
    pub labels: Option<(f64, f64)>,
    /// How wide the engraving tool cuts at the labels' depth, once one is picked: the labels keep
    /// half of it (or of the cutting bit, the wider) clear of every cut round them.
    pub engrave_width: f64,
    /// The end mill the joints are cut with: the dogbones are sized for it.
    pub bit: f64,
    /// Dogbones in the inside corners a square part seats in.
    pub relief: bool,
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
            joint: Joint::Butt,
            bottom: Bottom { fit: Fit::Groove, depth: 0.0, height: 0.0, play: 0.0 },
            front: Front { style: Style::Integral, pull: front::Pull::None, pull_diameter: 0.0, pull_drop: None, screws: None },
            bit: positive(p, "joint_bit", 3.175, k)?,
            relief: form::flag(p, "corner_relief", true)?,
            gap: at_least_0(p, "gap", 12.7, k)?,
            labels: None,
            engrave_width: 0.0,
            clearances: [0.0; 4],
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
            s.clearances = [side, top, bottom, back];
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
        let box_sizes = Sizes { t: s.thickness, h: s.height, depth: s.depth, bit: s.bit, relief: s.relief };
        let joint = Joint::from_form(p, k, &box_sizes, |v| s.show(v))?;
        s.joint = joint;
        let of = bottom::Of {
            t: s.thickness,
            h: s.height,
            bt: s.bottom_thickness,
            box_joint: matches!(joint, Joint::Box { .. }),
            recess: slide.bottom_recess(),
        };
        s.bottom = Bottom::from_form(p, k, &of, |v| s.show(v))?;
        if let Joint::Dado { stop: Some(stop), .. } = s.joint {
            let back = s.back_height();
            if stop >= back - 1e-9 {
                return Err(bad(
                    "blind_stop",
                    format!("with the bottom slid in, the back is {} high: the dados must stop less than that short of the top", s.show(back)),
                ));
            }
        }
        s.front = Front::from_form(p, k, &s.front_on(), |v| s.show(v))?;
        if form::flag(p, "labels_enable", false)? {
            let (h, d) = (positive(p, "label_height", 12.7, k)?, positive(p, "label_depth", 0.79375, k)?);
            let thinnest = s.thickness.min(s.bottom_thickness);
            if d >= thinnest {
                return Err(bad("label_depth", format!("must be less than the thinnest part ({})", s.show(thinnest))));
            }
            s.labels = Some((h, d));
        }
        Ok(s)
    }

    /// The holes through the front, from its bottom-left corner as laid out.
    pub fn front_holes(&self) -> Vec<Hole> {
        self.front.holes(&self.front_on())
    }

    /// Where the front's holes and cutout go: along its length, clear of its ends hidden in the
    /// sides, and above the bottom's groove.
    fn front_on(&self) -> front::On {
        let t = self.thickness;
        front::On {
            length: self.cross_length(),
            height: self.height,
            hidden: t - self.joint.cross_end_in(t),
            floor: self.bottom.top(self.bottom_thickness),
            bit: self.bit,
        }
    }

    /// A length as the reply says it: in the form's units.
    pub fn show(&self, mm: f64) -> String {
        // A 1/32 in step keeps its fifth place: 1/32 in is 0.03125 in, not 0.0312.
        let v = mm / 25.4;
        let places = if ((v * 32.0).round() - v * 32.0).abs() < 1e-9 { 5 } else { 4 };
        if self.inches { format!("{} in", trim(v, places)) } else { format!("{} mm", trim(mm, 2)) }
    }

    /// The front's and back's length, and how far the bottom reaches front to back.
    fn cross_length(&self) -> f64 {
        self.joint.cross_length(self.width, self.thickness)
    }

    /// The back's notch for the slide, from the back's end: the slide's runs from the box's
    /// outside face, and the back's ends are in from it by the joint. None when the slide has
    /// none, the sides already cover it, or the back is too small for both.
    fn back_notch(&self) -> Option<(f64, f64)> {
        self.notch_on_back().filter(|&(n, height)| self.notch_fits(n, height))
    }

    /// The slide's notch as it falls on the back: its length from the back's end, and its height
    /// above the back's bottom edge, which a slid-in bottom lifts. None when the back is clear of it.
    fn notch_on_back(&self) -> Option<(f64, f64)> {
        let (from_outside, height) = self.notch?;
        let n = from_outside - self.joint.cross_end_in(self.thickness);
        let lift = if self.bottom.fit == Fit::SlideIn { self.bottom.top(self.bottom_thickness) } else { 0.0 };
        let height = height - lift;
        (n > 0.0 && height > 1e-9).then_some((n, height))
    }

    /// Both notches fit in the back with some of its bottom edge left between them, and below its
    /// top.
    fn notch_fits(&self, n: f64, height: f64) -> bool {
        2.0 * n < self.cross_length() - 1e-9 && height < self.back_height() - 1e-9
    }

    /// What the run says when the back is too small for the slide's notches, which are then left
    /// off.
    pub fn notch_warning(&self) -> Option<String> {
        let (n, height) = self.notch_on_back()?;
        (!self.notch_fits(n, height)).then(|| {
            format!(
                "the back ({} long, {} high) is too small for the slide's notches, {} long by {} high at each bottom corner: they are left off",
                self.show(self.cross_length()),
                self.show(self.back_height()),
                self.show(n),
                self.show(height)
            )
        })
    }

    /// The parts' sizes: the sides the box's full depth, the front and back as the joint makes
    /// them, the bottom between all four (inside the front's and back's setback).
    fn sizes(&self) -> [(&'static str, f64, f64, f64); 5] {
        let t = self.thickness;
        let cross = self.cross_length();
        [
            ("Left side", self.depth, self.height, t),
            ("Right side", self.depth, self.height, t),
            ("Front", cross, self.height, t),
            ("Back", cross, self.back_height(), t),
            ("Bottom", self.bottom_length(), self.bottom_width(), self.bottom_thickness),
        ]
    }

    /// The back's height: the box's, or for a slid-in bottom, from the bottom's top up.
    fn back_height(&self) -> f64 {
        match self.bottom.fit {
            Fit::SlideIn => self.height - self.bottom.top(self.bottom_thickness),
            _ => self.height,
        }
    }

    /// The box's inside, between the sides and between the front and back.
    fn inside(&self) -> (f64, f64) {
        let t = self.thickness;
        (self.width - 2.0 * t, self.depth - 2.0 * (t + self.joint.setback()))
    }

    /// The bottom, side to side: the inside and its groove (or rabbet) each side, less the play.
    fn bottom_length(&self) -> f64 {
        self.inside().0 + 2.0 * self.bottom.depth - self.bottom.play
    }

    /// The bottom, front to back: the same, or for a slid-in bottom, from the front's groove to
    /// the back's outside face, less half the play.
    fn bottom_width(&self) -> f64 {
        let b = self.bottom;
        match b.fit {
            Fit::SlideIn => self.inside().1 + b.depth + self.thickness - b.play / 2.0,
            _ => self.inside().1 + 2.0 * b.depth - b.play,
        }
    }

    /// The bottom is cut from its own sheet when it isn't the parts' thickness.
    pub fn bottom_on_own_sheet(&self) -> bool {
        (self.bottom_thickness - self.thickness).abs() > 1e-6
    }

    /// Where a part's groove (or rabbet) starts along it, from its end: far enough past the
    /// bottom's edge (in the mating part, by the groove's depth) for the bit's round end; or
    /// through, when that would be before the part's end.
    fn groove_start(&self, name: &str) -> f64 {
        let t = self.thickness;
        // Where the mating part's inside face is, along this part.
        let mating = if name.ends_with(" side") { self.joint.setback() + t } else { t - self.joint.cross_end_in(t) };
        let start = mating - self.bottom.depth - self.run_past();
        if start < 0.0 { -self.run_past() } else { start }
    }

    /// What the run says when the slide asks for the bottom recessed and the bottom isn't there.
    pub fn recess_warning(&self) -> Option<String> {
        let recess = self.slide.bottom_recess()?;
        let name = self.slide.name();
        match self.bottom.fit {
            Fit::Rabbet => Some(format!(
                "{name} needs the bottom {} up from the sides' bottom edge; a bottom in a rabbet is flush with it. Pick In a groove{}",
                self.show(recess),
                if matches!(self.joint, Joint::Box { .. }) { "" } else { " or Slid in under the back" }
            )),
            _ if (self.bottom.height - recess).abs() > 0.5 => Some(format!(
                "{name} needs the bottom {} up from the sides' bottom edge; its groove is {} up",
                self.show(recess),
                self.show(self.bottom.height)
            )),
            _ => None,
        }
    }

    /// What the run says when a slid-in bottom leaves the back's dados open below the back.
    pub fn open_dado_warning(&self) -> Option<String> {
        (self.bottom.fit == Fit::SlideIn && matches!(self.joint, Joint::Dado { .. })).then(|| {
            format!(
                "with the bottom slid in, the back's dados are open for {} below the back: they show from below and behind",
                self.show(self.bottom.top(self.bottom_thickness))
            )
        })
    }

    /// What the run says when the groove is too deep to stop behind the front and back: the
    /// sides' grooves (or rabbets) then run out through their ends and show.
    pub fn groove_warning(&self) -> Option<String> {
        let what = if self.bottom.fit == Fit::Rabbet { "rabbet" } else { "groove" };
        let most = self.thickness - self.run_past();
        // The side's lip in front of the front (and behind the back) shows too.
        (self.groove_start("Left side") < self.joint.setback() - 1e-9).then(|| {
            format!(
                "the bottom's {what} is too deep ({}) to stop out of sight in the sides with the {} cutting bit: it runs out through their ends and shows. Make it no deeper than {}",
                self.show(self.bottom.depth),
                self.show(self.bit),
                self.show(most.max(0.0))
            )
        })
    }

    /// Each part's two ends, as bands up its height.
    fn ends(&self, name: &str) -> Vec<Band> {
        let (h, t) = (self.height, self.thickness);
        match name {
            "Left side" | "Right side" => self.joint.side_end(h, t),
            "Front" => self.joint.cross_end(h, t),
            "Back" => {
                let ends = self.joint.cross_end(self.back_height(), t);
                match self.back_notch() {
                    Some((n, nh)) => notched(&ends, n, nh),
                    None => ends,
                }
            }
            _ => vec![Band { y0: 0.0, y1: self.bottom_width(), inset: 0.0 }],
        }
    }

    /// What the cut list says of a part's joint at its ends: the sides' dados or the tongues in
    /// them, the fingers, or the front and back fitting between the sides.
    fn joint_note(&self, p: &Part) -> Vec<String> {
        let side = p.name.ends_with(" side");
        let u = |v: f64| self.show(v);
        let note = match (self.joint, p.name) {
            (_, "Bottom") => return Vec::new(),
            (Joint::Dado { depth, setback, stop }, _) if side => {
                let run = stop.map_or("through".to_string(), |st| format!("stopped {} short of the top", u(st)));
                format!("a dado at each end, {} wide and {} deep, {} in from the end, {run}", u(self.thickness), u(depth), u(setback))
            }
            (Joint::Dado { depth, stop, .. }, _) => {
                let cut = stop.map_or(String::new(), |st| format!(", stopping {} short of the top where the dados stop", u(st)));
                format!("a tongue {} long at each end, into the sides' dados{cut}", u(depth))
            }
            (Joint::Box { count }, _) => {
                let first = if side { "the first at the bottom edge" } else { "the first set in at the bottom edge" };
                format!("{count} finger bands at each end, {} high and {} deep, {first}", u(self.height / count as f64), u(self.thickness))
            }
            (Joint::Butt, _) if side => "the front and back fit between the sides".to_string(),
            (Joint::Butt, _) => "fits between the sides: screwed or glued through them".to_string(),
        };
        vec![note]
    }

    /// What the cut list says of a part's groove (or rabbet) for the bottom.
    fn groove_note(&self, p: &Part) -> Option<String> {
        let b = self.bottom;
        if p.name == "Bottom" || (b.fit == Fit::SlideIn && p.name == "Back") {
            return None;
        }
        let u = |v: f64| self.show(v);
        Some(
            match b.fit {
                Fit::Rabbet => format!("a rabbet {} deep and {} high along its bottom edge, inside", u(b.depth), u(self.bottom_thickness)),
                _ => format!("a groove {} deep and {} wide, {} up, inside", u(b.depth), u(self.bottom_thickness), u(b.height)),
            } + if self.groove_start(p.name) >= 0.0 { ", stopped short of the ends" } else { ", run out through the ends" },
        )
    }

    /// The dogbones' radius and distance from the corner: None without corner relief.
    fn relief_sizes(&self) -> Option<(f64, f64)> {
        self.relief.then(|| dogbone(self.bit / 2.0))
    }

    /// How far an inside corner's dogbone reaches past the corner along either of its edges: its
    /// centre sits off the corner on the bisector, into the cut, and its circle reaches back past
    /// the corner's edges. 0 without relief.
    fn dogbone_reach(&self) -> f64 {
        self.relief_sizes().map_or(0.0, |(r, c)| (r - c / std::f64::consts::SQRT_2).max(0.0))
    }

    /// How far a pocket's open end runs past the part's edge, relief or not: a round bit kept
    /// inside a pocket flush with the edge would leave wood in its corners there.
    pub fn run_past(&self) -> f64 {
        self.bit / 2.0 + RUN_PAST
    }

    /// What the run says when the dados' run-out reaches across the gap into the next part or
    /// past the material's edge: said, never changed.
    pub fn gap_warning(&self) -> Option<String> {
        let past = self.run_past();
        (self.gap < past + 1e-9).then(|| {
            format!(
                "the dados and grooves run out up to {} past the parts' edges, but the gap between the parts is {}: they cut into the next part or past the material's edge. Make the gap more than {}",
                self.show(past),
                self.show(self.gap),
                self.show(past)
            )
        })
    }

    /// What the run says when a box joint's bottom finger is lower than the slide's notch: the
    /// back's notch then reaches above it, leaving an open square at each back corner.
    pub fn finger_notch_warning(&self) -> Option<String> {
        let Joint::Box { count } = self.joint else { return None };
        let (_, height) = self.back_notch()?;
        let finger = self.height / count as f64;
        (height > finger + 1e-9).then(|| {
            format!(
                "the slide's notch ({} high) is taller than the box joint's bottom finger ({}): each back corner is left with an open square above the finger. Use fewer fingers",
                self.show(height),
                self.show(finger)
            )
        })
    }
}

fn trim(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// One part, laid flat: its name, its corner on the material and its size along X and Y, and its
/// outline. Its length, the grain's way, runs along X; its bottom edge (in the box) is along its
/// corner.
pub struct Part {
    pub name: &'static str,
    pub at: P,
    pub length: f64,
    pub width: f64,
    /// Its thickness.
    pub thick: f64,
    /// The slide's notch at each end of its bottom edge, from the end: its length and height.
    pub notch: Option<(f64, f64)>,
    /// Its outline, closed, with its joints and any dogbones.
    pub outline: Vec<P>,
    /// On the job's material; false for a bottom cut from its own sheet, drawn below it.
    pub on_job: bool,
}

/// What a run draws: the parts, the pockets the joints take (the sides' dados), and how many
/// inside corners were too tight for a dogbone.
pub struct Plan {
    pub parts: Vec<Part>,
    pub dados: Vec<Vec<P>>,
    /// The bottom's grooves or rabbets, one a part.
    pub grooves: Vec<Vec<P>>,
    /// The holes drilled through the front, where they are on the material.
    pub holes: Vec<Hole>,
    /// The part labels' strokes on the job's material, and the bottom's when it is on its own sheet.
    pub labels: Vec<Vec<P>>,
    pub bottom_label: Vec<Vec<P>>,
    /// Why the labels don't fit, refused by the run before anything is drawn.
    pub label_fault: Option<String>,
    pub unrelieved: usize,
}

/// Open strokes, each a run of lines.
pub type Strokes = Vec<Vec<P>>;

/// Each part's label.
fn label_text(name: &str) -> &'static str {
    match name {
        "Left side" => "LEFT SIDE",
        "Right side" => "RIGHT SIDE",
        "Front" => "FRONT",
        "Back" => "BACK",
        _ => "BOTTOM",
    }
}

/// How far in from each end of a part its joint reaches, where a label must not go: the sides'
/// dados (their setback and width), the front's and back's tongues in them, the box joint's
/// fingers, the butted parts' ends; the bottom's edges in its grooves.
fn joint_band(s: &Spec, p: &Part) -> f64 {
    let side = p.name.ends_with("side");
    let reach = s.dogbone_reach();
    match (p.name, s.joint) {
        ("Bottom", _) => s.bottom.depth,
        // A stopped dado's end, and the tongue cut back to it, have inside corners at the band's edge.
        (_, Joint::Dado { depth, setback, stop }) => {
            let bones = if stop.is_some() { reach } else { 0.0 };
            if side { setback + s.thickness + bones } else { depth + bones }
        }
        // The finger roots' inside corners.
        (_, Joint::Box { .. }) => s.thickness + reach,
        (_, Joint::Butt) => {
            if side {
                s.thickness
            } else {
                0.0
            }
        }
    }
}

/// The height up a part a label may take: between the bottom's groove (or the slid-in back's
/// foot, or the slide's notches) and the top, or a finger pull's cutout.
fn label_room(s: &Spec, p: &Part) -> (f64, f64) {
    // Above the slide's notches too, where they stand higher.
    let notch = p.notch.map_or(0.0, |(_, h)| h + s.dogbone_reach());
    let (floor, top) = match p.name {
        "Bottom" => (s.bottom.depth, p.width - s.bottom.depth),
        "Back" if s.bottom.fit == Fit::SlideIn => (0.0, p.width),
        "Front" => (s.bottom.top(s.bottom_thickness), p.width - s.front.cutout().map_or(0.0, |(_, d)| d)),
        _ => (s.bottom.top(s.bottom_thickness), p.width),
    };
    (floor.max(notch), top)
}

/// Where a part's label is centred, in the part's own terms, or why it doesn't fit: along its
/// middle, clear of the joints at its ends, and up the face between the bottom's groove and the
/// top (or a finger pull's cutout). On the front, a label that would cross a hole moves a quarter
/// of the way along, if it is still clear of the joints there. The margin round the strokes' centre
/// lines is half the wider of the cutting bit and the engraving's cut.
fn label_at(s: &Spec, p: &Part, h: f64) -> Result<P, String> {
    let text = label_text(p.name);
    let w = font::width(text, h);
    let m = s.bit.max(s.engrave_width) / 2.0;
    let band = joint_band(s, p);
    let (floor, top) = label_room(s, p);
    let (room_along, room_up) = ((p.length - 2.0 * band - 2.0 * m).max(0.0), (top - floor - 2.0 * m).max(0.0));
    if w > room_along || h > room_up {
        return Err(format!(
            "{} labels don't fit the {}: it has {} along and {} up for them. Make the label height smaller",
            s.show(h),
            p.name.to_lowercase(),
            s.show(room_along),
            s.show(room_up)
        ));
    }
    let y = (floor + top) / 2.0;
    let inside = |x: f64| x - w / 2.0 - m >= band - 1e-9 && x + w / 2.0 + m <= p.length - band + 1e-9;
    let clear = |x: f64| {
        p.name != "Front"
            || s.front_holes().iter().all(|o| {
                let r = o.diameter / 2.0;
                let dx = (o.at[0] - x).abs() - w / 2.0 - m;
                let dy = (o.at[1] - y).abs() - h / 2.0 - m;
                dx > r || dy > r
            })
    };
    let xs = if p.name == "Front" { vec![p.length / 2.0, p.length / 4.0, 3.0 * p.length / 4.0] } else { vec![p.length / 2.0] };
    xs.into_iter().find(|&x| inside(x) && clear(x)).map(|x| [x, y]).ok_or_else(|| {
        "the front's label meets its holes or its joints wherever it goes: make the label height smaller, or turn the labels off".to_string()
    })
}

/// The labels' strokes for the parts as laid out, or why they don't fit.
pub fn labels(s: &Spec, parts: &[Part]) -> Result<(Strokes, Strokes), String> {
    let Some((h, _)) = s.labels else { return Ok((Vec::new(), Vec::new())) };
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for p in parts {
        let [x, y] = label_at(s, p, h)?;
        let strokes = font::centred(label_text(p.name), [p.at[0] + x, p.at[1] + y], h);
        if p.on_job { on.extend(strokes) } else { off.extend(strokes) }
    }
    Ok((on, off))
}

/// A part's outline with a cutout `w` wide and `d` deep down from the middle of its top edge, at
/// `top` high, centred on `mid`. The cutout's inside corners are left square: a profile cut
/// outside the part rounds them with the bit, as a finger pull wants.
fn cut_top(outline: &[P], mid: f64, top: f64, w: f64, d: f64) -> Vec<P> {
    let (a, b) = (mid - w / 2.0, mid + w / 2.0);
    let on_top = |p: &P| (p[1] - top).abs() < 1e-9;
    let n = outline.len();
    for i in 0..n {
        let (p, q) = (outline[i], outline[(i + 1) % n]);
        if on_top(&p) && on_top(&q) && p[0].min(q[0]) < a && p[0].max(q[0]) > b {
            let (first, second) = if p[0] < q[0] { (a, b) } else { (b, a) };
            let mut out = outline[..=i].to_vec();
            out.extend([[first, top], [first, top - d], [second, top - d], [second, top]]);
            out.extend_from_slice(&outline[i + 1..]);
            return out;
        }
    }
    outline.to_vec()
}

/// A part's outline at `at`, `l` long, from its ends' bands: the left end up, the right end down.
fn outline(at: P, l: f64, ends: &[Band]) -> Vec<P> {
    let [x, y] = at;
    let mut pts = Vec::new();
    for b in ends {
        pts.push([x + b.inset, y + b.y0]);
        pts.push([x + b.inset, y + b.y1]);
    }
    for b in ends.iter().rev() {
        pts.push([x + l - b.inset, y + b.y1]);
        pts.push([x + l - b.inset, y + b.y0]);
    }
    polygon(&pts)
}

/// The parts laid out in rows from `corner`, a gap in from it: the two sides, then the front and
/// back above them, then the bottom, each a gap from the next; with their outlines and the sides'
/// dados.
pub fn plan(s: &Spec, corner: P) -> Plan {
    // A bottom of its own sheet's thickness is drawn below the job's material, a gap off it.
    let own = s.bottom_on_own_sheet();
    let rows: &[&[usize]] = if own { &[&[0, 1], &[2, 3]] } else { &[&[0, 1], &[2, 3], &[4]] };
    let sizes = s.sizes();
    let relief = s.relief_sizes();
    let mut unrelieved = 0;
    let mut parts = Vec::new();
    let mut y = corner[1] + s.gap;
    for row in rows.iter().copied() {
        let mut x = corner[0] + s.gap;
        let mut tallest: f64 = 0.0;
        for &i in row {
            let (name, length, width, thick) = sizes[i];
            let mut shape = outline([x, y], length, &s.ends(name));
            if let Some((r, at)) = relief {
                let marks = inside_corners(&shape);
                if marks.contains(&true) {
                    let (relieved, left) = relieve(&shape, &marks, r, at);
                    shape = relieved;
                    unrelieved += left;
                }
            }
            if let (true, Some((w, d))) = (name == "Front", s.front.cutout()) {
                shape = cut_top(&shape, x + length / 2.0, y + width, w, d);
            }
            let notch = (name == "Back").then(|| s.back_notch()).flatten();
            parts.push(Part { name, at: [x, y], length, width, thick, notch, outline: shape, on_job: true });
            x += length + s.gap;
            tallest = tallest.max(width);
        }
        y += tallest + s.gap;
    }
    if own {
        let (name, length, width, thick) = sizes[4];
        let at = [corner[0] + s.gap, corner[1] - s.gap - width];
        let outline = outline(at, length, &s.ends(name));
        parts.push(Part { name, at, length, width, thick, notch: None, outline, on_job: false });
    }
    let grooves = grooves(s, &parts);
    let mut dados = Vec::new();
    if let Joint::Dado { setback, stop, .. } = s.joint {
        let past = s.run_past();
        for side in parts.iter().filter(|p| p.name.ends_with(" side")) {
            let [x, y] = side.at;
            let top = match stop {
                Some(stop) => y + s.height - stop,
                None => y + s.height + past,
            };
            for x0 in [x + setback, x + side.length - setback - s.thickness] {
                let pts = vec![[x0, y - past], [x0 + s.thickness, y - past], [x0 + s.thickness, top], [x0, top]];
                match (relief, stop) {
                    (Some((r, at)), Some(_)) => {
                        let (relieved, left) = relieve(&pts, &[false, false, true, true], r, at);
                        unrelieved += left;
                        dados.push(relieved);
                    }
                    _ => dados.push(pts),
                }
            }
        }
    }
    let holes = parts
        .iter()
        .filter(|p| p.name == "Front")
        .flat_map(|p| s.front_holes().into_iter().map(move |h| Hole { at: [p.at[0] + h.at[0], p.at[1] + h.at[1]], diameter: h.diameter }))
        .collect();
    let (labels, bottom_label, label_fault) = match labels(s, &parts) {
        Ok((on, off)) => (on, off, None),
        Err(e) => (Vec::new(), Vec::new(), Some(e)),
    };
    Plan { parts, dados, grooves, holes, labels, bottom_label, label_fault, unrelieved }
}

/// The bottom's groove (or rabbet) in each part that holds it, on its inside face: from the
/// bottom's height up its thickness (a rabbet runs out past the bottom edge), along the part from
/// its groove start to the same from its other end. A slid-in bottom's grooves run out through the
/// sides' back ends, and the back has none.
fn grooves(s: &Spec, parts: &[Part]) -> Vec<Vec<P>> {
    let b = s.bottom;
    let past = s.run_past();
    let mut out = Vec::new();
    for p in parts.iter().filter(|p| p.name != "Bottom") {
        if b.fit == Fit::SlideIn && p.name == "Back" {
            continue;
        }
        let [x, y] = p.at;
        let (y0, y1) = match b.fit {
            Fit::Rabbet => (y - past, y + s.bottom_thickness),
            _ => (y + b.height, y + b.height + s.bottom_thickness),
        };
        let start = s.groove_start(p.name);
        let (mut x0, mut x1) = (x + start, x + p.length - start);
        // The left side's back end is at its far end, the right side's at its near end, as they
        // lie inside face up.
        if b.fit == Fit::SlideIn {
            match p.name {
                "Left side" => x1 = x + p.length + past,
                "Right side" => x0 = x - past,
                _ => {}
            }
        }
        out.push(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    }
    out
}

/// What the run says of inside corners too tight for a dogbone.
pub fn relief_warning(plan: &Plan) -> Option<String> {
    (plan.unrelieved > 0).then(|| {
        format!(
            "{} too tight for a dogbone the cutting bit's size: pare {} square by hand",
            if plan.unrelieved == 1 { "1 inside corner is".to_string() } else { format!("{} inside corners are", plan.unrelieved) },
            if plan.unrelieved == 1 { "it" } else { "them" }
        )
    })
}

/// The material the parts need, from the corner they are laid out from: their extent and a gap
/// beyond it.
pub fn material_size(s: &Spec, parts: &[Part], corner: [f64; 2]) -> (f64, f64) {
    let on = || parts.iter().filter(|p| p.on_job);
    let right = on().map(|p| p.at[0] + p.length).fold(corner[0], f64::max);
    let top = on().map(|p| p.at[1] + p.width).fold(corner[1], f64::max);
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
            let mut notes = Vec::new();
            if p.name == "Back" && s.bottom.fit == Fit::SlideIn {
                notes.push(format!("stands on the bottom, {} up", s.show(s.bottom.top(s.bottom_thickness))));
            }
            if p.name == "Front" && s.front.style == Style::Integral {
                notes.push("the drawer's show face".to_string());
            }
            if let Some((n, h)) = p.notch {
                // As the outline has them: dogboned with corner relief, unless too tight for one, when
                // the notch's inside corner is still a point of it.
                let corner = [p.at[0] + n, p.at[1] + h];
                let square = p.outline.iter().any(|q| (q[0] - corner[0]).abs() < 1e-6 && (q[1] - corner[1]).abs() < 1e-6);
                let corners = match (s.relief, square) {
                    (true, false) => "dogboned",
                    (true, true) => "too tight for a dogbone, so the profile leaves them rounded to the bit's radius",
                    (false, _) => "rounded to the bit's radius",
                };
                notes.push(format!(
                    "notched {} long by {} high at each bottom corner, for the slides; the notches' inside corners are {corners}",
                    s.show(n),
                    s.show(h)
                ));
            }
            if p.name == "Bottom" && !p.on_job {
                notes.push(format!("cut from its own {} sheet: drawn below the job's material", s.show(p.thick)));
            }
            if let Some(recess) = s.slide.bottom_recess().filter(|_| p.name == "Bottom" && s.bottom.fit != Fit::Rabbet) {
                notes.push(if (s.bottom.height - recess).abs() <= 0.5 {
                    format!("fitted {} up from the sides' bottom edge, for the slides", s.show(s.bottom.height))
                } else {
                    format!("fitted {} up from the sides' bottom edge; the slides ask for {}", s.show(s.bottom.height), s.show(recess))
                });
            }
            notes.extend(s.joint_note(p));
            notes.extend(s.groove_note(p));
            if !notes.is_empty() {
                line["notes"] = json!(notes.join("; "));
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
        let s = Spec::from_form(&json!({"joint": "butt"})).unwrap();
        let p = plan(&s, [0.0, 0.0]).parts;
        let names: Vec<_> = p.iter().map(|p| p.name).collect();
        assert_eq!(names, ["Left side", "Right side", "Front", "Back", "Bottom"]);
        assert!(near(p[0].length, 533.4) && near(p[0].width, 152.4));
        assert!(near(p[2].length, 15.0 * 25.4), "the front sits between the sides");
        // The inside and a 1/4 in groove each way, less 1/16 in of play.
        assert!(near(p[4].length, (15.5 - 0.0625) * 25.4) && near(p[4].width, (20.5 - 0.0625) * 25.4) && near(p[4].thick, 6.35));
        // In rows, a gap apart and a gap in from the corner.
        assert!(near(p[0].at[0], 12.7) && near(p[0].at[1], 12.7));
        assert!(near(p[1].at[0], 12.7 + 533.4 + 12.7) && near(p[1].at[1], 12.7));
        assert!(near(p[2].at[1], 12.7 + 152.4 + 12.7) && near(p[3].at[1], p[2].at[1]));
        // Thinner than the sides, the bottom is off the job's material, below it.
        assert!(!p[4].on_job && near(p[4].at[1], -12.7 - p[4].width) && near(p[4].at[0], 12.7));
        // The grain, along each part's length, runs along X.
        assert!(p.iter().all(|p| p.length >= p.width || p.name == "Bottom"));
    }

    #[test]
    fn the_material_holds_the_layout_with_a_gap_round_it() {
        let s = Spec::from_form(&json!({"joint": "butt"})).unwrap();
        let p = plan(&s, [100.0, 50.0]).parts;
        let (w, h) = material_size(&s, &p, [100.0, 50.0]);
        // Two sides and three gaps across; two rows and three gaps up, the bottom on its own sheet.
        assert!(near(w, 2.0 * 533.4 + 3.0 * 12.7), "{w}");
        assert!(near(h, 2.0 * 152.4 + 3.0 * 12.7), "{h}");
        let same = Spec::from_form(&json!({"joint": "butt", "bottom_thickness": "1/2"})).unwrap();
        let (_, h) = material_size(&same, &plan(&same, [0.0, 0.0]).parts, [0.0, 0.0]);
        assert!(near(h, 2.0 * 152.4 + (20.5 - 0.0625) * 25.4 + 4.0 * 12.7), "the parts' thickness: a third row, {h}");
    }

    #[test]
    fn a_box_from_its_opening() {
        let form = json!({"size_by": "opening", "width": "17", "height": "7", "depth": "22", "side_clearance": "1/2", "top_clearance": "3/4", "bottom_clearance": "1/4", "back_clearance": "1"});
        let s = Spec::from_form(&form).unwrap();
        assert!(near(s.width, 16.0 * 25.4) && near(s.height, 6.0 * 25.4) && near(s.depth, 21.0 * 25.4));
        assert!(s.opening.is_some());
        // The clearances are ignored when sized by the box.
        let b = Spec::from_form(&json!({"joint": "butt", "width": "17", "side_clearance": "1"})).unwrap();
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
        let e = Spec::from_form(&json!({"joint": "butt", "size_by": "opening", "height": "1", "top_clearance": "1/2", "bottom_clearance": "1/2"}))
            .err()
            .unwrap();
        assert!(format!("{e:?}").contains("no room for the box"), "{e:?}");
        assert!(Spec::from_form(&json!({"joint": "butt", "size_by": "opening", "side_clearance": "-1"})).is_err());
    }

    #[test]
    fn the_cut_list_counts_the_sides_once() {
        let s = Spec::from_form(
            &json!({"joint": "butt", "units": "mm", "width": "400", "height": "120", "depth": "500", "thickness": "15", "bottom_thickness": "6"}),
        )
        .unwrap();
        let mut list = cut_list(&s, &plan(&s, [0.0, 0.0]).parts);
        // The joints' and grooves' notes, tested on their own.
        assert_eq!(
            list[0]["notes"],
            "the front and back fit between the sides; a groove 6.35 mm deep and 6 mm wide, 12.7 mm up, inside, stopped short of the ends"
        );
        assert_eq!(
            list[1]["notes"],
            "fits between the sides: screwed or glued through them; a groove 6.35 mm deep and 6 mm wide, 12.7 mm up, inside, run out through the ends"
        );
        for line in &mut list[..3] {
            line.as_object_mut().unwrap().remove("notes");
        }
        assert_eq!(
            Value::Array(list),
            json!([
                {"part": "Side", "count": 2, "length": "500 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Front", "count": 1, "length": "370 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Back", "count": 1, "length": "370 mm", "width": "120 mm", "thickness": "15 mm"},
                {"part": "Bottom", "count": 1, "length": "381.11 mm", "width": "481.11 mm", "thickness": "6 mm", "notes": "cut from its own 6 mm sheet: drawn below the job's material"}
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
            let (a, b) = (Spec::from_form(&json!({"joint": "butt", "size_by": size_by})).unwrap(), Spec::from_form(&g).unwrap());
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
        let s = Spec::from_form(&json!({"joint": "butt", "units": "mm", "width": "400", "thickness": "1/2 in"})).unwrap();
        assert!(near(s.width, 400.0) && near(s.thickness, 12.7));
        assert_eq!(s.show(12.7), "12.7 mm");
    }

    #[test]
    fn a_box_no_wider_than_its_sides_is_refused() {
        let e = Spec::from_form(&json!({"joint": "butt", "width": "1"})).err().unwrap();
        assert!(format!("{e:?}").contains("two sides"), "{e:?}");
        let e = Spec::from_form(&json!({"joint": "butt", "depth": "1"})).err().unwrap();
        assert!(format!("{e:?}").contains("front and back"), "{e:?}");
        assert!(Spec::from_form(&json!({"joint": "butt", "height": "0"})).is_err());
        assert!(Spec::from_form(&json!({"joint": "butt", "gap": "-1"})).is_err());
        assert!(Spec::from_form(&json!({"joint": "butt", "units": "furlongs"})).is_err());
        assert!(Spec::from_form(&json!({"joint": "butt", "size_by": "guess"})).is_err());
    }
}

#[cfg(test)]
mod notch_tests {
    use super::*;

    #[test]
    fn an_undermount_slide_notches_the_backs_bottom_corners() {
        let s = Spec::from_form(&json!({"joint": "butt", "units": "mm", "slide": "blum_563h", "width": "400", "height": "120", "depth": "457", "thickness": "15", "corner_relief": false}))
            .unwrap();
        let p = plan(&s, [0.0, 0.0]).parts;
        let back = &p[3];
        assert_eq!(back.name, "Back");
        // 35 from the box's outside face; the back's end is 15 in from it.
        assert_eq!(back.notch, Some((20.0, 13.0)));
        let [x, y] = back.at;
        let o = &back.outline;
        assert_eq!(o.len(), 8);
        assert!(o.contains(&[x + 20.0, y]) && o.contains(&[x + 20.0, y + 13.0]), "{o:?}");
        assert!(o.contains(&[x + 370.0 - 20.0, y]) && o.contains(&[x + 370.0 - 20.0, y + 13.0]), "{o:?}");
        assert!(p.iter().filter(|p| p.name != "Back").all(|p| p.notch.is_none() && p.outline.len() == 4));
        let list = cut_list(&s, &p);
        assert!(list[2]["notes"].as_str().unwrap().starts_with(
            "notched 20 mm long by 13 mm high at each bottom corner, for the slides; the notches' inside corners are rounded to the bit's radius"
        ));
        // With corner relief, they are dogboned: the note says so, and the outline has them.
        let mut r = s.clone();
        r.relief = true;
        let rp = plan(&r, [0.0, 0.0]).parts;
        assert_eq!(plan(&r, [0.0, 0.0]).unrelieved, 0, "the notches' dogbones are drawn");
        assert!(cut_list(&r, &rp)[2]["notes"].as_str().unwrap().contains("the notches' inside corners are dogboned;"));
        // A notch too low for a 6 mm bit's dogbone (3 mm, under a back standing on a bottom 4 mm
        // up): left, and said so, as the run warns.
        let tight = Spec::from_form(&json!({"units": "mm", "width": "400", "height": "100", "depth": "450", "thickness": "12", "joint_bit": "6",
            "bottom_fit": "slide_in", "slide": "blum_563h", "groove_height": "4"}))
        .unwrap();
        let tp = plan(&tight, [0.0, 0.0]);
        let h = tp.parts[3].notch.map_or(0.0, |(_, h)| h);
        assert!(h > 0.0 && h < 4.3, "a low notch: {h}");
        assert!(tp.unrelieved >= 2, "{h}");
        assert!(cut_list(&tight, &tp.parts)[2]["notes"].as_str().unwrap().contains("too tight for a dogbone"), "{h}");
        assert_eq!(
            list[3]["notes"],
            "cut from its own 6.35 mm sheet: drawn below the job's material; fitted 13 mm up from the sides' bottom edge, for the slides"
        );
        // The notch fields, when given, win over the sheet's.
        let typed = Spec::from_form(
            &json!({"joint": "butt", "units": "mm", "slide": "blum_563h", "width": "400", "thickness": "15", "notch_length": "40", "notch_height": "14"}),
        )
        .unwrap();
        assert_eq!(plan(&typed, [0.0, 0.0]).parts[3].notch, Some((25.0, 14.0)));
        let plain = Spec::from_form(&json!({"joint": "butt", "slide": "accuride_3832e"})).unwrap();
        assert!(plan(&plain, [0.0, 0.0]).parts.iter().all(|p| p.notch.is_none()));
    }
}

#[cfg(test)]
mod notch_guard_tests {
    use super::*;

    #[test]
    fn a_back_too_small_for_the_notches_goes_without_them_and_says_so() {
        // 60 wide with 15 mm sides: a 30 mm back, less than the two 20 mm notches.
        let narrow =
            Spec::from_form(&json!({"joint": "butt", "units": "mm", "slide": "blum_563h", "width": "60", "height": "100", "thickness": "15", "front_style": "integral"}))
                .unwrap();
        assert!(plan(&narrow, [0.0, 0.0]).parts[3].notch.is_none());
        assert!(narrow.notch_warning().unwrap().contains("too small for the slide's notches"));
        // As low as the notch is high.
        let low = Spec::from_form(
            &json!({"joint": "butt", "units": "mm", "slide": "blum_563h", "width": "400", "height": "13", "thickness": "15", "bottom_fit": "rabbet", "front_style": "integral"}),
        )
        .unwrap();
        assert!(plan(&low, [0.0, 0.0]).parts[3].notch.is_none() && low.notch_warning().is_some());
        let fine = Spec::from_form(&json!({"joint": "butt", "units": "mm", "slide": "blum_563h", "width": "400", "thickness": "15"})).unwrap();
        assert!(fine.notch_warning().is_none());
    }
}

#[cfg(test)]
mod joint_tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn bbox(pts: &[P]) -> (P, P) {
        let lo = [pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min)];
        let hi = [pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), pts.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)];
        (lo, hi)
    }

    fn mm(form: Value) -> Spec {
        let mut f = json!({"units": "mm", "width": "400", "height": "100", "depth": "450", "thickness": "12", "joint_bit": "6"});
        for (k, v) in form.as_object().unwrap() {
            f[k] = v.clone();
        }
        Spec::from_form(&f).unwrap()
    }

    #[test]
    fn through_dados_cross_the_sides_and_the_front_reaches_into_them() {
        let s = mm(json!({"joint": "dado", "dado_depth": "5", "dado_setback": "8"}));
        let p = plan(&s, [0.0, 0.0]);
        let front = &p.parts[2];
        assert!(near(front.length, 400.0 - 24.0 + 10.0), "{}", front.length);
        assert!(near(p.parts[4].width, 450.0 - 2.0 * (12.0 + 8.0) + 2.0 * 6.35 - 1.5875), "the bottom sits between the front and back");
        assert!(p.parts.iter().all(|p| p.outline.len() == 4), "no inside corners on any part");
        assert_eq!(p.dados.len(), 4, "two on each side");
        let side = &p.parts[0];
        let (lo, hi) = bbox(&p.dados[0]);
        // A through dado, the front's thickness wide, runs out past both edges by the bit's radius and a bit.
        assert!(near(lo[0], side.at[0] + 8.0) && near(hi[0], side.at[0] + 20.0));
        assert!(near(lo[1], side.at[1] - 3.25) && near(hi[1], side.at[1] + 100.0 + 3.25));
        let (lo, _) = bbox(&p.dados[1]);
        assert!(near(lo[0], side.at[0] + 450.0 - 8.0 - 12.0));
        assert_eq!(p.unrelieved, 0);
        assert!(s.joint.describe(|v| s.show(v)).contains("through"));
    }

    #[test]
    fn stopped_dados_end_in_dogbones_and_the_front_is_cut_back_over_them() {
        let s = mm(json!({"joint": "dado", "dado_depth": "5", "dado_blind": true, "blind_stop": "15"}));
        let p = plan(&s, [0.0, 0.0]);
        let side = &p.parts[0];
        let (lo, hi) = bbox(&p.dados[0]);
        assert!(near(lo[1], side.at[1] - 3.25), "open at the bottom");
        // Stopped 15 short of the top; each dogbone's circle bulges a little past the dado's end.
        assert!(hi[1] > side.at[1] + 85.0 && hi[1] < side.at[1] + 86.5, "{}", hi[1]);
        assert!(p.dados[0].len() > 4);
        let front = &p.parts[2];
        let (flo, fhi) = bbox(&front.outline);
        assert!(near(fhi[0] - flo[0], front.length) && near(fhi[1] - flo[1], 100.0));
        // The shoulder: at the top the front is 5 shorter at each end, its inside corners relieved.
        assert!(front.outline.contains(&[front.at[0] + 5.0, front.at[1] + 100.0]), "{:?}", front.outline);
        assert!(front.outline.len() > 8);
        let mut plain = s;
        plain.relief = false;
        let q = plan(&plain, [0.0, 0.0]);
        assert_eq!(q.parts[2].outline.len(), 8);
        assert_eq!(q.dados[0].len(), 4);
    }

    #[test]
    fn box_joint_fingers_interlock_at_each_corner() {
        let s = mm(json!({"joint": "box", "fingers": "5", "corner_relief": false}));
        let p = plan(&s, [0.0, 0.0]);
        let (side, front) = (&p.parts[0], &p.parts[2]);
        assert!(near(front.length, 400.0), "the front runs to the corner");
        assert!(p.dados.is_empty());
        // Five fingers at each end: the side keeps three, so two notches an end: 4 + 2 x 2 x 4 corners.
        assert_eq!(side.outline.len(), 4 + 16);
        // The front's ends: its bottom and top fingers set in, so 2 + 2 x 2 x ... corners.
        let at = |part: &Part, x: f64, y: f64| part.outline.contains(&[part.at[0] + x, part.at[1] + y]);
        assert!(at(side, 0.0, 0.0) && at(side, 12.0, 20.0) && at(side, 12.0, 40.0), "{:?}", side.outline);
        assert!(at(front, 12.0, 0.0) && at(front, 0.0, 20.0) && at(front, 12.0, 100.0), "{:?}", front.outline);
        let relieved = plan(&mm(json!({"joint": "box", "fingers": "5"})), [0.0, 0.0]);
        assert!(relieved.parts[0].outline.len() > side.outline.len(), "the finger roots get dogbones");
        assert_eq!(relieved.unrelieved, 0);
    }

    #[test]
    fn the_slides_notch_follows_the_joint() {
        let blum = json!({"slide": "blum_563h", "thickness": "15", "corner_relief": false});
        let mut dado = blum.clone();
        dado["joint"] = json!("dado");
        dado["dado_depth"] = json!("6");
        // 35 from the outside face; the back's end is 15 - 6 in from it.
        assert_eq!(plan(&mm(dado), [0.0, 0.0]).parts[3].notch, Some((26.0, 13.0)));
        let mut fingers = blum;
        fingers["joint"] = json!("box");
        let p = plan(&mm(fingers), [0.0, 0.0]);
        assert_eq!(p.parts[3].notch, Some((35.0, 13.0)), "the back runs to the corner");
        let back = &p.parts[3];
        assert!(back.outline.contains(&[back.at[0] + 35.0, back.at[1]]), "{:?}", back.outline);
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    fn mm(extra: Value) -> Spec {
        let mut f = json!({"units": "mm", "width": "400", "height": "100", "depth": "450", "thickness": "12", "joint_bit": "6"});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        Spec::from_form(&f).unwrap()
    }

    #[test]
    fn dados_run_past_the_edges_without_relief_too() {
        let s = mm(json!({"joint": "dado", "corner_relief": false}));
        let p = plan(&s, [0.0, 0.0]);
        let side = &p.parts[0];
        let ys: Vec<f64> = p.dados[0].iter().map(|q| q[1]).collect();
        let (lo, hi) = (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        assert!((lo - (side.at[1] - 3.25)).abs() < 1e-9 && (hi - (side.at[1] + 103.25)).abs() < 1e-9, "{lo} {hi}");
        assert_eq!(p.dados[0].len(), 4, "no dogbones");
    }

    #[test]
    fn a_gap_narrower_than_the_dados_run_out_is_said() {
        assert!(mm(json!({"joint": "dado", "gap": "3"})).gap_warning().unwrap().contains("Make the gap more than 3.25 mm"));
        assert!(mm(json!({"joint": "dado", "gap": "4"})).gap_warning().is_none());
        assert!(mm(json!({"joint": "box", "gap": "0"})).gap_warning().is_some(), "the bottom's grooves run out too");
    }

    #[test]
    fn a_notch_above_the_bottom_finger_is_said() {
        // 100 high in 9 fingers: 11.1 each, under Blum's 13 mm notch.
        let s = mm(json!({"joint": "box", "fingers": "9", "corner_relief": false, "slide": "blum_563h", "thickness": "13"}));
        assert!(s.finger_notch_warning().unwrap().contains("open square"));
        assert!(mm(json!({"joint": "box", "fingers": "5", "slide": "blum_563h", "thickness": "13"})).finger_notch_warning().is_none());
    }

    #[test]
    fn the_relief_warning_counts_its_corners() {
        let mut p = plan(&mm(json!({})), [0.0, 0.0]);
        p.unrelieved = 1;
        assert!(relief_warning(&p).unwrap().starts_with("1 inside corner is too tight"));
        p.unrelieved = 3;
        assert!(relief_warning(&p).unwrap().starts_with("3 inside corners are too tight"));
    }
}

#[cfg(test)]
mod bottom_tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn mm(extra: Value) -> Spec {
        let mut f = json!({"units": "mm", "width": "400", "height": "100", "depth": "450", "thickness": "12", "joint": "butt",
            "joint_bit": "6", "bottom_thickness": "6", "groove_depth": "5", "groove_height": "10", "bottom_play": "1"});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        Spec::from_form(&f).unwrap()
    }

    fn span(r: &[P], i: usize) -> (f64, f64) {
        let v: Vec<f64> = r.iter().map(|q| q[i]).collect();
        (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    #[test]
    fn a_grooved_bottom_reaches_into_all_four_parts() {
        let s = mm(json!({}));
        let p = plan(&s, [0.0, 0.0]);
        let bottom = &p.parts[4];
        // Inside 376 x 426, a 5 mm groove each side, less 1 mm of play.
        assert!(near(bottom.length, 376.0 + 10.0 - 1.0) && near(bottom.width, 426.0 + 10.0 - 1.0));
        assert_eq!(p.grooves.len(), 4, "one in each side, the front and the back");
        let side = &p.parts[0];
        let (y0, y1) = span(&p.grooves[0], 1);
        assert!(near(y0, side.at[1] + 10.0) && near(y1, side.at[1] + 16.0), "as wide as the bottom is thick, 10 up");
        // It stops 12 - 5 - 3.25 from the side's ends, under the front and back.
        let (x0, x1) = span(&p.grooves[0], 0);
        assert!(near(x0, side.at[0] + 3.75) && near(x1, side.at[0] + 450.0 - 3.75), "{x0} {x1}");
        // Between the sides, the front's groove runs out through its ends, hidden by the sides.
        let front = &p.parts[2];
        let (x0, x1) = span(&p.grooves[2], 0);
        assert!(x0 < front.at[0] && x1 > front.at[0] + front.length);
        assert!(s.groove_warning().is_none());
        assert!(s.bottom_on_own_sheet());
        assert!(s.bottom.describe(|v| s.show(v)).contains("round all four parts"));
    }

    #[test]
    fn a_slid_in_bottom_runs_out_the_back_under_a_lower_back() {
        let s = mm(json!({"bottom_fit": "slide_in"}));
        let p = plan(&s, [0.0, 0.0]);
        assert_eq!(p.grooves.len(), 3, "no groove in the back");
        let back = &p.parts[3];
        assert!(near(back.width, 100.0 - 16.0), "it stands on the bottom");
        // From the front's groove to the back's outside face, less half the play.
        assert!(near(p.parts[4].width, 426.0 + 5.0 + 12.0 - 0.5));
        let (left, right) = (&p.parts[0], &p.parts[1]);
        let (_, x1) = span(&p.grooves[0], 0);
        assert!(x1 > left.at[0] + left.length, "the left side's groove runs out its back end");
        let (x0, _) = span(&p.grooves[1], 0);
        assert!(x0 < right.at[0], "the right side's, at its near end");
        assert!(cut_list(&s, &p.parts)[2]["notes"].as_str().unwrap().starts_with("stands on the bottom"));
        // No slide notch: the back is already above the bottom.
        let blum = mm(json!({"bottom_fit": "slide_in", "slide": "blum_563h", "groove_height": "13"}));
        assert!(plan(&blum, [0.0, 0.0]).parts[3].notch.is_none() && blum.notch_warning().is_none());
        // Unless the back stands lower than the notch: 4 + 6 up leaves 3 of Blum's 13 mm.
        let low = mm(json!({"bottom_fit": "slide_in", "slide": "blum_563h", "groove_height": "4"}));
        let lp = plan(&low, [0.0, 0.0]);
        assert_eq!(lp.parts[3].notch, Some((23.0, 3.0)));
        assert!(cut_list(&low, &lp.parts)[2]["notes"].as_str().unwrap().starts_with(
            "stands on the bottom, 10 mm up; notched 23 mm long by 3 mm high at each bottom corner, for the slides; the notches' inside corners are too tight for a dogbone, so the profile leaves them rounded to the bit's radius; "
        ));
        assert_eq!(lp.unrelieved, 2, "as the run warns");
    }

    #[test]
    fn a_rabbet_runs_out_under_the_parts() {
        let s = mm(json!({"bottom_fit": "rabbet"}));
        let p = plan(&s, [0.0, 0.0]);
        let side = &p.parts[0];
        let (y0, y1) = span(&p.grooves[0], 1);
        assert!(near(y0, side.at[1] - 3.25) && near(y1, side.at[1] + 6.0));
        assert_eq!(p.grooves.len(), 4);
    }

    #[test]
    fn a_bottom_as_thick_as_the_parts_is_laid_out_with_them() {
        let s = mm(json!({"bottom_thickness": "12"}));
        let p = plan(&s, [0.0, 0.0]);
        assert!(p.parts.iter().all(|p| p.on_job));
        assert!(near(p.parts[4].at[1], 12.7 + 2.0 * (100.0 + 12.7)), "{:?}", p.parts[4].at);
    }

    #[test]
    fn a_groove_too_deep_to_hide_is_said() {
        // 12 - 3.25: no deeper than 8.75 behind a butted front.
        assert!(mm(json!({"groove_depth": "9"})).groove_warning().unwrap().contains("no deeper than 8.75 mm"));
        assert!(mm(json!({"groove_depth": "8.5"})).groove_warning().is_none());
        // A dado's setback doesn't help: the side's lip in front of the front shows.
        assert!(mm(json!({"groove_depth": "9", "joint": "dado", "dado_depth": "5", "dado_setback": "5"})).groove_warning().is_some());
        assert!(mm(json!({"groove_depth": "8.5", "joint": "dado", "dado_depth": "5", "dado_setback": "5"})).groove_warning().is_none());
    }

    #[test]
    fn blums_recess_is_checked_against_the_groove() {
        let fit = mm(json!({"slide": "blum_563h", "groove_height": "13"}));
        assert!(fit.recess_warning().is_none());
        assert!(mm(json!({"slide": "blum_563h"})).recess_warning().unwrap().contains("its groove is 10 mm up"));
        assert!(mm(json!({"slide": "blum_563h", "bottom_fit": "rabbet"})).recess_warning().unwrap().contains("flush"));
        assert!(mm(json!({"slide": "accuride_3832e"})).recess_warning().is_none());
    }
}

#[cfg(test)]
mod bottom_review_tests {
    use super::*;

    fn mm(extra: Value) -> Spec {
        let mut f = json!({"units": "mm", "width": "400", "height": "100", "depth": "450", "thickness": "12", "joint": "butt",
            "joint_bit": "6", "bottom_thickness": "6", "groove_depth": "5", "groove_height": "10", "bottom_play": "1"});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        Spec::from_form(&f).unwrap()
    }

    fn span(r: &[P], i: usize) -> (f64, f64) {
        let v: Vec<f64> = r.iter().map(|q| q[i]).collect();
        (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_bottoms_outline_is_its_own_size() {
        for thick in ["6", "12"] {
            let p = plan(&mm(json!({"bottom_thickness": thick})), [0.0, 0.0]);
            let b = &p.parts[4];
            let (x0, x1) = span(&b.outline, 0);
            let (y0, y1) = span(&b.outline, 1);
            assert!(near(x1 - x0, b.length) && near(y1 - y0, b.width) && near(y0, b.at[1]), "{:?}", b.outline);
        }
    }

    #[test]
    fn grooves_behind_dados_reach_the_bottoms_edge_and_stay_hidden() {
        // Dados 5 deep, set back 8: the front's inside face is 20 from the side's end.
        for blind in [false, true] {
            let s = mm(json!({"joint": "dado", "dado_depth": "5", "dado_setback": "8", "dado_blind": blind, "blind_stop": "20"}));
            let p = plan(&s, [0.0, 0.0]);
            let side = &p.parts[0];
            let (x0, x1) = span(&p.grooves[0], 0);
            // The bottom's edge is 20 - 5 from the end; the groove starts the bit's radius and 0.25 before it, past the lip.
            assert!(near(x0 - side.at[0], 15.0 - 3.25) && x0 - side.at[0] >= 8.0, "{x0}");
            assert!(near(side.at[0] + 450.0 - x1, 15.0 - 3.25));
            // The front's ends sit in the dados, 5 into each side: its groove runs out through them, hidden there.
            let front = &p.parts[2];
            let (f0, f1) = span(&p.grooves[2], 0);
            assert!(f0 < front.at[0] && f1 > front.at[0] + front.length);
            assert!(s.groove_warning().is_none());
        }
    }

    #[test]
    fn grooves_and_a_rabbet_under_a_box_joint() {
        let s = mm(json!({"joint": "box", "fingers": "4"}));
        let p = plan(&s, [0.0, 0.0]);
        let side = &p.parts[0];
        // The front runs to the corner: its inside face is 12 from the side's end, the bottom's edge 7.
        let (x0, _) = span(&p.grooves[0], 0);
        assert!(near(x0 - side.at[0], 7.0 - 3.25), "{x0}");
        let front = &p.parts[2];
        let (f0, _) = span(&p.grooves[2], 0);
        assert!(near(f0 - front.at[0], 7.0 - 3.25), "the same along the front");
        let r = mm(json!({"joint": "box", "fingers": "4", "bottom_fit": "rabbet"}));
        let q = plan(&r, [0.0, 0.0]);
        let (y0, y1) = span(&q.grooves[2], 1);
        assert!(near(y0, q.parts[2].at[1] - 3.25) && near(y1, q.parts[2].at[1] + 6.0));
    }

    #[test]
    fn a_stop_the_lowered_back_cannot_hold_is_refused() {
        let f = json!({"units": "mm", "height": "100", "thickness": "12", "joint": "dado", "dado_blind": true, "blind_stop": "90",
            "bottom_fit": "slide_in", "groove_height": "10", "bottom_thickness": "6"});
        let e = Spec::from_form(&f).err().unwrap();
        assert!(format!("{e:?}").contains("blind_stop"), "{e:?}");
        let s = mm(json!({"joint": "dado", "bottom_fit": "slide_in"}));
        assert!(s.open_dado_warning().unwrap().contains("16 mm below the back"));
        assert!(mm(json!({"joint": "dado"})).open_dado_warning().is_none());
    }

    #[test]
    fn the_slides_recess_is_named_when_the_groove_is_elsewhere() {
        let s = mm(json!({"slide": "blum_563h"}));
        let list = cut_list(&s, &plan(&s, [0.0, 0.0]).parts);
        assert!(list[3]["notes"].as_str().unwrap().ends_with("fitted 10 mm up from the sides' bottom edge; the slides ask for 13 mm"));
        let b = mm(json!({"slide": "blum_563h", "joint": "box", "bottom_fit": "rabbet"}));
        assert!(b.recess_warning().unwrap().ends_with("Pick In a groove"));
    }
}

#[cfg(test)]
mod front_tests {
    use super::*;

    fn form(extra: Value) -> Value {
        let mut f = json!({"units": "mm", "width": "400", "height": "150", "depth": "450", "thickness": "15", "joint_bit": "6",
            "groove_height": "10", "bottom_thickness": "6", "front_style": "integral", "pull": "finger", "finger_width": "90", "finger_depth": "25"});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        f
    }

    #[test]
    fn the_finger_pull_is_cut_into_the_fronts_outline() {
        for joint in ["butt", "dado", "box"] {
            let s = Spec::from_form(&form(json!({"joint": joint}))).unwrap();
            let p = plan(&s, [0.0, 0.0]);
            let f = &p.parts[2];
            let mid = f.at[0] + f.length / 2.0;
            let top = f.at[1] + 150.0;
            for q in [[mid - 45.0, top], [mid - 45.0, top - 25.0], [mid + 45.0, top - 25.0], [mid + 45.0, top]] {
                assert!(f.outline.contains(&q), "{joint}: {q:?} in {:?}", f.outline);
            }
            assert!(!p.parts[3].outline.iter().any(|q| (q[1] - (p.parts[3].at[1] + 125.0)).abs() < 1e-9), "the back has none");
            assert!(p.holes.is_empty());
        }
    }

    #[test]
    fn the_holes_are_placed_on_the_front_as_laid_out() {
        let s = Spec::from_form(&form(json!({"joint": "butt", "front_style": "box", "pull": "knob", "pull_diameter": "5", "screw_inset": "30"})))
            .unwrap();
        let p = plan(&s, [100.0, 50.0]);
        let f = &p.parts[2];
        assert_eq!(p.holes.len(), 3);
        assert_eq!(p.holes[0].at, [f.at[0] + 185.0, f.at[1] + 75.0], "the knob, centred");
        assert_eq!(p.holes[1].at, [f.at[0] + 30.0, f.at[1] + 83.0]);
        let list = cut_list(&s, &p.parts);
        assert!(!list[1]["notes"].as_str().unwrap().contains("show face"), "a box front is no show face");
        let i = Spec::from_form(&form(json!({"joint": "butt"}))).unwrap();
        assert!(cut_list(&i, &plan(&i, [0.0, 0.0]).parts)[1]["notes"].as_str().unwrap().starts_with("the drawer's show face; "));
    }
}

#[cfg(test)]
mod joint_note_tests {
    use super::*;

    fn notes(form: Value) -> Vec<String> {
        let s = Spec::from_form(&form).unwrap();
        cut_list(&s, &plan(&s, [0.0, 0.0]).parts).iter().map(|l| l["notes"].as_str().unwrap_or("").to_string()).collect()
    }

    #[test]
    fn the_cut_list_says_each_parts_joint_and_groove() {
        let n = notes(json!({"units": "mm", "thickness": "15", "bottom_thickness": "15", "dado_blind": true}));
        assert_eq!(
            n[0],
            "a dado at each end, 15 mm wide and 6.35 mm deep, 6.35 mm in from the end, stopped 12.7 mm short of the top; a groove 6.35 mm deep and 15 mm wide, 12.7 mm up, inside, stopped short of the ends"
        );
        assert_eq!(
            n[1],
            "a tongue 6.35 mm long at each end, into the sides' dados, stopping 12.7 mm short of the top where the dados stop; a groove 6.35 mm deep and 15 mm wide, 12.7 mm up, inside, run out through the ends"
        );
        assert_eq!(n[3], "", "the bottom on the job, with nothing to say");
        let n = notes(
            json!({"units": "mm", "joint": "box", "fingers": "5", "height": "150", "thickness": "15", "bottom_thickness": "15", "bottom_fit": "rabbet"}),
        );
        assert_eq!(
            n[0],
            "5 finger bands at each end, 30 mm high and 15 mm deep, the first at the bottom edge; a rabbet 6.35 mm deep and 15 mm high along its bottom edge, inside, stopped short of the ends"
        );
        assert_eq!(
            n[1],
            "5 finger bands at each end, 30 mm high and 15 mm deep, the first set in at the bottom edge; a rabbet 6.35 mm deep and 15 mm high along its bottom edge, inside, stopped short of the ends"
        );
        // A slid-in bottom's back has no groove.
        let n = notes(json!({"units": "mm", "thickness": "15", "bottom_thickness": "15", "bottom_fit": "slide_in"}));
        assert!(n[2].contains("tongue") && !n[2].contains("groove"), "{}", n[2]);
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    fn bounds(strokes: &[Vec<P>]) -> ([f64; 2], [f64; 2]) {
        strokes
            .iter()
            .flatten()
            .fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
    }

    #[test]
    fn labels_are_off_by_default_and_on_each_part_when_asked() {
        let s = Spec::from_form(&json!({})).unwrap();
        assert!(s.labels.is_none());
        assert!(plan(&s, [0.0, 0.0]).labels.is_empty());
        let s = Spec::from_form(&json!({"labels_enable": true})).unwrap();
        assert_eq!(s.labels, Some((12.7, 0.79375)));
        let pl = plan(&s, [0.0, 0.0]);
        // The default 1/4 in bottom is on its own sheet: its label goes with it.
        assert!(!pl.labels.is_empty() && !pl.bottom_label.is_empty());
        // Each on-job part's label sits inside its outline, above the bottom's groove.
        for p in pl.parts.iter().filter(|p| p.on_job) {
            let [x, y] = label_at(&s, p, 12.7).unwrap();
            let strokes = font::centred(label_text(p.name), [p.at[0] + x, p.at[1] + y], 12.7);
            let (lo, hi) = bounds(&strokes);
            assert!(lo[0] > p.at[0] + s.thickness && hi[0] < p.at[0] + p.length - s.thickness, "{} along", p.name);
            assert!(lo[1] > p.at[1] + s.bottom.top(s.bottom_thickness) && hi[1] < p.at[1] + p.width, "{} up", p.name);
        }
    }

    #[test]
    fn labels_that_dont_fit_or_cut_too_deep_are_refused() {
        let Err(err) = Spec::from_form(&json!({"labels_enable": true, "label_depth": "1/2"})) else { panic!("a label as deep as the sides") };
        assert!(matches!(err, PluginError::InvalidInput(ref f) if f.field == "label_depth"), "{err}");
        let s = Spec::from_form(&json!({"labels_enable": true, "label_height": "4"})).unwrap();
        let e = labels(&s, &plan(&s, [0.0, 0.0]).parts).unwrap_err();
        assert!(e.contains("don't fit"), "{e}");
    }

    /// Whether two boxes (low, high corners) overlap.
    fn meet(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> bool {
        a.0[0] < b.1[0] && b.0[0] < a.1[0] && a.0[1] < b.1[1] && b.0[1] < a.1[1]
    }

    #[test]
    fn every_label_keeps_clear_of_every_cut_round_it() {
        let mut placed = 0;
        for (joint, blind) in [("dado", false), ("dado", true), ("box", false), ("butt", false)] {
            for fit in ["groove", "slide_in", "rabbet"] {
                for (style, pull) in [("box", "none"), ("box", "handle"), ("integral", "knob"), ("integral", "finger")] {
                    for slide in ["none", "blum_563h"] {
                        for (width, height, engrave) in [("10", "4", 0.0), ("16", "6", 0.0), ("24", "8", 0.0), ("10", "4", 8.0), ("16", "6", 8.0)] {
                            let form = json!({"labels_enable": true, "joint": joint, "bottom_fit": fit, "front_style": style, "pull": pull, "slide": slide,
                                "width": width, "height": height, "label_height": "3/4", "bottom_thickness": "1/2", "dado_blind": blind});
                            let Ok(mut s) = Spec::from_form(&form) else { continue };
                            // A wide engraving cut, too: the label's margin is then its half-width.
                            s.engrave_width = engrave;
                            let pl = plan(&s, [0.0, 0.0]);
                            if pl.label_fault.is_some() {
                                continue;
                            }
                            let m = s.bit.max(s.engrave_width) / 2.0;
                            let cuts: Vec<_> = pl.dados.iter().chain(&pl.grooves).map(|c| bounds(std::slice::from_ref(c))).collect();
                            for p in &pl.parts {
                                let [x, y] = label_at(&s, p, 19.05).unwrap();
                                let (lo, hi) = bounds(&font::centred(label_text(p.name), [p.at[0] + x, p.at[1] + y], 19.05));
                                let (lo, hi) = ([lo[0] - m, lo[1] - m], [hi[0] + m, hi[1] + m]);
                                let at = format!("{} in {form}", p.name);
                                // Inside the part, past the joints at its ends.
                                let band = joint_band(&s, p);
                                // The band holds every corner of the joints, dogbones and all, in the
                                // height a label may take: the outline's and the dados' points.
                                let (floor, top) = label_room(&s, p);
                                let pts = p.outline.iter().chain(pl.dados.iter().flatten().filter(|_| p.on_job));
                                for q in pts.map(|q| [q[0] - p.at[0], q[1] - p.at[1]]) {
                                    if q[1] > floor + 1e-6 && q[1] < top - 1e-6 && q[0] > 1e-6 && q[0] < p.length - 1e-6 {
                                        assert!(q[0] <= band + 1e-6 || q[0] >= p.length - band - 1e-6, "{q:?} past the band {band}: {at}");
                                    }
                                }
                                assert!(lo[0] >= p.at[0] + band - 1e-6 && hi[0] <= p.at[0] + p.length - band + 1e-6, "along: {at}");
                                assert!(lo[1] >= p.at[1] - 1e-6 && hi[1] <= p.at[1] + p.width + 1e-6, "up: {at}");
                                // Clear of the joints' shoulders in its outline (box fingers, notches, the finger pull).
                                for q in p.outline.iter().filter(|q| q[0] > lo[0] && q[0] < hi[0]) {
                                    assert!(q[1] <= lo[1] + 1e-6 || q[1] >= hi[1] - 1e-6, "outline corner {q:?} in the label: {at}");
                                }
                                // Clear of the dados, grooves and rabbets, and the holes.
                                if p.on_job {
                                    for c in &cuts {
                                        assert!(!meet((lo, hi), *c), "a dado or groove {c:?} under the label: {at}");
                                    }
                                }
                                for h in pl.holes.iter().filter(|_| p.name == "Front") {
                                    let r = h.diameter / 2.0;
                                    assert!(
                                        !meet((lo, hi), ([h.at[0] - r, h.at[1] - r], [h.at[0] + r, h.at[1] + r])),
                                        "a hole under the label: {at}"
                                    );
                                }
                                placed += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(placed > 300, "{placed}");
    }

    #[test]
    fn a_moved_front_label_stays_clear_of_the_joint() {
        // The review's case: a centred knob moves the label towards the front's end, where the box
        // joint's fingers are. There it is refused, or clear of them.
        for (joint, width, text) in [("box", "12", "1 1/2"), ("dado", "10", "1.18")] {
            let s = Spec::from_form(&json!({"labels_enable": true, "joint": joint, "front_style": "integral", "pull": "knob", "width": width, "height": "8", "label_height": text})).unwrap();
            let pl = plan(&s, [0.0, 0.0]);
            let front = pl.parts.iter().find(|p| p.name == "Front").unwrap();
            let h = s.labels.unwrap().0;
            match label_at(&s, front, h) {
                Ok([x, _]) => {
                    let w = font::width("FRONT", h);
                    assert!(x - w / 2.0 >= joint_band(&s, front) && x + w / 2.0 <= front.length - joint_band(&s, front), "{joint}");
                }
                Err(e) => assert!(e.contains("joints"), "{e}"),
            }
            assert!(pl.label_fault.is_some() || pl.labels.iter().flatten().all(|q| q[0] > front.at[0] + s.thickness || q[0] < front.at[0]));
        }
    }

    #[test]
    fn a_wide_engraving_keeps_the_label_further_in() {
        let mut s = Spec::from_form(&json!({"labels_enable": true, "height": "2", "label_height": "1"})).unwrap();
        assert!(plan(&s, [0.0, 0.0]).label_fault.is_none());
        s.engrave_width = 12.0;
        assert!(plan(&s, [0.0, 0.0]).label_fault.unwrap().contains("don't fit"), "a 12 mm cut leaves no room up a 2 in side");
    }

    #[test]
    fn the_fronts_label_moves_off_its_holes() {
        // A knob centred on the front: the label moves a quarter of the way along.
        let s = Spec::from_form(&json!({"labels_enable": true, "front_style": "integral", "pull": "knob", "pull_diameter": "1/2"})).unwrap();
        let pl = plan(&s, [0.0, 0.0]);
        let front = pl.parts.iter().find(|p| p.name == "Front").unwrap();
        let [x, _] = label_at(&s, front, 12.7).unwrap();
        assert!((x - front.length / 4.0).abs() < 1e-9, "{x}");
    }
}

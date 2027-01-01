//! The outlines and pockets the drawer is drawn with, in mm on the material's top: closed
//! polygons, with dogbones in the inside corners a square part seats in. Copied from CAMCarve
//! Lightbox Frame's `geom.rs` and `frame.rs` (the dogbone's size), trimmed to what the drawer uses.
//! Nothing here calls SolidCraft, so it is unit-tested natively.

pub type P = [f64; 2];

const EPS: f64 = 1e-9;

fn same(a: P, b: P) -> bool {
    (a[0] - b[0]).abs() < EPS && (a[1] - b[1]).abs() < EPS
}

/// A closed polygon with repeated corners and straight-through corners left out.
pub fn polygon(points: &[P]) -> Vec<P> {
    let mut pts: Vec<P> = Vec::new();
    for &p in points {
        if pts.last().is_none_or(|&q| !same(p, q)) {
            pts.push(p);
        }
    }
    while pts.len() > 1 && same(pts[0], pts[pts.len() - 1]) {
        pts.pop();
    }
    // Drop corners on a straight line between their neighbours, until none are left.
    loop {
        let n = pts.len();
        if n < 4 {
            break;
        }
        let straight = (0..n).find(|&i| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() < EPS
        });
        match straight {
            Some(i) => {
                pts.remove(i);
            }
            None => break,
        }
    }
    pts
}

/// The point at `angle` (radians) on the circle round `c` of radius `r`.
fn on(c: P, r: f64, angle: f64) -> P {
    [c[0] + r * angle.cos(), c[1] + r * angle.sin()]
}

/// Segments a dogbone's half circle is drawn with: within 0.5 % of its radius.
const RELIEF_SEGS: usize = 8;

fn unit(a: P) -> P {
    let l = a[0].hypot(a[1]);
    [a[0] / l, a[1] / l]
}

/// How far along each wall a dogbone reaches from a square corner: its circle of radius `r`
/// centred `s` from the corner on the bisector.
pub fn relief_reach(r: f64, s: f64) -> f64 {
    s / std::f64::consts::SQRT_2 + (r * r - s * s / 2.0).sqrt()
}

/// Dogbones: at each marked corner of a closed polygon, a circle of radius `r` centred `s` in
/// from the corner on its bisector (`s` ≤ `r`, so it reaches `r - s` past the corner), so a round
/// bit a little smaller than `r` cuts the corner out for a square part to seat in. The circle
/// reaches past both walls; the polygon takes its arc beyond them. Works the same on a pocket's
/// corner (the pocket grows) and on a board's inside corner (the board loses it). A corner whose
/// walls are too short for it, its neighbours' included, is left as it is. Returns the points and
/// how many corners were left.
pub fn relieve(pts: &[P], marks: &[bool], r: f64, s: f64) -> (Vec<P>, usize) {
    let n = pts.len();
    let dirs = |i: usize| {
        let (a, v, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        (unit([a[0] - v[0], a[1] - v[1]]), unit([b[0] - v[0], b[1] - v[1]]))
    };
    // How far along each wall a corner's circle reaches: where it crosses the wall.
    let chord = |i: usize| {
        let (d1, d2) = dirs(i);
        let half = (d1[0] * d2[0] + d1[1] * d2[1]).clamp(-1.0, 1.0).acos() / 2.0;
        s * half.cos() + (r * r - (s * half.sin()).powi(2)).max(0.0).sqrt()
    };
    let len = |i: usize, j: usize| (pts[i][0] - pts[j][0]).hypot(pts[i][1] - pts[j][1]);
    let reach = |i: usize| if marks[i] { chord(i) } else { 0.0 };
    let mut ok = vec![false; n];
    let mut left = 0;
    for i in (0..n).filter(|&i| marks[i]) {
        let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
        let (d1, d2) = dirs(i);
        let straight = (d1[0] + d2[0]).hypot(d1[1] + d2[1]) < 1e-9;
        if straight || chord(i) + reach(prev) > len(prev, i) + 1e-9 || chord(i) + reach(next) > len(i, next) + 1e-9 {
            left += 1;
        } else {
            ok[i] = true;
        }
    }
    let mut out = Vec::new();
    for i in 0..n {
        let v = pts[i];
        if !ok[i] {
            out.push(v);
            continue;
        }
        let (d1, d2) = dirs(i);
        let bis = unit([d1[0] + d2[0], d1[1] + d2[1]]);
        let c = [v[0] + s * bis[0], v[1] + s * bis[1]];
        let ch = chord(i);
        let p1 = [v[0] + ch * d1[0], v[1] + ch * d1[1]];
        let angle = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]);
        let turn = |from: f64, to: f64| (to - from + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        // Round through the circle's far point beyond the corner.
        let (a1, av) = (angle(p1), angle([v[0] - bis[0], v[1] - bis[1]]));
        let a2 = angle([v[0] + ch * d2[0], v[1] + ch * d2[1]]);
        let (t1, t2) = (turn(a1, av), turn(av, a2));
        for k in 0..=RELIEF_SEGS {
            out.push(on(c, r, a1 + t1 * k as f64 / RELIEF_SEGS as f64));
        }
        for k in 1..=RELIEF_SEGS {
            out.push(on(c, r, av + t2 * k as f64 / RELIEF_SEGS as f64));
        }
    }
    (out, left)
}

/// Twice a closed polygon's signed area: positive when its corners run anticlockwise.
pub fn area2(pts: &[P]) -> f64 {
    (0..pts.len())
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// The corners of a closed polygon that turn against its direction: its inside corners.
pub fn inside_corners(pts: &[P]) -> Vec<bool> {
    let n = pts.len();
    let sense = area2(pts).signum();
    (0..n)
        .map(|i| {
            let (a, v, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            ((v[0] - a[0]) * (b[1] - v[1]) - (v[1] - a[1]) * (b[0] - v[0])) * sense < -1e-9
        })
        .collect()
}

/// A dogbone's radius is the bit's and this; its centre is this nearer the corner than the bit's
/// radius, so it reaches twice this past the corner. Room for the bit, for the circle drawn as
/// segments and for the toolpath's own step.
pub const RELIEF_CLEAR: f64 = 0.1;

/// A dogbone for a bit of radius `bit_r`: its radius, and its centre's distance from the corner.
pub fn dogbone(bit_r: f64) -> (f64, f64) {
    (bit_r + RELIEF_CLEAR, (bit_r - RELIEF_CLEAR).max(bit_r / 2.0))
}

/// How far a pocket runs past the part's edge, over the bit's radius.
pub const RUN_PAST: f64 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_polygon_loses_repeated_and_straight_through_corners() {
        let p = polygon(&[[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]]);
        assert_eq!(p, vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
    }

    #[test]
    fn a_dogbone_reaches_past_the_corner() {
        // A square notch's two inside corners, relieved for a 6 mm bit.
        let pts = [[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [30.0, 40.0], [30.0, 20.0], [10.0, 20.0], [10.0, 40.0], [0.0, 40.0]];
        let marks = inside_corners(&pts);
        assert_eq!(marks, [false, false, false, false, true, true, false, false]);
        let (r, at) = dogbone(3.0);
        let (out, left) = relieve(&pts, &marks, r, at);
        assert_eq!(left, 0);
        // The notch's floor now dips below y = 20 at each corner, by r - at.
        let low = out.iter().map(|p| p[1]).filter(|&y| y < 20.0 + EPS).fold(f64::INFINITY, f64::min);
        assert!(low < 20.0 - 0.1, "{low}");
        assert!((area2(&out).abs() - area2(&pts).abs()) < 0.0, "the part loses the corners");
    }
}

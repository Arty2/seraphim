//! Gamut coverage: how much of a reference colour space a panel's primaries cover, in
//! CIE 1931 xy (the "≈ 98% DCI-P3" in the Specs tab). An approximation by design: xy
//! area, from EDID or DXGI primaries.

use crate::model::Chromaticity;

/// A CIE 1931 xy chromaticity.
pub type Xy = (f64, f64);

/// sRGB / BT.709 primaries (red, green, blue).
pub const SRGB: [Xy; 3] = [(0.640, 0.330), (0.300, 0.600), (0.150, 0.060)];
/// DCI-P3 primaries (red, green, blue).
pub const DCI_P3: [Xy; 3] = [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060)];
/// BT.2020 primaries (red, green, blue).
pub const BT2020: [Xy; 3] = [(0.708, 0.292), (0.170, 0.797), (0.131, 0.046)];

/// Share of `reference`'s area inside the panel's triangle, 0.0–1.0.
/// `None` when the primaries are missing or degenerate.
pub fn coverage(panel: &Chromaticity, reference: &[Xy; 3]) -> Option<f64> {
    let tri = [panel.red, panel.green, panel.blue].map(|(x, y)| (f64::from(x), f64::from(y)));
    let ref_area = area(reference).abs();
    if area(&tri).abs() < 1e-4 || ref_area < 1e-9 {
        return None;
    }
    let clipped = clip(&ccw(reference), &ccw(&tri));
    Some((area(&clipped).abs() / ref_area).clamp(0.0, 1.0))
}

/// Picks the label for the Specs tab: P3 coverage for wide-gamut panels, else sRGB.
pub fn summary(panel: &Chromaticity) -> Option<(f64, &'static str)> {
    let p3 = coverage(panel, &DCI_P3)?;
    let srgb = coverage(panel, &SRGB)?;
    Some(if p3 >= 0.85 {
        (p3, "DCI-P3")
    } else {
        (srgb, "sRGB")
    })
}

fn area(poly: &[Xy]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

fn ccw(t: &[Xy; 3]) -> Vec<Xy> {
    if area(t) < 0.0 {
        vec![t[0], t[2], t[1]]
    } else {
        t.to_vec()
    }
}

/// Sutherland–Hodgman: clips `subject` by the convex, counter-clockwise `clipper`.
fn clip(subject: &[Xy], clipper: &[Xy]) -> Vec<Xy> {
    let mut out = subject.to_vec();
    for i in 0..clipper.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clipper[i], clipper[(i + 1) % clipper.len()]);
        let inside = |p: Xy| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0;
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            match (inside(p), inside(q)) {
                (true, true) => out.push(q),
                (true, false) => out.push(intersect(p, q, a, b)),
                (false, true) => {
                    out.push(intersect(p, q, a, b));
                    out.push(q);
                }
                (false, false) => {}
            }
        }
    }
    out
}

fn intersect(p: Xy, q: Xy, a: Xy, b: Xy) -> Xy {
    let (x1, y1, x2, y2, x3, y3, x4, y4) = (p.0, p.1, q.0, q.1, a.0, a.1, b.0, b.1);
    let d = (x1 - x2) * (y3 - y4) - (y1 - y2) * (x3 - x4);
    if d.abs() < 1e-12 {
        return q;
    }
    let t = ((x1 - x3) * (y3 - y4) - (y1 - y3) * (x3 - x4)) / d;
    (x1 + t * (x2 - x1), y1 + t * (y2 - y1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chroma(t: [Xy; 3]) -> Chromaticity {
        let f = |p: Xy| (p.0 as f32, p.1 as f32);
        Chromaticity {
            red: f(t[0]),
            green: f(t[1]),
            blue: f(t[2]),
            white: (0.3127, 0.329),
        }
    }

    #[test]
    fn known_coverages() {
        assert!((coverage(&chroma(SRGB), &SRGB).unwrap() - 1.0).abs() < 1e-3);
        assert!((coverage(&chroma(DCI_P3), &DCI_P3).unwrap() - 1.0).abs() < 1e-3);
        // A BT.2020 panel covers all of P3; an sRGB panel covers ~74 % of P3 by xy area.
        assert!((coverage(&chroma(BT2020), &DCI_P3).unwrap() - 1.0).abs() < 1e-3);
        let s = coverage(&chroma(SRGB), &DCI_P3).unwrap();
        assert!((0.70..0.78).contains(&s), "{s}");
        // Order of primaries doesn't matter.
        let rev = chroma([SRGB[2], SRGB[1], SRGB[0]]);
        assert!((coverage(&rev, &SRGB).unwrap() - 1.0).abs() < 1e-3);
        assert_eq!(coverage(&Chromaticity::default(), &SRGB), None);
        assert_eq!(summary(&chroma(DCI_P3)).unwrap().1, "DCI-P3");
        assert_eq!(summary(&chroma(SRGB)).unwrap().1, "sRGB");
    }
}

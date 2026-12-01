//! What a filter's or beamsplitter's curve is worth (M21a): its kind, bands and edges, and
//! its blocking, measured from the curve alone.
//!
//! Everything is for a stated range of wavelengths: a filter that blocks in the visible may
//! open again in the infrared, and is another filter there. T between the points is the
//! curve's own (`CoatingCurve::at`: linear in optical density). Optical density is
//! OD = −log₁₀ T; where T is at the curve's floor (`CoatingCurve::floor`) the OD is a lower
//! bound, said so and never infinite.

use optobench_trace::coating::{CoatingCurve, at_floor};

/// What to measure.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveSettings {
    /// The wavelengths (µm); cut to what the curve covers.
    pub range: (f64, f64),
    /// The T that makes a band, 0.5; half the greatest T where that never reaches it.
    pub threshold: f64,
    /// Gaps narrower than this are ripple, and bands next to wider ones (µm).
    pub ripple: f64,
    /// The T a band's guaranteed part must keep.
    pub above: f64,
}

impl Default for CurveSettings {
    fn default() -> Self {
        Self {
            range: (0.35, 0.9),
            threshold: 0.5,
            ripple: 0.002,
            above: 0.9,
        }
    }
}

/// What a curve is, in the range measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// One or more bands with both edges in the range.
    Bandpass {
        /// How many.
        bands: usize,
    },
    /// Passes from an edge on.
    Longpass,
    /// Passes up to an edge.
    Shortpass,
    /// Passes everything but one or more gaps, narrower than the bands beside them.
    Notch {
        /// How many gaps.
        gaps: usize,
    },
    /// The same T throughout (to a fifth of its greatest): a window or a grey filter.
    Neutral,
    /// Passes nowhere.
    Blocking,
    /// None of these, such as a shortpass that opens again further on.
    Ambiguous,
}

impl Class {
    /// Its name in results.
    pub fn name(self) -> &'static str {
        match self {
            Class::Bandpass { .. } => "bandpass",
            Class::Longpass => "longpass",
            Class::Shortpass => "shortpass",
            Class::Notch { .. } => "notch",
            Class::Neutral => "neutral",
            Class::Blocking => "blocking",
            Class::Ambiguous => "ambiguous",
        }
    }
}

/// An edge of a band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    /// Where T crosses the threshold (µm).
    pub wavelength: f64,
    /// Between 10 % and 90 % of the band's greatest T (µm); `None` where the curve does not
    /// reach both on this edge.
    pub steepness: Option<f64>,
}

/// A band: where T stays at or above the threshold, ripple aside.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// Its lower edge; `None` where it runs out of the range.
    pub low: Option<Edge>,
    /// Its upper edge; likewise.
    pub high: Option<Edge>,
    /// Between its edges, or the range's ends (µm).
    pub extent: (f64, f64),
    /// The greatest T and where (µm).
    pub peak: (f64, f64),
    /// The mean T over the extent.
    pub mean: f64,
    /// The longest part that keeps `CurveSettings::above` (µm), if any.
    pub kept: Option<(f64, f64)>,
}

impl Band {
    /// The middle between its edges (µm); `None` for an open band.
    pub fn centre(&self) -> Option<f64> {
        Some((self.low?.wavelength + self.high?.wavelength) / 2.0)
    }

    /// The width between its edges (µm); `None` for an open band.
    pub fn width(&self) -> Option<f64> {
        Some(self.high?.wavelength - self.low?.wavelength)
    }
}

/// A curve measured.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveProperties {
    /// The range measured (µm).
    pub range: (f64, f64),
    /// The threshold used.
    pub threshold: f64,
    /// Whether it was lowered to half the greatest T.
    pub threshold_lowered: bool,
    /// What it is.
    pub class: Class,
    /// Its bands, in order.
    pub bands: Vec<Band>,
    /// Bands narrower than the ripple, left out (extents, µm).
    pub ripples: Vec<(f64, f64)>,
    /// The curve's floor, if it has one.
    pub floor: Option<f64>,
}

/// Blocking over a range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blocking {
    /// The range (µm).
    pub range: (f64, f64),
    /// The least OD, where T is greatest, and where (µm).
    pub least: (f64, f64),
    /// Whether the least OD is a lower bound (T at the floor everywhere).
    pub least_is_bound: bool,
    /// The OD of the mean T: what light spread evenly over the range meets.
    pub of_mean: f64,
    /// The share of the mean T that rests on the floor: 1 makes `of_mean` a lower bound.
    pub floor_share: f64,
}

/// The curve's points within `range`, with the range's ends added: (wavelength, T, R).
fn samples(curve: &CoatingCurve, range: (f64, f64)) -> Result<Vec<(f64, f64, f64)>, String> {
    let all = curve.range();
    let (low, high) = (range.0.max(all.0), range.1.min(all.1));
    if low >= high {
        return Err(format!(
            "the curve covers {} to {} nm, outside {} to {} nm",
            all.0 * 1e3,
            all.1 * 1e3,
            range.0 * 1e3,
            range.1 * 1e3
        ));
    }
    let at = |w: f64| -> Result<(f64, f64, f64), String> {
        let (r, t) = curve.at(w).map_err(|e| e.to_string())?;
        Ok((w, t, r))
    };
    let mut out = vec![at(low)?];
    out.extend(
        curve
            .points()
            .iter()
            .filter(|p| p.0 > low && p.0 < high)
            .map(|&(w, r, t)| (w, t, r)),
    );
    out.push(at(high)?);
    Ok(out)
}

/// Where T crosses `level` between two samples, T linear in OD as the curve has it.
fn crossing(a: (f64, f64, f64), b: (f64, f64, f64), level: f64) -> f64 {
    let s = if a.1 > 0.0 && b.1 > 0.0 {
        (level / a.1).ln() / (b.1 / a.1).ln()
    } else {
        (level - a.1) / (b.1 - a.1)
    };
    a.0 + s.clamp(0.0, 1.0) * (b.0 - a.0)
}

/// The stretches of `samples` with T at or above `level`: extents, with whether each end is
/// a crossing.
fn stretches(samples: &[(f64, f64, f64)], level: f64) -> Vec<Stretch> {
    let mut out = Vec::new();
    let mut start = (samples[0].1 >= level).then_some((samples[0].0, false));
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        match (a.1 >= level, b.1 >= level) {
            (false, true) => start = Some((crossing(a, b, level), true)),
            (true, false) => {
                if let Some((low, low_edge)) = start.take() {
                    out.push(Stretch {
                        low,
                        low_edge,
                        high: crossing(a, b, level),
                        high_edge: true,
                    });
                }
            }
            _ => {}
        }
    }
    if let Some((low, low_edge)) = start {
        out.push(Stretch {
            low,
            low_edge,
            high: samples[samples.len() - 1].0,
            high_edge: false,
        });
    }
    out
}

#[derive(Debug, Clone, Copy)]
struct Stretch {
    low: f64,
    low_edge: bool,
    high: f64,
    high_edge: bool,
}

/// The mean of `value` over the samples (trapezium rule).
fn mean(samples: &[(f64, f64, f64)], value: impl Fn(&(f64, f64, f64)) -> f64) -> f64 {
    let area: f64 = samples
        .windows(2)
        .map(|p| (p[1].0 - p[0].0) * (value(&p[0]) + value(&p[1])) / 2.0)
        .sum();
    area / (samples[samples.len() - 1].0 - samples[0].0)
}

/// The width of the edge at `at` between a tenth and nine tenths of `peak`: nine tenths
/// between it and `inner` (the band's other end), a tenth between it and `outer` (the next
/// band's edge, or the range's end).
fn steepness(
    samples: &[(f64, f64, f64)],
    at: f64,
    inner: f64,
    outer: f64,
    peak: f64,
) -> Option<f64> {
    // The first place from `at` towards `end` where T has reached `level`.
    let walk = |end: f64, reached: &dyn Fn(f64) -> bool, level: f64| -> Option<f64> {
        let up = end > at;
        let mut pairs: Vec<&[(f64, f64, f64)]> = samples
            .windows(2)
            .filter(|p| p[1].0 > at.min(end) && p[0].0 < at.max(end))
            .collect();
        if !up {
            pairs.reverse();
        }
        pairs.into_iter().find_map(|p| {
            let (near, far) = if up { (p[0], p[1]) } else { (p[1], p[0]) };
            reached(far.1).then(|| crossing(near, far, level))
        })
    };
    let (high, low) = (0.9 * peak, 0.1 * peak);
    let top = walk(inner, &|t| t >= high, high)?;
    let bottom = walk(outer, &|t| t <= low, low)?;
    // Only within this band and its gap.
    let within = |w: f64, end: f64| (w - at) * (w - end) <= 0.0;
    (within(top, inner) && within(bottom, outer)).then(|| (top - bottom).abs())
}

/// Measures `curve`.
pub fn properties(
    curve: &CoatingCurve,
    settings: &CurveSettings,
) -> Result<CurveProperties, String> {
    let samples = samples(curve, settings.range)?;
    let range = (samples[0].0, samples[samples.len() - 1].0);
    let greatest = samples.iter().map(|s| s.1).fold(0.0, f64::max);
    let least = samples.iter().map(|s| s.1).fold(1.0, f64::min);
    let threshold_lowered = greatest < settings.threshold;
    let threshold = if threshold_lowered {
        greatest / 2.0
    } else {
        settings.threshold
    };
    let floor = curve.floor();
    let blocked = greatest <= 0.0 || floor.is_some_and(|f| at_floor(greatest, f));
    // Stretches, gaps of ripple closed first, then stretches of ripple left out.
    let mut merged: Vec<Stretch> = Vec::new();
    if !blocked {
        for s in stretches(&samples, threshold) {
            match merged.last_mut() {
                Some(last) if s.low - last.high < settings.ripple => {
                    last.high = s.high;
                    last.high_edge = s.high_edge;
                }
                _ => merged.push(s),
            }
        }
    }
    let narrow = |s: &Stretch| s.low_edge && s.high_edge && s.high - s.low < settings.ripple;
    let mut ripples = Vec::new();
    // A laser-line filter may be narrower than the ripple of a wider one: a narrow stretch
    // is ripple only next to a band that is not.
    if !merged.iter().all(narrow) {
        ripples.extend(merged.iter().filter(|s| narrow(s)).map(|s| (s.low, s.high)));
        merged.retain(|s| !narrow(s));
    }
    let bands: Vec<Band> = merged
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let inside = self::samples(curve, (s.low, s.high))?;
            let peak =
                inside.iter().fold(
                    (0.0, s.low),
                    |best, p| {
                        if p.1 > best.0 { (p.1, p.0) } else { best }
                    },
                );
            let kept = stretches(&inside, settings.above)
                .iter()
                .map(|k| (k.low, k.high))
                .filter(|k| k.1 > k.0)
                .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
            let edge = |wavelength: f64, inner: f64, outer: f64| Edge {
                wavelength,
                steepness: steepness(&samples, wavelength, inner, outer, peak.0),
            };
            let below = if k > 0 { merged[k - 1].high } else { range.0 };
            let beyond = merged.get(k + 1).map_or(range.1, |next| next.low);
            Ok(Band {
                low: s.low_edge.then(|| edge(s.low, s.high, below)),
                high: s.high_edge.then(|| edge(s.high, s.low, beyond)),
                extent: (s.low, s.high),
                peak,
                mean: mean(&inside, |p| p.1),
                kept,
            })
        })
        .collect::<Result<_, String>>()?;
    let closed = bands
        .iter()
        .filter(|b| b.low.is_some() && b.high.is_some())
        .count();
    let opens_low = bands.first().is_some_and(|b| b.low.is_none());
    let opens_high = bands.last().is_some_and(|b| b.high.is_none());
    // A notch's gaps are narrower than the bands beside them; a wide gap with a comb of bands
    // after it is a shortpass opening again.
    let length = |b: &Band| b.extent.1 - b.extent.0;
    let gaps_are_narrow = bands
        .windows(2)
        .all(|b| b[1].extent.0 - b[0].extent.1 < length(&b[0]).min(length(&b[1])));
    let class = if blocked {
        Class::Blocking
    } else if greatest - least <= 0.2 * greatest {
        Class::Neutral
    } else if bands.is_empty() {
        Class::Blocking
    } else if closed == bands.len() {
        Class::Bandpass { bands: closed }
    } else if opens_low && opens_high && bands.len() > 1 && gaps_are_narrow {
        Class::Notch {
            gaps: bands.len() - 1,
        }
    } else if bands.len() == 1 && opens_high && !opens_low {
        Class::Longpass
    } else if bands.len() == 1 && opens_low && !opens_high {
        Class::Shortpass
    } else {
        Class::Ambiguous
    };
    Ok(CurveProperties {
        range,
        threshold,
        threshold_lowered,
        class,
        bands,
        ripples,
        floor,
    })
}

/// The blocking of `curve` over `range` (µm), cut to what the curve covers.
pub fn blocking(curve: &CoatingCurve, range: (f64, f64)) -> Result<Blocking, String> {
    let samples = samples(curve, range)?;
    let floor = curve.floor();
    let is_floor = |t: f64| t <= 0.0 || floor.is_some_and(|f| at_floor(t, f));
    // A zero stands for the floor: what the table cannot tell from zero.
    let known = |t: f64| {
        if t > 0.0 {
            t
        } else {
            floor.unwrap_or(f64::MIN_POSITIVE)
        }
    };
    let greatest = samples.iter().fold((0.0, samples[0].0), |best, s| {
        if s.1 > best.0 { (s.1, s.0) } else { best }
    });
    let all = mean(&samples, |s| known(s.1));
    let resting = mean(&samples, |s| if is_floor(s.1) { known(s.1) } else { 0.0 });
    Ok(Blocking {
        range: (samples[0].0, samples[samples.len() - 1].0),
        least: (density(known(greatest.0)), greatest.1),
        least_is_bound: is_floor(greatest.0),
        of_mean: density(all),
        floor_share: resting / all,
    })
}

/// The mean and the least R over `range` (µm), and where it is least (µm).
pub fn reflectance(curve: &CoatingCurve, range: (f64, f64)) -> Result<(f64, (f64, f64)), String> {
    let samples = samples(curve, range)?;
    let least = samples.iter().fold((f64::MAX, samples[0].0), |best, s| {
        if s.2 < best.0 { (s.2, s.0) } else { best }
    });
    Ok((mean(&samples, |s| s.2), least))
}

/// The optical density of a transmittance, −log₁₀ T.
pub fn density(transmittance: f64) -> f64 {
    let od = -transmittance.log10();
    // −log₁₀ 1 is −0.
    if od == 0.0 { 0.0 } else { od }
}

#[cfg(test)]
mod tests {
    //! Made-up curves whose edges, widths and densities are exact: straight lines in
    //! optical density, the curve's own interpolation.

    use super::*;

    /// A lossless curve from (nm, T).
    fn curve(points: &[(f64, f64)]) -> CoatingCurve {
        CoatingCurve::new(points.iter().map(|&(w, t)| (w / 1e3, 1.0 - t, t)).collect())
            .expect("valid")
    }

    fn measured(points: &[(f64, f64)]) -> CurveProperties {
        properties(&curve(points), &CurveSettings::default()).expect("measured")
    }

    /// Edges between 10⁻⁶ and T = 1 over 12 nm: each nm is OD ½,
    /// so T = ½ (OD log₁₀ 2) lies 2 log₁₀ 2 nm from the top.
    fn band(low_top: f64, high_top: f64) -> Vec<(f64, f64)> {
        vec![
            (low_top - 12.0, 1e-6),
            (low_top, 1.0),
            (high_top, 1.0),
            (high_top + 12.0, 1e-6),
        ]
    }

    fn close(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} vs {b}");
    }

    #[test]
    fn a_band_has_its_edges_centre_and_width() {
        let mut points = vec![(300.0, 1e-6)];
        points.extend(band(500.0, 540.0));
        points.push((1000.0, 1e-6));
        let p = measured(&points);
        assert_eq!(p.class, Class::Bandpass { bands: 1 });
        assert_eq!(p.floor, Some(1e-6));
        let b = &p.bands[0];
        let half = 2.0 * 2f64.log10();
        close(b.low.expect("edge").wavelength * 1e3, 500.0 - half, 1e-9);
        close(b.high.expect("edge").wavelength * 1e3, 540.0 + half, 1e-9);
        close(b.centre().expect("closed") * 1e3, 520.0, 1e-9);
        close(b.width().expect("closed") * 1e3, 40.0 + 2.0 * half, 1e-9);
        // From T 0.1 to 0.9: OD 1 to log₁₀(1/0.9), at 2 nm for each OD.
        let steep = 2.0 * (1.0 + 0.9f64.log10());
        close(
            b.low.and_then(|e| e.steepness).expect("steep") * 1e3,
            steep,
            1e-9,
        );
        close(
            b.high.and_then(|e| e.steepness).expect("steep") * 1e3,
            steep,
            1e-9,
        );
        assert_eq!(b.peak.0, 1.0);
        let kept = b.kept.expect("kept");
        close(kept.0 * 1e3, 500.0 + 2.0 * 0.9f64.log10(), 1e-9);
        close(kept.1 * 1e3, 540.0 - 2.0 * 0.9f64.log10(), 1e-9);
        // The trapezium over the points and the band's ends: 40 nm at 1, two flanks at ¾.
        close(
            b.mean,
            (40.0 + 2.0 * half * 0.75) / (40.0 + 2.0 * half),
            1e-9,
        );
    }

    #[test]
    fn two_and_three_bands_are_found_and_ripple_is_not() {
        for count in [2, 3] {
            let mut points = vec![(300.0, 1e-6)];
            for k in 0..count {
                let start = 420.0 + 120.0 * f64::from(k);
                points.extend(band(start, start + 40.0));
            }
            points.push((1000.0, 1e-6));
            let p = measured(&points);
            assert_eq!(
                p.class,
                Class::Bandpass {
                    bands: count as usize
                }
            );
            for (k, b) in p.bands.iter().enumerate() {
                close(
                    b.centre().expect("closed") * 1e3,
                    440.0 + 120.0 * k as f64,
                    1e-9,
                );
            }
        }
        // A 1 nm dip in a band and a 1 nm spike outside it.
        let p = measured(&[
            (300.0, 0.01),
            (400.0, 0.01),
            (400.5, 0.8),
            (401.0, 0.01),
            (499.0, 0.01),
            (500.0, 0.9),
            (520.0, 0.9),
            (520.5, 0.1),
            (521.0, 0.9),
            (540.0, 0.9),
            (541.0, 0.01),
            (1000.0, 0.01),
        ]);
        assert_eq!(p.class, Class::Bandpass { bands: 1 });
        assert_eq!(p.ripples.len(), 1);
        close(p.ripples[0].0 * 1e3, 400.4, 0.1);
        // Its guaranteed part does not run over the dip.
        let settings = CurveSettings {
            above: 0.85,
            ..CurveSettings::default()
        };
        let kept = properties(
            &curve(&[
                (499.0, 0.01),
                (500.0, 0.9),
                (520.0, 0.9),
                (520.5, 0.1),
                (521.0, 0.9),
                (540.0, 0.9),
                (541.0, 0.01),
            ]),
            &settings,
        )
        .expect("measured")
        .bands[0]
            .kept
            .expect("kept");
        assert!(kept.0 * 1e3 > 499.9 && kept.1 * 1e3 < 520.5);
    }

    #[test]
    fn every_class_is_told_from_the_curve() {
        let class = |points: &[(f64, f64)]| measured(points).class;
        let (low, high) = ((300.0, 1e-4), (1000.0, 1e-4));
        assert_eq!(
            class(&[low, (600.0, 1e-4), (610.0, 0.9), (1000.0, 0.9)]),
            Class::Longpass
        );
        assert_eq!(
            class(&[(300.0, 0.9), (600.0, 0.9), (610.0, 1e-4), high]),
            Class::Shortpass
        );
        let notch = [
            (300.0, 0.9),
            (520.0, 0.9),
            (530.0, 1e-4),
            (540.0, 1e-4),
            (550.0, 0.9),
            (1000.0, 0.9),
        ];
        assert_eq!(class(&notch), Class::Notch { gaps: 1 });
        assert_eq!(class(&[(300.0, 0.3), (1000.0, 0.32)]), Class::Neutral);
        assert_eq!(class(&[low, high]), Class::Neutral);
        // A shortpass that opens again in the infrared, up to the range's end.
        let reopened = [
            (300.0, 0.9),
            (600.0, 0.9),
            (610.0, 1e-4),
            (700.0, 1e-4),
            (710.0, 0.9),
            (750.0, 0.9),
            (760.0, 1e-4),
            high,
        ];
        assert_eq!(class(&reopened), Class::Ambiguous);
        // Up to the end of the range with a comb, as an interference shortpass does: no notch.
        assert_eq!(
            class(&[
                (300.0, 0.9),
                (600.0, 0.9),
                (610.0, 1e-4),
                (800.0, 1e-4),
                (801.0, 0.9),
                (805.0, 0.9),
                (806.0, 1e-4),
                (880.0, 1e-4),
                (881.0, 0.9),
                (1000.0, 0.9),
            ]),
            Class::Ambiguous
        );
        // Measured where it blocks, the first curve is a shortpass.
        let settings = CurveSettings {
            range: (0.35, 0.7),
            ..CurveSettings::default()
        };
        assert_eq!(
            properties(&curve(&reopened), &settings)
                .expect("measured")
                .class,
            Class::Shortpass
        );
        // A weak filter's bands are at half its greatest T, which is said.
        let weak = measured(&[low, (500.0, 1e-4), (510.0, 0.3), (520.0, 1e-4), high]);
        assert!(weak.threshold_lowered);
        close(weak.threshold, 0.15, 1e-12);
        assert_eq!(weak.class, Class::Bandpass { bands: 1 });
        // Outside the curve: an error that names both ranges.
        assert!(
            properties(
                &curve(&[(300.0, 0.5), (340.0, 0.1)]),
                &CurveSettings::default()
            )
            .is_err_and(|e| e.contains("300 to 340 nm"))
        );
    }

    #[test]
    fn an_edge_s_width_stays_within_its_own_gap() {
        // Two bands with a gap that only falls to T 0.3: no tenth is reached between them,
        // so neither inner edge has a width; the outer edges do.
        let p = measured(&[
            (300.0, 0.01),
            (500.0, 0.01),
            (510.0, 1.0),
            (530.0, 1.0),
            (540.0, 0.3),
            (550.0, 1.0),
            (570.0, 1.0),
            (580.0, 0.01),
            (1000.0, 0.01),
        ]);
        assert_eq!(p.class, Class::Bandpass { bands: 2 });
        let widths: Vec<bool> = p
            .bands
            .iter()
            .flat_map(|b| [b.low, b.high])
            .map(|e| e.and_then(|e| e.steepness).is_some())
            .collect();
        assert_eq!(widths, [true, false, false, true]);
    }

    #[test]
    fn blocking_is_a_bound_where_it_rests_on_the_floor() {
        // OD 5 from 400 to 500 nm (not a floor: it rises to OD 7 elsewhere), OD 7 the floor.
        let c = curve(&[
            (400.0, 1e-5),
            (500.0, 1e-5),
            (500.1, 1e-7),
            (600.0, 1e-7),
            (700.0, 1e-7),
            (710.0, 0.9),
        ]);
        let b = blocking(&c, (0.4, 0.5)).expect("measured");
        close(b.least.0, 5.0, 1e-12);
        close(b.of_mean, 5.0, 1e-12);
        assert!(!b.least_is_bound && b.floor_share == 0.0);
        let b = blocking(&c, (0.55, 0.65)).expect("measured");
        close(b.least.0, 7.0, 1e-12);
        close(b.floor_share, 1.0, 1e-12);
        assert!(b.least_is_bound);
        // Zeros in a table: at least what its least value tells.
        let zeros = curve(&[(400.0, 0.0), (500.0, 0.0), (510.0, 0.01), (520.0, 0.9)]);
        let b = blocking(&zeros, (0.4, 0.5)).expect("measured");
        close(b.least.0, 2.0, 1e-12);
        assert!(b.least_is_bound && b.of_mean.is_finite());
        let (mean, least) = reflectance(&c, (0.4, 0.5)).expect("measured");
        close(mean, 1.0 - 1e-5, 1e-12);
        close(least.0, 1.0 - 1e-5, 1e-12);
    }
}

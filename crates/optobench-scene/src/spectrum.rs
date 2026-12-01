//! Sources with a continuous spectrum (M21c): the bands their rays are traced in and the
//! wavelengths each band is resolved at.
//!
//! Glasses change slowly with wavelength, filters within a nm. So the geometry is traced at
//! a few wavelengths, one per band of at most [`SourceSpectrum::step`], and each ray carries
//! its band's nodes, which the curves it meets act on one by one
//! (`optobench_trace::nonsequential::Band`). The nodes are every point of the spectrum and
//! of the curves in the scene, with none further apart than [`FINEST_GAP`]; power is summed
//! by the trapezium rule.

use optobench_trace::coating::Coating;
use optobench_trace::nonsequential::{Band, Role};

use crate::{Built, Scene, Source};

/// The widest band a ray carries, unless the source says otherwise (µm).
pub const BAND_STEP: f64 = 0.02;

/// The widest gap between a band's nodes (µm).
pub const FINEST_GAP: f64 = 0.001;

/// Nodes closer than this are one (µm).
const SAME: f64 = 1e-9;

/// The most nodes over a source's whole spectrum; with more points in the curves, those
/// are left out that lie closest together.
pub const MOST_NODES: usize = 20_000;

/// Either side of an ideal filter's edge, where it steps (µm).
const EDGE: f64 = 1e-7;

/// A source's continuous spectrum.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceSpectrum {
    /// (Vacuum wavelength µm, relative power per nm), increasing, linear between.
    pub points: Vec<(f64, f64)>,
    /// Where it comes from.
    pub origin: String,
    /// The widest band a ray carries (µm).
    pub step: f64,
}

impl SourceSpectrum {
    /// A spectrum; `None` with fewer than two points, wavelengths that do not increase, a
    /// negative or undefined value, or no light in it.
    pub fn new(points: Vec<(f64, f64)>, origin: String) -> Option<Self> {
        let valid = points.len() >= 2
            && points.iter().all(|p| p.0 > 0.0 && p.0.is_finite())
            && points.iter().all(|p| p.1 >= 0.0 && p.1.is_finite())
            && points.windows(2).all(|w| w[1].0 > w[0].0 + SAME)
            && points.iter().any(|p| p.1 > 0.0);
        valid.then_some(Self {
            points,
            origin,
            step: BAND_STEP,
        })
    }

    /// A laser line of full width at half maximum `width`, as a Gaussian out to four
    /// standard deviations (µm).
    pub fn line(centre: f64, width: f64) -> Option<Self> {
        let sigma = width / (8.0 * 2f64.ln()).sqrt();
        let points = (-40..=40)
            .map(|k| {
                let u = f64::from(k) / 10.0;
                (centre + u * sigma, (-u * u / 2.0).exp())
            })
            .collect();
        Self::new(
            points,
            format!("a Gaussian line of {} nm", (width * 1e9).round() / 1e6),
        )
    }

    /// The relative power per nm at a wavelength, 0 outside.
    pub fn at(&self, wavelength: f64) -> f64 {
        let upper = self.points.partition_point(|p| p.0 < wavelength);
        if upper == 0 {
            return if (self.points[0].0 - wavelength).abs() <= SAME {
                self.points[0].1
            } else {
                0.0
            };
        }
        let Some(&(w1, v1)) = self.points.get(upper) else {
            return 0.0;
        };
        let (w0, v0) = self.points[upper - 1];
        v0 + (v1 - v0) * (wavelength - w0) / (w1 - w0)
    }

    /// The wavelengths it covers (µm).
    pub fn range(&self) -> (f64, f64) {
        (self.points[0].0, self.points[self.points.len() - 1].0)
    }

    /// The edges of its bands (µm).
    fn edges(&self) -> Vec<f64> {
        let (low, high) = self.range();
        let count = ((high - low) / self.step - 1e-9).ceil().max(1.0) as usize;
        (0..=count)
            .map(|k| {
                if k == count {
                    high
                } else {
                    low + (high - low) * k as f64 / count as f64
                }
            })
            .collect()
    }

    /// Its bands resolved at their edges, its own points and `more` (µm), no further apart
    /// than `gap`: per band its nodes and the power at each (relative).
    fn resolved(&self, more: &[f64], gap: f64) -> Vec<(Vec<f64>, Vec<f64>, Vec<f64>)> {
        let edges = self.edges();
        let mut out = Vec::new();
        for pair in edges.windows(2) {
            let (low, high) = (pair[0], pair[1]);
            let mut marks: Vec<f64> = self
                .points
                .iter()
                .map(|p| p.0)
                .chain(more.iter().copied())
                .filter(|w| *w > low + SAME && *w < high - SAME)
                .chain([low, high])
                .collect();
            marks.sort_by(f64::total_cmp);
            marks.dedup_by(|b, a| *b - *a <= SAME);
            let mut nodes = vec![low];
            for step in marks.windows(2) {
                let parts = ((step[1] - step[0]) / gap - 1e-9).ceil().max(1.0) as usize;
                for k in 1..=parts {
                    nodes.push(if k == parts {
                        step[1]
                    } else {
                        step[0] + (step[1] - step[0]) * k as f64 / parts as f64
                    });
                }
            }
            let n = nodes.len();
            let widths: Vec<f64> = (0..n)
                .map(|k| {
                    let before = if k > 0 { nodes[k] - nodes[k - 1] } else { 0.0 };
                    let after = if k + 1 < n {
                        nodes[k + 1] - nodes[k]
                    } else {
                        0.0
                    };
                    0.5 * (before + after) * 1e3
                })
                .collect();
            let powers: Vec<f64> = nodes
                .iter()
                .zip(&widths)
                .map(|(w, d)| self.at(*w) * d)
                .collect();
            if powers.iter().sum::<f64>() > 0.0 {
                out.push((nodes, widths, powers));
            }
        }
        out
    }

    /// Its bands' mean wavelengths (µm) and shares of the power, without curves.
    pub fn lines(&self) -> Vec<(f64, f64)> {
        let bands = self.resolved(&[], f64::INFINITY);
        let total: f64 = bands.iter().flat_map(|b| &b.2).sum();
        bands
            .iter()
            .map(|(nodes, _, powers)| {
                let power: f64 = powers.iter().sum();
                let mean = nodes.iter().zip(powers).map(|(w, p)| w * p).sum::<f64>() / power;
                (mean, power / total)
            })
            .collect()
    }
}

impl Source {
    /// Whether it emits more than one wavelength.
    pub fn has_spectrum(&self) -> bool {
        !self.spectrum.is_empty() || self.table.is_some()
    }

    /// The wavelengths it is traced at (µm) and their shares of its power: its lines, its
    /// bands' mean wavelengths, or its one wavelength.
    pub fn lines(&self) -> Vec<(f64, f64)> {
        if let Some(table) = &self.table {
            return table.lines();
        }
        if self.spectrum.is_empty() {
            return vec![(self.wavelength, 1.0)];
        }
        let total: f64 = self.spectrum.iter().map(|l| l.1).sum();
        self.spectrum.iter().map(|&(w, p)| (w, p / total)).collect()
    }
}

/// The wavelengths at which the coatings of a system change (µm).
fn breakpoints(built: &Built) -> Vec<f64> {
    let mut out = Vec::new();
    for face in &built.system.faces {
        let Role::Refract { coating, .. } = &face.role else {
            continue;
        };
        match coating {
            Coating::Curve(curve) => out.extend(curve.points().iter().map(|p| p.0)),
            Coating::Pair(pair) => {
                out.extend(pair.s.points().iter().map(|p| p.0));
                out.extend(pair.p.points().iter().map(|p| p.0));
            }
            Coating::Bands(bands) => {
                for &(low, high) in &bands.pass {
                    for edge in [low, high] {
                        if edge > 0.0 && edge.is_finite() {
                            out.extend([edge - EDGE, edge, edge + EDGE]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|b, a| *b - *a <= SAME);
    out
}

impl Scene {
    /// Gives a built system the bands of this scene's sources with a continuous spectrum;
    /// per source the index of its first band and how many it has.
    pub(crate) fn add_bands(&self, built: &mut Built) -> Vec<Option<(usize, usize)>> {
        if self.sources.iter().all(|s| s.table.is_none()) {
            return vec![None; self.sources.len()];
        }
        let marks = breakpoints(built);
        let mut bands: Vec<Band> = Vec::new();
        let mut of = Vec::new();
        for (index, source) in self.sources.iter().enumerate() {
            let Some(table) = &source.table else {
                of.push(None);
                continue;
            };
            let (low, high) = table.range();
            let mut own: Vec<f64> = marks
                .iter()
                .copied()
                .filter(|w| (low..=high).contains(w))
                .collect();
            // Too many to carry: the points closest to their neighbours go.
            let mut least = (high - low) / MOST_NODES as f64;
            while own.len() > MOST_NODES {
                let mut last = f64::NEG_INFINITY;
                own.retain(|w| {
                    let keep = w - last >= least;
                    if keep {
                        last = *w;
                    }
                    keep
                });
                least *= 1.5;
            }
            let start = bands.len();
            for (wavelengths, widths, powers) in table.resolved(&own, FINEST_GAP) {
                let power: f64 = powers.iter().sum();
                bands.push(Band {
                    wavelengths,
                    widths,
                    shares: powers.iter().map(|p| p / power).collect(),
                    source: index,
                });
            }
            of.push(Some((start, bands.len() - start)));
        }
        built.system.set_bands(bands);
        of
    }
}

/// What reached a place of a source with a continuous spectrum: its nodes in order, the
/// power at each (W) and the width each stands for (nm), so that power over width is the
/// spectral power (W/nm).
#[derive(Debug, Clone, PartialEq)]
pub struct ArrivedSpectrum {
    /// The source (index into the scene's sources).
    pub source: usize,
    /// (wavelength µm, power W, width nm).
    pub nodes: Vec<(f64, f64, f64)>,
}

/// Adds up what records of `bands` bring, per source: (band, shares, power) each.
pub(crate) fn arrived<'a>(
    bands: &[Band],
    records: impl Iterator<Item = (usize, &'a [f64], f64)>,
) -> Vec<ArrivedSpectrum> {
    let mut sums: Vec<Option<Vec<f64>>> = vec![None; bands.len()];
    for (band, shares, power) in records {
        let sum = sums[band].get_or_insert_with(|| vec![0.0; bands[band].wavelengths.len()]);
        for (s, share) in sum.iter_mut().zip(shares) {
            *s += power * share;
        }
    }
    let mut out: Vec<ArrivedSpectrum> = Vec::new();
    for (band, sum) in bands.iter().zip(sums) {
        // A band no light of arrived is a gap at zero, if its source arrived at all.
        let sum = sum.unwrap_or_else(|| vec![0.0; band.wavelengths.len()]);
        let at = match out.iter().position(|a| a.source == band.source) {
            Some(i) => i,
            None => {
                out.push(ArrivedSpectrum {
                    source: band.source,
                    nodes: Vec::new(),
                });
                out.len() - 1
            }
        };
        let nodes = &mut out[at].nodes;
        for ((&w, &d), p) in band.wavelengths.iter().zip(&band.widths).zip(sum) {
            match nodes.last_mut() {
                // Bands meet at a node: each has half of it.
                Some(last) if (w - last.0).abs() <= SAME => {
                    last.1 += p;
                    last.2 += d;
                }
                _ => nodes.push((w, p, d)),
            }
        }
    }
    out.retain(|a| a.nodes.iter().any(|n| n.1 > 0.0));
    out
}

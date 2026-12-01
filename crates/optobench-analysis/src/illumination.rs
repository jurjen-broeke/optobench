//! The light at the sample (M21d): per source what arrives at a detector there, its spectrum,
//! how much of it lies outside the band its filter is for, and how fast it excites each
//! fluorophore (one photon).
//!
//! Each source is traced alone. The irradiance is the detector's: its greatest pixel, and the
//! mean weighted by power, Σ E² / Σ E (what the light itself meets on average). Pixels hold
//! whole rays, so both follow the source's sampling. A molecule's rate is
//! ∫ σ₁(λ) E_λ λ / (h c) dλ (M11b), the spectrum taken as the same across the spot; the rate
//! times the lifetime must stay well below 1 (`excitation`, saturation).

use optobench_scene::spectrum::Light;
use optobench_scene::{DetectorResult, ElementKind, Owner, Scene};
use optobench_trace::coating::Coating;
use optobench_trace::nonsequential::Role;

use crate::excitation::photon_energy;
use crate::light::{Summary, in_band, samples, summary};

/// The share of a filter's greatest T from which light counts as in its band.
pub const BAND_LEVEL: f64 = 0.5;

/// How fast a source excites a fluorophore at the detector.
#[derive(Debug, Clone, PartialEq)]
pub struct Rate {
    /// The fluorophore's id.
    pub fluorophore: String,
    /// Excitations per second of one molecule at the greatest irradiance.
    pub peak: f64,
    /// At the mean irradiance.
    pub mean: f64,
    /// The peak rate times the lifetime; `None` without a lifetime.
    pub saturation: Option<f64>,
    /// The share of the light at wavelengths the cross-section does not cover (not
    /// counted).
    pub outside: f64,
}

/// The filter a source's light is meant to be cut by.
#[derive(Debug, Clone, PartialEq)]
pub struct Exciter {
    /// Its id.
    pub id: String,
    /// The bands it is for (µm).
    pub bands: Vec<(f64, f64)>,
    /// The share of the arriving power outside them.
    pub outside: f64,
}

/// What one source brings to the detector.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    /// The source's id.
    pub source: String,
    /// The power it launches (W).
    pub launched: f64,
    /// The light arriving (along the detector's axis, for a passive one).
    pub light: Light,
    /// Summed up.
    pub summary: Summary,
    /// The greatest irradiance (W/mm²).
    pub peak_irradiance: f64,
    /// The mean irradiance, weighted by power (W/mm²).
    pub mean_irradiance: f64,
    /// The first filter its main path passes; `None`: no filter with a curve or bands.
    pub exciter: Option<Exciter>,
    /// Per fluorophore with a one-photon cross-section.
    pub rates: Vec<Rate>,
    /// Power of light outside the curves it met (W).
    pub outside_curves: f64,
}

/// The wavelengths (µm) where a coating passes at least [`BAND_LEVEL`] of its greatest T.
fn bands_of(coating: &Coating) -> Option<Vec<(f64, f64)>> {
    if let Coating::Bands(bands) = coating {
        return Some(bands.pass.clone());
    }
    let curve = coating.curve(None)?;
    let points = curve.points();
    let level = BAND_LEVEL * points.iter().map(|p| p.2).fold(0.0, f64::max);
    // T is linear in its logarithm between points.
    let crossing = |a: &(f64, f64, f64), b: &(f64, f64, f64)| {
        let s = if a.2 > 0.0 && b.2 > 0.0 {
            (level / a.2).ln() / (b.2 / a.2).ln()
        } else {
            (level - a.2) / (b.2 - a.2)
        };
        a.0 + s * (b.0 - a.0)
    };
    let mut out = Vec::new();
    let mut start = (points[0].2 >= level).then_some(points[0].0);
    for pair in points.windows(2) {
        match (pair[0].2 >= level, pair[1].2 >= level) {
            (false, true) => start = Some(crossing(&pair[0], &pair[1])),
            (true, false) => {
                if let Some(from) = start.take() {
                    out.push((from, crossing(&pair[0], &pair[1])));
                }
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push((from, points[points.len() - 1].0));
    }
    Some(out)
}

/// The greatest irradiance and the mean weighted by power (W/mm²).
fn irradiance(result: &DetectorResult) -> (f64, f64) {
    let per_mm2 = |e: f64| e * 1e-6;
    let peak = result.irradiance.iter().copied().fold(0.0, f64::max);
    let sum: f64 = result.irradiance.iter().sum();
    let squared: f64 = result.irradiance.iter().map(|e| e * e).sum();
    let mean = if sum > 0.0 { squared / sum } else { 0.0 };
    (per_mm2(peak), per_mm2(mean))
}

/// What every source brings to detector `detector` (index into the scene's detectors).
pub fn illumination(scene: &Scene, detector: usize) -> Result<Vec<Arrival>, String> {
    let wanted = scene.detectors.get(detector).ok_or("no such detector")?;
    if wanted.returning {
        return Err(format!(
            "detector `{}` records returning light; the light at the sample needs a passive or an ordinary one",
            wanted.id
        ));
    }
    scene
        .sources
        .iter()
        .map(|source| {
            let mut alone = scene.clone();
            alone.sources = vec![source.clone()];
            let built = alone.build().map_err(|e| e.to_string())?;
            let trace = alone.trace_built(&built);
            let result = &trace.detectors[detector];
            let light = Light {
                spectra: result.spectra.clone(),
                lines: result.lines.clone(),
            };
            let summed = summary(&light);
            let power = summed.amount.watts;
            let (peak_irradiance, mean_irradiance) = irradiance(result);
            // The first filter on a main path: a face with a curve that does not split.
            let filter = trace
                .records
                .iter()
                .filter(|r| r.generation == 0)
                .flat_map(|r| &r.acts)
                .find_map(|act| {
                    let face = &built.system.faces[act.face];
                    let Role::Refract {
                        coating,
                        splits: false,
                        ..
                    } = &face.role
                    else {
                        return None;
                    };
                    let bands = bands_of(coating)?;
                    let id = match built.owners[face.owner] {
                        Owner::Element(i) => match alone.elements[i].kind {
                            ElementKind::Plate { .. } | ElementKind::Lens { .. } => {
                                alone.elements[i].id.clone()
                            }
                            _ => return None,
                        },
                        Owner::Solid(i) => alone.solids[i].id.clone(),
                        _ => return None,
                    };
                    Some((id, bands))
                });
            let exciter = filter.filter(|_| power > 0.0).map(|(id, bands)| {
                let inside: f64 = bands.iter().map(|b| in_band(&light, *b)).sum();
                Exciter {
                    id,
                    bands,
                    outside: (1.0 - inside / power).max(0.0),
                }
            });
            let rates = scene
                .fluorophores
                .iter()
                .filter_map(|dye| {
                    let cross_section = dye.one_photon.as_ref()?;
                    // Per unit irradiance: Σ share σ₁ λ/(h c).
                    let (mut per, mut outside) = (0.0, 0.0);
                    for (wavelength, watts) in samples(&light).filter(|s| s.1 > 0.0) {
                        let share = watts / power;
                        match cross_section.at(wavelength) {
                            Ok(sigma) => per += share * sigma / photon_energy(wavelength),
                            Err(_) => outside += share,
                        }
                    }
                    let peak = per * peak_irradiance;
                    Some(Rate {
                        fluorophore: dye.id.clone(),
                        peak,
                        mean: per * mean_irradiance,
                        saturation: dye.lifetime.map(|t| peak * t),
                        outside,
                    })
                })
                .collect();
            Ok(Arrival {
                source: source.id.clone(),
                launched: trace.ledger.launched,
                light,
                summary: summed,
                peak_irradiance,
                mean_irradiance,
                exciter,
                rates,
                outside_curves: trace.ledger.outside_curves,
            })
        })
        .collect()
}

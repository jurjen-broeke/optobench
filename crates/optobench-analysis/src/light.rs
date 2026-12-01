//! What light is, by wavelength (M21d): power and photons, mean and peak wavelength, the
//! share in a band, and what a detector counts of it.
//!
//! Spectral power is a node's power over the width it stands for, linear between nodes; the
//! trapezium rule over it is the power the trace booked.

use optobench_materials::Spectrum;
use optobench_scene::spectrum::{ArrivedSpectrum, Light};

use crate::emission::Amount;

/// Light summed up.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    /// Power and photons.
    pub amount: Amount,
    /// The mean wavelength, weighted by power (µm); `None` without light.
    pub mean: Option<f64>,
    /// The wavelength of the greatest spectral power, or of the strongest line where there
    /// is no spectrum (µm).
    pub peak: Option<f64>,
}

/// Every (wavelength µm, power W) of some light.
pub fn samples(light: &Light) -> impl Iterator<Item = (f64, f64)> + '_ {
    light
        .spectra
        .iter()
        .flat_map(|s| s.nodes.iter().map(|n| (n.0, n.1)))
        .chain(light.lines.iter().copied())
}

/// Sums light up.
pub fn summary(light: &Light) -> Summary {
    let mut amount = Amount::default();
    let mut moment = 0.0;
    for (wavelength, watts) in samples(light) {
        let more = Amount::of(watts, wavelength);
        amount.watts += more.watts;
        amount.photons += more.photons;
        moment += watts * wavelength;
    }
    let greatest = |of: &mut dyn Iterator<Item = (f64, f64)>| {
        of.filter(|(_, v)| *v > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(w, _)| w)
    };
    let density = greatest(&mut light.spectra.iter().flat_map(|s| {
        s.nodes
            .iter()
            .filter(|n| n.2 > 0.0)
            .map(|n| (n.0, n.1 / n.2))
    }));
    Summary {
        amount,
        mean: (amount.watts > 0.0).then(|| moment / amount.watts),
        peak: density.or_else(|| greatest(&mut light.lines.iter().copied())),
    }
}

/// The power of a spectrum in a band (µm): its spectral power, linear between nodes,
/// integrated from edge to edge.
fn in_band_of(spectrum: &ArrivedSpectrum, (low, high): (f64, f64)) -> f64 {
    let density = |n: &(f64, f64, f64)| if n.2 > 0.0 { n.1 / n.2 } else { 0.0 };
    spectrum
        .nodes
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0], &pair[1]);
            let (from, to) = (a.0.max(low), b.0.min(high));
            if to <= from || b.0 <= a.0 {
                return 0.0;
            }
            let at = |w: f64| {
                let s = (w - a.0) / (b.0 - a.0);
                density(a) + s * (density(b) - density(a))
            };
            0.5 * (at(from) + at(to)) * (to - from) * 1e3
        })
        .sum()
}

/// The power in a band (µm, both ends included).
pub fn in_band(light: &Light, band: (f64, f64)) -> f64 {
    let lines: f64 = light
        .lines
        .iter()
        .filter(|l| l.0 >= band.0 && l.0 <= band.1)
        .map(|l| l.1)
        .sum();
    lines
        + light
            .spectra
            .iter()
            .map(|s| in_band_of(s, band))
            .sum::<f64>()
}

/// What a detector of quantum efficiency `response` counts of light, and the light at
/// wavelengths the response does not cover (not counted).
pub fn counted(light: &Light, response: &Spectrum) -> (Amount, Amount) {
    let (mut counted, mut outside) = (Amount::default(), Amount::default());
    for (wavelength, watts) in samples(light) {
        if watts <= 0.0 {
            continue;
        }
        let all = Amount::of(watts, wavelength);
        let (to, share) = match response.at(wavelength) {
            Ok(efficiency) => (&mut counted, efficiency),
            Err(_) => (&mut outside, 1.0),
        };
        to.watts += all.watts * share;
        to.photons += all.photons * share;
    }
    (counted, outside)
}

//! The response to wavelength (M22c): of the light emitted at each wavelength at a point in
//! a sample, the share a detector counts.
//!
//! The point emits a spectrum flat in photons over a range, equally in every direction, as
//! `fluorescence` launches a dye's light: only the cone an ideal objective takes in
//! (sin θ ≤ NA / n in the layer, towards the objective's side; without an objective the
//! half-sphere), which holds (1 − cos θ) / 2 of it. The light is carried along the rays in
//! bands (M21c), so every filter and beamsplitter on the way acts on every wavelength. At
//! each of the bands' nodes the share is what arrives per nm over what was emitted per nm,
//! times the detector's quantum efficiency where it has one. A dye's signal is its emission
//! spectrum weighted by this response; [`Response::dyes`] gives that share for the design's
//! dyes.

use optobench_math::Vec3;
use optobench_scene::spectrum::{SourceSpectrum, light};
use optobench_scene::{ElementKind, Scene, Source, SourceKind, disk_samples};
use optobench_trace::Ray;
use optobench_trace::nonsequential::{End, Launch};

use crate::fluorescence::{layer_medium, objective_na, prepared, towards_objective};

/// Where the light is emitted and over what.
#[derive(Debug, Clone, PartialEq)]
pub struct ResponseSettings {
    /// The sample's id; the design's first sample when `None`.
    pub sample: Option<String>,
    /// Its layer, counted from 1; the first that holds a dye, else the last, when `None`.
    pub layer: Option<usize>,
    /// How far into that layer from its first face (mm); 1 µm (or half the layer, if it
    /// is thinner) when `None`.
    pub depth: Option<f64>,
    /// The wavelengths (µm).
    pub range: (f64, f64),
    /// Rings of directions.
    pub rings: usize,
}

impl Default for ResponseSettings {
    fn default() -> Self {
        Self {
            sample: None,
            layer: None,
            depth: None,
            range: (0.35, 0.9),
            rings: 8,
        }
    }
}

/// A detector's response to wavelength.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// The detector's id.
    pub detector: String,
    /// Where the light was emitted (scene frame), and in which sample and layer.
    pub point: Vec3,
    /// The sample's id.
    pub sample: String,
    /// The layer, counted from 1.
    pub layer: usize,
    /// The share of all directions the objective takes in, (1 − cos θ) / 2, at the middle
    /// of the range; the half-sphere's 0.5 without an objective.
    pub cone: f64,
    /// Per node: wavelength (µm), the share of the light emitted there that arrives, and
    /// the share counted (by the quantum efficiency; the same as arriving without one).
    pub nodes: Vec<(f64, f64, f64)>,
    /// Whether the detector has a quantum efficiency.
    pub counted: bool,
    /// Per dye of the design with an emission spectrum: the share of its photons counted.
    pub dyes: Vec<(String, f64)>,
}

/// The response of detector `detector` (id).
pub fn response(
    scene: &Scene,
    detector: &str,
    settings: &ResponseSettings,
) -> Result<Response, String> {
    let (element, sample) = scene
        .elements
        .iter()
        .enumerate()
        .find(|(_, e)| {
            matches!(e.kind, ElementKind::Sample { .. })
                && settings.sample.as_deref().is_none_or(|id| e.id == id)
        })
        .ok_or_else(|| match &settings.sample {
            Some(id) => format!("no sample `{id}`"),
            None => "no sample to emit in".to_owned(),
        })?;
    let ElementKind::Sample { layers, .. } = &sample.kind else {
        unreachable!("a sample")
    };
    let layer = match settings.layer {
        Some(l) if (1..=layers.len()).contains(&l) => l,
        Some(l) => {
            return Err(format!(
                "sample `{}` has {} layers, not a layer {l}",
                sample.id,
                layers.len()
            ));
        }
        None => scene
            .fluorophores
            .iter()
            .flat_map(|f| &f.concentrations)
            .filter(|c| c.sample == sample.id)
            .map(|c| c.layer)
            .min()
            .unwrap_or(layers.len()),
    };
    let thickness = layers[layer - 1].0;
    let depth = settings.depth.unwrap_or((1e-3_f64).min(thickness / 2.0));
    if !(depth >= 0.0 && depth <= thickness) {
        return Err(format!(
            "a depth of {depth} mm is outside layer {layer} ({thickness} mm)"
        ));
    }
    let start: f64 = layers[..layer - 1].iter().map(|l| l.0).sum();
    let point = sample
        .frame
        .to_parent_point(Vec3::new(0.0, 0.0, start + depth));
    let (low, high) = settings.range;
    if !(low > 0.0 && high > low) {
        return Err("the range runs from a shorter to a longer wavelength".into());
    }
    let index = scene
        .detectors
        .iter()
        .position(|d| d.id == detector)
        .ok_or_else(|| format!("no detector `{detector}`"))?;
    let d = &scene.detectors[index];
    if d.passive || d.returning {
        return Err(format!("detector `{detector}` stops no light"));
    }
    let emission =
        SourceSpectrum::of_photons(vec![(low, 1.0), (high, 1.0)], "flat in photons".into())
            .ok_or("an empty range")?;
    let mut alone = prepared(scene, &[]);
    alone.sources = vec![Source {
        id: "emitter".into(),
        frame: optobench_math::Frame::new(point, Vec3::Z, Vec3::X).ok_or("no frame")?,
        kind: SourceKind::Isotropic {
            half_angle: core::f64::consts::PI,
        },
        wavelength: 0.5 * (low + high),
        power: 1.0,
        rings: 1,
        spectrum: Vec::new(),
        table: Some(emission.clone()),
        polarization: None,
        pulse: None,
    }];
    let built = alone.build().map_err(|e| e.to_string())?;
    let (first, count) = built
        .source_bands
        .first()
        .copied()
        .flatten()
        .ok_or("a spectrum without bands")?;
    let bands = built.system.bands();
    // Each band's share of the watt, by the nodes its rays carry (as `fluorescence`).
    let weights: Vec<f64> = (0..count)
        .map(|k| {
            let band = &bands[first + k];
            band.wavelengths
                .iter()
                .zip(&band.widths)
                .map(|(w, width)| emission.at(*w) * width)
                .sum()
        })
        .collect();
    let whole: f64 = weights.iter().sum();
    let medium =
        layer_medium(&built, element, layer).ok_or("a layer the trace knows nothing of")?;
    let na = objective_na(&built);
    let [x, y, z] = alone.elements[element].frame.axes();
    let out = towards_objective(&built, point, z);
    let cap_at = |wavelength: f64| -> Result<f64, String> {
        let n = built.system.media[medium]
            .material()
            .refractive_index(wavelength)
            .map_err(|e| e.to_string())?;
        let sine = na.map_or(1.0, |na| (na / n).min(1.0));
        Ok(1.0 - (1.0 - sine * sine).max(0.0).sqrt())
    };
    let mut launches = Vec::new();
    for k in 0..count {
        let band = &bands[first + k];
        let wavelength = band.wavelengths[band.wavelengths.len() / 2];
        let cap = cap_at(wavelength)?;
        let watts = weights[k] / whole;
        for (u, v, part) in disk_samples(settings.rings) {
            // Equal areas of the disc are equal solid angles of the cap.
            let rho2 = u * u + v * v;
            let cos = 1.0 - rho2 * cap;
            let sin = (1.0 - cos * cos).max(0.0).sqrt();
            let (cu, su) = if rho2 > 0.0 {
                (u / rho2.sqrt(), v / rho2.sqrt())
            } else {
                (1.0, 0.0)
            };
            let direction = x * (sin * cu) + y * (sin * su) + out * cos;
            if let Some(ray) = Ray::new(point, direction, wavelength, watts * part * cap / 2.0) {
                launches.push(Launch {
                    ray,
                    medium,
                    band: Some(first + k),
                    polarization: None,
                    shares: None,
                });
            }
        }
    }
    let (records, _) = built.system.trace_launches(launches);
    let arrived = light(
        bands,
        records
            .iter()
            .filter(|r| matches!(r.end, End::Detected { detector, .. } if detector == index))
            .map(|r| (r.band, r.ray.wavelength, r.shares.as_slice(), r.ray.power)),
    );
    // Every node of the range, those no light reached at zero.
    let mut nodes: Vec<(f64, f64, f64)> = Vec::new();
    let mut seen: Vec<(f64, f64, f64)> = Vec::new();
    for k in 0..count {
        let band = &bands[first + k];
        for (&w, &width) in band.wavelengths.iter().zip(&band.widths) {
            match seen.last_mut() {
                Some(last) if (w - last.0).abs() <= 1e-12 => last.2 += width,
                _ => seen.push((w, 0.0, width)),
            }
        }
    }
    let got = arrived
        .spectra
        .first()
        .map(|s| s.nodes.as_slice())
        .unwrap_or(&[]);
    for (w, _, _) in seen {
        let emitted = emission.at(w) / whole;
        let arriving = got
            .iter()
            .find(|n| (n.0 - w).abs() <= 1e-12 && n.2 > 0.0)
            .map_or(0.0, |n| n.1 / n.2 / emitted);
        let counted = match &d.quantum_efficiency {
            Some(q) => arriving * q.curve.at(w).unwrap_or(0.0),
            None => arriving,
        };
        nodes.push((w, arriving, counted));
    }
    // Each dye's share: its photons per nm weighted by the response, by the trapezium rule
    // over the nodes.
    let dyes = scene
        .fluorophores
        .iter()
        .filter_map(|f| {
            let e = f.emission.as_ref()?;
            let (mut all, mut counted) = (0.0, 0.0);
            for pair in nodes.windows(2) {
                let ((w0, _, c0), (w1, _, c1)) = (pair[0], pair[1]);
                let (e0, e1) = (e.at(w0).unwrap_or(0.0), e.at(w1).unwrap_or(0.0));
                let width = w1 - w0;
                all += 0.5 * (e0 + e1) * width;
                counted += 0.5 * (e0 * c0 + e1 * c1) * width;
            }
            (all > 0.0).then(|| (f.id.clone(), counted / all))
        })
        .collect();
    Ok(Response {
        detector: detector.to_owned(),
        point,
        sample: sample.id.clone(),
        layer,
        cone: cap_at(0.5 * (low + high))? / 2.0,
        nodes,
        counted: d.quantum_efficiency.is_some(),
        dyes,
    })
}

//! One-photon fluorescence on the detectors (M21f).
//!
//! **Excitation.** Each source's light is traced alone. Where a ray crosses a layer that
//! holds a fluorophore, it excites σ₁ C ∫ P ds / (h ν) molecules per second over its way
//! there (σ₁ the absorption cross-section, C molecules per volume, P the ray's power, which
//! falls along the way as the layer's medium takes it). One-photon excitation is linear in
//! the irradiance, so this fills an illuminated layer (widefield) and follows a focused beam
//! (laser scanning) alike. The dye itself is taken as dilute: it takes nothing from the
//! light. The total is exact for the rays; where it happens is gathered into places
//! ([`FluorescenceSettings`]: slices through the layer, cells across the light in each),
//! each at the mean of what it holds.
//!
//! **Emission.** Each place emits quantum yield times its excitations, equally in every
//! direction. Only the cone an ideal objective takes in is launched (sin θ ≤ NA / n in the
//! layer, towards its first face, or its last when the objective is on that side; without an
//! objective the half-sphere), which holds
//! (1 − cos θ) / 2 of it. The emission spectrum is taken as relative photons per nm; the
//! traced power is that over the wavelength. It is carried along the rays (M21c), so every
//! filter acts on every wavelength. Reabsorption and light scattered on the way are not
//! followed beyond what the layer's medium takes.

use optobench_math::Vec3;
use optobench_scene::spectrum::{Light, SourceSpectrum, light};
use optobench_scene::{Built, ElementKind, Scene, SceneTrace, Source, SourceKind, disk_samples};
use optobench_trace::Ray;
use optobench_trace::nonsequential::{End, Launch, Ledger, Monitor, Role};

use crate::emission::Amount;
use crate::excitation::photon_energy;
use crate::light::counted;

/// Avogadro's constant (1/mol), exact in the SI since 2019.
const AVOGADRO: f64 = 6.022_140_76e23;

/// How finely the emitters are placed and traced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FluorescenceSettings {
    /// Slices through each layer.
    pub slices: usize,
    /// Cells across the light in each slice, each way.
    pub cells: usize,
    /// Rings of directions per place.
    pub rings: usize,
}

impl Default for FluorescenceSettings {
    fn default() -> Self {
        Self {
            slices: 8,
            cells: 5,
            rings: 5,
        }
    }
}

/// A dye's light on one detector.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaching {
    /// The detector's id.
    pub detector: String,
    /// The light.
    pub light: Light,
    /// Summed up.
    pub arriving: Amount,
    /// Counted by its quantum efficiency; `None` without one.
    pub counted: Option<Amount>,
    /// Light its response does not cover (not counted).
    pub outside_response: Amount,
}

/// One fluorophore's fluorescence, excited by one source.
#[derive(Debug, Clone, PartialEq)]
pub struct Fluorescence {
    /// The source's id.
    pub source: String,
    /// The fluorophore's id.
    pub fluorophore: String,
    /// Excitations per second.
    pub excited: f64,
    /// The share of the light in the layers at wavelengths the cross-section does not cover
    /// (not counted).
    pub outside: f64,
    /// Emitted, in every direction.
    pub emitted: Amount,
    /// Launched: in the cone the objective takes in.
    pub launched: Amount,
    /// Taken in by an objective; what was launched without one.
    pub collected: Amount,
    /// Per detector, in scene order (returning and passive ones are left out).
    pub detectors: Vec<Reaching>,
}

/// A place that emits: where (scene frame), and excitations per second.
#[derive(Debug, Clone, Copy)]
struct Place {
    point: Vec3,
    rate: f64,
}

/// What was excited in one layer.
struct Excited {
    element: usize,
    layer: usize,
    places: Vec<Place>,
    rate: f64,
    outside: f64,
    total: f64,
}

/// The scene with what is needed for one thing only: `sources` on, and detectors standing in
/// a sample (reference planes for the focus) passing the light.
pub(crate) fn prepared(scene: &Scene, sources: &[usize]) -> Scene {
    let mut alone = scene.clone();
    alone.sources = sources
        .iter()
        .filter_map(|k| scene.sources.get(*k).cloned())
        .collect();
    for d in &mut alone.detectors {
        let inside = scene.elements.iter().any(|e| {
            let ElementKind::Sample {
                layers, diameter, ..
            } = &e.kind
            else {
                return false;
            };
            let p = e.frame.to_local_point(d.frame.origin());
            let depth: f64 = layers.iter().map(|l| l.0).sum();
            p.z >= -1e-9 && p.z <= depth + 1e-9 && p.x.hypot(p.y) <= diameter / 2.0
        });
        if inside && !d.returning {
            d.passive = true;
        }
    }
    alone
}

/// A sample layer's index of medium in a built system.
pub(crate) fn layer_medium(built: &Built, element: usize, layer: usize) -> Option<usize> {
    let part = format!("layer {layer}");
    built
        .sample_media
        .iter()
        .find(|(e, p, _)| *e == element && *p == part)
        .map(|(_, _, m)| *m)
}

/// Where source `source` excites fluorophore `dye`, per layer that holds it.
fn excite(
    scene: &Scene,
    source: usize,
    dye: usize,
    settings: &FluorescenceSettings,
) -> Result<Vec<Excited>, String> {
    let fluorophore = &scene.fluorophores[dye];
    let Some(cross_section) = &fluorophore.one_photon else {
        return Ok(Vec::new());
    };
    let alone = prepared(scene, &[source]);
    let mut out = Vec::new();
    for c in &fluorophore.concentrations {
        let Some(element) = alone.elements.iter().position(|e| e.id == c.sample) else {
            continue;
        };
        let ElementKind::Sample {
            layers, diameter, ..
        } = &alone.elements[element].kind
        else {
            continue;
        };
        let mut built = alone.build().map_err(|e| e.to_string())?;
        let depth: f64 = layers[..c.layer - 1].iter().map(|l| l.0).sum();
        let thickness = layers[c.layer - 1].0;
        let medium =
            layer_medium(&built, element, c.layer).ok_or("a layer the trace knows nothing of")?;
        let frame = alone.elements[element].frame;
        // Every ray through the layer crosses its middle.
        built.system.monitors = vec![Monitor {
            placement: frame.transform()
                * optobench_math::Transform::from_translation(Vec3::new(
                    0.0,
                    0.0,
                    depth + thickness / 2.0,
                )),
            half_width: diameter / 2.0,
            half_height: diameter / 2.0,
        }];
        built.monitors.clear();
        let (records, _) = built.system.trace_launches(alone.launches(&built));
        // mol/L → molecules per mm³.
        let molecules = c.molar * AVOGADRO * 1e-6;
        let mut excited = Excited {
            element,
            layer: c.layer,
            places: Vec::new(),
            rate: 0.0,
            outside: 0.0,
            total: 0.0,
        };
        // Per slice: (x, y, rate) in the sample's frame.
        let n = settings.slices.max(1);
        let mut slices: Vec<Vec<(f64, f64, f64)>> = vec![Vec::new(); n];
        for record in &records {
            for p in record.passages.iter().filter(|p| p.medium == medium) {
                let d = frame.to_local_vector(p.direction);
                if d.z.abs() < 1e-9 {
                    continue;
                }
                let material = built.system.media[medium].material();
                let wavelength = record.ray.wavelength;
                let taken = material
                    .absorption_coefficient(wavelength)
                    .and_then(|a| Ok(a + material.scattering_coefficient(wavelength)?))
                    .map_err(|e| e.to_string())?;
                // Σ shares σ₁ / (h ν): excitations per watt and mm⁻² of column.
                let (mut per_watt, mut outside) = (0.0, 0.0);
                let mut add = |w: f64, share: f64| match cross_section.at(w) {
                    Ok(sigma) => per_watt += share * sigma / photon_energy(w),
                    Err(_) => outside += share,
                };
                match record.band {
                    None => add(wavelength, 1.0),
                    Some(b) => {
                        for (w, share) in built.system.bands()[b].wavelengths.iter().zip(&p.shares)
                        {
                            if *share > 0.0 {
                                add(*w, *share);
                            }
                        }
                    }
                }
                excited.total += p.power;
                excited.outside += p.power * outside;
                // From the middle a distance s along the ray (negative: before).
                let half = thickness / 2.0 / d.z.abs();
                let column = |a: f64, b: f64| {
                    if taken > 0.0 {
                        ((-taken * a).exp() - (-taken * b).exp()) / taken
                    } else {
                        b - a
                    }
                };
                for k in 0..n {
                    // A ray the other way meets the slices from the far side.
                    let slice = &mut slices[if d.z > 0.0 { k } else { n - 1 - k }];
                    let a = -half + 2.0 * half * k as f64 / n as f64;
                    let b = -half + 2.0 * half * (k + 1) as f64 / n as f64;
                    let rate = molecules * per_watt * p.power * column(a, b);
                    let s = 0.5 * (a + b);
                    if rate > 0.0 {
                        slice.push((p.point.0 + s * d.x, p.point.1 + s * d.y, rate));
                    }
                }
            }
        }
        // Gathered into cells.
        for (k, slice) in slices.iter().enumerate() {
            let z = depth + thickness * (k as f64 + 0.5) / n as f64;
            let cells = settings.cells.max(1);
            let bounds = |of: &dyn Fn(&(f64, f64, f64)) -> f64| {
                slice
                    .iter()
                    .map(of)
                    .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)))
            };
            let (x, y) = (bounds(&|p| p.0), bounds(&|p| p.1));
            let cell = |v: f64, (low, high): (f64, f64)| {
                if high - low > 1e-12 {
                    (((v - low) / (high - low) * cells as f64) as usize).min(cells - 1)
                } else {
                    0
                }
            };
            let mut sums = vec![(0.0, 0.0, 0.0); cells * cells];
            for p in slice {
                let s = &mut sums[cell(p.0, x) * cells + cell(p.1, y)];
                s.0 += p.0 * p.2;
                s.1 += p.1 * p.2;
                s.2 += p.2;
            }
            for (mx, my, rate) in sums.into_iter().filter(|s| s.2 > 0.0) {
                excited.rate += rate;
                excited.places.push(Place {
                    point: frame.to_parent_point(Vec3::new(mx / rate, my / rate, z)),
                    rate,
                });
            }
        }
        out.push(excited);
    }
    Ok(out)
}

/// An emission spectrum of relative photons per nm, linear between its points in photons.
fn emission_spectrum(
    emission: &optobench_materials::Spectrum,
    origin: &str,
) -> Option<SourceSpectrum> {
    let optobench_materials::Spectrum::Table(rows) = emission else {
        return None;
    };
    SourceSpectrum::of_photons(rows.clone(), origin.to_owned())
}

/// The greatest NA of the ideal objectives of a system, if it has any.
pub(crate) fn objective_na(built: &Built) -> Option<f64> {
    built
        .system
        .faces
        .iter()
        .filter_map(|f| match &f.role {
            Role::ObjectiveFront { objective } => Some(objective.na),
            _ => None,
        })
        .reduce(f64::max)
}

/// The way out of a sample the light emitted at `point` is collected in: towards its first
/// face (−`z`, the sample's local −z), unless the nearest objective's front is on the other
/// side, as for a sample placed face down over it; then +`z`.
pub(crate) fn towards_objective(built: &Built, point: Vec3, z: Vec3) -> Vec3 {
    let front = built
        .system
        .faces
        .iter()
        .filter(|f| matches!(f.role, Role::ObjectiveFront { .. }))
        .map(|f| f.placement.apply_point(Vec3::ZERO))
        .min_by(|a, b| {
            (*a - point)
                .length_squared()
                .total_cmp(&(*b - point).length_squared())
        });
    match front {
        Some(c) if (c - point).dot(z) > 0.0 => z,
        _ => -z,
    }
}

/// A dye's emission as a source of its own, for tracing what it gives off: the scene
/// without its sources ([`prepared`]), built with one source carrying the emission
/// spectrum, whose bands the launches use.
struct Emitter {
    alone: Scene,
    built: Built,
    /// The emission's first band and how many it has.
    start: usize,
    count: usize,
    /// Per band: its middle wavelength (µm) and its share of the emitted power.
    lines: Vec<(f64, f64)>,
    /// Photons per second per watt emitted.
    per_watt: f64,
}

fn emitter(scene: &Scene, dye: usize) -> Result<Emitter, String> {
    let fluorophore = &scene.fluorophores[dye];
    let emission = fluorophore
        .emission
        .as_ref()
        .and_then(|e| emission_spectrum(e, &fluorophore.source))
        .ok_or_else(|| format!("fluorophore `{}` has no emission spectrum", fluorophore.id))?;
    // The spectrum's mean photon energy, by its own bands.
    let mut alone = prepared(scene, &[]);
    alone.sources = vec![Source {
        id: fluorophore.id.clone(),
        frame: optobench_math::Frame::new(Vec3::ZERO, Vec3::Z, Vec3::X).ok_or("no frame")?,
        kind: SourceKind::Isotropic {
            half_angle: core::f64::consts::PI,
        },
        wavelength: emission.lines().iter().map(|(w, s)| w * s).sum(),
        power: 1.0,
        rings: 1,
        spectrum: Vec::new(),
        table: Some(emission.clone()),
        polarization: None,
        pulse: None,
    }];
    let built = alone.build().map_err(|e| e.to_string())?;
    let lines = emission.lines();
    let (start, count) = built
        .source_bands
        .first()
        .copied()
        .flatten()
        .ok_or("an emission spectrum without bands")?;
    let bands = built.system.bands();
    // Each band's share of the power by the nodes its rays carry, so that the photons, linear
    // between the spectrum's points, add up by the trapezium rule over those nodes.
    let weights: Vec<f64> = (0..count)
        .map(|k| {
            let band = &bands[start + k];
            band.wavelengths
                .iter()
                .zip(&band.widths)
                .map(|(w, d)| emission.at(*w) * d)
                .sum()
        })
        .collect();
    let whole: f64 = weights.iter().sum();
    let lines: Vec<(f64, f64)> = lines
        .iter()
        .zip(&weights)
        .map(|(&(w, _), p)| (w, p / whole))
        .collect();
    // Watts per photon and second: Σ shares h ν over every node, weighted so photons add up.
    // The power's share at each node over its photon energy are the photons per watt.
    let per_watt: f64 = (0..count)
        .map(|k| {
            let band = &bands[start + k];
            lines[k].1
                * band
                    .wavelengths
                    .iter()
                    .zip(&band.shares)
                    .map(|(w, s)| s / photon_energy(*w))
                    .sum::<f64>()
        })
        .sum();
    Ok(Emitter {
        alone,
        built,
        start,
        count,
        lines,
        per_watt,
    })
}

/// The rays one band of a dye's emission launches from every place of `layer`: the cone the
/// objective takes in, towards it ([`towards_objective`]), `rings` rings of equal solid
/// angle. `(band, (wavelength, share))`: the band, its middle wavelength and its share of
/// the power; `watts_per_excitation`: the quantum yield over the photons per watt.
fn cone_launches(
    alone: &Scene,
    built: &Built,
    layer: &Excited,
    (band, (wavelength, share)): (usize, (f64, f64)),
    watts_per_excitation: f64,
    rings: usize,
) -> Result<Vec<Launch>, String> {
    let na = objective_na(built);
    let medium = layer_medium(built, layer.element, layer.layer)
        .ok_or("a layer the trace knows nothing of")?;
    let [x, y, z] = alone.elements[layer.element].frame.axes();
    let n = built.system.media[medium]
        .material()
        .refractive_index(wavelength)
        .map_err(|e| e.to_string())?;
    let sine = na.map_or(1.0, |na| (na / n).min(1.0));
    let cap = 1.0 - (1.0 - sine * sine).max(0.0).sqrt();
    let mut launches = Vec::new();
    for place in &layer.places {
        let out = towards_objective(built, place.point, z);
        let watts = place.rate * watts_per_excitation * share;
        for (u, v, part) in disk_samples(rings) {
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
            if let Some(ray) =
                Ray::new(place.point, direction, wavelength, watts * part * cap / 2.0)
            {
                launches.push(Launch {
                    ray,
                    medium,
                    band: Some(band),
                    polarization: None,
                    shares: None,
                });
            }
        }
    }
    Ok(launches)
}

/// The light dye `dye` gives off where `source` excites it, traced: from the middle of what
/// is excited in each layer that holds it, in the band of the emission's peak, `rings`
/// rings over the cone the objective takes in. With the scene it was traced in (the
/// design without its sources, [`prepared`]) and how it was built; `None` where the source
/// excites nothing.
fn emission_traced(
    scene: &Scene,
    source: usize,
    dye: usize,
    rings: usize,
) -> Result<
    Option<(
        Emitter,
        Vec<optobench_trace::nonsequential::RayRecord>,
        Ledger,
    )>,
    String,
> {
    if scene.sources.get(source).is_none() || scene.fluorophores.get(dye).is_none() {
        return Err("no such source or fluorophore".into());
    }
    let settings = FluorescenceSettings {
        slices: 1,
        cells: 1,
        rings,
    };
    let layers = excite(scene, source, dye, &settings)?;
    if layers.iter().all(|l| l.places.is_empty()) {
        return Ok(None);
    }
    let em = emitter(scene, dye)?;
    let Some(peak) = (0..em.count).max_by(|a, b| em.lines[*a].1.total_cmp(&em.lines[*b].1)) else {
        return Ok(None);
    };
    let quantum_yield = scene.fluorophores[dye].quantum_yield;
    let mut launches = Vec::new();
    for layer in &layers {
        launches.extend(cone_launches(
            &em.alone,
            &em.built,
            layer,
            (em.start + peak, em.lines[peak]),
            quantum_yield / em.per_watt,
            rings,
        )?);
    }
    let (records, ledger) = em.built.system.trace_launches(launches);
    Ok(Some((em, records, ledger)))
}

/// A few rays of the light dye `dye` gives off where `source` excites it, for drawing
/// (M24): from the middle of what is excited in each layer that holds it, in the band of
/// the emission's peak, `rings` rings over the cone the objective takes in. Traced through
/// the scene; empty where the source excites nothing.
pub fn emission_paths(
    scene: &Scene,
    source: usize,
    dye: usize,
    rings: usize,
) -> Result<Vec<optobench_trace::nonsequential::RayRecord>, String> {
    Ok(emission_traced(scene, source, dye, rings)?
        .map(|(_, records, _)| records)
        .unwrap_or_default())
}

/// A dye's light traced ([`dye_light`]).
pub struct DyeLight {
    /// The id of the source exciting it.
    pub source: String,
    /// The scene it is traced in: the design with the dye's light as its one source, which
    /// has the dye's id.
    pub scene: Scene,
    /// That scene built.
    pub built: Built,
    /// The trace, collected like one of the sources (`Scene::results`).
    pub traced: SceneTrace,
}

/// The light of dye `dye` (its id) where `source` (its id) excites it, or the first source
/// in the scene's order that excites it, as the detectors take it in: the same light
/// [`emission_paths`] draws, with `rings` rings. Its main paths are the `direct_*` results,
/// so the terms on a detector can be measured on it.
pub fn dye_light(
    scene: &Scene,
    dye: &str,
    source: Option<&str>,
    rings: usize,
) -> Result<DyeLight, String> {
    let d = scene
        .fluorophores
        .iter()
        .position(|f| f.id == dye)
        .ok_or_else(|| format!("no fluorophore `{dye}`"))?;
    let sources: Vec<usize> = match source {
        Some(id) => vec![
            scene
                .sources
                .iter()
                .position(|s| s.id == id)
                .ok_or_else(|| format!("no source `{id}` (or it is off)"))?,
        ],
        None => (0..scene.sources.len()).collect(),
    };
    for k in sources {
        if let Some((em, records, ledger)) = emission_traced(scene, k, d, rings)? {
            let traced = em.alone.results(&em.built, records, ledger);
            return Ok(DyeLight {
                source: scene.sources[k].id.clone(),
                scene: em.alone,
                built: em.built,
                traced,
            });
        }
    }
    Err(match source {
        Some(id) => format!("source `{id}` excites none of dye `{dye}`"),
        None => format!("no source that is on excites dye `{dye}`"),
    })
}

/// The fluorescence of fluorophore `dye` (index into the scene's) excited by `source`.
pub fn fluorescence(
    scene: &Scene,
    source: usize,
    dye: usize,
    settings: &FluorescenceSettings,
) -> Result<Fluorescence, String> {
    let src = scene.sources.get(source).ok_or("no such source")?;
    let fluorophore = scene.fluorophores.get(dye).ok_or("no such fluorophore")?;
    let layers = excite(scene, source, dye, settings)?;
    let rate: f64 = layers.iter().map(|l| l.rate).sum();
    let (crossing, outside): (f64, f64) = layers
        .iter()
        .fold((0.0, 0.0), |s, l| (s.0 + l.total, s.1 + l.outside));
    let mut out = Fluorescence {
        source: src.id.clone(),
        fluorophore: fluorophore.id.clone(),
        excited: rate,
        outside: if crossing > 0.0 {
            outside / crossing
        } else {
            0.0
        },
        emitted: Amount::default(),
        launched: Amount::default(),
        collected: Amount::default(),
        detectors: scene
            .detectors
            .iter()
            .filter(|d| !d.returning && !d.passive)
            .map(|d| Reaching {
                detector: d.id.clone(),
                light: Light::default(),
                arriving: Amount::default(),
                counted: d.quantum_efficiency.as_ref().map(|_| Amount::default()),
                outside_response: Amount::default(),
            })
            .collect(),
    };
    let photons = rate * fluorophore.quantum_yield;
    if photons <= 0.0 {
        return Ok(out);
    }
    let Emitter {
        alone,
        built,
        start,
        count,
        lines,
        per_watt,
    } = emitter(scene, dye)?;
    let bands = built.system.bands();
    out.emitted = Amount {
        watts: photons / per_watt,
        photons,
    };
    let na = objective_na(&built);
    let mut launches = Vec::new();
    for layer in &layers {
        for (k, line) in lines.iter().enumerate().take(count) {
            launches.extend(cone_launches(
                &alone,
                &built,
                layer,
                (start + k, *line),
                fluorophore.quantum_yield / per_watt,
                settings.rings,
            )?);
        }
    }
    let (records, ledger) = built.system.trace_launches(launches);
    let photons_of = |band: usize, shares: &[f64], watts: f64| -> Amount {
        Amount {
            watts,
            photons: watts
                * bands[band]
                    .wavelengths
                    .iter()
                    .zip(shares)
                    .map(|(w, s)| s / photon_energy(*w))
                    .sum::<f64>(),
        }
    };
    let add = |to: &mut Amount, more: Amount| {
        to.watts += more.watts;
        to.photons += more.photons;
    };
    for record in &records {
        let Some(band) = record.band else { continue };
        if !record.child {
            add(
                &mut out.launched,
                photons_of(band, &bands[band].shares, record.launched.power),
            );
        }
        for k in 1..record.faces.len() {
            let f = record.faces[k];
            let through = record.faces[k - 1] == f
                && matches!(built.system.faces[f].role, Role::ObjectiveFront { .. });
            if through && record.generation == 0 {
                // Before any filter the band's own shares.
                add(
                    &mut out.collected,
                    photons_of(band, &bands[band].shares, record.powers[k]),
                );
            }
        }
    }
    if na.is_none() {
        out.collected = out.launched;
    }
    debug_assert!(ledger.imbalance().abs() <= 1e-6 * ledger.launched.max(f64::MIN_POSITIVE));
    for (index, detector) in alone.detectors.iter().enumerate() {
        let Some(reaching) = out.detectors.iter_mut().find(|r| r.detector == detector.id) else {
            continue;
        };
        reaching.light = light(
            bands,
            records
                .iter()
                .filter(|r| matches!(r.end, End::Detected { detector, .. } if detector == index))
                .map(|r| (r.band, r.ray.wavelength, r.shares.as_slice(), r.ray.power)),
        );
        reaching.arriving = crate::light::summary(&reaching.light).amount;
        if let Some(q) = &detector.quantum_efficiency {
            let (counts, left) = counted(&reaching.light, &q.curve);
            reaching.counted = Some(counts);
            reaching.outside_response = left;
        }
    }
    Ok(out)
}

/// The signal to noise ratio of counts per second over `exposure` s, shot noise alone:
/// S t / √((S + B) t).
pub fn signal_to_noise(signal: f64, background: f64, exposure: f64) -> f64 {
    let total = (signal + background) * exposure;
    if total > 0.0 {
        signal * exposure / total.sqrt()
    } else {
        0.0
    }
}

/// Every dye's light on every detector, with the excitation light that leaks there.
#[derive(Debug, Clone, PartialEq)]
pub struct Signals {
    /// Per source and fluorophore with a cross-section and a concentration.
    pub fluorescence: Vec<Fluorescence>,
    /// Per source its leaks.
    pub leaks: Vec<crate::leak::Leak>,
    /// Per detector.
    pub detectors: Vec<DetectorSignals>,
}

/// What one detector counts per second: photons times its quantum efficiency, or photons
/// arriving where it has none.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectorSignals {
    /// Its id.
    pub detector: String,
    /// Whether it has a quantum efficiency.
    pub counted: bool,
    /// Per fluorophore (its id), over every source.
    pub dyes: Vec<(String, f64)>,
    /// Excitation light, over every source: on main paths, reflected and scattered back.
    pub leak: f64,
}

/// What a detector counts of light (photons per second).
pub(crate) fn counts(scene: &Scene, detector: &str, light: &Light) -> f64 {
    let q = scene
        .detectors
        .iter()
        .find(|d| d.id == detector)
        .and_then(|d| d.quantum_efficiency.as_ref());
    match q {
        Some(q) => counted(light, &q.curve).0.photons,
        None => crate::light::summary(light).amount.photons,
    }
}

/// The signals of `sources` (indices into the scene's), each traced alone and added up.
pub fn signals(
    scene: &Scene,
    sources: &[usize],
    settings: &FluorescenceSettings,
    leak_settings: &crate::leak::LeakSettings,
) -> Result<Signals, String> {
    let mut all = Vec::new();
    let mut leaks = Vec::new();
    for &source in sources {
        for (dye, fluorophore) in scene.fluorophores.iter().enumerate() {
            if fluorophore.one_photon.is_some() && !fluorophore.concentrations.is_empty() {
                all.push(fluorescence(scene, source, dye, settings)?);
            }
        }
        // A detector at the focus must not stop the light on its way.
        let open = prepared(scene, &(0..scene.sources.len()).collect::<Vec<_>>());
        leaks.push(crate::leak::leak(&open, source, leak_settings)?);
    }
    let detectors = scene
        .detectors
        .iter()
        .filter(|d| !d.returning && !d.passive)
        .map(|d| {
            let mut dyes: Vec<(String, f64)> = Vec::new();
            for f in &all {
                let got = f
                    .detectors
                    .iter()
                    .filter(|r| r.detector == d.id)
                    .map(|r| r.counted.unwrap_or(r.arriving).photons)
                    .sum::<f64>();
                match dyes.iter_mut().find(|x| x.0 == f.fluorophore) {
                    Some(x) => x.1 += got,
                    None => dyes.push((f.fluorophore.clone(), got)),
                }
            }
            let leak = leaks
                .iter()
                .flat_map(|l| &l.detectors)
                .filter(|x| x.detector == d.id)
                .flat_map(|x| [&x.direct.light, &x.reflected.light, &x.scattered.light])
                .map(|light| counts(scene, &d.id, light))
                .sum();
            DetectorSignals {
                detector: d.id.clone(),
                counted: d.quantum_efficiency.is_some(),
                dyes,
                leak,
            }
        })
        .collect();
    Ok(Signals {
        fluorescence: all,
        leaks,
        detectors,
    })
}

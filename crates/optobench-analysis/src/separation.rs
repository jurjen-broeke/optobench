//! Independent light paths (M21g): what each path's light does in the sample, to the
//! actuators, to the dyes and on the detectors, so that paths can be told apart; and which
//! filters keep them apart best.
//!
//! **Received light.** A path's light is measured where it crosses planes through the
//! sample. The spot is the radius that holds 86.5 % of the power (1 − e⁻², a Gaussian's
//! 1/e² radius) about its centre, and the irradiance that power over its area, the mean over
//! the spot of an evenly filled one. Rays focus to a point where light does not: the radius is
//! no smaller than 0.61 λ / NA, the Airy disc's (E. Hecht, Optics, ch. 10), NA the steepest
//! ray's there. There is no threshold and no judgement of what is enough.
//!
//! **Actuators.** The share of a path's light an actuator takes up, ∫ E a dλ / ∫ E dλ with
//! its relative action a, compares paths only. Wavelengths outside the action's table count
//! as 0 and are reported.
//!
//! Every path is traced alone; light adds up, so paths together are their sums.

use std::sync::Arc;

use optobench_math::Vec3;
use optobench_scene::spectrum::{Light, light};
use optobench_scene::{ElementKind, Purpose, Scene};
use optobench_trace::coating::Coating;
use optobench_trace::nonsequential::{Monitor, Passage, RayRecord};

use crate::fluorescence::{FluorescenceSettings, Signals, prepared, signals};
use crate::leak::LeakSettings;
use crate::light::{Summary, samples, summary};

/// The share of the power within a spot's radius, 1 − e⁻².
pub const SPOT_SHARE: f64 = 0.864_664_716_763_387_3;

/// A path's light at a depth in the sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    /// Depth from the sample's first face (mm).
    pub depth: f64,
    /// The light going in.
    pub light: Light,
    /// Summed up.
    pub summary: Summary,
    /// The radius that holds [`SPOT_SHARE`] of the power, by the rays (mm).
    pub ray_radius: f64,
    /// 0.61 λ / NA there (mm); `None` for parallel light.
    pub diffraction_radius: Option<f64>,
    /// The share over the larger radius's area (W/mm²).
    pub irradiance: f64,
}

/// What an actuator takes up of a path's light.
#[derive(Debug, Clone, PartialEq)]
pub struct Uptake {
    /// The actuator's id.
    pub actuator: String,
    /// ∫ E a / ∫ E.
    pub share: f64,
    /// Times the power entering the sample (W).
    pub power: f64,
    /// The share of the light at wavelengths the action does not cover.
    pub outside: f64,
}

/// What a path does to a fluorophore.
#[derive(Debug, Clone, PartialEq)]
pub struct DyeLight {
    /// The fluorophore's id.
    pub fluorophore: String,
    /// Excitations per second, in every layer that holds it.
    pub excited: f64,
    /// Per detector (id): photons per second counted (arriving, without a quantum
    /// efficiency).
    pub on_detectors: Vec<(String, f64)>,
}

/// One light path.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    /// Its id.
    pub id: String,
    /// What it is for.
    pub purpose: Purpose,
    /// The sample its light is measured in; `None` without one.
    pub sample: Option<String>,
    /// The light through the sample, by depth.
    pub received: Vec<Received>,
    /// Per actuator.
    pub uptake: Vec<Uptake>,
    /// Per fluorophore.
    pub dyes: Vec<DyeLight>,
    /// Per detector (id): the path's own light on it, photons per second counted.
    pub leak: Vec<(String, f64)>,
}

/// Light in the sample that goes deeper (along the sample's +z), at each depth.
fn received(
    scene: &Scene,
    sources: &[usize],
    element: usize,
    depths: &[f64],
) -> Result<Vec<Received>, String> {
    let alone = prepared(scene, sources);
    let ElementKind::Sample { diameter, .. } = &alone.elements[element].kind else {
        return Err("not a sample".into());
    };
    let mut built = alone.build().map_err(|e| e.to_string())?;
    let frame = alone.elements[element].frame;
    built.monitors.clear();
    built.system.monitors = depths
        .iter()
        .map(|z| Monitor {
            placement: frame.transform()
                * optobench_math::Transform::from_translation(Vec3::new(0.0, 0.0, *z)),
            half_width: diameter / 2.0,
            half_height: diameter / 2.0,
        })
        .collect();
    let (records, _) = built.system.trace_launches(alone.launches(&built));
    depths
        .iter()
        .enumerate()
        .map(|(index, depth)| {
            let here: Vec<(&RayRecord, &Passage)> = records
                .iter()
                .flat_map(|r| {
                    r.passages
                        .iter()
                        .filter(move |p| p.monitor == index && p.along)
                        .map(move |p| (r, p))
                })
                .collect();
            let light = light(
                built.system.bands(),
                here.iter()
                    .map(|(r, p)| (r.band, r.ray.wavelength, p.shares.as_slice(), p.power)),
            );
            let summed = summary(&light);
            let total: f64 = here.iter().map(|(_, p)| p.power).sum();
            let centre = here.iter().fold((0.0, 0.0), |c, (_, p)| {
                (
                    c.0 + p.point.0 * p.power / total.max(f64::MIN_POSITIVE),
                    c.1 + p.point.1 * p.power / total.max(f64::MIN_POSITIVE),
                )
            });
            let mut by_radius: Vec<(f64, f64)> = here
                .iter()
                .map(|(_, p)| {
                    let r = (p.point.0 - centre.0).hypot(p.point.1 - centre.1);
                    (r, p.power)
                })
                .collect();
            by_radius.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Where the running sum, each ring's power taken as spread over its annulus,
            // reaches the share: linear in r² between rays.
            let (mut sum, mut last, mut ray_radius) = (0.0, 0.0, 0.0);
            for (r, power) in by_radius {
                let next = sum + power;
                if next >= SPOT_SHARE * total {
                    let part = if power > 0.0 {
                        (SPOT_SHARE * total - sum) / power
                    } else {
                        1.0
                    };
                    ray_radius = (last * last + part * (r * r - last * last)).max(0.0).sqrt();
                    break;
                }
                sum = next;
                last = r;
            }
            // The steepest ray's n sin θ about the sample's axis.
            let mut na: f64 = 0.0;
            for (r, p) in &here {
                let n = built.system.media[p.medium]
                    .material()
                    .refractive_index(r.ray.wavelength)
                    .map_err(|e| e.to_string())?;
                let d = frame.to_local_vector(p.direction);
                na = na.max(n * d.x.hypot(d.y));
            }
            let diffraction_radius = summed
                .mean
                .filter(|_| na > 1e-6)
                .map(|w| 0.61 * w * 1e-3 / na);
            let radius = ray_radius.max(diffraction_radius.unwrap_or(0.0));
            Ok(Received {
                depth: *depth,
                light,
                summary: summed,
                ray_radius,
                diffraction_radius,
                irradiance: if radius > 0.0 {
                    SPOT_SHARE * total / (core::f64::consts::PI * radius * radius)
                } else {
                    0.0
                },
            })
        })
        .collect()
}

/// What an actuator takes up of some light.
fn uptake(light: &Light, actuator: &optobench_scene::Actuator) -> Uptake {
    let (mut total, mut taken, mut outside) = (0.0, 0.0, 0.0);
    for (wavelength, watts) in samples(light) {
        total += watts;
        match actuator.action.at(wavelength) {
            Ok(a) => taken += watts * a,
            Err(_) => outside += watts,
        }
    }
    let share = |x: f64| if total > 0.0 { x / total } else { 0.0 };
    Uptake {
        actuator: actuator.id.clone(),
        share: share(taken),
        power: taken,
        outside: share(outside),
    }
}

/// How `separation` looks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeparationSettings {
    /// Where the light is measured, from the sample's first face (mm); empty: at the faces
    /// of its layers and halfway through each.
    pub depths: Vec<f64>,
    /// The sample (id); `None`: the first.
    pub sample: Option<String>,
    /// Fluorescence.
    pub fluorescence: FluorescenceSettings,
    /// Leaks.
    pub leak: LeakSettings,
}

/// The sources of a light path (indices into the scene's).
fn sources_of(scene: &Scene, path: &optobench_scene::LightPath) -> Vec<usize> {
    path.sources
        .iter()
        .filter_map(|id| scene.sources.iter().position(|s| s.id == *id))
        .collect()
}

/// The light paths of a scene, each alone.
pub fn separation(scene: &Scene, settings: &SeparationSettings) -> Result<Vec<Path>, String> {
    if scene.light_paths.is_empty() {
        return Err("the design has no [[light_path]]".into());
    }
    let sample = match &settings.sample {
        Some(id) => Some(
            scene
                .elements
                .iter()
                .position(|e| e.id == *id && matches!(e.kind, ElementKind::Sample { .. }))
                .ok_or_else(|| format!("no sample `{id}`"))?,
        ),
        None => scene
            .elements
            .iter()
            .position(|e| matches!(e.kind, ElementKind::Sample { .. })),
    };
    let depths = match (sample, settings.depths.is_empty()) {
        (Some(element), true) => {
            let ElementKind::Sample { layers, .. } = &scene.elements[element].kind else {
                return Err("not a sample".into());
            };
            let mut depths = vec![0.0];
            let mut z = 0.0;
            for (thickness, _) in layers {
                depths.push(z + thickness / 2.0);
                z += thickness;
                depths.push(z);
            }
            depths
        }
        _ => settings.depths.clone(),
    };
    scene
        .light_paths
        .iter()
        .map(|path| {
            let sources = sources_of(scene, path);
            let received = match sample {
                Some(element) => received(scene, &sources, element, &depths)?,
                None => Vec::new(),
            };
            // What enters the sample, at its first face.
            let entering = match sample {
                Some(element) => self::received(scene, &sources, element, &[0.0])?
                    .into_iter()
                    .next()
                    .map(|r| r.light)
                    .unwrap_or_default(),
                None => Light::default(),
            };
            let s: Signals = signals(scene, &sources, &settings.fluorescence, &settings.leak)?;
            let mut dyes: Vec<DyeLight> = Vec::new();
            for f in &s.fluorescence {
                match dyes.iter_mut().find(|d| d.fluorophore == f.fluorophore) {
                    Some(d) => d.excited += f.excited,
                    None => dyes.push(DyeLight {
                        fluorophore: f.fluorophore.clone(),
                        excited: f.excited,
                        on_detectors: Vec::new(),
                    }),
                }
            }
            for dye in &mut dyes {
                dye.on_detectors = s
                    .detectors
                    .iter()
                    .filter_map(|d| {
                        d.dyes
                            .iter()
                            .find(|x| x.0 == dye.fluorophore)
                            .map(|x| (d.detector.clone(), x.1))
                    })
                    .collect();
            }
            Ok(Path {
                id: path.id.clone(),
                purpose: path.purpose,
                sample: sample.map(|k| scene.elements[k].id.clone()),
                received,
                uptake: scene
                    .actuators
                    .iter()
                    .map(|a| uptake(&entering, a))
                    .collect(),
                dyes,
                leak: s
                    .detectors
                    .iter()
                    .map(|d| (d.detector.clone(), d.leak))
                    .collect(),
            })
        })
        .collect()
}

/// A number `combinations` ranks or limits by, over the light paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quantity {
    /// A dye's counts per second on a detector, of the imaging paths that image there.
    Signal {
        /// The fluorophore.
        fluorophore: String,
        /// The detector.
        detector: String,
    },
    /// Excitation light on a detector (counts per second), of every path.
    Leak {
        /// The detector.
        detector: String,
    },
    /// The other dyes' counts per second on a detector, of every path, and what the
    /// stimulation paths make the dye itself emit.
    Crosstalk {
        /// The dye that is wanted there.
        fluorophore: String,
        /// The detector.
        detector: String,
    },
    /// The power an actuator takes up of a path (W).
    Uptake {
        /// The actuator.
        actuator: String,
        /// The path.
        path: String,
    },
    /// The signal to noise ratio of a dye on a detector in one second, the leak and the
    /// crosstalk its background.
    SignalToNoise {
        /// The fluorophore.
        fluorophore: String,
        /// The detector.
        detector: String,
    },
}

/// Whether a path images on a detector.
fn images_on(scene: &Scene, path: &Path, detector: &str) -> bool {
    path.purpose == Purpose::Image
        && scene.light_paths.iter().any(|p| {
            p.id == path.id && (p.detectors.is_empty() || p.detectors.iter().any(|d| d == detector))
        })
}

/// A quantity over the paths of a design.
pub fn value(scene: &Scene, paths: &[Path], quantity: &Quantity) -> Result<f64, String> {
    let known = |detector: &str| {
        scene
            .detectors
            .iter()
            .any(|d| d.id == detector && !d.passive && !d.returning)
            .then_some(())
            .ok_or_else(|| format!("no detector `{detector}` that stops light"))
    };
    let dye = |fluorophore: &str| {
        scene
            .fluorophores
            .iter()
            .any(|f| f.id == fluorophore)
            .then_some(())
            .ok_or_else(|| format!("no fluorophore `{fluorophore}`"))
    };
    let on = |path: &Path, fluorophore: &str, detector: &str| -> f64 {
        path.dyes
            .iter()
            .filter(|d| d.fluorophore == fluorophore)
            .flat_map(|d| &d.on_detectors)
            .filter(|x| x.0 == detector)
            .map(|x| x.1)
            .sum()
    };
    match quantity {
        Quantity::Signal {
            fluorophore,
            detector,
        } => {
            known(detector)?;
            dye(fluorophore)?;
            Ok(paths
                .iter()
                .filter(|p| images_on(scene, p, detector))
                .map(|p| on(p, fluorophore, detector))
                .sum())
        }
        Quantity::Leak { detector } => {
            known(detector)?;
            Ok(paths
                .iter()
                .flat_map(|p| &p.leak)
                .filter(|x| x.0 == *detector)
                .map(|x| x.1)
                .sum())
        }
        Quantity::Crosstalk {
            fluorophore,
            detector,
        } => {
            known(detector)?;
            dye(fluorophore)?;
            Ok(paths
                .iter()
                .map(|p| {
                    let others: f64 = p
                        .dyes
                        .iter()
                        .filter(|d| d.fluorophore != *fluorophore || !images_on(scene, p, detector))
                        .map(|d| on(p, &d.fluorophore, detector))
                        .sum();
                    others
                })
                .sum())
        }
        Quantity::Uptake { actuator, path } => {
            let path = paths
                .iter()
                .find(|p| p.id == *path)
                .ok_or_else(|| format!("no light path `{path}`"))?;
            path.uptake
                .iter()
                .find(|u| u.actuator == *actuator)
                .map(|u| u.power)
                .ok_or_else(|| format!("no actuator `{actuator}`"))
        }
        Quantity::SignalToNoise {
            fluorophore,
            detector,
        } => {
            let of = |q: Quantity| value(scene, paths, &q);
            let signal = of(Quantity::Signal {
                fluorophore: fluorophore.clone(),
                detector: detector.clone(),
            })?;
            let leak = of(Quantity::Leak {
                detector: detector.clone(),
            })?;
            let crosstalk = of(Quantity::Crosstalk {
                fluorophore: fluorophore.clone(),
                detector: detector.clone(),
            })?;
            Ok(crate::fluorescence::signal_to_noise(
                signal,
                leak + crosstalk,
                1.0,
            ))
        }
    }
}

/// A slot: an element whose coating is to be chosen, and what it may be.
#[derive(Debug, Clone)]
pub struct Slot {
    /// The element (a filter or beamsplitter; a cube's is `<cube>_exciter` and so on).
    pub element: String,
    /// Candidates by name.
    pub candidates: Vec<(String, Arc<optobench_trace::coating::CoatingCurve>)>,
}

/// What to rank by: a quantity, and whether more of it is better.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    /// The quantity.
    pub quantity: Quantity,
    /// More is better.
    pub most: bool,
}

/// A limit a combination must keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// The quantity.
    pub quantity: Quantity,
    /// At least this, if given.
    pub least: Option<f64>,
    /// At most this, if given.
    pub most: Option<f64>,
}

/// One combination.
#[derive(Debug, Clone, PartialEq)]
pub struct Combination {
    /// Per slot the candidate's name.
    pub choice: Vec<String>,
    /// The goal's value.
    pub goal: f64,
    /// Per limit its quantity's value.
    pub limits: Vec<f64>,
    /// Whether it keeps them all.
    pub kept: bool,
}

/// How many combinations slots have.
pub fn count(slots: &[Slot]) -> usize {
    slots
        .iter()
        .fold(1usize, |n, s| n.saturating_mul(s.candidates.len()))
}

/// Every combination of the slots' candidates, those that keep the limits first, best goal
/// first. Every combination is traced for itself.
pub fn combinations(
    scene: &Scene,
    slots: &[Slot],
    goal: &Goal,
    limits: &[Limit],
    settings: &SeparationSettings,
) -> Result<Vec<Combination>, String> {
    let mut at = Vec::with_capacity(slots.len());
    for slot in slots {
        let index = scene
            .elements
            .iter()
            .position(|e| e.id == slot.element)
            .ok_or_else(|| format!("no element `{}`", slot.element))?;
        if !matches!(scene.elements[index].kind, ElementKind::Plate { .. }) {
            return Err(format!("`{}` is no filter or beamsplitter", slot.element));
        }
        if slot.candidates.is_empty() {
            return Err(format!("no candidates for `{}`", slot.element));
        }
        at.push(index);
    }
    let mut out = Vec::new();
    for n in 0..count(slots) {
        let mut candidate = scene.clone();
        let mut choice = Vec::with_capacity(slots.len());
        let mut rest = n;
        for (slot, &index) in slots.iter().zip(&at) {
            let (name, curve) = &slot.candidates[rest % slot.candidates.len()];
            rest /= slot.candidates.len();
            if let ElementKind::Plate { coatings, .. } = &mut candidate.elements[index].kind {
                // A curve is the whole part's.
                *coatings = [Coating::Curve(curve.clone()), Coating::Ideal];
            }
            choice.push(name.clone());
        }
        let paths = separation(&candidate, settings)?;
        let reached = value(&candidate, &paths, &goal.quantity)?;
        let values = limits
            .iter()
            .map(|l| value(&candidate, &paths, &l.quantity))
            .collect::<Result<Vec<_>, _>>()?;
        let kept = limits.iter().zip(&values).all(|(l, v)| {
            l.least.is_none_or(|least| *v >= least) && l.most.is_none_or(|most| *v <= most)
        });
        out.push(Combination {
            choice,
            goal: reached,
            limits: values,
            kept,
        });
    }
    out.sort_by(|a, b| {
        let better = if goal.most {
            b.goal.total_cmp(&a.goal)
        } else {
            a.goal.total_cmp(&b.goal)
        };
        b.kept.cmp(&a.kept).then(better)
    });
    Ok(out)
}

//! Excitation light on the detectors (M21e): per source what reaches each detector by
//! reflection and by the sample's diffuse scattering, which filters held it back by how
//! much, and how much more is needed.
//!
//! Each source is traced alone, following reflections down to a cutoff of its own
//! ([`CUTOFF`] of the launched power). A sample with a diffuse reflectance scatters in a
//! second trace: the light entering its layer is launched again from where it entered, into
//! the medium above, spread as from a Lambertian surface (radiance the same in every
//! direction). With an ideal objective in front only the cone it takes in is launched,
//! sin θ ≤ NA / n, which holds (NA / n)² of it; the rest is reported, not followed. Light the
//! scattered light scatters again is not followed.
//!
//! Blocking is optical density, −log₁₀ of the share that goes on. Along one path the
//! densities of the filters add up; over paths they are averaged, weighted by the power each
//! path brings. A path that rests on a curve's floor brings at most what is given: its share
//! of the power is reported and the OD is a lower bound.

use optobench_math::Vec3;
use optobench_scene::spectrum::Light;
use optobench_scene::{Built, ElementKind, Scene, disk_samples, spectrum};
use optobench_trace::Ray;
use optobench_trace::nonsequential::{Act, End, Launch, Monitor, RayRecord, Role};

use crate::emission::owner_id;
use crate::light::{Summary, summary};

/// Reflections followed, as a share of the launched power.
pub const CUTOFF: f64 = 1e-12;

/// How to look for leaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeakSettings {
    /// Reflections below this share of the launched power are not followed.
    pub cutoff: f64,
    /// Rings of directions for the light a sample scatters back, per place.
    pub rings: usize,
}

impl Default for LeakSettings {
    fn default() -> Self {
        Self {
            cutoff: CUTOFF,
            rings: 3,
        }
    }
}

/// How much one element held back.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocking {
    /// Its id.
    pub id: String,
    /// Whether the light is what it reflected; else what it passed.
    pub reflected: bool,
    /// Mean optical density, weighted by the power of the paths.
    pub density: f64,
}

/// Light of one kind on a detector.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    /// The light.
    pub light: Light,
    /// Summed up.
    pub summary: Summary,
    /// OD from the launched power to this; `None` without light.
    pub density: Option<f64>,
    /// The share of it that rests on a curve's floor, so that it is at most this.
    pub floored: f64,
    /// What held it back, in the order of the elements' first act.
    pub blocking: Vec<Blocking>,
}

/// What reaches one detector.
#[derive(Debug, Clone, PartialEq)]
pub struct AtDetector {
    /// Its id.
    pub detector: String,
    /// On main paths: aimed at it, not a leak.
    pub direct: Way,
    /// By reflections.
    pub reflected: Way,
    /// Scattered back by the sample.
    pub scattered: Way,
}

/// What one source scatters in a sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Scattering {
    /// The sample's id.
    pub sample: String,
    /// The layer, counted from 1.
    pub layer: usize,
    /// Where its reflectance comes from.
    pub source: String,
    /// The light entering the layer (W).
    pub entering: f64,
    /// What comes back out of it, in every direction (W).
    pub back: f64,
    /// Of that, what is followed (the objective's cone, if there is one).
    pub followed: f64,
    /// Light at wavelengths the reflectance does not cover: not scattered (W).
    pub outside: f64,
}

/// One source's leaks.
#[derive(Debug, Clone, PartialEq)]
pub struct Leak {
    /// The source's id.
    pub source: String,
    /// The power it launches (W).
    pub launched: f64,
    /// Per detector, in scene order (returning and passive ones are left out).
    pub detectors: Vec<AtDetector>,
    /// Per sample that scatters back.
    pub scattering: Vec<Scattering>,
    /// Rays traced.
    pub rays: usize,
    /// Reflections not followed, below the cutoff (W), both traces.
    pub below_cutoff: f64,
    /// Light outside the curves it met (W), both traces.
    pub outside_curves: f64,
}

/// The optical density still needed for a signal `ratio` times the leak, `signal` and `leak`
/// in the same unit: log₁₀ (ratio · leak / signal), 0 where there is enough.
pub fn needed(leak: f64, signal: f64, ratio: f64) -> f64 {
    if leak > 0.0 && signal > 0.0 && ratio > 0.0 {
        (ratio * leak / signal).log10().max(0.0)
    } else {
        0.0
    }
}

/// Records' light on a detector, as one way.
fn way<'a>(
    scene: &Scene,
    built: &Built,
    records: impl Iterator<Item = &'a RayRecord>,
    before: &dyn Fn(&RayRecord) -> Vec<Act>,
    launched: f64,
) -> Way {
    let records: Vec<&RayRecord> = records.collect();
    let light = spectrum::light(
        built.system.bands(),
        records
            .iter()
            .map(|r| (r.band, r.ray.wavelength, r.shares.as_slice(), r.ray.power)),
    );
    let total: f64 = records.iter().map(|r| r.ray.power).sum();
    let mut floored = 0.0;
    let mut blocking: Vec<Blocking> = Vec::new();
    for r in records.iter().filter(|r| r.ray.power > 0.0) {
        let share = if r.band.is_some() {
            r.shares
                .iter()
                .zip(&r.floored)
                .filter(|(_, f)| **f)
                .map(|(s, _)| s)
                .sum()
        } else {
            f64::from(u8::from(r.floored.first() == Some(&true)))
        };
        floored += r.ray.power * share;
        for act in before(r).iter().chain(&r.acts) {
            let id = owner_id(scene, built.owners[built.system.faces[act.face].owner]);
            let density = -act.factor.log10() * r.ray.power / total;
            match blocking
                .iter_mut()
                .find(|b| b.id == id && b.reflected == act.reflected)
            {
                Some(b) => b.density += density,
                None => blocking.push(Blocking {
                    id: id.to_owned(),
                    reflected: act.reflected,
                    density,
                }),
            }
        }
    }
    Way {
        summary: summary(&light),
        light,
        density: (total > 0.0).then(|| -(total / launched).log10()),
        floored: if total > 0.0 { floored / total } else { 0.0 },
        blocking,
    }
}

/// The leaks of source `source` (index into the scene's sources).
pub fn leak(scene: &Scene, source: usize, settings: &LeakSettings) -> Result<Leak, String> {
    let src = scene.sources.get(source).ok_or("no such source")?;
    if !(settings.cutoff > 0.0 && settings.cutoff < 1.0) {
        return Err("the cutoff lies between 0 and 1".into());
    }
    let mut alone = scene.clone();
    alone.sources = vec![src.clone()];
    alone.split_cutoff = Some(settings.cutoff);
    // Passive detectors are not needed, and would only cost time.
    let mut built = alone.build().map_err(|e| e.to_string())?;
    built.system.monitors.clear();
    built.monitors.clear();
    // A monitor on the first face of every layer that scatters back.
    let mut scatterers = Vec::new();
    for element in &alone.elements {
        if let ElementKind::Sample {
            layers,
            diameter,
            diffuse: Some(diffuse),
            ..
        } = &element.kind
        {
            let depth: f64 = layers[..diffuse.layer - 1].iter().map(|l| l.0).sum();
            let placement = element.frame.transform()
                * optobench_math::Transform::from_translation(Vec3::new(0.0, 0.0, depth));
            built.system.monitors.push(Monitor {
                placement,
                half_width: diameter / 2.0,
                half_height: diameter / 2.0,
            });
            scatterers.push((element, diffuse, placement));
        }
    }
    let (first, ledger) = built.system.trace_launches(alone.launches(&built));
    let launched = ledger.launched;

    // What the samples scatter back.
    let mut scattering = Vec::new();
    let mut launches: Vec<Launch> = Vec::new();
    // Per second launch the acts and floors of the light that made it.
    let mut made_by: Vec<(Vec<Act>, Vec<bool>)> = Vec::new();
    for (monitor, (element, diffuse, placement)) in scatterers.iter().enumerate() {
        let normal = placement.apply_vector(Vec3::Z);
        let [x, y, _] = element.frame.axes();
        let mut account = Scattering {
            sample: element.id.clone(),
            layer: diffuse.layer,
            source: diffuse.source.clone(),
            entering: 0.0,
            back: 0.0,
            followed: 0.0,
            outside: 0.0,
        };
        for record in &first {
            for passage in record
                .passages
                .iter()
                .filter(|p| p.monitor == monitor && p.along)
            {
                account.entering += passage.power;
                // The reflectance acts on each node.
                let (power, shares) = match record.band {
                    None => match diffuse.reflectance.at(record.ray.wavelength) {
                        Ok(r) => (passage.power * r, None),
                        Err(_) => {
                            account.outside += passage.power;
                            continue;
                        }
                    },
                    Some(b) => {
                        let mut left: Vec<f64> = Vec::with_capacity(passage.shares.len());
                        for (w, share) in built.system.bands()[b]
                            .wavelengths
                            .iter()
                            .zip(&passage.shares)
                        {
                            left.push(match diffuse.reflectance.at(*w) {
                                Ok(r) => share * r,
                                Err(_) => {
                                    account.outside += passage.power * share;
                                    0.0
                                }
                            });
                        }
                        let sum: f64 = left.iter().sum();
                        if sum <= 0.0 {
                            continue;
                        }
                        for s in &mut left {
                            *s /= sum;
                        }
                        (passage.power * sum, Some(left))
                    }
                };
                if power <= 0.0 {
                    continue;
                }
                account.back += power;
                // The medium above the layer's face, where the light was before it crossed.
                let n = built.system.media[passage.medium]
                    .material()
                    .refractive_index(record.ray.wavelength)
                    .map_err(|e| e.to_string())?;
                let reach = objective_na(&built).map_or(1.0, |na| (na / n).min(1.0));
                account.followed += power * reach * reach;
                let place = placement.apply_point(Vec3::new(passage.point.0, passage.point.1, 0.0));
                // Equal areas of the disc of direction sines are equal shares of a
                // Lambertian's power.
                for (u, v, share) in disk_samples(settings.rings) {
                    let (u, v) = (u * reach, v * reach);
                    let cos = (1.0 - u * u - v * v).max(0.0).sqrt();
                    let direction = x * u + y * v - normal * cos;
                    // A hair above the face, so it starts in the medium above.
                    let start = place - normal * 1e-6;
                    let Some(mut ray) = Ray::new(
                        start,
                        direction,
                        record.ray.wavelength,
                        power * reach * reach * share,
                    ) else {
                        continue;
                    };
                    // Its number, to find what made it.
                    ray.optical_path = made_by.len() as f64;
                    launches.push(Launch {
                        ray,
                        medium: passage.medium,
                        band: record.band,
                        polarization: None,
                        shares: shares.clone(),
                    });
                }
                made_by.push((
                    record.acts[..passage.acts].to_vec(),
                    passage.floored.clone(),
                ));
            }
        }
        scattering.push(account);
    }
    // No second scattering.
    built.system.monitors.clear();
    let (mut second, second_ledger) = built.system.trace_launches(launches);
    for record in &mut second {
        let (_, floors) = &made_by[record.origin.optical_path as usize];
        for (f, before) in record.floored.iter_mut().zip(floors) {
            *f |= before;
        }
    }

    let nothing = |_: &RayRecord| Vec::new();
    let earlier = |r: &RayRecord| made_by[r.origin.optical_path as usize].0.clone();
    let on = |index: usize| move |r: &&RayRecord| matches!(r.end, End::Detected { detector, .. } if detector == index);
    let detectors = alone
        .detectors
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.returning && !d.passive)
        .map(|(index, d)| AtDetector {
            detector: d.id.clone(),
            direct: way(
                &alone,
                &built,
                first.iter().filter(on(index)).filter(|r| r.generation == 0),
                &nothing,
                launched,
            ),
            reflected: way(
                &alone,
                &built,
                first.iter().filter(on(index)).filter(|r| r.generation > 0),
                &nothing,
                launched,
            ),
            scattered: way(
                &alone,
                &built,
                second.iter().filter(on(index)),
                &earlier,
                launched,
            ),
        })
        .collect();
    Ok(Leak {
        source: src.id.clone(),
        launched,
        detectors,
        scattering,
        rays: first.len() + second.len(),
        below_cutoff: ledger.below_cutoff + second_ledger.below_cutoff,
        outside_curves: ledger.outside_curves + second_ledger.outside_curves,
    })
}

/// The greatest NA of the ideal objectives of a system, if it has any.
fn objective_na(built: &Built) -> Option<f64> {
    built
        .system
        .faces
        .iter()
        .filter_map(|f| match &f.role {
            Role::ObjectiveFront { objective } => Some(objective.na),
            _ => None,
        })
        .fold(None, |m: Option<f64>, na| Some(m.map_or(na, |m| m.max(na))))
}

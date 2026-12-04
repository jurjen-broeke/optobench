//! Damped least squares over degrees of freedom, merit functions and tolerancing.
//!
//! Layer L4. See `docs/design.md`, section Architecture, and the M6 milestone.
//!
//! - [`lm`]: the Levenberg–Marquardt method with bounds, on any residuals.
//! - [`Term`] and [`Merit`]: what alignment means, as residuals from a traced scene:
//!   focus, centring, pointing, collimation, diameter, power, backscatter, and the
//!   fluorescence signal and the irradiance in a sample (M22c), which are maximised, and
//!   an objective's back aperture filled (M24).
//! - [`optimise`]: the free DOFs of a scene (neither locked nor coupled) that minimise a
//!   merit.

#![forbid(unsafe_code)]

pub mod lm;
pub mod tolerance;

use std::collections::BTreeMap;

use optobench_scene::{Scene, SceneTrace};

/// One thing alignment should achieve, at a detector.
#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    /// The direct light's RMS spot radius as small as possible (residual in mm).
    Focus,
    /// The direct light's centroid on `target` (detector x, y; mm).
    Centring {
        /// Where, in the detector's own frame (mm).
        target: (f64, f64),
    },
    /// The direct beam's mean direction at `target` slopes (dx/dz, dy/dz in the
    /// detector's frame; residual in mrad).
    Pointing {
        /// The wanted slopes (radians).
        target: (f64, f64),
    },
    /// The direct beam collimated: its RMS slope spread as small as possible (mrad).
    Collimation,
    /// The direct beam's diameter at `target` (mm): 2√2 times its power-weighted RMS
    /// radius, which is the edge diameter of an evenly filled disc and the 1/e² diameter
    /// of a Gaussian beam (residual in mm).
    Diameter {
        /// The wanted diameter (mm).
        target: f64,
    },
    /// As much of the launched power as possible arriving directly (residual: the
    /// fraction that does not).
    Power,
    /// As little light as possible coming back (%). On a returning detector (in the
    /// beam, facing along it; at a laser, what comes back into it): its Gaussian-weighted
    /// returned power (`DetectorResult::returned`) over the power going through it
    /// (`DetectorResult::through`), so above 100 more comes back than goes through; at a
    /// laser that is all the launched power. On any other detector (behind a part, to
    /// catch spill): the power reaching it over the launched power. The light is the
    /// ghosts of partly reflecting faces; tilting or moving them sends it past. On a
    /// returning detector its slope is zero where the returning light is centred (at
    /// normal incidence exactly), so a DOF that should tilt it away starts a little off.
    Backscatter,
    /// Every free DOF with a range near the middle of it, leaving room to adjust both
    /// ways: one residual per such DOF, (value − middle) / half the range (0 in the
    /// middle, ±1 at the ends). Measured on the DOFs, not at a detector. With a small
    /// weight it decides only where the optics leave a choice (two mirrors steering one
    /// beam, a lens and its detector refocusing alike).
    Headroom,
    /// As much fluorescence on the detector as possible (M22c): the photons per second it
    /// counts (by its quantum efficiency, where it has one) of `fluorophore`, or of every
    /// dye, from every source that is on (`optobench_analysis::fluorescence`). Residual:
    /// `per` over the signal, `per` its value where the design stands ([`prepare`]), so 1
    /// at the start and 0.5 where the signal has doubled.
    Signal {
        /// The dye, by id; every one when `None`.
        fluorophore: Option<String>,
        /// The signal it is compared with (photons/s); 0 until [`prepare`]d.
        per: f64,
    },
    /// As high an irradiance as possible where the light crosses `depth` (mm) into
    /// `sample` (M22c): the power P of the light going in across that plane over π times
    /// its power-weighted mean r² about its centroid, which is a Gaussian beam's peak
    /// irradiance (P / (π w²/2), w its 1/e² radius). From the RMS radius, so that it
    /// changes smoothly as the beam does. Residual: √(`per` / irradiance), `per` its value
    /// where the design stands ([`prepare`]): 1 at the start, falling as the RMS radius.
    /// Measured in the sample, not at a detector.
    Irradiance {
        /// The sample's id.
        sample: String,
        /// The plane's depth from the sample's first face, along its axis (mm).
        depth: f64,
        /// The irradiance it is compared with (W/mm²); 0 until [`prepare`]d.
        per: f64,
    },
    /// An objective's back aperture filled to `target` (M24): the beam's diameter in its
    /// pupil plane over the back aperture's, in % (`optobench_analysis::backfill`).
    /// Residual: fill − target, in %. Measured at the objective, not at a detector.
    Backfill {
        /// The objective's id.
        objective: String,
        /// The source whose light is measured; every source together when `None`.
        source: Option<String>,
        /// The wanted fill (%): 100 fills the aperture.
        target: f64,
    },
}

impl Term {
    /// Its name in files and reports.
    pub fn name(&self) -> &'static str {
        match self {
            Term::Focus => "focus",
            Term::Centring { .. } => "centring",
            Term::Pointing { .. } => "pointing",
            Term::Collimation => "collimation",
            Term::Diameter { .. } => "diameter",
            Term::Power => "power",
            Term::Backscatter => "backscatter",
            Term::Headroom => "headroom",
            Term::Signal { .. } => "signal",
            Term::Irradiance { .. } => "irradiance",
            Term::Backfill { .. } => "backfill",
        }
    }
}

/// A weighted term at a detector.
#[derive(Debug, Clone, PartialEq)]
pub struct Merit {
    /// What.
    pub term: Term,
    /// At which detector (id).
    pub detector: String,
    /// Its weight: residuals are multiplied by it.
    pub weight: f64,
    /// For a term on a detector (focus, centring, pointing, collimation, diameter):
    /// measured on a dye's light instead of the sources' direct light.
    pub emission: Option<Emission>,
}

/// A dye's light to measure a term on: what the dye gives off where a source excites it,
/// from the middle of what is excited, over the cone the objective takes in, at its
/// emission's peak (`optobench_analysis::fluorescence::dye_light`). Its main paths count,
/// as a source's direct light does.
#[derive(Debug, Clone, PartialEq)]
pub struct Emission {
    /// The dye's id.
    pub fluorophore: String,
    /// The source exciting it; the first in the scene's order that does when `None`.
    pub source: Option<String>,
}

/// Rings of rays over the cone the objective takes in when a term is measured on a dye's
/// light: 1 + 6 + … + 36 = 127 rays from each excited layer.
pub const EMISSION_RINGS: usize = 6;

/// The headroom residuals of `scene`'s free DOFs (neither locked nor coupled) that have a
/// range, at `values` (by name; a DOF not in it at its own value), in scene order.
pub fn headroom(scene: &Scene, values: &BTreeMap<String, f64>) -> Vec<f64> {
    scene
        .dofs
        .iter()
        .filter(|d| !d.locked && d.follows.is_none())
        .filter_map(|d| {
            let (low, high) = d.range?;
            let half = 0.5 * (high - low);
            (half > 0.0).then(|| {
                let v = values.get(&d.name).copied().unwrap_or(d.value);
                (v - 0.5 * (low + high)) / half
            })
        })
        .collect()
}

/// A beam's diameter over its power-weighted RMS radius, 2√2: for an evenly filled disc
/// of radius a the mean of r² is a²/2; for a Gaussian of 1/e² radius w it is w²/2.
pub const DIAMETER_PER_RMS_RADIUS: f64 = 2.0 * std::f64::consts::SQRT_2;

/// The value a term that is maximised measures in `scene` (traced as `traced`): the
/// signal (photons/s) or the irradiance (W/mm²); `None` for the other terms.
pub fn value(m: &Merit, scene: &Scene, traced: &SceneTrace) -> Result<Option<f64>, String> {
    match &m.term {
        Term::Signal { fluorophore, .. } => {
            signal(scene, &m.detector, fluorophore.as_deref()).map(Some)
        }
        Term::Irradiance { sample, depth, .. } => {
            irradiance(scene, traced, sample, *depth).map(|(i, _)| Some(i))
        }
        _ => Ok(None),
    }
}

/// `merit` with every `signal` and `irradiance` term compared with its value in `scene`
/// as it stands (`per`). A value of zero there is an error: there is nothing to improve on.
pub fn prepare(merit: &[Merit], scene: &Scene) -> Result<Vec<Merit>, String> {
    let wanted = merit
        .iter()
        .any(|m| matches!(m.term, Term::Signal { .. } | Term::Irradiance { .. }));
    if !wanted {
        return Ok(merit.to_vec());
    }
    let traced = scene.trace().map_err(|e| e.to_string())?;
    merit
        .iter()
        .map(|m| {
            let mut m = m.clone();
            if let Some(v) = value(&m, scene, &traced)? {
                if !(v > 0.0 && v.is_finite()) {
                    return Err(format!(
                        "the {} is {v} where the design stands: nothing to improve on",
                        m.term.name()
                    ));
                }
                match &mut m.term {
                    Term::Signal { per, .. } | Term::Irradiance { per, .. } => *per = v,
                    _ => {}
                }
            }
            Ok(m)
        })
        .collect()
}

/// The fluorescence photons per second detector `detector` counts, of `fluorophore` or of
/// every dye, from every source (M22c).
pub fn signal(scene: &Scene, detector: &str, fluorophore: Option<&str>) -> Result<f64, String> {
    if !scene.detectors.iter().any(|d| d.id == detector) {
        return Err(format!("no detector `{detector}`"));
    }
    let dyes: Vec<usize> = match fluorophore {
        Some(id) => vec![
            scene
                .fluorophores
                .iter()
                .position(|f| f.id == id)
                .ok_or_else(|| format!("no fluorophore `{id}`"))?,
        ],
        None => (0..scene.fluorophores.len()).collect(),
    };
    if dyes.is_empty() {
        return Err("no fluorophores: give the sample a dye".into());
    }
    let settings = optobench_analysis::fluorescence::FluorescenceSettings::default();
    let mut total = 0.0;
    for source in 0..scene.sources.len() {
        for &dye in &dyes {
            let f = optobench_analysis::fluorescence::fluorescence(scene, source, dye, &settings)?;
            total += f
                .detectors
                .iter()
                .filter(|r| r.detector == detector)
                .map(|r| r.counted.unwrap_or(r.arriving).photons)
                .sum::<f64>();
        }
    }
    Ok(total)
}

/// The irradiance where the light going into `sample` crosses `depth` (mm) from its first
/// face (M22c), and the RMS radius there (mm): P / (π ⟨r²⟩) over the rays that cross it
/// going in (each at the power it reaches the next face with), r about their
/// power-weighted centroid in the plane.
pub fn irradiance(
    scene: &Scene,
    traced: &SceneTrace,
    sample: &str,
    depth: f64,
) -> Result<(f64, f64), String> {
    let element = scene
        .elements
        .iter()
        .find(|e| e.id == sample && matches!(e.kind, optobench_scene::ElementKind::Sample { .. }))
        .ok_or_else(|| format!("no sample `{sample}`"))?;
    let frame = element.frame;
    let mut crossings: Vec<(f64, f64, f64)> = Vec::new();
    for r in &traced.records {
        let local: Vec<optobench_math::Vec3> =
            r.points.iter().map(|p| frame.to_local_point(*p)).collect();
        for (i, w) in local.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if a.z < depth && b.z >= depth && b.z > a.z {
                let t = (depth - a.z) / (b.z - a.z);
                let power = r.powers.get(i).copied().unwrap_or(r.ray.power);
                crossings.push((a.x + t * (b.x - a.x), a.y + t * (b.y - a.y), power));
                break;
            }
        }
    }
    let power: f64 = crossings.iter().map(|c| c.2).sum();
    if power <= 0.0 {
        return Err(format!(
            "no light goes into sample `{sample}` across {depth} mm"
        ));
    }
    let cx = crossings.iter().map(|c| c.0 * c.2).sum::<f64>() / power;
    let cy = crossings.iter().map(|c| c.1 * c.2).sum::<f64>() / power;
    let mean_r2 = crossings
        .iter()
        .map(|c| c.2 * ((c.0 - cx).powi(2) + (c.1 - cy).powi(2)))
        .sum::<f64>()
        / power;
    Ok((power / (std::f64::consts::PI * mean_r2), mean_r2.sqrt()))
}

/// The residuals of `merit` for `scene` traced as `traced`, term by term (unweighted). A
/// detector the direct light misses is an error: there is nothing to align. Headroom terms
/// are measured on the DOFs ([`headroom`]) and come out empty here. `signal` and
/// `irradiance` terms must be [`prepare`]d.
pub fn residuals(
    merit: &[Merit],
    scene: &Scene,
    traced: &SceneTrace,
) -> Result<Vec<Vec<f64>>, String> {
    merit
        .iter()
        .map(|m| {
            match &m.term {
                Term::Headroom => return Ok(Vec::new()),
                Term::Signal { per, .. } | Term::Irradiance { per, .. } => {
                    if *per <= 0.0 {
                        return Err(format!(
                            "a `{}` term is compared with its value where the design stands: prepare it first",
                            m.term.name()
                        ));
                    }
                    let v = value(m, scene, traced)?.unwrap_or(0.0);
                    return Ok(vec![match m.term {
                        Term::Signal { .. } if v > 0.0 => per / v,
                        Term::Signal { .. } => f64::MAX.sqrt(),
                        _ => (per / v).sqrt(),
                    }]);
                }
                Term::Backfill {
                    objective,
                    source,
                    target,
                } => {
                    let built = scene.build().map_err(|e| e.to_string())?;
                    let b = optobench_analysis::backfill::measure(
                        scene,
                        &built,
                        traced,
                        objective,
                        source.as_deref(),
                    )?;
                    return Ok(vec![100.0 * b.fill - target]);
                }
                _ => {}
            }
            // On a dye's light: traced from where it is excited, its main paths the direct light.
            let dye = match &m.emission {
                Some(e) => Some(optobench_analysis::fluorescence::dye_light(
                    scene,
                    &e.fluorophore,
                    e.source.as_deref(),
                    EMISSION_RINGS,
                )?),
                None => None,
            };
            let d = dye
                .as_ref()
                .map_or(traced, |l| &l.traced)
                .detectors
                .iter()
                .find(|d| d.id == m.detector)
                .ok_or_else(|| format!("no detector `{}`", m.detector))?;
            if let (Some(light), true) = (&dye, d.direct_power <= 0.0) {
                let ends = optobench_analysis::direct::ends(&light.scene, &light.built, &light.traced);
                let fluorophore = &light.scene.sources[0].id;
                return Err(format!(
                    "a `{}` term cannot be measured: none of the light of dye `{fluorophore}`, excited by `{}`, reaches detector `{}` along its main paths{}",
                    m.term.name(),
                    light.source,
                    m.detector,
                    optobench_analysis::direct::in_words(&ends, fluorophore)
                        .map(|w| format!(": {w}"))
                        .unwrap_or_default()
                ));
            }
            if d.direct_power <= 0.0 && !matches!(m.term, Term::Power | Term::Backscatter) {
                // Say why, and where the direct light goes instead (the trace is there).
                let why = scene.build().ok().and_then(|built| {
                    optobench_analysis::direct::why_none(scene, &built, traced, &m.detector)
                });
                return Err(match why {
                    Some(why) => format!("a `{}` term cannot be measured: {why}", m.term.name()),
                    None => format!("no direct light reaches detector `{}`", m.detector),
                });
            }
            Ok(match &m.term {
                Term::Focus => vec![d.direct_rms_radius],
                Term::Centring { target } => vec![
                    d.direct_centroid.0 - target.0,
                    d.direct_centroid.1 - target.1,
                ],
                Term::Pointing { target } => vec![
                    1e3 * (d.direct_mean_slope.0 - target.0),
                    1e3 * (d.direct_mean_slope.1 - target.1),
                ],
                Term::Collimation => vec![1e3 * d.direct_rms_slope],
                Term::Diameter { target } => {
                    vec![DIAMETER_PER_RMS_RADIUS * d.direct_rms_radius - target]
                }
                Term::Headroom
                | Term::Signal { .. }
                | Term::Irradiance { .. }
                | Term::Backfill { .. } => Vec::new(),
                Term::Backscatter if d.returning => {
                    if d.through <= 0.0 {
                        return Err(format!(
                            "no light goes through returning detector `{}` along its axis, so nothing to compare what comes back with",
                            m.detector
                        ));
                    }
                    vec![100.0 * d.returned / d.through]
                }
                Term::Backscatter => {
                    let launched = traced.ledger.launched;
                    vec![if launched > 0.0 {
                        100.0 * d.power / launched
                    } else {
                        0.0
                    }]
                }
                Term::Power => {
                    let launched = traced.ledger.launched;
                    vec![if launched > 0.0 {
                        1.0 - d.direct_power / launched
                    } else {
                        1.0
                    }]
                }
            })
        })
        .collect()
}

/// The result of an optimisation.
#[derive(Debug, Clone, PartialEq)]
pub struct Optimised {
    /// The free DOFs, in scene order, with their start and end values (mm or radians).
    pub values: Vec<(String, f64, f64)>,
    /// Each merit term's residuals (unweighted) at the start and at the end.
    pub terms: Vec<(Vec<f64>, Vec<f64>)>,
    /// The optimiser's account.
    pub outcome: lm::Outcome,
}

impl Optimised {
    /// The end values of the free DOFs, by name.
    pub fn end(&self) -> BTreeMap<String, f64> {
        self.values
            .iter()
            .map(|(n, _, v)| (n.clone(), *v))
            .collect()
    }
}

/// Finite-difference steps: 1 µm for slides, 1 µrad for tilts.
const SLIDE_STEP: f64 = 1e-3;
const TILT_STEP: f64 = 1e-6;

/// The values of the scene's free DOFs (neither locked nor coupled) that minimise the
/// weighted merit, starting from the scene's own values, within the DOFs' ranges.
pub fn optimise(
    scene: &Scene,
    merit: &[Merit],
    options: &lm::Options,
) -> Result<Optimised, String> {
    if merit.iter().all(|m| m.term == Term::Headroom) {
        return Err("no merit terms: say what alignment should achieve".into());
    }
    let merit = &prepare(merit, scene)?;
    let free: Vec<&optobench_scene::dof::Dof> = scene
        .dofs
        .iter()
        .filter(|d| !d.locked && d.follows.is_none())
        .collect();
    if scene.dofs.is_empty() {
        return Err("nothing to move: give the items it may move a degree of freedom (a slide or tilt; in the interface: select the item, then Add under Degrees of freedom)".into());
    }
    if free.is_empty() {
        return Err("no free degrees of freedom (every DOF is locked or coupled)".into());
    }
    let variables: Vec<lm::Variable> = free
        .iter()
        .map(|d| lm::Variable {
            start: d.value,
            bounds: d.range,
            step: if d.motion.is_angle() {
                TILT_STEP
            } else {
                SLIDE_STEP
            },
        })
        .collect();
    let evaluate = |x: &[f64]| -> Result<Vec<Vec<f64>>, String> {
        let values: BTreeMap<String, f64> = free
            .iter()
            .zip(x)
            .map(|(d, &v)| (d.name.clone(), v))
            .collect();
        let moved = scene.moved(&values).map_err(|e| e.to_string())?;
        let traced = moved.trace().map_err(|e| e.to_string())?;
        let mut terms = residuals(merit, &moved, &traced)?;
        for (term, m) in terms.iter_mut().zip(merit) {
            if m.term == Term::Headroom {
                *term = headroom(scene, &values);
            }
        }
        Ok(terms)
    };
    let weighted = |x: &[f64]| -> Result<Vec<f64>, String> {
        Ok(evaluate(x)?
            .iter()
            .zip(merit)
            .flat_map(|(r, m)| r.iter().map(move |v| v * m.weight))
            .collect())
    };
    let start: Vec<f64> = variables.iter().map(|v| v.start).collect();
    let before = evaluate(&start)?;
    let outcome = lm::minimise(weighted, &variables, options)?;
    let after = evaluate(&outcome.x)?;
    Ok(Optimised {
        values: free
            .iter()
            .zip(&outcome.x)
            .map(|(d, &v)| (d.name.clone(), d.value, v))
            .collect(),
        terms: before.into_iter().zip(after).collect(),
        outcome,
    })
}

/// Which degrees of freedom Optimise may move (M24): to focus, then to align, each on its
/// own (`Scene::focuses`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Moves {
    /// Every free DOF.
    #[default]
    All,
    /// Only those that focus: slides along an item's optical axis, correction collars.
    Focus,
    /// Only those that align: every other DOF.
    Alignment,
}

impl Moves {
    /// From its name in parameters: `all`, `focus` or `alignment`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "all" => Some(Moves::All),
            "focus" => Some(Moves::Focus),
            "alignment" => Some(Moves::Alignment),
            _ => None,
        }
    }

    /// Its name in parameters and reports.
    pub fn name(self) -> &'static str {
        match self {
            Moves::All => "all",
            Moves::Focus => "focus",
            Moves::Alignment => "alignment",
        }
    }
}

/// `scene` with every free DOF that `moves` leaves out locked where it stands, so that
/// Optimise moves only the others. An error when none of those is free.
pub fn only(scene: &Scene, moves: Moves) -> Result<Scene, String> {
    if moves == Moves::All {
        return Ok(scene.clone());
    }
    let wanted = |d: &optobench_scene::dof::Dof| scene.focuses(d) == (moves == Moves::Focus);
    let mut out = scene.clone();
    for d in &mut out.dofs {
        if !wanted(d) {
            d.locked = true;
        }
    }
    if out.dofs.iter().all(|d| d.locked || d.follows.is_some()) {
        return Err(match moves {
            Moves::Focus => "no free degree of freedom focuses: give an item a slide along its own axis (or an objective a collar)",
            _ => "no free degree of freedom aligns: give an item a slide across its axis or a tilt",
        }
        .into());
    }
    Ok(out)
}

/// One stage of [`optimise_in_stages`]: which DOFs it moved, and its result.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    /// `rough` (the free DOFs, rough placements) or `fine` (the adjusters).
    pub name: &'static str,
    /// Its result: the DOFs it moved, from where it found them.
    pub result: Optimised,
}

/// Rough placement, then fine adjustment (M18): the free DOFs (`Dof::free`, rough
/// placements) take the space around their parts as their range (`Scene::clearance`
/// with `settings`); stage one moves only them, every other free DOF (an adjuster) held
/// in the middle of its range (where it has one); stage two only the adjusters, from
/// there. Returns both stages combined (every free DOF from its start to its end, the
/// merit from before stage one to after stage two) and each stage. Without free DOFs,
/// one stage as [`optimise`] runs it.
pub fn optimise_in_stages(
    scene: &Scene,
    merit: &[Merit],
    options: &lm::Options,
    settings: &optobench_scene::clearance::Settings,
) -> Result<(Optimised, Vec<Stage>), String> {
    let movable = |d: &optobench_scene::dof::Dof| !d.locked && d.follows.is_none();
    if !scene.dofs.iter().any(|d| d.free && movable(d)) {
        let result = optimise(scene, merit, options)?;
        let stage = Stage {
            name: "fine",
            result: result.clone(),
        };
        return Ok((result, vec![stage]));
    }
    // The free DOFs' ranges: the space around their parts.
    let mut ranged = scene.clone();
    for k in 0..ranged.dofs.len() {
        let d = &scene.dofs[k];
        if d.free && movable(d) {
            let found = scene
                .clearance(&d.name, settings)
                .map_err(|e| e.to_string())?;
            ranged.dofs[k].range = Some(found.range);
        }
    }
    // Stage one: the adjusters in the middle of their travel, held there.
    let middles: BTreeMap<String, f64> = ranged
        .dofs
        .iter()
        .filter(|d| !d.free && movable(d))
        .filter_map(|d| Some((d.name.clone(), d.range.map(|(a, b)| 0.5 * (a + b))?)))
        .collect();
    let mut rough_scene = ranged.moved(&middles).map_err(|e| e.to_string())?;
    for d in &mut rough_scene.dofs {
        if !d.free {
            d.locked = true;
        }
    }
    let rough = optimise(&rough_scene, merit, options)?;
    // Stage two: the rough placements held where stage one left them.
    let mut fine_scene = rough_scene.moved(&rough.end()).map_err(|e| e.to_string())?;
    for (k, d) in fine_scene.dofs.iter_mut().enumerate() {
        d.locked = if d.free { true } else { scene.dofs[k].locked };
    }
    let adjusters = fine_scene.dofs.iter().any(movable);
    let fine = if adjusters {
        Some(optimise(&fine_scene, merit, options)?)
    } else {
        None
    };
    // Both together: every free DOF from where it was to where it ends.
    let mut values = Vec::new();
    let mut at_bound = Vec::new();
    for d in scene.dofs.iter().filter(|d| movable(d)) {
        let from_stage = |r: &Optimised| {
            r.values
                .iter()
                .zip(&r.outcome.at_bound)
                .find(|(v, _)| v.0 == d.name)
                .map(|(v, b)| (v.2, *b))
        };
        // A rough placement ends where stage one left it; an adjuster where stage two
        // did, else in the middle of its travel.
        let (end, bound) = if d.free {
            from_stage(&rough)
        } else {
            fine.as_ref()
                .and_then(from_stage)
                .or_else(|| middles.get(&d.name).map(|m| (*m, false)))
        }
        .unwrap_or((d.value, false));
        values.push((d.name.clone(), d.value, end));
        at_bound.push(bound);
    }
    let last = fine.as_ref().unwrap_or(&rough);
    let mut outcome = last.outcome.clone();
    outcome.start_cost = rough.outcome.start_cost;
    outcome.iterations =
        rough.outcome.iterations + fine.as_ref().map_or(0, |f| f.outcome.iterations);
    outcome.evaluations =
        rough.outcome.evaluations + fine.as_ref().map_or(0, |f| f.outcome.evaluations);
    outcome.history = rough
        .outcome
        .history
        .iter()
        .chain(fine.iter().flat_map(|f| f.outcome.history.iter().skip(1)))
        .copied()
        .collect();
    outcome.x = values.iter().map(|v| v.2).collect();
    outcome.at_bound = at_bound;
    let terms = rough
        .terms
        .iter()
        .zip(&last.terms)
        .map(|((start, _), (_, end))| (start.clone(), end.clone()))
        .collect();
    let combined = Optimised {
        values,
        terms,
        outcome,
    };
    let mut stages = vec![Stage {
        name: "rough",
        result: rough,
    }];
    if let Some(fine) = fine {
        stages.push(Stage {
            name: "fine",
            result: fine,
        });
    }
    Ok((combined, stages))
}

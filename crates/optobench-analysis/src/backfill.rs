//! How well light fills an ideal objective's back aperture (M24).
//!
//! An objective forms its smallest spot, and so the brightest image, only with its back
//! aperture filled: Ø = 2 f NA, the pupil the ideal objective passes
//! (`IdealObjective::pupil_radius`). Light outside it is lost on the barrel, or scatters
//! inside a real one.
//!
//! **Where.** Each ray's first meeting with the objective from behind: its pupil, or the
//! back ring of its drawn barrel (M22d), which stops light just behind the pupil plane.
//! The line it arrives on is followed to the pupil plane (local z = 0), so light the barrel
//! stops is counted where it would have crossed. Light meeting the barrel's sides, or
//! coming from the front, is not light into the back aperture and is left out.
//!
//! **The fill.** The beam's diameter there over the back aperture's: 2√2 times its
//! power-weighted RMS radius about its centroid, which is the edge diameter of an evenly
//! filled disc and the 1/e² diameter of a Gaussian beam (as the `diameter` merit term).
//! 100 % fills the aperture; above it is overfilled, below underfilled. How far the beam is
//! off the axis is given apart (`offset`), as is the share of its power inside the aperture.

use optobench_math::Vec3;
use optobench_scene::{Built, ElementKind, Owner, Scene, SceneTrace};
use optobench_trace::nonsequential::{Role, Shape};

/// A beam's diameter over its power-weighted RMS radius, 2√2.
const DIAMETER_PER_RMS_RADIUS: f64 = 2.0 * core::f64::consts::SQRT_2;

/// The light into one objective's back aperture, from one source or all of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Backfill {
    /// The objective's id.
    pub objective: String,
    /// The source's id; `None` for every source together.
    pub source: Option<String>,
    /// The power arriving at the pupil plane from behind (W).
    pub power: f64,
    /// Its share inside the back aperture, which the objective passes.
    pub inside: f64,
    /// The beam's diameter there: 2√2 × its RMS radius about its centroid (mm).
    pub diameter: f64,
    /// The back aperture's diameter, 2 f NA (mm).
    pub back_aperture: f64,
    /// `diameter` over `back_aperture`: 1 fills it.
    pub fill: f64,
    /// The centroid's distance from the objective's axis (mm).
    pub offset: f64,
}

/// One crossing of the pupil plane: x, y in the objective's frame (mm), power (W), and
/// the source it comes from.
struct Crossing {
    x: f64,
    y: f64,
    power: f64,
    source: usize,
}

/// Every ray's crossing of objective `element`'s pupil plane from behind.
fn crossings(scene: &Scene, built: &Built, traced: &SceneTrace, element: usize) -> Vec<Crossing> {
    let Some(pupil) = built.system.faces.iter().find(|f| {
        matches!(f.role, Role::Objective { .. })
            && matches!(built.owners.get(f.owner), Some(Owner::Element(i)) if *i == element)
    }) else {
        return Vec::new();
    };
    let owner = pupil.owner;
    let to_local = pupil.placement.inverse();
    let owners = scene.launch_sources();
    let mut out = Vec::new();
    for r in &traced.records {
        let Some(k) = r
            .faces
            .iter()
            .position(|f| built.system.faces[*f].owner == owner)
        else {
            continue;
        };
        let face = &built.system.faces[r.faces[k]];
        // The pupil, or a ring of the barrel square to the axis (its back), not its sides.
        let square =
            matches!(face.role, Role::Objective { .. }) || matches!(face.shape, Shape::Profile(_));
        let (a, b): (Vec3, Vec3) = (
            to_local.apply_point(r.points[k]),
            to_local.apply_point(r.points[k + 1]),
        );
        if !square || a.z >= 0.0 || b.z <= a.z || b.z > 1e-9 {
            continue;
        }
        let t = -a.z / (b.z - a.z);
        out.push(Crossing {
            x: a.x + t * (b.x - a.x),
            y: a.y + t * (b.y - a.y),
            power: r.powers.get(k).copied().unwrap_or(r.ray.power),
            source: owners.get(r.launch).copied().unwrap_or(0),
        });
    }
    out
}

/// The fill of objective `objective` (its id) by `source` (its id), or by every source
/// when `None`. An error when there is no such objective or no light reaches its back.
pub fn measure(
    scene: &Scene,
    built: &Built,
    traced: &SceneTrace,
    objective: &str,
    source: Option<&str>,
) -> Result<Backfill, String> {
    let (element, radius) = scene
        .elements
        .iter()
        .enumerate()
        .find_map(|(i, e)| match &e.kind {
            ElementKind::Objective { objective: o, .. } if e.id == objective => {
                Some((i, o.pupil_radius()))
            }
            _ => None,
        })
        .ok_or_else(|| format!("no objective `{objective}`"))?;
    let wanted = match source {
        None => None,
        Some(id) => Some(
            scene
                .sources
                .iter()
                .position(|s| s.id == id)
                .ok_or_else(|| format!("no source `{id}`"))?,
        ),
    };
    let list: Vec<Crossing> = crossings(scene, built, traced, element)
        .into_iter()
        .filter(|c| wanted.is_none_or(|k| c.source == k) && c.power > 0.0)
        .collect();
    let power: f64 = list.iter().map(|c| c.power).sum();
    if power <= 0.0 {
        return Err(format!(
            "no light reaches the back of objective `{objective}`{}",
            source
                .map(|s| format!(" from source `{s}`"))
                .unwrap_or_default()
        ));
    }
    let cx = list.iter().map(|c| c.x * c.power).sum::<f64>() / power;
    let cy = list.iter().map(|c| c.y * c.power).sum::<f64>() / power;
    let mean_r2 = list
        .iter()
        .map(|c| c.power * ((c.x - cx).powi(2) + (c.y - cy).powi(2)))
        .sum::<f64>()
        / power;
    let inside = list
        .iter()
        .filter(|c| c.x.hypot(c.y) <= radius)
        .map(|c| c.power)
        .sum::<f64>()
        / power;
    let diameter = DIAMETER_PER_RMS_RADIUS * mean_r2.sqrt();
    Ok(Backfill {
        objective: objective.to_owned(),
        source: source.map(str::to_owned),
        power,
        inside,
        diameter,
        back_aperture: 2.0 * radius,
        fill: diameter / (2.0 * radius),
        offset: cx.hypot(cy),
    })
}

/// Every objective's fill by each source whose light reaches its back, objectives and
/// sources in scene order.
pub fn backfill(scene: &Scene, built: &Built, traced: &SceneTrace) -> Vec<Backfill> {
    let mut out = Vec::new();
    for e in &scene.elements {
        if !matches!(e.kind, ElementKind::Objective { .. }) {
            continue;
        }
        for s in &scene.sources {
            if let Ok(b) = measure(scene, built, traced, &e.id, Some(&s.id)) {
                out.push(b);
            }
        }
    }
    out
}

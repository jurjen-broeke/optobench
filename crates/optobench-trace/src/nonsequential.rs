//! Non-sequential trace: each ray finds the nearest face in the whole scene, in any
//! order, until it is detected, clipped, escapes or reaches the interaction limit.
//!
//! # Faces
//!
//! A [`Face`] is a [`Shape`] in its own local frame, placed in the scene frame by a
//! transform and bounded by a [`Region`]. It separates two media, given as indices into
//! [`NonSequentialSystem::media`]:
//!
//! - for a surface profile, `negative_medium` lies on the −z side of the local frame and
//!   `positive_medium` on the +z side;
//! - for a cylinder, `negative_medium` is inside and `positive_medium` outside;
//! - for a B-rep face (from STEP), `negative_medium` is behind the face (inside the solid)
//!   and `positive_medium` on the side its normal points to.
//!
//! # Interactions and power
//!
//! The same physics as the sequential trace (`crate::sequential`): vector Snell's law;
//! at uncoated refracting faces the unpolarised Fresnel transmission, with the reflected
//! part leaving the path until ray splitting arrives in M5; total internal reflection is
//! followed; mirrors are ideal; media absorb by Beer–Lambert. Per ray,
//! launched = final power + reflected + absorbed, and the final power is booked as
//! detected, clipped, escaped or stopped.
//!
//! Coincident faces (two solids sharing a face, as in a cemented doublet) are resolved
//! together: the ray leaves the inside medium of the body it exits and enters the inside
//! medium of the body it enters, or the surrounding medium of the face if it enters none.
//! So a cemented interface refracts once, glass to glass.
//!
//! The nearest-hit search uses a BVH over the faces' bounding boxes once
//! [`NonSequentialSystem::build_index`] has been called, and tests every face otherwise.

use std::sync::Arc;

use optobench_materials::{MaterialError, Medium};
use optobench_math::{Transform, Vec3};
use optobench_surfaces::Surface;
use optobench_surfaces::brep::{Aabb, BrepFace};

use crate::bvh::Bvh;

use crate::coating::{Coating, Incidence, Polarization, Response};
use crate::interaction::{Refraction, reflect, refract};
use crate::ray::Ray;

/// Hits closer than this to a ray's origin are ignored, so a ray leaving a face does not
/// hit it again through rounding (mm).
pub const MINIMUM_DISTANCE: f64 = 1e-9;

/// Faces hit within this distance of each other at the same point are coincident: the
/// shared face of two cemented or touching bodies (mm).
pub const COINCIDENT: f64 = 1e-6;

/// Default limit on interactions per ray.
pub const DEFAULT_INTERACTION_LIMIT: usize = 1000;

/// The most branches one launched ray may split into, by default. Past it, a branch is
/// followed to its end but what it splits off is booked as unfollowed: light that meets
/// reflectors facing each other (a mirror across filters that reflect what they do not
/// pass) would otherwise split without end.
pub const DEFAULT_BRANCH_LIMIT: usize = 256;

/// The most paths [`NonSequentialSystem::trace_reaching`] tries per ray.
pub const MAXIMUM_BRANCHES: usize = 64;

/// Rays per thread below which tracing uses fewer threads.
#[cfg(not(target_arch = "wasm32"))]
const MIN_RAYS_PER_THREAD: usize = 32;

/// Chunks of rays per thread, so threads that finish early take more.
#[cfg(not(target_arch = "wasm32"))]
const CHUNKS_PER_THREAD: usize = 8;

/// The geometry of a face in its local frame.
#[derive(Debug, Clone)]
pub enum Shape {
    /// A rotationally symmetric profile z = sag(r), vertex at the origin.
    Profile(Arc<dyn Surface>),
    /// The inner or outer wall of a cylinder of `radius` around the local z axis, from
    /// z = 0 to z = `length`.
    Cylinder {
        /// Radius (mm).
        radius: f64,
        /// Length along local +z (mm).
        length: f64,
    },
    /// An exact trimmed face of a solid, from STEP; the region is not used.
    Brep(Arc<BrepFace>),
    /// The wall of a truncated cone around the local z axis, of radius `start_radius` at
    /// z = 0 and `end_radius` at z = `length`; the region is not used (M22, an objective's
    /// nose).
    Cone {
        /// Radius at z = 0 (mm).
        start_radius: f64,
        /// Radius at z = `length` (mm).
        end_radius: f64,
        /// Length along local +z (mm).
        length: f64,
    },
}

/// Where on a profile face the face exists, in local (x, y). Ignored for cylinders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Region {
    /// r ≤ radius.
    Disk {
        /// Radius (mm).
        radius: f64,
    },
    /// inner < r ≤ outer.
    Annulus {
        /// Hole radius (mm).
        inner: f64,
        /// Outer radius (mm).
        outer: f64,
    },
    /// |x| ≤ half_width and |y| ≤ half_height.
    Rectangle {
        /// Half the width along local x (mm).
        half_width: f64,
        /// Half the height along local y (mm).
        half_height: f64,
    },
    /// A square plate with a centred round hole: |x|, |y| ≤ half_size and r > hole_radius.
    SquareWithHole {
        /// Half the side of the plate (mm).
        half_size: f64,
        /// Radius of the hole (mm).
        hole_radius: f64,
    },
    /// A rectangular wall, not centred, with a round hole at the local origin (none with
    /// radius 0): x and y within their ranges and r > hole_radius.
    Wall {
        /// Least and greatest x (mm).
        x: (f64, f64),
        /// Least and greatest y (mm).
        y: (f64, f64),
        /// Radius of the hole (mm), 0 for none.
        hole_radius: f64,
    },
}

impl Region {
    /// Whether local point (x, y) lies on the face.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let r = x.hypot(y);
        match *self {
            Region::Disk { radius } => r <= radius,
            Region::Annulus { inner, outer } => r > inner && r <= outer,
            Region::Rectangle {
                half_width,
                half_height,
            } => x.abs() <= half_width && y.abs() <= half_height,
            Region::SquareWithHole {
                half_size,
                hole_radius,
            } => x.abs() <= half_size && y.abs() <= half_size && r > hole_radius,
            Region::Wall {
                x: (x0, x1),
                y: (y0, y1),
                hole_radius,
            } => {
                (x0..=x1).contains(&x)
                    && (y0..=y1).contains(&y)
                    && (hole_radius <= 0.0 || r > hole_radius)
            }
        }
    }
}

/// The part of a refracting face that is clear, about its local origin; light outside it
/// is clipped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clear {
    /// Round.
    Round {
        /// Radius (mm).
        radius: f64,
    },
    /// An ellipse along the local axes, as of a plate used at 45°.
    Ellipse {
        /// Half the width along local x (mm).
        half_width: f64,
        /// Half the height along local y (mm).
        half_height: f64,
    },
}

impl Clear {
    /// Whether local point (x, y) is in it.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        match *self {
            Clear::Round { radius } => x.hypot(y) <= radius,
            Clear::Ellipse {
                half_width,
                half_height,
            } => (x / half_width).hypot(y / half_height) <= 1.0,
        }
    }
}

/// What a face does to a ray.
#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    /// Refraction between the face's two media. Hits outside `clear` (if given) are
    /// clipped at the element's edge instead.
    Refract {
        /// The coating.
        coating: Coating,
        /// The clear aperture, or `None` if all of the region is clear.
        clear: Option<Clear>,
        /// Whether it is a beamsplitter's face: what it reflects is a main path like what
        /// it transmits, and keeps its generation; elsewhere a reflection is a ghost.
        splits: bool,
    },
    /// An ideal mirror on both sides. Hits beyond `clear_radius` are clipped.
    Mirror {
        /// Radius of the clear aperture (mm), or `None`.
        clear_radius: Option<f64>,
    },
    /// Absorbs and records clipping: mounts, tubes, plates, stops.
    Absorber,
    /// The soft rim of an iris (a face in its local z = 0 plane, whose region leaves a
    /// hole of radius `inner`): a ray hitting it at radius r ≥ `outer` is clipped; between
    /// the two it goes on with the share (outer − r)/(outer − inner) of its power, the
    /// rest clipped there (`RayRecord::edge_losses`). Over an evenly filled beam it passes
    /// what a sharp hole of radius (inner + outer)/2 does, to first order in the width,
    /// and the power through it changes smoothly with the hole's size.
    SoftEdge {
        /// Where the rim starts, from the axis (mm).
        inner: f64,
        /// Where it ends, closed (mm).
        outer: f64,
    },
    /// An ideal thin lens of focal length `focal_length` (mm) in the local z = 0 plane: a
    /// ray at local height (x, y) has its direction's slopes (taken along its own sense
    /// of travel) changed by −(x, y) / f, exactly. Hits beyond `clear_radius` are clipped.
    /// It adds the optical path of a perfect lens, so a plane wave of slopes u meets in
    /// its focal plane in phase: n [f √(1 + |u|²) − h·u / √(1 + |u|²) − f √(1 + |u − h/f|²)]
    /// at height h (Fermat; the chief ray gets nothing). Like an objective it is recorded
    /// twice, the second entry carrying that path (a step of no length).
    IdealLens {
        /// Focal length (mm); negative for a diverging lens.
        focal_length: f64,
        /// Radius of the clear aperture (mm), or `None`.
        clear_radius: Option<f64>,
    },
    /// The pupil of an ideal objective (`crate::objective`): a ray arriving from the
    /// local −z side leaves from the objective's front plane into `exit_medium`, the
    /// medium in front of it; rays beyond the pupil or the wrong way are clipped.
    Objective {
        /// The objective.
        objective: Arc<crate::objective::IdealObjective>,
        /// The medium in front of the front plane.
        exit_medium: usize,
        /// The clear front lens's radius (mm), where its barrel clips (M22): a ray that
        /// would leave the front plane further out is stopped. `None`: no limit.
        front_radius: Option<f64>,
    },
    /// The front plane of an ideal objective, for light coming back from the sample
    /// (M11c): a ray arriving from the local +z side within the NA leaves from the
    /// objective's pupil (`IdealObjective::pass_back`), `pupil_distance` behind, into the
    /// face's −z medium; other rays are clipped.
    ObjectiveFront {
        /// The objective.
        objective: Arc<crate::objective::IdealObjective>,
    },
    /// Absorbs and records a detection, for detector `detector`.
    Detector {
        /// The detector's index (meaning set by the caller).
        detector: usize,
    },
}

impl Role {
    /// Whether a hit on such a face is recorded twice: arrival, then departure with the
    /// optical path the face adds (an ideal objective, an ideal lens). Readers that walk
    /// a record's faces skip the second entry.
    pub fn records_twice(&self) -> bool {
        matches!(
            self,
            Role::Objective { .. } | Role::ObjectiveFront { .. } | Role::IdealLens { .. }
        )
    }
}

/// One face of the scene.
#[derive(Debug, Clone)]
pub struct Face {
    /// The geometry in the local frame.
    pub shape: Shape,
    /// Local frame to scene frame.
    pub placement: Transform,
    /// Where on the profile the face exists.
    pub region: Region,
    /// What it does.
    pub role: Role,
    /// Medium on the local −z side (profile) or inside (cylinder).
    pub negative_medium: usize,
    /// Medium on the local +z side (profile) or outside (cylinder).
    pub positive_medium: usize,
    /// The element, proxy or detector the face belongs to (meaning set by the caller).
    pub owner: usize,
}

/// A local hit: distance, local point and local unit normal (z ≥ 0 for profiles,
/// outward for cylinders).
struct LocalHit {
    distance: f64,
    point: Vec3,
    normal: Vec3,
}

impl Face {
    fn intersect(&self, origin: Vec3, direction: Vec3) -> Option<LocalHit> {
        self.intersect_within(origin, direction, f64::INFINITY)
    }

    /// As `intersect`, for hits nearer than `maximum` only (a nearer hit is known; the
    /// placement is rigid, so distances are the same in the face's frame).
    fn intersect_within(&self, origin: Vec3, direction: Vec3, maximum: f64) -> Option<LocalHit> {
        let to_local = self.placement.inverse();
        let p = to_local.apply_point(origin);
        let d = to_local.apply_vector(direction);
        match &self.shape {
            Shape::Profile(surface) => {
                let hit = surface.intersect(p, d)?;
                (hit.distance > MINIMUM_DISTANCE && self.region.contains(hit.point.x, hit.point.y))
                    .then_some(LocalHit {
                        distance: hit.distance,
                        point: hit.point,
                        normal: hit.normal,
                    })
            }
            Shape::Brep(face) => {
                face.intersect_within(p, d, MINIMUM_DISTANCE, maximum)
                    .map(|hit| LocalHit {
                        distance: hit.distance,
                        point: hit.point,
                        normal: hit.normal,
                    })
            }
            Shape::Cylinder { radius, length } => {
                // (px + t dx)² + (py + t dy)² = r².
                let a = d.x * d.x + d.y * d.y;
                if a == 0.0 {
                    return None;
                }
                let half_b = p.x * d.x + p.y * d.y;
                let c = p.x * p.x + p.y * p.y - radius * radius;
                let discriminant = half_b * half_b - a * c;
                if discriminant < 0.0 {
                    return None;
                }
                let root = discriminant.sqrt();
                [(-half_b - root) / a, (-half_b + root) / a]
                    .into_iter()
                    .filter(|&t| t > MINIMUM_DISTANCE)
                    .map(|t| (t, p + d * t))
                    .find(|(_, q)| q.z >= 0.0 && q.z <= *length)
                    .map(|(t, q)| LocalHit {
                        distance: t,
                        point: q,
                        normal: Vec3::new(q.x / radius, q.y / radius, 0.0),
                    })
            }
            Shape::Cone {
                start_radius,
                end_radius,
                length,
            } => {
                // x² + y² = (r0 + k z)², k = (r1 − r0) / L, for 0 ≤ z ≤ L.
                let (r0, k) = (*start_radius, (end_radius - start_radius) / length);
                let rho = |z: f64| r0 + k * z;
                let a = d.x * d.x + d.y * d.y - k * k * d.z * d.z;
                let half_b = p.x * d.x + p.y * d.y - k * d.z * rho(p.z);
                let c = p.x * p.x + p.y * p.y - rho(p.z) * rho(p.z);
                let roots: [f64; 2] = if a.abs() <= 1e-15 * (half_b.abs() + c.abs()) {
                    // Along a generator: one crossing.
                    if half_b == 0.0 {
                        return None;
                    }
                    [-c / (2.0 * half_b), f64::NAN]
                } else {
                    let discriminant = half_b * half_b - a * c;
                    if discriminant < 0.0 {
                        return None;
                    }
                    let root = discriminant.sqrt();
                    let (t0, t1) = ((-half_b - root) / a, (-half_b + root) / a);
                    [t0.min(t1), t0.max(t1)]
                };
                roots
                    .into_iter()
                    .filter(|&t| t.is_finite() && t > MINIMUM_DISTANCE)
                    .map(|t| (t, p + d * t))
                    .find(|(_, q)| q.z >= 0.0 && q.z <= *length && rho(q.z) >= 0.0)
                    .and_then(|(t, q)| {
                        // Outward: the gradient of x² + y² − (r0 + k z)², over 2 ρ.
                        let r = rho(q.z).max(f64::MIN_POSITIVE);
                        let normal = Vec3::new(q.x / r, q.y / r, -k).normalized()?;
                        Some(LocalHit {
                            distance: t,
                            point: q,
                            normal,
                        })
                    })
            }
        }
    }
}

impl Face {
    /// Every distance along the line from `origin` in the unit `direction` at which it
    /// crosses the face, nearest first, up to `length` (scene frame, mm): for telling
    /// inside from outside of a closed body by counting crossings.
    pub fn crossings(&self, origin: Vec3, direction: Vec3, length: f64) -> Vec<f64> {
        let mut out = Vec::new();
        let mut travelled = 0.0;
        // Each search starts just past the last crossing (beyond MINIMUM_DISTANCE).
        for _ in 0..64 {
            match self.intersect_within(
                origin + direction * travelled,
                direction,
                length - travelled,
            ) {
                Some(hit) if travelled + hit.distance <= length => {
                    travelled += hit.distance;
                    out.push(travelled);
                }
                _ => break,
            }
        }
        out
    }

    /// A bounding box of the face in the scene frame.
    pub fn bounds(&self) -> Aabb {
        let local = match &self.shape {
            Shape::Brep(face) => face.bounds(),
            Shape::Cylinder { radius, length } => Aabb {
                min: Vec3::new(-radius, -radius, 0.0),
                max: Vec3::new(*radius, *radius, *length),
            },
            Shape::Cone {
                start_radius,
                end_radius,
                length,
            } => {
                let r = start_radius.max(*end_radius);
                Aabb {
                    min: Vec3::new(-r, -r, 0.0),
                    max: Vec3::new(r, r, *length),
                }
            }
            Shape::Profile(surface) => {
                let (half_x, half_y) = match self.region {
                    Region::Disk { radius } => (radius, radius),
                    Region::Annulus { outer, .. } => (outer, outer),
                    Region::Rectangle {
                        half_width,
                        half_height,
                    } => (half_width, half_height),
                    Region::SquareWithHole { half_size, .. } => (half_size, half_size),
                    Region::Wall { x, y, .. } => {
                        (x.0.abs().max(x.1.abs()), y.0.abs().max(y.1.abs()))
                    }
                };
                let reach = half_x.hypot(half_y);
                let (low, high) = (0..=32)
                    .filter_map(|k| surface.sag(reach * k as f64 / 32.0))
                    .fold((0.0_f64, 0.0_f64), |(lo, hi), z| (lo.min(z), hi.max(z)));
                // Between samples a profile can bulge a little further; pad by the sag span.
                let pad = 0.05 * (high - low).abs();
                Aabb {
                    min: Vec3::new(-half_x, -half_y, low - pad),
                    max: Vec3::new(half_x, half_y, high + pad),
                }
            }
        };
        local
            .corners()
            .iter()
            .fold(Aabb::EMPTY, |b, c| b.with(self.placement.apply_point(*c)))
            .padded(1e-6)
    }
}

/// The wavelengths one ray stands for: a piece of a continuous spectrum, narrow enough that
/// the light goes one way (the geometry and the glasses are the ray's own wavelength's) and
/// resolved finely enough for the curves it meets, which act on each of its nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The nodes (µm), increasing.
    pub wavelengths: Vec<f64>,
    /// The width each node stands for (nm): the trapezium rule's.
    pub widths: Vec<f64>,
    /// Each node's share of the band's power; they add up to 1.
    pub shares: Vec<f64>,
    /// The source it belongs to (meaning set by the caller).
    pub source: usize,
}

/// A plane that records the light crossing it and stops nothing (a passive detector): the
/// rectangle |x|, |y| within its half sizes in the local z = 0 plane. Rays are not cut at
/// it, so it changes no path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    /// Local frame to scene frame.
    pub placement: Transform,
    /// Half its width (mm).
    pub half_width: f64,
    /// Half its height (mm).
    pub half_height: f64,
}

/// A ray crossing a [`Monitor`].
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    /// The monitor.
    pub monitor: usize,
    /// Where, in its frame (mm).
    pub point: (f64, f64),
    /// The ray's direction (scene frame).
    pub direction: Vec3,
    /// The power it carries there (W).
    pub power: f64,
    /// Each node's share of it, for a band.
    pub shares: Vec<f64>,
    /// The medium it is in.
    pub medium: usize,
    /// How many of the record's [`RayRecord::acts`] came before.
    pub acts: usize,
    /// [`RayRecord::floored`] as it was there.
    pub floored: Vec<bool>,
    /// Whether it crosses along the monitor's +z.
    pub along: bool,
}

/// What an R/T curve (or ideal bands, or a constant coating) did to a ray on its way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Act {
    /// The face.
    pub face: usize,
    /// Whether the ray is what it reflected; else what it passed.
    pub reflected: bool,
    /// The share of the arriving power that went on.
    pub factor: f64,
}

/// A ray to trace and what goes with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    /// The ray.
    pub ray: Ray,
    /// The medium it starts in.
    pub medium: usize,
    /// The band it carries (index into [`NonSequentialSystem`]'s bands); `None`: its one
    /// wavelength.
    pub band: Option<usize>,
    /// Its polarisation at tilted curves, if it has one.
    pub polarization: Option<Polarization>,
    /// Each node's share of its power, where they are not the band's own.
    pub shares: Option<Vec<f64>>,
}

impl Launch {
    /// A ray of one wavelength starting in `medium`.
    pub fn new(ray: Ray, medium: usize) -> Self {
        Self {
            ray,
            medium,
            band: None,
            polarization: None,
            shares: None,
        }
    }
}

/// What a curve face does to each node of a band: (R, T, whether T is at the curve's
/// floor), not a number outside its range.
type Table = Vec<(f64, f64, bool)>;

/// Whether a transmittance a coating gave is at its floor.
fn floored(coating: &Coating, polarization: Option<Polarization>, transmittance: f64) -> bool {
    coating
        .curve(polarization)
        .and_then(crate::coating::CoatingCurve::floor)
        .is_some_and(|floor| crate::coating::at_floor(transmittance, floor))
}

/// A ray waiting to be traced: launched, or split off another.
#[derive(Debug, Clone)]
pub struct Branch {
    ray: Ray,
    medium: usize,
    generation: usize,
    /// The ray the source launched, for a ray split off it.
    parent: Option<Ray>,
    /// The band it carries, and each node's share of its power.
    band: Option<usize>,
    shares: Vec<f64>,
    polarization: Option<Polarization>,
    /// What acted on it before, and per node (one for a single wavelength) whether a
    /// transmittance at a floor is among it.
    acts: Vec<Act>,
    floored: Vec<bool>,
    /// Faces to ignore within [`COINCIDENT`] of the start (just handled).
    skip: Vec<usize>,
}

impl Branch {
    fn root(ray: Ray, medium: usize) -> Self {
        Self {
            ray,
            medium,
            generation: 0,
            parent: None,
            band: None,
            shares: Vec::new(),
            polarization: None,
            acts: Vec::new(),
            floored: vec![false],
            skip: Vec::new(),
        }
    }
}

/// How a ray's trip ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    /// Absorbed by a detector face.
    Detected {
        /// The face.
        face: usize,
        /// The detector index from the face's role.
        detector: usize,
    },
    /// Absorbed by an absorber, or outside an element's clear aperture.
    Clipped {
        /// The face.
        face: usize,
    },
    /// Left the scene without hitting anything more.
    Escaped,
    /// Reached the interaction limit.
    Stopped,
    /// Its wavelength lies outside the R/T curve of the face it met.
    OutsideCurve {
        /// The face.
        face: usize,
    },
    /// A medium could not be evaluated at the ray's wavelength.
    MaterialUndefined {
        /// Index into the system's media.
        medium: usize,
        /// Why.
        error: MaterialError,
    },
}

/// One traced ray.
#[derive(Debug, Clone, PartialEq)]
pub struct RayRecord {
    /// The ray as launched.
    pub launched: Ray,
    /// Which launch of [`NonSequentialSystem::trace_launches`] it comes from, split-off
    /// rays included (M22b); 0 when traced otherwise.
    pub launch: usize,
    /// The ray at the end: position of the last hit (or the start, if it escaped at
    /// once), last direction and remaining power.
    pub ray: Ray,
    /// Start point and every hit point, in order (scene frame). An ideal objective
    /// counts twice: where the ray reaches its pupil, and where it leaves its front plane.
    pub points: Vec<Vec3>,
    /// The optical path (mm) at each of `points`: the index of the medium between two
    /// points is the difference over their distance.
    pub optical_paths: Vec<f64>,
    /// How it ended.
    pub end: End,
    /// Power reflected out of the path and not followed, because splitting is off (W).
    pub reflected_power: f64,
    /// Power reflected at faces but below the splitting cutoff, so not followed (W).
    pub below_cutoff_power: f64,
    /// Power handed to child rays at partly reflecting faces (W); counted where those
    /// children end, not here.
    pub split_power: f64,
    /// Power split off past the most branches its ray may make, not followed (W).
    pub unfollowed_power: f64,
    /// Power absorbed in media and coatings (W).
    pub absorbed_power: f64,
    /// Power scattered out of the ray by turbid media (W): no longer in the direct beam,
    /// handed to the diffuse light (not followed as rays).
    pub scattered_power: f64,
    /// Per medium the ray crossed: the power absorbed and scattered in its bulk (coatings
    /// not included), for accounts by layer.
    pub deposits: Vec<Deposit>,
    /// For a detected ray: the hit in the detector face's local frame (x, y).
    pub detector_point: Option<(f64, f64)>,
    /// The face of each hit, in the order of `points[1..]` (an objective's face twice).
    pub faces: Vec<usize>,
    /// The power arriving at each hit (W), in the order of `points[1..]`.
    pub powers: Vec<f64>,
    /// The medium (index into the system's media) the ray crossed to reach each hit, in
    /// the order of `points[1..]`; [`NO_MEDIUM`] for the step through an ideal objective
    /// (from its pupil to its front plane, or back), which holds no modelled medium.
    pub media: Vec<usize>,
    /// At each refracting face crossed: (face, power not transmitted there), that is
    /// reflected (followed as a child ray or not) and absorbed in its coating (W).
    pub face_losses: Vec<(usize, f64)>,
    /// At each soft rim crossed (`Role::SoftEdge`): (face, power clipped there) (W).
    pub edge_losses: Vec<(usize, f64)>,
    /// At each face with an R/T curve: (face, n sin θ of the light there, the sine of its
    /// angle of incidence in air).
    pub curve_incidences: Vec<(usize, f64)>,
    /// At each face with an R/T curve that does not cover all of the ray's band: (face,
    /// power of the light outside it, stopped there (W), its least and greatest wavelength).
    pub outside_curves: Vec<(usize, f64, (f64, f64))>,
    /// The band it carries, if it is not one wavelength's (index into the system's bands).
    pub band: Option<usize>,
    /// Each of the band's nodes' share of the final power.
    pub shares: Vec<f64>,
    /// Its polarisation at tilted curves, if it has one.
    pub polarization: Option<Polarization>,
    /// What curves (and constant and ideal-band coatings) did to it, in order and from its
    /// launch on, also before it was split off.
    pub acts: Vec<Act>,
    /// Per node of its band (one for a single wavelength): whether its power there rests on
    /// a transmittance at a curve's floor, so that it is at most what is given.
    pub floored: Vec<bool>,
    /// The monitors it crossed, in order.
    pub passages: Vec<Passage>,
    /// 0 for a main path: a launched ray, and both branches at a beamsplitter; 1 for a ray
    /// reflected off a main path at any other face, and so on.
    pub generation: usize,
    /// Whether it was split off another ray: its record starts where it was split, its
    /// power came from the other's, and what a source launched is [`Self::origin`].
    pub child: bool,
    /// The ray the source launched: `launched`, or for a child the one it came from.
    pub origin: Ray,
}

/// In [`RayRecord::media`]: the step through an ideal objective, no medium.
pub const NO_MEDIUM: usize = usize::MAX;

/// What a ray left in one medium's bulk (W).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deposit {
    /// The medium (index into the system's media).
    pub medium: usize,
    /// Absorbed.
    pub absorbed: f64,
    /// Scattered out of the ray.
    pub scattered: f64,
}

/// Power totals over many rays (W).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ledger {
    /// Launched.
    pub launched: f64,
    /// Arrived at detectors.
    pub detected: f64,
    /// Absorbed by absorbers and element edges.
    pub clipped: f64,
    /// Absorbed in media.
    pub absorbed: f64,
    /// Scattered out of the direct beam by turbid media (handed to the diffuse light).
    pub scattered: f64,
    /// Reflected out of the path at uncoated faces.
    pub reflected: f64,
    /// Left the scene.
    pub escaped: f64,
    /// Still carried by rays that reached the interaction limit or an undefined medium.
    pub stopped: f64,
    /// Carried by rays whose wavelength lies outside the R/T curve of a face they met.
    pub outside_curves: f64,
    /// Reflected below the splitting cutoff, so not followed.
    pub below_cutoff: f64,
    /// Split off past the most branches a ray may make ([`DEFAULT_BRANCH_LIMIT`]), so not
    /// followed.
    pub unfollowed: f64,
}

impl Ledger {
    /// launched − (everything booked); zero up to rounding.
    pub fn imbalance(&self) -> f64 {
        self.launched
            - (self.detected
                + self.clipped
                + self.absorbed
                + self.scattered
                + self.reflected
                + self.escaped
                + self.stopped
                + self.outside_curves
                + self.below_cutoff
                + self.unfollowed)
    }

    fn add(&mut self, record: &RayRecord) {
        // A child's power came from its parent's split, not from a source.
        if !record.child {
            self.launched += record.launched.power;
        }
        self.absorbed += record.absorbed_power;
        self.scattered += record.scattered_power;
        self.reflected += record.reflected_power;
        self.below_cutoff += record.below_cutoff_power;
        self.unfollowed += record.unfollowed_power;
        self.outside_curves += record.outside_curves.iter().map(|o| o.1).sum::<f64>();
        self.clipped += record.edge_losses.iter().map(|e| e.1).sum::<f64>();
        let remaining = record.ray.power;
        match record.end {
            End::Detected { .. } => self.detected += remaining,
            End::Clipped { .. } => self.clipped += remaining,
            End::Escaped => self.escaped += remaining,
            End::OutsideCurve { .. } => self.outside_curves += remaining,
            End::Stopped | End::MaterialUndefined { .. } => self.stopped += remaining,
        }
    }
}

/// A scene's faces and media.
#[derive(Debug, Clone)]
pub struct NonSequentialSystem {
    /// Every medium in the scene; faces refer to them by index.
    pub media: Vec<Medium>,
    /// Every face.
    pub faces: Vec<Face>,
    /// The medium rays start in (usually the surrounding air).
    pub start_medium: usize,
    /// The most interactions a ray may have.
    pub interaction_limit: usize,
    /// The most branches one launched ray may split into ([`DEFAULT_BRANCH_LIMIT`]).
    pub branch_limit: usize,
    /// Splitting: reflected power at partly reflecting faces is followed as a child ray
    /// when it is at least this many watts, and booked as below the cutoff otherwise.
    /// `None` (the default) follows only the transmitted part and books the reflection as
    /// reflected.
    pub split_cutoff: Option<f64>,
    /// At a beamsplitter's face without splitting (`split_cutoff` `None`): reflected power
    /// of at least this many watts is followed all the same, as a main path.
    pub branch_cutoff: f64,
    /// Threads to trace rays on: 0 (the default) uses every core the platform reports, 1
    /// traces on the calling thread. Rays are independent, so the records and ledger are
    /// the same, bit for bit, whatever the count; on wasm32 rays are always traced on the
    /// calling thread.
    pub threads: usize,
    /// Planes that record the light crossing them.
    pub monitors: Vec<Monitor>,
    /// The bands rays may carry, and per band and face the response of the faces that
    /// depend on the wavelength alone: for light neither s nor p, for s and for p.
    bands: Vec<Band>,
    tables: Vec<Vec<Option<[Arc<Table>; 3]>>>,
    /// The search index over `faces`, if built, with the faces' bounding boxes.
    index: Option<(Bvh, Vec<Aabb>)>,
}

impl NonSequentialSystem {
    /// An empty system with one surrounding medium.
    pub fn new(surrounding: Medium) -> Self {
        Self {
            media: vec![surrounding],
            faces: Vec::new(),
            start_medium: 0,
            interaction_limit: DEFAULT_INTERACTION_LIMIT,
            branch_limit: DEFAULT_BRANCH_LIMIT,
            split_cutoff: None,
            branch_cutoff: 1e-12,
            threads: 0,
            monitors: Vec::new(),
            bands: Vec::new(),
            tables: Vec::new(),
            index: None,
        }
    }

    /// Adds a medium and returns its index.
    pub fn add_medium(&mut self, medium: Medium) -> usize {
        self.media.push(medium);
        self.media.len() - 1
    }

    /// The index, absorption coefficient and scattering coefficient of a medium (1/mm).
    fn medium(&self, index: usize, wavelength: f64) -> Result<(f64, f64, f64), End> {
        let material = self.media[index].material();
        let fail = |error| End::MaterialUndefined {
            medium: index,
            error,
        };
        let n = material.refractive_index(wavelength).map_err(fail)?;
        let alpha = material.absorption_coefficient(wavelength).map_err(fail)?;
        let scattering = material.scattering_coefficient(wavelength).map_err(fail)?;
        Ok((n, alpha, scattering))
    }

    /// The bands rays may carry ([`Launch::band`]).
    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    /// Sets the bands rays may carry. Call it after the faces are complete.
    pub fn set_bands(&mut self, bands: Vec<Band>) {
        let table = |coating: &Coating, band: &Band, polarization| -> Arc<Table> {
            let rows = band.wavelengths.iter().map(|&wavelength| {
                // These coatings depend on the wavelength alone.
                let incidence = Incidence {
                    wavelength,
                    cos_incidence: 1.0,
                    index_from: 1.0,
                    index_to: 1.0,
                    from_outside: true,
                };
                coating.response_to(&incidence, polarization).map_or(
                    (f64::NAN, f64::NAN, false),
                    |r| {
                        (
                            r.reflectance,
                            r.transmittance,
                            floored(coating, polarization, r.transmittance),
                        )
                    },
                )
            });
            Arc::new(rows.collect())
        };
        self.tables = bands
            .iter()
            .map(|band| {
                self.faces
                    .iter()
                    .map(|face| match &face.role {
                        Role::Refract { coating, .. } if coating.by_wavelength_alone() => {
                            let plain = table(coating, band, None);
                            Some(if matches!(coating, Coating::Pair(_)) {
                                [
                                    plain,
                                    table(coating, band, Some(Polarization::S)),
                                    table(coating, band, Some(Polarization::P)),
                                ]
                            } else {
                                [plain.clone(), plain.clone(), plain]
                            })
                        }
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        self.bands = bands;
    }

    /// Each node's (R, T) of a face's coating for a band, not a number outside its range.
    fn node_responses(
        &self,
        face: usize,
        coating: &Coating,
        incidence: &Incidence,
        band: usize,
        polarization: Option<Polarization>,
    ) -> Result<Arc<Table>, MaterialError> {
        if let Some(Some(known)) = self.tables[band].get(face) {
            let which = match polarization {
                None => 0,
                Some(Polarization::S) => 1,
                Some(Polarization::P) => 2,
            };
            return Ok(known[which].clone());
        }
        let curve = coating.curve(polarization).is_some();
        let rows = self.bands[band]
            .wavelengths
            .iter()
            .map(|&wavelength| {
                let at = Incidence {
                    wavelength,
                    ..*incidence
                };
                match coating.response_to(&at, polarization) {
                    Ok(r) => Ok((
                        r.reflectance,
                        r.transmittance,
                        floored(coating, polarization, r.transmittance),
                    )),
                    Err(_) if curve => Ok((f64::NAN, f64::NAN, false)),
                    Err(error) => Err(error),
                }
            })
            .collect::<Result<Table, MaterialError>>()?;
        Ok(Arc::new(rows))
    }

    /// Builds the search index over the faces. Call it again after changing `faces`;
    /// a stale index (built over a different number of faces) is ignored.
    pub fn build_index(&mut self) {
        let boxes: Vec<Aabb> = self.faces.iter().map(Face::bounds).collect();
        self.index = Some((Bvh::build(&boxes), boxes));
    }

    fn current_index(&self) -> Option<&Bvh> {
        self.index
            .as_ref()
            .map(|(bvh, _)| bvh)
            .filter(|bvh| bvh.len() == self.faces.len())
    }

    /// Faces other than `primary` that the ray meets at the same point (within
    /// [`COINCIDENT`]) and that refract.
    fn coincident(&self, primary: usize, ray: &Ray, distance: f64) -> Vec<(usize, LocalHit)> {
        let point = ray.position + ray.direction * distance;
        let candidates: Vec<usize> = match self.current_index() {
            Some(bvh) => bvh.containing(point),
            None => (0..self.faces.len()).collect(),
        };
        candidates
            .into_iter()
            .filter(|&i| i != primary && matches!(self.faces[i].role, Role::Refract { .. }))
            .filter_map(|i| {
                self.faces[i]
                    .intersect(ray.position, ray.direction)
                    .map(|h| (i, h))
            })
            .filter(|(_, h)| (h.distance - distance).abs() < COINCIDENT)
            .collect()
    }

    /// The nearest face hit by the ray, with the local hit. Faces in `skip` are ignored
    /// within [`COINCIDENT`] of the ray's start, where they were just handled.
    fn nearest(&self, ray: &Ray, skip: &[usize]) -> Option<(usize, LocalHit)> {
        let skipped = |i: usize, hit: &LocalHit| skip.contains(&i) && hit.distance < COINCIDENT;
        if let Some(index) = self.current_index() {
            let mut found: Option<LocalHit> = None;
            let best = index.nearest_within(ray.position, ray.direction, |i, limit| {
                // A hit that could only be skipped must still be seen (its face is
                // ignored there), so the limit never drops below COINCIDENT.
                let hit = self.faces[i].intersect_within(
                    ray.position,
                    ray.direction,
                    limit.max(COINCIDENT),
                )?;
                if skipped(i, &hit) {
                    return None;
                }
                let distance = hit.distance;
                if found.as_ref().is_none_or(|f| distance < f.distance) {
                    found = Some(hit);
                }
                Some(distance)
            })?;
            // `found` holds the hit with the smallest distance seen, which is `best`.
            return found.map(|hit| (best.0, hit));
        }
        self.faces
            .iter()
            .enumerate()
            .filter_map(|(i, face)| face.intersect(ray.position, ray.direction).map(|h| (i, h)))
            .filter(|(i, h)| !skipped(*i, h))
            .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))
    }

    /// Records the monitors a ray crosses over `length` of its way (more than
    /// [`COINCIDENT`] from its start unless `from_start`).
    fn cross(
        &self,
        record: &mut RayRecord,
        medium: usize,
        extinction: f64,
        length: f64,
        from_start: bool,
    ) {
        for (monitor, m) in self.monitors.iter().enumerate() {
            let local = m.placement.inverse();
            let p = local.apply_point(record.ray.position);
            let d = local.apply_vector(record.ray.direction);
            if d.z == 0.0 {
                continue;
            }
            let t = -p.z / d.z;
            let least = if from_start { -COINCIDENT } else { COINCIDENT };
            if t <= least || t > length + COINCIDENT {
                continue;
            }
            let point = (p.x + t * d.x, p.y + t * d.y);
            if point.0.abs() <= m.half_width && point.1.abs() <= m.half_height {
                record.passages.push(Passage {
                    monitor,
                    point,
                    direction: record.ray.direction,
                    power: record.ray.power * (-extinction * t.max(0.0)).exp(),
                    shares: record.shares.clone(),
                    medium,
                    acts: record.acts.len(),
                    floored: record.floored.clone(),
                    along: d.z > 0.0,
                });
            }
        }
    }

    /// Traces one ray along its main branch (children split off it are not followed; see
    /// [`NonSequentialSystem::trace_tree`]).
    pub fn trace(&self, launched: Ray) -> RayRecord {
        let mut children = Vec::new();
        let branch = Branch::root(launched, self.start_medium);
        self.trace_branch(branch, &mut children, &[]).0
    }

    /// Traces one ray along the main path that ends where `wanted` says, its whole way from
    /// the launch in one record. Without a beamsplitter this is [`Self::trace`]. With them,
    /// each may be passed or reflected off; of the paths `wanted` accepts the one with the
    /// most power is given, and where there is none the one transmitted at every
    /// beamsplitter. What leaves the path at a beamsplitter is in `reflected_power`. At
    /// most [`MAXIMUM_BRANCHES`] paths are tried, those meeting fewer beamsplitters first.
    pub fn trace_reaching(&self, launched: Ray, wanted: impl Fn(&RayRecord) -> bool) -> RayRecord {
        let mut routes: std::collections::VecDeque<Vec<bool>> = [Vec::new()].into();
        let mut first: Option<RayRecord> = None;
        let mut best: Option<RayRecord> = None;
        let mut tried = 0;
        while let Some(route) = routes.pop_front() {
            tried += 1;
            let branch = Branch::root(launched, self.start_medium);
            let (record, met) = self.trace_branch(branch, &mut Vec::new(), &route);
            // Every beamsplitter past the route's end was passed; reflect at each in turn.
            for k in route.len()..met {
                if tried + routes.len() < MAXIMUM_BRANCHES {
                    let mut next = route.clone();
                    next.resize(k, false);
                    next.push(true);
                    routes.push_back(next);
                }
            }
            if wanted(&record) && best.as_ref().is_none_or(|b| record.ray.power > b.ray.power) {
                best = Some(record.clone());
            }
            first.get_or_insert(record);
        }
        best.or(first).unwrap_or_else(|| self.trace(launched))
    }

    /// Traces one ray and every ray split off it: the launched ray's record first.
    pub fn trace_tree(&self, launched: Ray) -> Vec<RayRecord> {
        self.trace_tree_from(Launch::new(launched, self.start_medium))
    }

    /// Traces a branch. `route` is what it does at the beamsplitter faces it meets, in
    /// order (`true`: it is reflected, and the transmitted part is not followed); past its
    /// end it is transmitted, the reflection a child. Returns how many it met as well.
    fn trace_branch(
        &self,
        branch: Branch,
        children: &mut Vec<Branch>,
        route: &[bool],
    ) -> (RayRecord, usize) {
        let mut met = 0;
        let record = self.follow(branch, children, route, &mut met);
        (record, met)
    }

    fn follow(
        &self,
        branch: Branch,
        children: &mut Vec<Branch>,
        route: &[bool],
        met: &mut usize,
    ) -> RayRecord {
        let launched = branch.ray;
        let origin = branch.parent.unwrap_or(launched);
        let mut record = RayRecord {
            launched,
            launch: 0,
            ray: launched,
            points: vec![launched.position],
            optical_paths: vec![launched.optical_path],
            end: End::Escaped,
            reflected_power: 0.0,
            below_cutoff_power: 0.0,
            split_power: 0.0,
            unfollowed_power: 0.0,
            absorbed_power: 0.0,
            scattered_power: 0.0,
            deposits: Vec::new(),
            detector_point: None,
            faces: Vec::new(),
            powers: Vec::new(),
            media: Vec::new(),
            face_losses: Vec::new(),
            edge_losses: Vec::new(),
            curve_incidences: Vec::new(),
            outside_curves: Vec::new(),
            band: branch.band,
            shares: branch.shares,
            polarization: branch.polarization,
            acts: branch.acts,
            floored: branch.floored,
            passages: Vec::new(),
            generation: branch.generation,
            child: branch.parent.is_some(),
            origin,
        };
        let mut medium = branch.medium;
        let mut skip: Vec<usize> = branch.skip;
        for step in 0..self.interaction_limit {
            let (index_here, alpha, scattering) = match self.medium(medium, launched.wavelength) {
                Ok(values) => values,
                Err(end) => {
                    record.end = end;
                    return record;
                }
            };
            let found = self.nearest(&record.ray, &skip);
            if !self.monitors.is_empty() {
                let length = found.as_ref().map_or(f64::INFINITY, |(_, h)| h.distance);
                // A launched ray may start on a monitor; one split off was counted there.
                let from_start = step == 0 && !record.child;
                self.cross(&mut record, medium, alpha + scattering, length, from_start);
            }
            let Some((face_index, hit)) = found else {
                record.end = End::Escaped;
                return record;
            };
            let face = &self.faces[face_index];
            // Coincident refracting faces, found before the ray moves.
            let coincident = if matches!(face.role, Role::Refract { .. }) {
                self.coincident(face_index, &record.ray, hit.distance)
            } else {
                Vec::new()
            };
            skip.clear();
            skip.push(face_index);
            skip.extend(coincident.iter().map(|(i, _)| *i));
            let ray = &mut record.ray;

            // Propagate to the hit.
            ray.optical_path += index_here * hit.distance;
            // Beer–Lambert with extinction µa + µs; the loss shared in proportion.
            let extinction = alpha + scattering;
            if extinction > 0.0 {
                let kept = (-extinction * hit.distance).exp();
                let lost = ray.power * (1.0 - kept);
                let (absorbed, scattered) =
                    (lost * alpha / extinction, lost * scattering / extinction);
                record.absorbed_power += absorbed;
                record.scattered_power += scattered;
                match record.deposits.iter_mut().find(|d| d.medium == medium) {
                    Some(d) => {
                        d.absorbed += absorbed;
                        d.scattered += scattered;
                    }
                    None => record.deposits.push(Deposit {
                        medium,
                        absorbed,
                        scattered,
                    }),
                }
                ray.power *= kept;
            }
            ray.position = face.placement.apply_point(hit.point);
            record.points.push(ray.position);
            record.faces.push(face_index);
            record.powers.push(ray.power);
            record.media.push(medium);
            record.optical_paths.push(ray.optical_path);

            let r = hit.point.x.hypot(hit.point.y);
            let outside_clear = |clear: Option<f64>| clear.is_some_and(|c| r > c);
            match &face.role {
                Role::Absorber => {
                    record.end = End::Clipped { face: face_index };
                    return record;
                }
                Role::SoftEdge { inner, outer } => {
                    let kept = if outer > inner {
                        ((outer - r) / (outer - inner)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if kept <= 0.0 {
                        record.end = End::Clipped { face: face_index };
                        return record;
                    }
                    let ray = &mut record.ray;
                    record
                        .edge_losses
                        .push((face_index, ray.power * (1.0 - kept)));
                    ray.power *= kept;
                    continue;
                }
                Role::Detector { detector } => {
                    record.end = End::Detected {
                        face: face_index,
                        detector: *detector,
                    };
                    record.detector_point = Some((hit.point.x, hit.point.y));
                    return record;
                }
                Role::IdealLens {
                    focal_length,
                    clear_radius,
                } => {
                    if outside_clear(*clear_radius) {
                        record.end = End::Clipped { face: face_index };
                        return record;
                    }
                    let to_local = face.placement.inverse();
                    let d = to_local.apply_vector(ray.direction);
                    if d.z.abs() > 1e-15 {
                        let sense = d.z.signum();
                        let (ux, uy) = (d.x / d.z.abs(), d.y / d.z.abs());
                        let f = *focal_length;
                        let (hx, hy) = (hit.point.x, hit.point.y);
                        let (tx, ty) = (ux - hx / f, uy - hy / f);
                        if let Some(new) = Vec3::new(tx, ty, sense).normalized() {
                            ray.direction = face.placement.apply_vector(new);
                        }
                        let incoming = (1.0 + ux * ux + uy * uy).sqrt();
                        let added = f * incoming
                            - (hx * ux + hy * uy) / incoming
                            - f * (1.0 + tx * tx + ty * ty).sqrt();
                        ray.optical_path += index_here * added;
                        record.points.push(ray.position);
                        record.faces.push(face_index);
                        record.powers.push(ray.power);
                        record.media.push(medium);
                        record.optical_paths.push(ray.optical_path);
                    }
                }
                Role::Objective {
                    objective,
                    exit_medium,
                    front_radius,
                } => {
                    let to_local = face.placement.inverse();
                    let exit_index = match self.medium(*exit_medium, launched.wavelength) {
                        Ok((n, _, _)) => n,
                        Err(end) => {
                            record.end = end;
                            return record;
                        }
                    };
                    let passage = objective.pass(
                        hit.point,
                        to_local.apply_vector(ray.direction),
                        launched.wavelength,
                        exit_index,
                    );
                    match passage {
                        Ok(crate::objective::Passage::Leaves { position, .. })
                            if front_radius.is_some_and(|f| position.x.hypot(position.y) > f) =>
                        {
                            // Past the front lens: on the nose's metal.
                            record.end = End::Clipped { face: face_index };
                            return record;
                        }
                        Ok(crate::objective::Passage::Leaves {
                            position,
                            direction,
                            optical_path,
                        }) => {
                            ray.position = face.placement.apply_point(position);
                            ray.direction = face.placement.apply_vector(direction);
                            ray.optical_path += optical_path;
                            // Where it leaves: a second entry for the objective's face.
                            record.points.push(ray.position);
                            record.faces.push(face_index);
                            record.powers.push(ray.power);
                            record.media.push(NO_MEDIUM);
                            record.optical_paths.push(ray.optical_path);
                            medium = *exit_medium;
                            // It leaves from another place: nothing to skip there.
                            skip.clear();
                        }
                        Ok(_) => {
                            record.end = End::Clipped { face: face_index };
                            return record;
                        }
                        Err(error) => {
                            record.end = End::MaterialUndefined {
                                medium: *exit_medium,
                                error,
                            };
                            return record;
                        }
                    }
                }
                Role::ObjectiveFront { objective } => {
                    let to_local = face.placement.inverse();
                    let local = to_local.apply_point(ray.position);
                    let passage = objective.pass_back(
                        local,
                        to_local.apply_vector(ray.direction),
                        launched.wavelength,
                        index_here,
                    );
                    match passage {
                        Ok(crate::objective::Passage::Leaves {
                            position,
                            direction,
                            optical_path,
                        }) => {
                            // `position` is on the pupil plane, `pupil_distance` behind
                            // this face's plane.
                            let pupil = Vec3::new(
                                position.x,
                                position.y,
                                local.z - objective.pupil_distance,
                            );
                            ray.position = face.placement.apply_point(pupil);
                            ray.direction = face.placement.apply_vector(direction);
                            ray.optical_path += optical_path;
                            record.points.push(ray.position);
                            record.faces.push(face_index);
                            record.powers.push(ray.power);
                            record.media.push(NO_MEDIUM);
                            record.optical_paths.push(ray.optical_path);
                            medium = face.negative_medium;
                            skip.clear();
                        }
                        Ok(_) => {
                            record.end = End::Clipped { face: face_index };
                            return record;
                        }
                        Err(error) => {
                            record.end = End::MaterialUndefined { medium, error };
                            return record;
                        }
                    }
                }
                Role::Mirror { clear_radius } => {
                    if outside_clear(*clear_radius) {
                        record.end = End::Clipped { face: face_index };
                        return record;
                    }
                    let normal = face.placement.apply_vector(hit.normal);
                    ray.direction = reflect(ray.direction, normal);
                }
                Role::Refract {
                    coating,
                    clear,
                    splits,
                } => {
                    if clear.is_some_and(|c| !c.contains(hit.point.x, hit.point.y)) {
                        record.end = End::Clipped { face: face_index };
                        return record;
                    }
                    let normal = face.placement.apply_vector(hit.normal);
                    // Which side the ray comes from decides the two media. With coincident
                    // faces, the ray leaves the inside of the body it exits and enters the
                    // inside of the body it enters.
                    let towards_positive = ray.direction.dot(normal) > 0.0;
                    let (mut from, mut to) = if towards_positive {
                        (face.negative_medium, face.positive_medium)
                    } else {
                        (face.positive_medium, face.negative_medium)
                    };
                    for (other, other_hit) in &coincident {
                        let other_face = &self.faces[*other];
                        let other_normal = other_face.placement.apply_vector(other_hit.normal);
                        if ray.direction.dot(other_normal) > 0.0 {
                            // The ray leaves this body.
                            from = other_face.negative_medium;
                        } else {
                            // The ray enters this body.
                            to = other_face.negative_medium;
                        }
                    }
                    let (n1, n2) = match (
                        self.medium(from, launched.wavelength),
                        self.medium(to, launched.wavelength),
                    ) {
                        (Ok((n1, _, _)), Ok((n2, _, _))) => (n1, n2),
                        (Err(end), _) | (_, Err(end)) => {
                            record.end = end;
                            return record;
                        }
                    };
                    match refract(ray.direction, normal, n1, n2) {
                        Refraction::Refracted(direction) => {
                            let incidence = Incidence {
                                wavelength: launched.wavelength,
                                cos_incidence: normal.dot(ray.direction).abs(),
                                index_from: n1,
                                index_to: n2,
                                from_outside: !towards_positive,
                            };
                            // What it does to the ray: of a band, the nodes' mean, with
                            // the shares the two parts then have. A bare or constant face
                            // treats them alike.
                            let by_node = record.band.filter(|_| {
                                !matches!(
                                    coating,
                                    Coating::Uncoated | Coating::Ideal | Coating::Constant { .. }
                                )
                            });
                            let is_curve = coating.curve(None).is_some();
                            let mut parts: Option<(Vec<f64>, Vec<f64>)> = None;
                            let mut at_floor: Vec<bool> = Vec::new();
                            let answer = match by_node {
                                None => coating.response_to(&incidence, record.polarization),
                                Some(band) => self
                                    .node_responses(
                                        face_index,
                                        coating,
                                        &incidence,
                                        band,
                                        record.polarization,
                                    )
                                    .map(|table| {
                                        // Light outside the curve's range stops here.
                                        let mut outside = 0.0;
                                        let mut range: Option<(f64, f64)> = None;
                                        for (k, (r, _, _)) in table.iter().enumerate() {
                                            if r.is_nan() && record.shares[k] > 0.0 {
                                                outside += record.shares[k];
                                                record.shares[k] = 0.0;
                                                let w = self.bands[band].wavelengths[k];
                                                range =
                                                    Some(range.map_or((w, w), |(l, h)| {
                                                        (l.min(w), h.max(w))
                                                    }));
                                            }
                                        }
                                        if let Some(range) = range {
                                            record.outside_curves.push((
                                                face_index,
                                                ray.power * outside,
                                                range,
                                            ));
                                            let left = 1.0 - outside;
                                            // All of it, to rounding: nothing goes on.
                                            if record.shares.iter().all(|s| *s == 0.0) {
                                                ray.power = 0.0;
                                            } else {
                                                ray.power *= left;
                                                let sum: f64 = record.shares.iter().sum();
                                                for s in &mut record.shares {
                                                    *s /= sum;
                                                }
                                            }
                                        }
                                        let (mut r, mut t) = (
                                            Vec::with_capacity(table.len()),
                                            Vec::with_capacity(table.len()),
                                        );
                                        at_floor = table.iter().map(|row| row.2).collect();
                                        for (k, &(rk, tk, _)) in table.iter().enumerate() {
                                            let share = record.shares[k];
                                            let of =
                                                |x: f64| if share > 0.0 { share * x } else { 0.0 };
                                            r.push(of(rk));
                                            t.push(of(tk));
                                        }
                                        let (sum_r, sum_t) =
                                            (r.iter().sum::<f64>(), t.iter().sum::<f64>());
                                        for x in &mut r {
                                            *x /= sum_r.max(f64::MIN_POSITIVE);
                                        }
                                        for x in &mut t {
                                            *x /= sum_t.max(f64::MIN_POSITIVE);
                                        }
                                        parts = Some((r, t));
                                        Response {
                                            reflectance: sum_r,
                                            transmittance: sum_t,
                                        }
                                    }),
                            };
                            let response = match answer {
                                Ok(r) => r,
                                Err(error) => {
                                    record.end = if is_curve {
                                        End::OutsideCurve { face: face_index }
                                    } else {
                                        End::MaterialUndefined { medium: to, error }
                                    };
                                    return record;
                                }
                            };
                            if by_node.is_some() && ray.power <= 0.0 {
                                record.end = End::OutsideCurve { face: face_index };
                                return record;
                            }
                            // What it did, for the account of filters.
                            let acts_here = !matches!(
                                coating,
                                Coating::Uncoated | Coating::Ideal | Coating::Stack(_)
                            );
                            if by_node.is_none() {
                                at_floor = vec![floored(
                                    coating,
                                    record.polarization,
                                    response.transmittance,
                                )];
                            }
                            let (reflected_shares, transmitted_shares) = parts
                                .unwrap_or_else(|| (record.shares.clone(), record.shares.clone()));
                            if is_curve {
                                let c = incidence.cos_incidence;
                                let invariant = n1 * (1.0 - c * c).max(0.0).sqrt();
                                record.curve_incidences.push((face_index, invariant));
                            }
                            if *splits {
                                *met += 1;
                                if route.get(*met - 1) == Some(&true) {
                                    // This path is the reflected one.
                                    record.face_losses.push((
                                        face_index,
                                        ray.power * (1.0 - response.reflectance),
                                    ));
                                    record.absorbed_power += ray.power * response.absorptance();
                                    record.reflected_power += ray.power * response.transmittance;
                                    ray.power *= response.reflectance;
                                    record.shares = reflected_shares;
                                    if acts_here {
                                        record.acts.push(Act {
                                            face: face_index,
                                            reflected: true,
                                            factor: response.reflectance,
                                        });
                                    }
                                    ray.direction = reflect(ray.direction, normal);
                                    medium = from;
                                    continue;
                                }
                            }
                            let reflected = ray.power * response.reflectance;
                            record
                                .face_losses
                                .push((face_index, ray.power * (1.0 - response.transmittance)));
                            record.absorbed_power += ray.power * response.absorptance();
                            let cutoff = self.split_cutoff.or(splits.then_some(self.branch_cutoff));
                            match cutoff {
                                Some(cutoff) if reflected > 0.0 && reflected >= cutoff => {
                                    // The reflected part goes on as a child ray, back into
                                    // the medium it came from.
                                    children.push(Branch {
                                        ray: Ray {
                                            direction: reflect(ray.direction, normal),
                                            power: reflected,
                                            ..*ray
                                        },
                                        medium: from,
                                        generation: branch.generation + usize::from(!splits),
                                        parent: Some(origin),
                                        band: record.band,
                                        shares: reflected_shares,
                                        polarization: record.polarization,
                                        acts: {
                                            let mut acts = record.acts.clone();
                                            if acts_here {
                                                acts.push(Act {
                                                    face: face_index,
                                                    reflected: true,
                                                    factor: response.reflectance,
                                                });
                                            }
                                            acts
                                        },
                                        floored: record.floored.clone(),
                                        skip: skip.clone(),
                                    });
                                    record.split_power += reflected;
                                }
                                Some(_) => record.below_cutoff_power += reflected,
                                None => record.reflected_power += reflected,
                            }
                            ray.power *= response.transmittance;
                            record.shares = transmitted_shares;
                            if acts_here {
                                record.acts.push(Act {
                                    face: face_index,
                                    reflected: false,
                                    factor: response.transmittance,
                                });
                                for (f, now) in record.floored.iter_mut().zip(&at_floor) {
                                    *f |= now;
                                }
                            }
                            ray.direction = direction;
                            medium = to;
                        }
                        Refraction::TotalInternalReflection(direction) => {
                            ray.direction = direction;
                            medium = from;
                        }
                    }
                }
            }
        }
        record.end = End::Stopped;
        record
    }

    /// Traces many rays, and with splitting every ray split off them, and totals their
    /// power.
    pub fn trace_all(&self, rays: impl IntoIterator<Item = Ray>) -> (Vec<RayRecord>, Ledger) {
        self.trace_launches(
            rays.into_iter()
                .map(|ray| Launch::new(ray, self.start_medium)),
        )
    }

    /// As [`Self::trace_all`], each ray starting in its own medium (a source inside a
    /// sample's layer), with the band and the polarisation it carries.
    pub fn trace_launches(
        &self,
        launches: impl IntoIterator<Item = Launch>,
    ) -> (Vec<RayRecord>, Ledger) {
        let launches: Vec<Launch> = launches.into_iter().collect();
        let trees = self.trace_trees(&launches);
        let mut ledger = Ledger::default();
        let mut records = Vec::with_capacity(trees.iter().map(Vec::len).sum());
        // Booked in the rays' order, so the sums do not depend on the threads.
        for (launch, tree) in trees.into_iter().enumerate() {
            for mut record in tree {
                record.launch = launch;
                ledger.add(&record);
                records.push(record);
            }
        }
        (records, ledger)
    }

    /// As [`Self::trace_tree`], for a launch.
    fn trace_tree_from(&self, launch: Launch) -> Vec<RayRecord> {
        let mut root = Branch::root(launch.ray, launch.medium);
        root.band = launch.band.filter(|b| *b < self.bands.len());
        root.shares = root.band.map_or_else(Vec::new, |b| {
            let own = &self.bands[b].shares;
            launch
                .shares
                .filter(|s| s.len() == own.len())
                .unwrap_or_else(|| own.clone())
        });
        if let Some(b) = root.band {
            root.floored = vec![false; self.bands[b].wavelengths.len()];
        }
        root.polarization = launch.polarization;
        let mut pending = vec![root];
        let mut tree = Vec::new();
        while let Some(branch) = pending.pop() {
            if tree.len() + pending.len() < self.branch_limit {
                tree.push(self.trace_branch(branch, &mut pending, &[]).0);
            } else {
                // Followed to its end; what it splits off is booked, not followed.
                let mut off = Vec::new();
                let mut record = self.trace_branch(branch, &mut off, &[]).0;
                let power: f64 = off.iter().map(|b| b.ray.power).sum();
                record.split_power -= power;
                record.unfollowed_power += power;
                tree.push(record);
            }
        }
        tree
    }

    /// The threads to use for `rays` rays.
    #[cfg(not(target_arch = "wasm32"))]
    fn thread_count(&self, rays: usize) -> usize {
        let available = match self.threads {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            n => n,
        };
        // A thread is worth starting for some tens of rays at least.
        available.min(rays / MIN_RAYS_PER_THREAD).max(1)
    }

    /// Every ray's tree, in the rays' order.
    fn trace_trees(&self, rays: &[Launch]) -> Vec<Vec<RayRecord>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let threads = self.thread_count(rays.len());
            if threads > 1 {
                return self.trace_trees_threaded(rays, threads);
            }
        }
        rays.iter()
            .map(|launch| self.trace_tree_from(launch.clone()))
            .collect()
    }

    /// Chunks of rays handed out to `threads` threads as they come free (rays differ a lot
    /// in cost: some leave at once, others split many times), put back in order.
    #[cfg(not(target_arch = "wasm32"))]
    fn trace_trees_threaded(&self, rays: &[Launch], threads: usize) -> Vec<Vec<RayRecord>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let chunk = rays.len().div_ceil(threads * CHUNKS_PER_THREAD).max(1);
        let chunks: Vec<&[Launch]> = rays.chunks(chunk).collect();
        let next = AtomicUsize::new(0);
        let mut done: Vec<(usize, Vec<Vec<RayRecord>>)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let k = next.fetch_add(1, Ordering::Relaxed);
                            let Some(part) = chunks.get(k) else {
                                break;
                            };
                            let trees = part.iter().map(|l| self.trace_tree_from(l.clone()));
                            out.push((k, trees.collect()));
                        }
                        out
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        done.sort_unstable_by_key(|(k, _)| *k);
        done.into_iter().flat_map(|(_, trees)| trees).collect()
    }
}

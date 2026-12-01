//! The vectorial point-spread function behind an ideal objective (M9c2), fed by the traced
//! pupil field and valid in stratified media.
//!
//! A coherent source (a collimated or TEM₀₀ Gaussian beam) is sampled on a square grid of
//! rays and traced. Each ray that reaches the detector through an objective stands for a
//! plane wave in the medium at the focus, and the focal field is their sum: the angular
//! spectrum (Debye) form of the Richards–Wolf integral (B. Richards and E. Wolf, Proc. R.
//! Soc. A 253, 358 (1959)). Across flat layers the transverse wave vector k₀ p, p = n sin θ,
//! is kept, so the integral over the objective's pupil is an integral over p; the layers
//! enter through the phase and Fresnel transmission of each plane wave, which is the
//! stratified-media form of P. Török, P. Varga, Z. Laczik and G. R. Booker (J. Opt. Soc.
//! Am. A 12, 325 (1995)) and, for the phase, of S. F. Gibson and F. Lanni (J. Opt. Soc. Am.
//! A 8, 1601 (1991)). Here both come from the trace itself:
//!
//! - **Amplitude.** A ray's power at the pupil, P, over the pupil area it stands for
//!   (from its neighbours on the grid, so a relay's magnification is included) gives the
//!   plane wave's amplitude |Ã|² = P / (λ₀² n cos θ d²p), with d²p = d²ρ / f² (the sine
//!   condition, ρ the pupil coordinate). By Parseval's theorem the power through a plane
//!   in the focal region is then Σ P, and the result n |E|² is in W/mm²: the irradiance of
//!   a plane wave, and of the focus at low NA. The aplanatic apodization (√cos θ on the
//!   reference sphere) is this same energy balance.
//! - **Polarization.** The pupil field's polarization, given in the objective's own x and
//!   y, splits into its radial (p) and azimuthal (s) parts at each pupil point; the
//!   objective turns the radial part into the meridional direction across the converging
//!   ray and keeps the azimuthal one (Richards and Wolf 1959). At every face the ray
//!   crosses after the objective, the s and p parts are multiplied by the Fresnel
//!   amplitude transmissions there, and an ideal mirror reflects the field as a perfect
//!   conductor would.
//! - **Phase.** The ray's optical path where it reaches the detector, L, fixes the plane
//!   wave's phase there; at a point r the wave's phase is k₀ (L + n s·(r − r₀)). The
//!   objective sets the path so that design rays meet at the design focus in phase, so a
//!   mismatch of the layers appears as the traced path difference.
//!
//! Losses before the pupil are in P. Bulk losses after the objective (absorption and
//! scattering out of the direct beam, µa + µs, in turbid layers) are left out unless
//! [`PsfSettings::attenuated`] is set: then each plane wave carries the ballistic
//! transmission exp(−Σ (µa + µs) L) of its own ray from the objective's front plane to the
//! detector, so the focus is the focus of the light that is still unscattered (M11b).
//! [`Psf::transmission`] gives that transmission averaged over the pupil power either way.
//!
//! **Volume integrals** ([`PsfSettings::volume`], M11b): ∫ I dA and ∫ I² dA over planes
//! across the focus line, and ∫ I² dV over the whole depth, as two-photon excitation in a
//! sample much thicker than the focus needs (C. Xu and W. W. Webb, J. Opt. Soc. Am. B 13,
//! 481 (1996), Eq. (5)). The planes are spaced as z = z_peak + a tan t, t evenly spaced,
//! a the half axial FWHM, so they are dense at the focus and sparse far from it; each is
//! sampled on a square grid that widens with the cone, |z − z_peak| tan θ_max. The sum of
//! discrete plane waves repeats across a plane with period λ₀ / Δp (Δp their spacing in
//! n sin θ), so the planes stop where the cone fills a third of that period, and at least
//! three half axial widths are needed. Beyond them ∫ I² dA is taken as K / (z² + b²)
//! (z from the peak) through the two outermost planes on each side, which is exact for a
//! Gaussian focus and tends to the geometric cone's K / z² far out, and the tails are
//! added in closed form.

use optobench_math::{Complex, Vec3};
use optobench_scene::{Scene, SourceKind};
use optobench_trace::Ray;
use optobench_trace::fresnel_amplitudes;
use optobench_trace::nonsequential::{End, NO_MEDIUM, RayRecord, Role};

/// The polarization of the field at the objective's pupil, in the objective's own frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarization {
    /// Linear along the objective's x axis.
    X,
    /// Linear along its y axis.
    Y,
    /// Circular: (x + i y) / √2.
    Circular,
    /// Radial: along the pupil radius at every point.
    Radial,
    /// Azimuthal: across the pupil radius at every point.
    Azimuthal,
}

/// How to compute a PSF.
#[derive(Debug, Clone, PartialEq)]
pub struct PsfSettings {
    /// Rays across the source's beam (a square grid of `samples`²).
    pub samples: usize,
    /// The pupil field's polarization.
    pub polarization: Polarization,
    /// The axial scan, from and to (mm along the focus line, measured as the detector's z);
    /// by default the span of the rays' axial crossings plus two axial fringes either side.
    pub axial: Option<(f64, f64)>,
    /// Half-width of the lateral profiles (mm); by default 2.5 λ₀ / NA.
    pub lateral: Option<f64>,
    /// Points in the axial scan; by default eight per axial fringe.
    pub points: Option<usize>,
    /// An x–z section through the peak, (columns, rows): across the lateral half-width
    /// along the detector's x, and over the axial scan along the focus line.
    pub section: Option<(usize, usize)>,
    /// Each plane wave attenuated by its ray's ballistic transmission after the objective.
    pub attenuated: bool,
    /// Volume integrals over (planes, points across each plane); see the module notes.
    pub volume: Option<(usize, usize)>,
    /// Intensities on a grid around the peak (M11c, emitters through the excited volume):
    /// (points across, along x and y; points along the focus line; half-extent in widths
    /// of I², `fwhm_squared`), cell centres.
    pub cloud: Option<(usize, usize, f64)>,
}

impl Default for PsfSettings {
    fn default() -> Self {
        Self {
            samples: 128,
            polarization: Polarization::X,
            axial: None,
            lateral: None,
            points: None,
            section: None,
            attenuated: false,
            volume: None,
            cloud: None,
        }
    }
}

/// Integrals of the focus over planes and over the whole depth (detector frame).
#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    /// Per plane: (z (mm), ∫ I dA (W), ∫ I² dA (W²/mm²)), I = n |E|².
    pub planes: Vec<(f64, f64, f64)>,
    /// ∫ I² dV over the whole depth (W²/mm), the tails included.
    pub squared: f64,
    /// Of that, the geometric tails beyond the outermost planes.
    pub tails: f64,
    /// The planes reach this far from the peak on either side (mm).
    pub reach: f64,
}

/// A sampled profile: (position, n |E|²) pairs.
pub type Profile = Vec<(f64, f64)>;

/// An x–z section of the PSF: n |E|² on cells, row by row from the start of the axial
/// scan, each from −x to +x.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Cells across, along the detector's x.
    pub columns: usize,
    /// Cells along the focus line.
    pub rows: usize,
    /// x range, edge to edge (mm, offset from the focus line).
    pub x: (f64, f64),
    /// z range, edge to edge (mm, as the detector's z).
    pub z: (f64, f64),
    /// n |E|² (W/mm²).
    pub values: Vec<f64>,
}

/// The wavefront error of the light reaching the focus, over the source's beam: each
/// ray's optical path to the PSF peak (as the plane wave it stands for), less the
/// power-weighted mean, in waves. Referred to the peak, so tilt and the defocus to it are
/// gone; what is left is aberration (spherical aberration behind a mismatched layer).
#[derive(Debug, Clone, PartialEq)]
pub struct PupilWavefront {
    /// Cells across the beam (the source's grid), along its x.
    pub columns: usize,
    /// Cells along its y.
    pub rows: usize,
    /// x range at the source, edge to edge (mm).
    pub x: (f64, f64),
    /// y range at the source (mm).
    pub y: (f64, f64),
    /// Optical path difference (waves), row by row from −y, each from −x; NaN where no
    /// ray reached the focus.
    pub values: Vec<f64>,
    /// Power-weighted RMS (waves).
    pub rms: f64,
    /// Greatest minus least (waves).
    pub peak_to_valley: f64,
}

/// The PSF near a detector, in the detector's frame (+z its axis, z = 0 its plane).
#[derive(Debug, Clone, PartialEq)]
pub struct Psf {
    /// Vacuum wavelength (µm).
    pub wavelength: f64,
    /// Index of the medium at the focus.
    pub index: f64,
    /// The largest n sin θ of the plane waves that arrive (to the focus line).
    pub na: f64,
    /// Power at the pupil of the rays that arrive (W).
    pub power: f64,
    /// Rays (plane waves) in the sum.
    pub rays: usize,
    /// Where the intensity is greatest (mm, detector frame).
    pub peak: Vec3,
    /// n |E|² there (W/mm²).
    pub peak_intensity: f64,
    /// The peak over that of the same pupil field brought to focus in phase.
    pub strehl: f64,
    /// Full widths at half maximum through the peak: along the detector's x and y, and
    /// along the focus line (mm); `None` where the profile does not fall to half.
    pub fwhm: (Option<f64>, Option<f64>, Option<f64>),
    /// The same for I², the two-photon excitation: where I falls to 1/√2 of its peak.
    pub fwhm_squared: (Option<f64>, Option<f64>, Option<f64>),
    /// The ballistic transmission after the objective, averaged over the pupil power
    /// (1 where nothing absorbs or scatters).
    pub transmission: f64,
    /// The focus line: through the rays' power-weighted centre on the detector plane,
    /// along their mean direction (unit, detector frame).
    pub line: (Vec3, Vec3),
    /// The axial scan: (z, n |E|²) along the focus line.
    pub axial: Profile,
    /// The lateral profiles through the peak along the detector's x and y: (offset,
    /// n |E|²).
    pub lateral: (Profile, Profile),
    /// The axial crossings of the rays with the focus line: least and greatest z (mm),
    /// the geometric span of the focus.
    pub crossings: (f64, f64),
    /// The x–z section, if asked for.
    pub section: Option<Section>,
    /// The wavefront error over the beam, referred to the peak.
    pub wavefront: PupilWavefront,
    /// Volume integrals, if asked for.
    pub volume: Option<Volume>,
    /// Intensities on a grid around the peak, if asked for: the grid's cell centres
    /// (detector frame) and n |E|² there (W/mm²).
    pub cloud: Vec<(Vec3, f64)>,
    /// The volume of one cell of that grid (mm³).
    pub cloud_cell: f64,
}

/// A complex 3-vector.
type Field = [Complex; 3];

fn scale(e: Field, s: Complex) -> Field {
    [e[0] * s, e[1] * s, e[2] * s]
}

fn along(v: Vec3, s: Complex) -> Field {
    [s * v.x, s * v.y, s * v.z]
}

fn add(a: Field, b: Field) -> Field {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// e · v (no conjugate).
fn dot(e: Field, v: Vec3) -> Complex {
    e[0] * v.x + e[1] * v.y + e[2] * v.z
}

/// A plane wave of the focal field: E(r) = amplitude · exp(i (phase + k·r)).
#[derive(Debug, Clone, Copy)]
struct Wave {
    amplitude: Field,
    phase: f64,
    k: Vec3,
}

/// The field of all waves at `r` (detector frame).
fn field(waves: &[Wave], r: Vec3) -> Field {
    let mut e = [Complex::ZERO; 3];
    for w in waves {
        let (s, c) = (w.phase + w.k.dot(r)).sin_cos();
        let f = Complex::new(c, s);
        e = add(e, scale(w.amplitude, f));
    }
    e
}

fn intensity(waves: &[Wave], index: f64, r: Vec3) -> f64 {
    let e = field(waves, r);
    index * (e[0].norm_squared() + e[1].norm_squared() + e[2].norm_squared())
}

/// The field after a face where the ray goes from direction `d_in` in index `n_in` to
/// `d_out` in `n_out`: Fresnel transmission of its s and p parts, or a perfect mirror.
fn across(e: Field, d_in: Vec3, n_in: f64, d_out: Vec3, n_out: f64) -> Field {
    if (n_in - n_out).abs() < 1e-12 {
        let turn = d_out - d_in;
        let Some(normal) = turn.normalized().filter(|_| turn.length() > 1e-12) else {
            return e; // no face to speak of (a detector, a dummy plane)
        };
        // A perfect conductor: E' = 2 (E·N) N − E.
        return add(
            along(normal, dot(e, normal) * 2.0),
            scale(e, Complex::real(-1.0)),
        );
    }
    // Vector Snell's law: n_out d_out − n_in d_in lies along the normal.
    let difference = d_out * n_out - d_in * n_in;
    let mut normal = if difference.length() > 1e-12 * n_in {
        difference.normalized().unwrap_or(d_in)
    } else {
        d_in
    };
    if normal.dot(d_in) < 0.0 {
        normal = -normal;
    }
    let cos_in = normal.dot(d_in).clamp(0.0, 1.0);
    let Some(t) = fresnel_amplitudes(cos_in, n_in, n_out) else {
        return [Complex::ZERO; 3]; // totally reflected
    };
    let s = d_in.cross(normal);
    let Some(s) = s.normalized().filter(|_| s.length() > 1e-9) else {
        // Normal incidence: s and p alike.
        return scale(e, Complex::real(t.transmission_s));
    };
    let (p_in, p_out) = (s.cross(d_in), s.cross(d_out));
    add(
        along(s, dot(e, s) * t.transmission_s),
        along(p_out, dot(e, p_in) * t.transmission_p),
    )
}

/// The index between points k and k + 1 of a record (from the optical path) and the
/// direction there.
fn segment(record: &RayRecord, k: usize) -> Option<(Vec3, f64)> {
    let step = record.points[k + 1] - record.points[k];
    let length = step.length();
    if length <= 0.0 {
        return None;
    }
    let index = (record.optical_paths[k + 1] - record.optical_paths[k]) / length;
    Some((step.normalized()?, index))
}

/// A traced ray that reached the detector through the objective.
struct Arrived {
    cell: (usize, usize),
    record: RayRecord,
    /// The record's hit index at the pupil.
    pupil_hit: usize,
    /// Pupil coordinate (objective frame, mm).
    pupil: (f64, f64),
}

/// Golden-section search for the greatest value of `f` on [a, b].
fn maximise(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64, tolerance: f64) -> f64 {
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let mut c = b - g * (b - a);
    let mut d = a + g * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    while (b - a).abs() > tolerance {
        if fc > fd {
            b = d;
            d = c;
            fd = fc;
            c = b - g * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + g * (b - a);
            fd = f(d);
        }
    }
    0.5 * (a + b)
}

/// Where `f` falls to `level` going from `from` in steps of `step` (sign gives the side),
/// refined by bisection; `None` within `limit` steps.
fn falls_to(f: &dyn Fn(f64) -> f64, level: f64, from: f64, step: f64, limit: usize) -> Option<f64> {
    let mut inside = from;
    for _ in 0..limit {
        let next = inside + step;
        if f(next) < level {
            let (mut a, mut b) = (inside, next);
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if f(m) < level {
                    b = m;
                } else {
                    a = m;
                }
            }
            return Some(0.5 * (a + b));
        }
        inside = next;
    }
    None
}

/// The PSF of source `source` (index into the scene's sources; a collimated or Gaussian
/// beam) through the scene's objective near detector `detector`.
pub fn psf(
    scene: &Scene,
    source: usize,
    detector: usize,
    settings: &PsfSettings,
) -> Result<Psf, String> {
    let src = scene.sources.get(source).ok_or("no such source")?;
    let det = scene.detectors.get(detector).ok_or("no such detector")?;
    if !src.spectrum.is_empty() {
        return Err(format!(
            "source `{}` has a spectrum; the PSF is for one wavelength",
            src.id
        ));
    }
    // The beam's irradiance profile (per unit power) and the half-width of the grid.
    let (half, profile): (f64, Box<dyn Fn(f64) -> f64>) = match src.kind {
        SourceKind::Collimated { diameter } => {
            let a = diameter / 2.0;
            let level = 1.0 / (core::f64::consts::PI * a * a);
            (a, Box::new(move |r: f64| if r <= a { level } else { 0.0 }))
        }
        SourceKind::Gaussian {
            waist_diameter,
            m_squared,
            ..
        } => {
            if (m_squared - 1.0).abs() > 1e-9 {
                return Err(format!(
                    "source `{}`: the PSF needs a coherent TEM₀₀ beam (M² = 1), not M² = {m_squared}",
                    src.id
                ));
            }
            let w = waist_diameter / 2.0;
            let level = 2.0 / (core::f64::consts::PI * w * w);
            // Out to 2w the beam holds all but e⁻⁸ of its power.
            (
                2.0 * w,
                Box::new(move |r: f64| level * (-2.0 * r * r / (w * w)).exp()),
            )
        }
        _ => {
            return Err(format!(
                "source `{}`: the PSF needs a coherent beam, a collimated or Gaussian source",
                src.id
            ));
        }
    };
    let n = settings.samples.max(8);
    let h = 2.0 * half / n as f64;
    let built = scene.build().map_err(|e| e.to_string())?;
    let [ax, ay, az] = src.frame.axes();
    let origin = src.frame.origin();

    // Trace the grid; keep the rays that reach the detector through an objective.
    let mut objective_face: Option<usize> = None;
    let mut arrived: Vec<Arrived> = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let u = -half + (i as f64 + 0.5) * h;
            let v = -half + (j as f64 + 0.5) * h;
            let level = profile(u.hypot(v));
            if level <= 0.0 {
                continue;
            }
            let Some(ray) = Ray::new(
                origin + ax * u + ay * v,
                az,
                src.wavelength,
                src.power * level * h * h,
            ) else {
                return Err("a source axis of zero length".into());
            };
            let record = built.system.trace_reaching(ray, |r| {
                matches!(r.end, End::Detected { detector: d, .. } if d == detector)
                    && r.faces
                        .iter()
                        .any(|&f| matches!(built.system.faces[f].role, Role::Objective { .. }))
            });
            let End::Detected { detector: d, .. } = record.end else {
                continue;
            };
            if d != detector {
                continue;
            }
            let Some(k) = record
                .faces
                .iter()
                .position(|&f| matches!(built.system.faces[f].role, Role::Objective { .. }))
            else {
                continue;
            };
            let face = record.faces[k];
            match objective_face {
                None => objective_face = Some(face),
                Some(f) if f != face => {
                    return Err("rays reach the detector through different objectives".into());
                }
                Some(_) => {}
            }
            // Pupil arrival, then the departure from the front plane, then onwards.
            if record.faces.get(k + 1) != Some(&face) || record.points.len() < k + 4 {
                continue;
            }
            let local = built.system.faces[face]
                .placement
                .inverse()
                .apply_point(record.points[k + 1]);
            arrived.push(Arrived {
                cell: (i, j),
                record,
                pupil_hit: k,
                pupil: (local.x, local.y),
            });
        }
    }
    let face = objective_face.ok_or_else(|| {
        format!(
            "no ray of source `{}` reaches detector `{}` through an objective",
            src.id, det.id
        )
    })?;
    if arrived.len() < 3 {
        return Err("too few rays reach the detector for a PSF".into());
    }
    let objective_face = &built.system.faces[face];
    let Role::Objective { objective, .. } = &objective_face.role else {
        return Err("not an objective".into());
    };
    let f = objective.focal_length;
    let placement = objective_face.placement;
    let (ex, ey, ez) = (
        placement.apply_vector(Vec3::X),
        placement.apply_vector(Vec3::Y),
        placement.apply_vector(Vec3::Z),
    );

    // Pupil area per grid cell, from the neighbours on the grid.
    let mut grid: Vec<Option<usize>> = vec![None; n * n];
    for (a, r) in arrived.iter().enumerate() {
        grid[r.cell.0 * n + r.cell.1] = Some(a);
    }
    let at = |i: isize, j: isize| -> Option<(f64, f64)> {
        if i < 0 || j < 0 || i >= n as isize || j >= n as isize {
            return None;
        }
        grid[i as usize * n + j as usize].map(|a| arrived[a].pupil)
    };
    let derivative = |i: isize, j: isize, di: isize, dj: isize| -> Option<(f64, f64)> {
        let here = at(i, j)?;
        match (at(i + di, j + dj), at(i - di, j - dj)) {
            (Some(p), Some(m)) => Some(((p.0 - m.0) / 2.0, (p.1 - m.1) / 2.0)),
            (Some(p), None) => Some((p.0 - here.0, p.1 - here.1)),
            (None, Some(m)) => Some((here.0 - m.0, here.1 - m.1)),
            (None, None) => None,
        }
    };
    let areas: Vec<Option<f64>> = arrived
        .iter()
        .map(|r| {
            let (i, j) = (r.cell.0 as isize, r.cell.1 as isize);
            let du = derivative(i, j, 1, 0)?;
            let dv = derivative(i, j, 0, 1)?;
            Some((du.0 * dv.1 - du.1 * dv.0).abs())
        })
        .collect();
    let mut known: Vec<f64> = areas.iter().flatten().copied().collect();
    known.sort_by(f64::total_cmp);
    let typical = known.get(known.len() / 2).copied().ok_or("no pupil area")?;

    // The plane waves, in the detector's frame.
    let wavelength = src.wavelength * 1e-3; // mm
    let k0 = 2.0 * core::f64::consts::PI / wavelength;
    let frame = det.frame;
    let reference = arrived[0]
        .record
        .optical_paths
        .last()
        .copied()
        .unwrap_or(0.0);
    let mut waves: Vec<Wave> = Vec::with_capacity(arrived.len());
    let mut directions: Vec<(Vec3, Vec3, f64)> = Vec::with_capacity(arrived.len()); // point, direction, power
    let mut cells: Vec<(usize, usize)> = Vec::with_capacity(arrived.len());
    let mut index: Option<f64> = None;
    let mut power = 0.0;
    let mut transmitted = 0.0;
    for (r, area) in arrived.iter().zip(&areas) {
        let record = &r.record;
        let k = r.pupil_hit;
        let p_pupil = record.powers[k];
        let d2p = area.unwrap_or(typical) / (f * f);
        // Pupil polarization, split into radial (p) and azimuthal (s) parts.
        let rho = r.pupil.0.hypot(r.pupil.1);
        let (c, s) = if rho > 1e-12 * f {
            (r.pupil.0 / rho, r.pupil.1 / rho)
        } else {
            (1.0, 0.0)
        };
        let (px, py) = match settings.polarization {
            Polarization::X => (Complex::ONE, Complex::ZERO),
            Polarization::Y => (Complex::ZERO, Complex::ONE),
            Polarization::Circular => (
                Complex::real(core::f64::consts::FRAC_1_SQRT_2),
                Complex::new(0.0, core::f64::consts::FRAC_1_SQRT_2),
            ),
            Polarization::Radial => (Complex::real(c), Complex::real(s)),
            Polarization::Azimuthal => (Complex::real(-s), Complex::real(c)),
        };
        let e_radial = px * c + py * s;
        let e_azimuthal = py * c - px * s;
        let azimuthal = ex * (-s) + ey * c;
        // Leaving the front plane (segment from the departure point).
        let Some((d1, n1)) = segment(record, k + 2) else {
            continue;
        };
        let meridional = azimuthal.cross(d1);
        let cos1 = d1.dot(ez);
        if cos1 <= 0.0 {
            continue;
        }
        // Ballistic transmission from the front plane to the detector.
        let last = record.points.len() - 2; // the segment that ends on the detector
        let mut extinction = 0.0;
        for m in (k + 2)..=last {
            let medium = record.media.get(m).copied().unwrap_or(NO_MEDIUM);
            if medium == NO_MEDIUM {
                continue;
            }
            let material = built.system.media[medium].material();
            let (Ok(a), Ok(b)) = (
                material.absorption_coefficient(src.wavelength),
                material.scattering_coefficient(src.wavelength),
            ) else {
                continue;
            };
            extinction += (a + b) * (record.points[m + 1] - record.points[m]).length();
        }
        let kept = (-extinction).exp();
        transmitted += p_pupil * kept;
        let carried = if settings.attenuated { kept } else { 1.0 };
        let amplitude = (p_pupil * carried / (wavelength * wavelength * n1 * cos1 * d2p)).sqrt();
        let mut e = add(along(meridional, e_radial), along(azimuthal, e_azimuthal));
        e = scale(e, Complex::real(amplitude));
        // Every face after the objective.
        let (mut d, mut n_here) = (d1, n1);
        for m in (k + 3)..=last {
            let Some((d_next, n_next)) = segment(record, m) else {
                continue;
            };
            e = across(e, d, n_here, d_next, n_next);
            d = d_next;
            n_here = n_next;
        }
        match index {
            None => index = Some(n_here),
            Some(n0) if (n0 - n_here).abs() > 1e-9 => {
                return Err("rays reach the detector through different media".into());
            }
            Some(_) => {}
        }
        // To the detector's frame.
        let point = frame.to_local_point(record.points[last + 1]);
        let direction = frame.to_local_vector(d);
        let to_local = |v: Field| -> Field {
            let re = frame.to_local_vector(Vec3::new(v[0].re, v[1].re, v[2].re));
            let im = frame.to_local_vector(Vec3::new(v[0].im, v[1].im, v[2].im));
            [
                Complex::new(re.x, im.x),
                Complex::new(re.y, im.y),
                Complex::new(re.z, im.z),
            ]
        };
        let path = record.optical_paths[last + 1] - reference;
        let kv = direction * (k0 * n_here);
        waves.push(Wave {
            amplitude: scale(to_local(e), Complex::real(d2p)),
            phase: k0 * path - kv.dot(point),
            k: kv,
        });
        directions.push((point, direction, p_pupil));
        cells.push(r.cell);
        power += p_pupil;
    }
    let index = index.ok_or("no ray reaches the detector")?;

    // The focus line: through the power-weighted centre, along the mean direction.
    let (mut centre, mut mean) = (Vec3::ZERO, Vec3::ZERO);
    for (p, d, w) in &directions {
        centre = centre + *p * (*w / power);
        mean = mean + *d * *w;
    }
    let mean = mean.normalized().ok_or("the rays cancel in direction")?;
    if mean.z.abs() < 1e-6 {
        return Err("the light runs along the detector plane".into());
    }
    let on_line = |z: f64| centre + mean * ((z - centre.z) / mean.z);
    let along_line = |z: f64| intensity(&waves, index, on_line(z));
    // Aperture and axial crossings with the line.
    let mut na: f64 = 0.0;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let slope = |d: Vec3| (d.x / d.z, d.y / d.z);
    let line_slope = slope(mean);
    for (p, d, _) in &directions {
        let cos = d.dot(mean).clamp(-1.0, 1.0);
        na = na.max(index * (1.0 - cos * cos).sqrt());
        let q0 = (p.x - centre.x, p.y - centre.y);
        let s = slope(*d);
        let g = (s.0 - line_slope.0, s.1 - line_slope.1);
        let gg = g.0 * g.0 + g.1 * g.1;
        if gg > 1e-18 {
            let z = -(q0.0 * g.0 + q0.1 * g.1) / gg;
            low = low.min(z);
            high = high.max(z);
        }
    }
    if !low.is_finite() {
        (low, high) = (0.0, 0.0);
    }
    if na <= 0.0 {
        return Err("the light at the detector is not converging".into());
    }
    let cos_max = (1.0 - (na / index).powi(2)).max(0.0).sqrt();
    let fringe = wavelength / (index * (1.0 - cos_max)); // axial period of the focus
    let (from, to) = settings
        .axial
        .unwrap_or((low - 2.0 * fringe, high + 2.0 * fringe));
    if to <= from {
        return Err("the axial scan runs from low to high".into());
    }
    let points = settings
        .points
        .unwrap_or(((to - from) / (fringe / 8.0)).ceil() as usize + 1)
        .clamp(3, 100_001);
    let step = (to - from) / (points - 1) as f64;
    let axial: Vec<(f64, f64)> = (0..points)
        .map(|i| {
            let z = from + step * i as f64;
            (z, along_line(z))
        })
        .collect();
    let best = (0..points)
        .max_by(|&a, &b| axial[a].1.total_cmp(&axial[b].1))
        .unwrap_or(0);
    let z_peak = maximise(
        &along_line,
        axial[best.saturating_sub(1)].0,
        axial[(best + 1).min(points - 1)].0,
        1e-6 * fringe,
    );
    let peak = on_line(z_peak);
    let peak_intensity = intensity(&waves, index, peak);

    // Widths through the peak, found on the field itself.
    let lateral_scale = wavelength / na;
    let width = |direction: Vec3, scale: f64, fraction: f64| -> Option<f64> {
        let f = |t: f64| intensity(&waves, index, peak + direction * t);
        let level = peak_intensity * fraction;
        let step = scale / 16.0;
        let right = falls_to(&f, level, 0.0, step, 400)?;
        let left = falls_to(&f, level, 0.0, -step, 400)?;
        Some(right - left)
    };
    let widths = |fraction: f64| {
        (
            width(Vec3::X, lateral_scale, fraction),
            width(Vec3::Y, lateral_scale, fraction),
            width(mean, fringe, fraction).map(|w| w * mean.z.abs()),
        )
    };
    let fwhm = widths(0.5);
    let fwhm_squared = widths(core::f64::consts::FRAC_1_SQRT_2);
    let half_width = settings.lateral.unwrap_or(2.5 * lateral_scale);
    let lateral_points = 81;
    let profile = |direction: Vec3| -> Vec<(f64, f64)> {
        (0..lateral_points)
            .map(|i| {
                let t = -half_width + 2.0 * half_width * i as f64 / (lateral_points - 1) as f64;
                (t, intensity(&waves, index, peak + direction * t))
            })
            .collect()
    };
    let lateral = (profile(Vec3::X), profile(Vec3::Y));
    let section = settings.section.map(|(columns, rows)| {
        let (columns, rows) = (columns.max(2), rows.max(2));
        let mut values = Vec::with_capacity(columns * rows);
        for j in 0..rows {
            let z = from + (to - from) * (j as f64 + 0.5) / rows as f64;
            let base = on_line(z);
            for i in 0..columns {
                let x = -half_width + 2.0 * half_width * (i as f64 + 0.5) / columns as f64;
                values.push(intensity(&waves, index, base + Vec3::X * x));
            }
        }
        Section {
            columns,
            rows,
            x: (-half_width, half_width),
            z: (from, to),
            values,
        }
    });

    // The wavefront error: each wave's optical path to the peak, less the mean.
    let paths: Vec<f64> = waves
        .iter()
        .map(|w| (w.phase + w.k.dot(peak)) / k0)
        .collect();
    let weights: Vec<f64> = directions.iter().map(|d| d.2).collect();
    let piston = paths.iter().zip(&weights).map(|(p, w)| p * w).sum::<f64>() / power;
    let mut values = vec![f64::NAN; n * n];
    let (mut least, mut greatest, mut square) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for ((p, w), (i, j)) in paths.iter().zip(&weights).zip(&cells) {
        let waves_off = (p - piston) / wavelength;
        values[j * n + i] = waves_off;
        least = least.min(waves_off);
        greatest = greatest.max(waves_off);
        square += w * waves_off * waves_off;
    }
    let wavefront = PupilWavefront {
        columns: n,
        rows: n,
        x: (-half, half),
        y: (-half, half),
        values,
        rms: (square / power).sqrt(),
        peak_to_valley: greatest - least,
    };

    // A grid of intensities around the peak, ± `extent` widths of I² each way.
    let (mut cloud, mut cloud_cell) = (Vec::new(), 0.0);
    if let Some((across, along, extent)) = settings.cloud {
        let (across, along) = (across.max(1), along.max(1));
        let wx = fwhm_squared.0.or(fwhm.0).unwrap_or(lateral_scale);
        let wy = fwhm_squared.1.or(fwhm.1).unwrap_or(lateral_scale);
        let wz = fwhm_squared.2.or(fwhm.2).unwrap_or(fringe);
        let offset =
            |k: usize, n: usize, w: f64| extent * w * (-1.0 + (2 * k + 1) as f64 / n as f64);
        for k in 0..along {
            let dz = offset(k, along, wz);
            let centre = peak + mean * (dz / mean.z);
            for j in 0..across {
                for i in 0..across {
                    let r = centre + Vec3::new(offset(i, across, wx), offset(j, across, wy), 0.0);
                    cloud.push((r, intensity(&waves, index, r)));
                }
            }
        }
        cloud_cell = (2.0 * extent).powi(3) * wx * wy * wz / (across * across * along) as f64;
    }

    let volume = match settings.volume {
        None => None,
        Some((planes, across)) => {
            let spacing = typical.sqrt() / f; // Δp between neighbouring plane waves
            let half_axial = fwhm.2.unwrap_or(fringe) / 2.0;
            Some(volume_integrals(
                &waves,
                index,
                &VolumeGrid {
                    peak,
                    line: mean,
                    half_axial,
                    near: settings.lateral.unwrap_or(2.5 * lateral_scale),
                    cone: na / (index * index - na * na).max(1e-12).sqrt(),
                    period: wavelength / spacing,
                    planes: planes.max(4),
                    across: across.max(4),
                },
            )?)
        }
    };

    // The same pupil field in phase.
    let in_phase = waves
        .iter()
        .fold([Complex::ZERO; 3], |e, w| add(e, w.amplitude));
    let ideal = index
        * (in_phase[0].norm_squared() + in_phase[1].norm_squared() + in_phase[2].norm_squared());
    let strehl = if ideal > 0.0 {
        peak_intensity / ideal
    } else {
        0.0
    };

    Ok(Psf {
        wavelength: src.wavelength,
        index,
        na,
        power,
        rays: waves.len(),
        peak,
        peak_intensity,
        strehl,
        fwhm,
        fwhm_squared,
        transmission: if power > 0.0 {
            transmitted / power
        } else {
            1.0
        },
        line: (centre, mean),
        axial,
        lateral,
        crossings: (low, high),
        section,
        wavefront,
        volume,
        cloud,
        cloud_cell,
    })
}

/// Where and how finely to integrate a focus.
struct VolumeGrid {
    peak: Vec3,
    /// The focus line's direction (unit, detector frame).
    line: Vec3,
    /// Half the axial FWHM (mm): the scale of the plane spacing.
    half_axial: f64,
    /// The half-width of a plane at the peak (mm).
    near: f64,
    /// tan θ_max of the cone.
    cone: f64,
    /// The period λ₀ / Δp of the discrete plane-wave sum (mm).
    period: f64,
    planes: usize,
    across: usize,
}

/// ∫ I dA and ∫ I² dA over planes z = const across the focus line, and ∫ I² dV with the
/// geometric tails (see the module notes).
fn volume_integrals(waves: &[Wave], index: f64, grid: &VolumeGrid) -> Result<Volume, String> {
    let a = grid.half_axial.max(1e-12);
    // The cone may fill a third of the period at the outermost planes.
    let reach = (grid.period / 3.0 - grid.near).max(0.0) / (2.0 * grid.cone.max(1e-12));
    if reach < 3.0 * a {
        return Err(format!(
            "too few rays for the volume integral: the plane-wave sum repeats every {:.3} µm, \
             which limits the depth to ±{:.3} µm, less than 3 half axial widths ({:.3} µm); \
             raise `samples`",
            grid.period * 1e3,
            reach * 1e3,
            3.0 * a * 1e3
        ));
    }
    let t_max = (reach / a).atan();
    let dt = 2.0 * t_max / grid.planes as f64;
    let along = |dz: f64| grid.peak + grid.line * (dz / grid.line.z);
    let mut planes = Vec::with_capacity(grid.planes);
    let mut squared = 0.0;
    let n = grid.across;
    let mut row = vec![[Complex::ZERO; 3]; n * n];
    for p in 0..grid.planes {
        let t = -t_max + (p as f64 + 0.5) * dt;
        let dz = a * t.tan();
        let centre = along(dz);
        let half = grid.near + dz.abs() * grid.cone;
        let h = 2.0 * half / n as f64;
        let x0 = centre.x - half + 0.5 * h;
        let y0 = centre.y - half + 0.5 * h;
        for e in row.iter_mut() {
            *e = [Complex::ZERO; 3];
        }
        // E(x_i, y_j) = Σ_w A_w exp(i (φ_w + k_z z)) exp(i k_x x_i) exp(i k_y y_j).
        let mut along_x = vec![Complex::ZERO; n];
        for w in waves {
            let (s0, c0) = (w.phase + w.k.x * x0 + w.k.y * y0 + w.k.z * centre.z).sin_cos();
            let start = Complex::new(c0, s0);
            let (sx, cx) = (w.k.x * h).sin_cos();
            let (sy, cy) = (w.k.y * h).sin_cos();
            let (step_x, step_y) = (Complex::new(cx, sx), Complex::new(cy, sy));
            let mut f = Complex::ONE;
            for value in along_x.iter_mut() {
                *value = f;
                f = f * step_x;
            }
            let mut g = start;
            for j in 0..n {
                let base = scale(w.amplitude, g);
                let cells = &mut row[j * n..(j + 1) * n];
                for (cell, &fx) in cells.iter_mut().zip(&along_x) {
                    cell[0] = cell[0] + base[0] * fx;
                    cell[1] = cell[1] + base[1] * fx;
                    cell[2] = cell[2] + base[2] * fx;
                }
                g = g * step_y;
            }
        }
        let (mut first, mut second) = (0.0, 0.0);
        for e in &row {
            let i = index * (e[0].norm_squared() + e[1].norm_squared() + e[2].norm_squared());
            first += i;
            second += i * i;
        }
        let area = h * h;
        let (first, second) = (first * area, second * area);
        // dz = a sec²t dt, measured along the detector's z.
        squared += second * a / (t.cos() * t.cos()) * dt;
        planes.push((centre.z, first, second));
    }
    // The tails beyond the outermost planes: Q(z) = K / (z² + b²) through the two
    // outermost planes on each side (exact for a Gaussian focus, and K / z² far out);
    // ∫_Z^∞ K / (z² + b²) dz = (K / b) (π/2 − atan(Z / b)), or K / Z if b² comes out ≤ 0.
    let tail = |outer: &(f64, f64, f64), inner: &(f64, f64, f64)| {
        let (z1, z2) = ((outer.0 - grid.peak.z).abs(), (inner.0 - grid.peak.z).abs());
        let (q1, q2) = (outer.2, inner.2);
        let b2 = if q1 > q2 || q1 <= 0.0 || q2 <= 0.0 {
            -1.0
        } else {
            (q1 * z1 * z1 - q2 * z2 * z2) / (q2 - q1)
        };
        if b2 > 0.0 {
            let b = b2.sqrt();
            let k = q1 * (z1 * z1 + b2);
            k / b * (core::f64::consts::FRAC_PI_2 - (reach / b).atan())
        } else {
            q1 * z1 * z1 / reach
        }
    };
    let count = planes.len();
    let tails = if count >= 4 {
        tail(&planes[0], &planes[1]) + tail(&planes[count - 1], &planes[count - 2])
    } else {
        0.0
    };
    Ok(Volume {
        planes,
        squared: squared + tails,
        tails,
        reach,
    })
}

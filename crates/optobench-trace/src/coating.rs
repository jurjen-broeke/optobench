//! Coatings: what fraction of the power an interface reflects, transmits and absorbs.
//!
//! - [`Coating::Uncoated`]: the bare interface, Fresnel's equations.
//! - [`Coating::Ideal`]: a perfect anti-reflection coating (all transmitted).
//! - [`Coating::Stack`]: a thin-film stack, by the characteristic-matrix method (H. A.
//!   Macleod, Thin-Film Optical Filters, 4th ed., ch. 2; Born & Wolf, Principles of
//!   Optics, 7th ed., ch. 1). Layers have complex indices N = n − ik, so absorbing layers
//!   work; s and p are computed separately and averaged for unpolarised light.
//! - [`Coating::Curve`]: measured reflectance and transmittance against wavelength, as
//!   vendors publish for filters, dichroics and beamsplitters. Between its points T is
//!   interpolated in optical density (see [`CoatingCurve::at`]). Taken as independent of
//!   the angle of incidence, which holds near the angle the curve is for, unless it has an
//!   effective index ([`CoatingCurve::with_angle_shift`]).
//! - [`Coating::Constant`]: the same R and T everywhere.
//! - [`Coating::Bands`]: an ideal filter, from typed bands.
//!
//! In every case reflectance + transmittance + absorptance = 1.

use std::sync::Arc;

use optobench_materials::{MaterialError, Medium};
use optobench_math::Complex;

use crate::interaction::fresnel_power;

/// One layer of a thin-film stack.
#[derive(Debug, Clone)]
pub struct Layer {
    /// Physical thickness (µm, like wavelengths).
    pub thickness: f64,
    /// The layer material (its n and k are used).
    pub material: Medium,
}

/// A thin-film stack. Layers are listed from the face's outer side (the side its normal
/// points to, its positive medium) to the substrate (its negative medium).
#[derive(Debug, Clone)]
pub struct ThinFilm {
    /// The layers, outer side first.
    pub layers: Vec<Layer>,
}

/// Measured reflectance and transmittance against vacuum wavelength.
#[derive(Debug, Clone, PartialEq)]
pub struct CoatingCurve {
    /// (wavelength µm, reflectance, transmittance), strictly increasing in wavelength,
    /// R and T in 0..=1 with R + T ≤ 1.
    points: Vec<(f64, f64, f64)>,
    /// How it moves with the angle of incidence, if it does.
    shift: Option<AngleShift>,
    /// The name it goes by in the library, for warnings.
    name: Option<String>,
    /// The angle of incidence in air it is for (radians), where its table says.
    angle: Option<f64>,
    /// See [`CoatingCurve::floor`].
    floor: Option<f64>,
}

/// The floor of a curve's points (see [`CoatingCurve::floor`]).
fn floor_of(points: &[(f64, f64, f64)]) -> Option<f64> {
    let least = points.iter().map(|p| p.2).fold(f64::MAX, f64::min);
    let greatest = points.iter().map(|p| p.2).fold(0.0, f64::max);
    if least <= 0.0 {
        let positive = points.iter().map(|p| p.2).filter(|t| *t > 0.0);
        return positive.reduce(f64::min);
    }
    let plateau = points.iter().filter(|p| at_floor(p.2, least)).count();
    (plateau >= 3 && greatest > 2.0 * least).then_some(least)
}

/// How a curve moves with the angle of incidence: the curve known at one angle, and the
/// coating's effective index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngleShift {
    /// The angle of incidence in air the curve is for (radians).
    pub angle: f64,
    /// The coating's effective index n (above 1).
    pub effective_index: f64,
}

impl AngleShift {
    /// The wavelength at which to read the curve for light of vacuum wavelength
    /// `wavelength` whose `n sin θ` (the same in every layer, sin θ in air) is
    /// `invariant`: a feature at λ₀ at the curve's angle θ₀ is at
    /// λ₀ √((n² − sin² θ) / (n² − sin² θ₀)) at θ (H. A. Macleod, Thin-Film Optical Filters,
    /// 4th ed.: the phase thickness of a layer of the effective index goes with its cosine).
    /// The formula moves the curve and does not split s from p.
    pub fn wavelength(&self, wavelength: f64, invariant: f64) -> f64 {
        let squared = self.effective_index * self.effective_index;
        let known = self.angle.sin();
        wavelength * ((squared - known * known) / (squared - invariant * invariant)).sqrt()
    }
}

/// The least and greatest value of T (or R) for linearly polarised light where only the
/// average of s and p, `average`, is known: T_s and T_p lie in 0..=1 and average to it, so
/// each lies between max(0, 2T − 1) and min(1, 2T), and so does any mixture of them.
pub fn polarization_bounds(average: f64) -> (f64, f64) {
    ((2.0 * average - 1.0).max(0.0), (2.0 * average).min(1.0))
}

/// Why a curve was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveError {
    /// Fewer than two points.
    TooShort,
    /// Row `row` is not strictly after the previous one, or its R and T are not valid.
    InvalidRow {
        /// 0-based row.
        row: usize,
    },
    /// The angle is not within 0..90° or the effective index not above 1.
    InvalidShift,
}

impl CoatingCurve {
    /// Its (wavelength µm, R, T) rows.
    pub fn points(&self) -> &[(f64, f64, f64)] {
        &self.points
    }

    /// A curve from (wavelength µm, R, T) rows.
    pub fn new(points: Vec<(f64, f64, f64)>) -> Result<Self, CurveError> {
        if points.len() < 2 {
            return Err(CurveError::TooShort);
        }
        for (row, &(w, r, t)) in points.iter().enumerate() {
            let valid = w > 0.0
                && w.is_finite()
                && (0.0..=1.0).contains(&r)
                && (0.0..=1.0).contains(&t)
                && r + t <= 1.0 + 1e-12
                && (row == 0 || w > points[row - 1].0);
            if !valid {
                return Err(CurveError::InvalidRow { row });
            }
        }
        let floor = floor_of(&points);
        Ok(Self {
            points,
            floor,
            shift: None,
            name: None,
            angle: None,
        })
    }

    /// The same curve, known by a name (in warnings).
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Its name, if it has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The same curve, measured or designed at an angle of incidence in air (radians); it
    /// does not move with the angle for that ([`Self::with_angle_shift`]).
    pub fn for_angle(mut self, angle: f64) -> Self {
        self.angle = Some(angle);
        self
    }

    /// The angle of incidence in air it is for (radians), if known.
    pub fn angle(&self) -> Option<f64> {
        self.shift.map(|s| s.angle).or(self.angle)
    }

    /// The same curve, moving with the angle of incidence.
    pub fn with_angle_shift(mut self, shift: AngleShift) -> Result<Self, CurveError> {
        let valid = (0.0..core::f64::consts::FRAC_PI_2).contains(&shift.angle)
            && shift.effective_index > 1.0
            && shift.effective_index.is_finite();
        if !valid {
            return Err(CurveError::InvalidShift);
        }
        self.shift = Some(shift);
        Ok(self)
    }

    /// How it moves with the angle of incidence, if it does.
    pub fn angle_shift(&self) -> Option<AngleShift> {
        self.shift
    }

    /// The curve as it is for light whose `n sin θ` is `invariant`, every point moved there
    /// (no shift left in it); `None` without an angle shift.
    pub fn seen_at(&self, invariant: f64) -> Option<Self> {
        let shift = self.shift?;
        // Where the curve is read for 1 µm is how far a feature moves back.
        let scale = 1.0 / shift.wavelength(1.0, invariant);
        let points = self
            .points
            .iter()
            .map(|&(w, r, t)| (w * scale, r, t))
            .collect();
        Self::new(points).ok()
    }

    /// The average of an s and a p curve, at every point of either where both are known;
    /// `None` where they share no range or do not move alike with the angle.
    pub fn average(s: &Self, p: &Self) -> Option<Self> {
        if s.shift != p.shift {
            return None;
        }
        let (low, high) = (s.range().0.max(p.range().0), s.range().1.min(p.range().1));
        let mut wavelengths: Vec<f64> = s
            .points
            .iter()
            .chain(&p.points)
            .map(|q| q.0)
            .chain([low, high])
            .filter(|w| (low..=high).contains(w))
            .collect();
        wavelengths.sort_by(f64::total_cmp);
        wavelengths.dedup();
        let points = wavelengths
            .into_iter()
            .map(|w| {
                let ((rs, ts), (rp, tp)) = (s.at(w).ok()?, p.at(w).ok()?);
                Some((w, 0.5 * (rs + rp), 0.5 * (ts + tp)))
            })
            .collect::<Option<Vec<_>>>()?;
        let mut average = Self::new(points).ok()?;
        average.shift = s.shift;
        average.angle = s.angle.filter(|a| p.angle == Some(*a));
        Some(average)
    }

    /// The wavelengths it covers (µm).
    pub fn range(&self) -> (f64, f64) {
        (self.points[0].0, self.points[self.points.len() - 1].0)
    }

    /// The least transmittance the curve resolves: its least T where that is a plateau (on
    /// three rows or more, with values more than twice as large elsewhere), as vendors'
    /// tables end at a fixed value where the filter blocks; the least T above zero where
    /// the table holds zeros. A T at or below it says "at most". `None`: no floor.
    pub fn floor(&self) -> Option<f64> {
        self.floor
    }

    /// The curve read at `wavelength` for light whose `n sin θ` is `invariant`: moved by
    /// its angle shift, or as it is without one.
    pub fn at_incidence(
        &self,
        wavelength: f64,
        invariant: f64,
    ) -> Result<(f64, f64), MaterialError> {
        match &self.shift {
            Some(shift) => self.at(shift.wavelength(wavelength, invariant)),
            None => self.at(wavelength),
        }
    }

    /// (R, T) at a wavelength; outside the curve, an error. Between two points T is
    /// interpolated in optical density (log T linear), as it spans decades at an edge and
    /// in blocking, linearly where either is zero. Where the curve loses nothing at both
    /// (R + T = 1), R is 1 − T; elsewhere R is linear.
    pub fn at(&self, wavelength: f64) -> Result<(f64, f64), MaterialError> {
        let range = (self.points[0].0, self.points[self.points.len() - 1].0);
        if !(range.0..=range.1).contains(&wavelength) {
            return Err(MaterialError::OutsideRange { wavelength, range });
        }
        let upper = self.points.partition_point(|p| p.0 < wavelength).max(1);
        let (w0, r0, t0) = self.points[upper - 1];
        let (w1, r1, t1) = self.points[upper];
        let s = (wavelength - w0) / (w1 - w0);
        // Exactly the points at the points, and a constant T kept exactly.
        let t = if s >= 1.0 {
            t1
        } else if t0 > 0.0 && t1 > 0.0 {
            t0 * (t1 / t0).powf(s)
        } else {
            t0 + s * (t1 - t0)
        };
        let lossless = |r: f64, t: f64| (r + t - 1.0).abs() <= 1e-12;
        let r = if lossless(r0, t0) && lossless(r1, t1) {
            1.0 - t
        } else {
            r0 + s * (r1 - r0)
        };
        Ok((r, t))
    }
}

/// Whether a transmittance is at a floor (to the rounding of the table).
pub fn at_floor(transmittance: f64, floor: f64) -> bool {
    transmittance <= floor * (1.0 + 1e-6)
}

/// The coating on an interface.
#[derive(Debug, Clone, Default)]
pub enum Coating {
    /// Bare interface: Fresnel reflection.
    #[default]
    Uncoated,
    /// A perfect anti-reflection coating: no reflection.
    Ideal,
    /// A thin-film stack.
    Stack(Arc<ThinFilm>),
    /// A measured R/T curve.
    Curve(Arc<CoatingCurve>),
    /// The same R and T at every wavelength and angle: a neutral beamsplitter as its data
    /// sheet gives it. R + T ≤ 1.
    Constant {
        /// Reflected fraction.
        reflectance: f64,
        /// Transmitted fraction.
        transmittance: f64,
    },
    /// An ideal filter: typed bands, not a real part.
    Bands(Arc<IdealBands>),
    /// Measured R/T curves for s and p: a polarised source's light takes its own, other
    /// light their average.
    Pair(Arc<CurvePair>),
}

/// Linear polarisation relative to the plane of incidence of the tilted curves light
/// meets. Not traced: the light keeps it (polarised ray tracing is out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarization {
    /// Across the plane of incidence.
    S,
    /// In it.
    P,
}

/// The s and p curves of one coating.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvePair {
    /// For s.
    pub s: CoatingCurve,
    /// For p.
    pub p: CoatingCurve,
    /// For light that is neither: their average.
    pub average: CoatingCurve,
}

impl CurvePair {
    /// The pair; `None` where the curves share no range or move differently with the angle.
    pub fn new(s: CoatingCurve, p: CoatingCurve) -> Option<Self> {
        let average = CoatingCurve::average(&s, &p)?;
        Some(Self { s, p, average })
    }

    /// The curve for light of a polarisation.
    pub fn of(&self, polarization: Option<Polarization>) -> &CoatingCurve {
        match polarization {
            Some(Polarization::S) => &self.s,
            Some(Polarization::P) => &self.p,
            None => &self.average,
        }
    }
}

/// An ideal filter or dichroic: one transmittance inside its pass bands, another outside,
/// the rest reflected, at every angle. Not a real part: what a user types to try a design.
#[derive(Debug, Clone, PartialEq)]
pub struct IdealBands {
    /// The wavelengths it passes, (from, to) in µm; 0 and infinity for no limit.
    pub pass: Vec<(f64, f64)>,
    /// Transmittance inside them.
    pub inside: f64,
    /// Transmittance outside them.
    pub outside: f64,
}

impl IdealBands {
    /// Its transmittance at a wavelength (µm).
    pub fn transmittance(&self, wavelength: f64) -> f64 {
        let passed = self
            .pass
            .iter()
            .any(|(low, high)| wavelength >= *low && wavelength <= *high);
        if passed { self.inside } else { self.outside }
    }
}

impl PartialEq for Coating {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Coating::Uncoated, Coating::Uncoated) | (Coating::Ideal, Coating::Ideal) => true,
            (Coating::Stack(a), Coating::Stack(b)) => Arc::ptr_eq(a, b),
            (Coating::Curve(a), Coating::Curve(b)) => Arc::ptr_eq(a, b),
            (Coating::Bands(a), Coating::Bands(b)) => a == b,
            (Coating::Pair(a), Coating::Pair(b)) => Arc::ptr_eq(a, b),
            (
                Coating::Constant {
                    reflectance: r1,
                    transmittance: t1,
                },
                Coating::Constant {
                    reflectance: r2,
                    transmittance: t2,
                },
            ) => r1 == r2 && t1 == t2,
            _ => false,
        }
    }
}

/// Fractions of the incident power (unpolarised).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Response {
    /// Reflected.
    pub reflectance: f64,
    /// Transmitted.
    pub transmittance: f64,
}

impl Response {
    /// Absorbed in the coating: 1 − R − T.
    pub fn absorptance(&self) -> f64 {
        (1.0 - self.reflectance - self.transmittance).max(0.0)
    }
}

/// The incidence, for a coating's response.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Incidence {
    /// Vacuum wavelength (µm).
    pub wavelength: f64,
    /// cos θ of the angle of incidence (0 to 1).
    pub cos_incidence: f64,
    /// Index of the medium the light comes from.
    pub index_from: f64,
    /// Index of the medium the light goes into.
    pub index_to: f64,
    /// Whether the light comes from the face's outer (positive) side, so the stack is met
    /// in its listed order.
    pub from_outside: bool,
}

/// R and T of a thin-film stack for one polarisation.
fn stack_one(layers: &[(Complex, f64)], incidence: &Incidence, p_polarised: bool) -> (f64, f64) {
    let n0 = incidence.index_from;
    let sin0 = (1.0 - incidence.cos_incidence * incidence.cos_incidence)
        .max(0.0)
        .sqrt();
    let invariant = Complex::real(n0 * sin0); // n sin θ, the same in every layer (Snell)
    // cos θ in a medium of index N, on the branch where the wave decays or propagates
    // forward (Im(N cos θ) ≤ 0 with N = n − ik; Macleod, ch. 2).
    let cosine = |n: Complex| {
        let s = invariant / n;
        let mut c = (Complex::ONE - s * s).sqrt();
        if (n * c).im > 0.0 {
            c = -c;
        }
        c
    };
    let admittance = |n: Complex| {
        let c = cosine(n);
        if p_polarised { n / c } else { n * c }
    };
    let eta0 = admittance(Complex::real(n0));
    let eta_s = admittance(Complex::real(incidence.index_to));
    // [B; C] = Π Mⱼ · [1; η_s], Mⱼ = [[cos δ, i sin δ / η], [i η sin δ, cos δ]].
    let (mut b, mut c) = (Complex::ONE, eta_s);
    for &(n, thickness) in layers.iter().rev() {
        let eta = admittance(n);
        let delta = n * cosine(n) * (core::f64::consts::TAU * thickness / incidence.wavelength);
        let (cos_d, sin_d) = (delta.cos(), delta.sin());
        let i_sin = Complex::I * sin_d;
        let (nb, nc) = (cos_d * b + (i_sin / eta) * c, (i_sin * eta) * b + cos_d * c);
        b = nb;
        c = nc;
    }
    let denominator = eta0 * b + c;
    let r = (eta0 * b - c) / denominator;
    let reflectance = r.norm_squared();
    let transmittance = 4.0 * eta0.re * eta_s.re / denominator.norm_squared();
    (reflectance, transmittance.max(0.0))
}

impl Coating {
    /// The same coating seen from its other side: a stack's layers in reverse order.
    pub fn turned(&self) -> Coating {
        match self {
            Coating::Stack(film) => Coating::Stack(Arc::new(ThinFilm {
                layers: film.layers.iter().rev().cloned().collect(),
            })),
            other => other.clone(),
        }
    }

    /// The R/T curve that light of a polarisation meets, if the coating is one or a pair.
    pub fn curve(&self, polarization: Option<Polarization>) -> Option<&CoatingCurve> {
        match self {
            Coating::Curve(curve) => Some(curve),
            Coating::Pair(pair) => Some(pair.of(polarization)),
            _ => None,
        }
    }

    /// Whether its response depends on the wavelength alone (besides the polarisation): a
    /// curve that does not move with the angle, ideal bands.
    pub fn by_wavelength_alone(&self) -> bool {
        match self {
            Coating::Bands(_) => true,
            other => other
                .curve(None)
                .is_some_and(|curve| curve.angle_shift().is_none()),
        }
    }

    /// As [`Self::response`], for light of a polarisation.
    pub fn response_to(
        &self,
        incidence: &Incidence,
        polarization: Option<Polarization>,
    ) -> Result<Response, MaterialError> {
        match (self, polarization) {
            (Coating::Pair(pair), Some(_)) => {
                let curve = pair.of(polarization);
                let sin = (1.0 - incidence.cos_incidence * incidence.cos_incidence)
                    .max(0.0)
                    .sqrt();
                let (reflectance, transmittance) =
                    curve.at_incidence(incidence.wavelength, incidence.index_from * sin)?;
                Ok(Response {
                    reflectance,
                    transmittance,
                })
            }
            _ => self.response(incidence),
        }
    }

    /// The coating's response to (unpolarised) light arriving as described.
    pub fn response(&self, incidence: &Incidence) -> Result<Response, MaterialError> {
        Ok(match self {
            Coating::Pair(pair) => {
                return Coating::Curve(Arc::new(pair.average.clone())).response(incidence);
            }
            Coating::Uncoated => {
                let f = fresnel_power(
                    incidence.cos_incidence,
                    incidence.index_from,
                    incidence.index_to,
                );
                Response {
                    reflectance: f.unpolarised_reflectance(),
                    transmittance: f.unpolarised_transmittance(),
                }
            }
            Coating::Ideal => Response {
                reflectance: 0.0,
                transmittance: 1.0,
            },
            Coating::Curve(curve) => {
                let sin = (1.0 - incidence.cos_incidence * incidence.cos_incidence)
                    .max(0.0)
                    .sqrt();
                let (r, t) =
                    curve.at_incidence(incidence.wavelength, incidence.index_from * sin)?;
                Response {
                    reflectance: r,
                    transmittance: t,
                }
            }
            Coating::Constant {
                reflectance,
                transmittance,
            } => Response {
                reflectance: *reflectance,
                transmittance: *transmittance,
            },
            Coating::Bands(bands) => {
                let t = bands.transmittance(incidence.wavelength);
                Response {
                    reflectance: 1.0 - t,
                    transmittance: t,
                }
            }
            Coating::Stack(film) => {
                let mut layers = film
                    .layers
                    .iter()
                    .map(|layer| {
                        let m = layer.material.material();
                        let n = m.refractive_index(incidence.wavelength)?;
                        let k = m.extinction(incidence.wavelength)?;
                        Ok((Complex::new(n, -k), layer.thickness))
                    })
                    .collect::<Result<Vec<_>, MaterialError>>()?;
                if !incidence.from_outside {
                    layers.reverse();
                }
                let (rs, ts) = stack_one(&layers, incidence, false);
                let (rp, tp) = stack_one(&layers, incidence, true);
                Response {
                    reflectance: 0.5 * (rs + rp),
                    transmittance: 0.5 * (ts + tp),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use optobench_materials::Tabulated;

    fn normal(n_from: f64, n_to: f64) -> Incidence {
        Incidence {
            wavelength: 0.55,
            cos_incidence: 1.0,
            index_from: n_from,
            index_to: n_to,
            from_outside: true,
        }
    }

    fn stack(layers: Vec<(f64, f64)>) -> Coating {
        Coating::Stack(Arc::new(ThinFilm {
            layers: layers
                .into_iter()
                .map(|(n, d)| Layer {
                    thickness: d,
                    material: n.into(),
                })
                .collect(),
        }))
    }

    #[test]
    fn empty_stack_equals_the_bare_interface() {
        for (n1, n2) in [(1.0, 1.5), (1.5, 1.0), (1.33, 1.7)] {
            for degrees in [0.0_f64, 20.0, 40.0, 60.0, 80.0] {
                let incidence = Incidence {
                    cos_incidence: degrees.to_radians().cos(),
                    ..normal(n1, n2)
                };
                if n1 > n2 && degrees.to_radians().sin() * n1 / n2 >= 1.0 {
                    continue;
                }
                let bare = Coating::Uncoated.response(&incidence).expect("defined");
                let film = stack(vec![]).response(&incidence).expect("defined");
                assert!(
                    (bare.reflectance - film.reflectance).abs() < 1e-12,
                    "{n1}→{n2} at {degrees}°"
                );
                assert!((bare.transmittance - film.transmittance).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn quarter_wave_layer_follows_the_closed_form() {
        // A quarter-wave layer of index n₁ on a substrate nₛ at normal incidence reflects
        // R = ((n₀nₛ − n₁²)/(n₀nₛ + n₁²))² (Macleod, Thin-Film Optical Filters, ch. 3):
        // MgF₂ (1.38) on crown glass (1.52) in air gives the classic 1.26 %.
        let (n1, ns) = (1.38, 1.52);
        let quarter = 0.55 / (4.0 * n1);
        let r = stack(vec![(n1, quarter)])
            .response(&normal(1.0, ns))
            .expect("defined");
        let expected = ((ns - n1 * n1) / (ns + n1 * n1)).powi(2);
        assert!((r.reflectance - expected).abs() < 1e-12);
        assert!((expected - 0.0126).abs() < 1e-4);
        assert!(
            (r.reflectance + r.transmittance - 1.0).abs() < 1e-12,
            "lossless"
        );
    }

    #[test]
    fn half_wave_layer_is_absent() {
        // A half-wave layer changes nothing at its design wavelength (an absentee layer;
        // Macleod, ch. 2).
        let half = 0.55 / (2.0 * 2.1);
        let with = stack(vec![(2.1, half)])
            .response(&normal(1.0, 1.52))
            .expect("defined");
        let bare = Coating::Uncoated
            .response(&normal(1.0, 1.52))
            .expect("defined");
        assert!((with.reflectance - bare.reflectance).abs() < 1e-12);
    }

    #[test]
    fn quarter_wave_mirror_follows_the_closed_form() {
        // (HL)ᴺ H at normal incidence: admittance Y = (n_H/n_L)²ᴺ n_H²/nₛ, R = ((n₀ − Y)/(n₀ + Y))²
        // (Macleod, ch. 6).
        let (nh, nl, ns, pairs) = (2.35, 1.38, 1.52, 5);
        let mut layers = Vec::new();
        for _ in 0..pairs {
            layers.push((nh, 0.55 / (4.0 * nh)));
            layers.push((nl, 0.55 / (4.0 * nl)));
        }
        layers.push((nh, 0.55 / (4.0 * nh)));
        let r = stack(layers).response(&normal(1.0, ns)).expect("defined");
        let y = (nh / nl).powi(2 * pairs) * nh * nh / ns;
        let expected = ((1.0 - y) / (1.0 + y)).powi(2);
        assert!(
            (r.reflectance - expected).abs() < 1e-10,
            "{} vs {expected}",
            r.reflectance
        );
        assert!(r.reflectance > 0.99);
    }

    #[test]
    fn absorbing_layer_conserves_power_and_transmits_alike_both_ways() {
        // A thin metal-like layer (n = 0.5, k = 3, 20 nm) between air and glass: R + T + A = 1
        // with A > 0, and transmittance is the same in both directions (reciprocity;
        // Macleod, ch. 2), while reflectance differs.
        let metal = Tabulated::new(vec![(0.4, 0.5, 3.0), (0.7, 0.5, 3.0)]).expect("valid");
        let film = Coating::Stack(Arc::new(ThinFilm {
            layers: vec![Layer {
                thickness: 0.02,
                material: metal.into(),
            }],
        }));
        let forward = film.response(&normal(1.0, 1.52)).expect("defined");
        let back = film
            .response(&Incidence {
                from_outside: false,
                ..normal(1.52, 1.0)
            })
            .expect("defined");
        assert!(forward.absorptance() > 0.01);
        assert!(
            (forward.reflectance + forward.transmittance + forward.absorptance() - 1.0).abs()
                < 1e-12
        );
        assert!((forward.transmittance - back.transmittance).abs() < 1e-12);
        assert!((forward.reflectance - back.reflectance).abs() > 1e-3);
    }

    #[test]
    fn curve_interpolates_and_rejects_bad_rows() {
        let curve = CoatingCurve::new(vec![(0.5, 0.9, 0.1), (0.6, 0.1, 0.9)]).expect("valid");
        let coating = Coating::Curve(Arc::new(curve));
        let at = |w: f64| {
            coating.response(&Incidence {
                wavelength: w,
                ..normal(1.0, 1.5)
            })
        };
        // Halfway between T 0.1 and 0.9 in optical density: √(0.1 · 0.9) = 0.3.
        let mid = at(0.55).expect("in range");
        assert!((mid.reflectance - 0.7).abs() < 1e-12 && (mid.transmittance - 0.3).abs() < 1e-12);
        assert!(at(0.7).is_err());
        assert_eq!(
            CoatingCurve::new(vec![(0.5, 0.9, 0.2), (0.6, 0.1, 0.9)]),
            Err(CurveError::InvalidRow { row: 0 })
        );
    }

    #[test]
    fn between_points_blocking_is_interpolated_in_optical_density() {
        // OD 6 to OD 2: halfway OD 4. A constant OD stays exactly what it is, and the
        // points are met exactly.
        let curve = CoatingCurve::new(vec![
            (0.50, 1.0 - 1e-6, 1e-6),
            (0.51, 1.0 - 1e-2, 1e-2),
            (0.52, 1.0 - 1e-2, 1e-2),
            (0.53, 0.0, 0.0),
            (0.54, 0.2, 0.5),
        ])
        .expect("valid");
        let at = |w: f64| curve.at(w).expect("in range");
        assert!((at(0.505).1 / 1e-4 - 1.0).abs() < 1e-9);
        assert!((at(0.505).0 + at(0.505).1 - 1.0).abs() < 1e-15);
        assert_eq!(at(0.515).1, 1e-2);
        assert_eq!(at(0.51), (1.0 - 1e-2, 1e-2));
        assert_eq!(at(0.50).1, 1e-6);
        // Next to a zero: linear; with losses R is linear too, and R + T stays below 1.
        let (r, t) = at(0.535);
        assert!((t - 0.25).abs() < 1e-9 && (r - 0.1).abs() < 1e-9);
        for k in 0..=400 {
            let (r, t) = at(0.50 + 0.04 * f64::from(k) / 400.0);
            assert!(r >= 0.0 && t >= 0.0 && r + t <= 1.0 + 1e-12);
        }
    }

    #[test]
    fn a_floor_is_a_plateau_of_the_least_value() {
        let curve = |t: &[f64]| {
            let points = t
                .iter()
                .enumerate()
                .map(|(i, &t)| (0.5 + 0.01 * i as f64, 1.0 - t, t))
                .collect();
            CoatingCurve::new(points).expect("valid").floor()
        };
        assert_eq!(curve(&[1e-7, 1e-7, 1e-7, 0.9]), Some(1e-7));
        // The least value once or twice is a value, not a floor; so is a neutral filter.
        assert_eq!(curve(&[1e-5, 1e-4, 1e-4, 0.9]), None);
        assert_eq!(curve(&[0.01, 0.01, 0.01, 0.01]), None);
        // Zeros: nothing below the least value the table writes is known.
        assert_eq!(curve(&[0.0, 0.001, 0.9, 0.5]), Some(0.001));
    }

    /// A single-cavity bandpass: (HL)³ H 2L H (LH)³, quarter waves at 0.55 µm.
    fn cavity() -> ThinFilm {
        let (nh, nl) = (2.35, 1.46);
        let layer = |n: f64, quarters: f64| Layer {
            thickness: quarters * 0.55 / (4.0 * n),
            material: n.into(),
        };
        let mut layers = Vec::new();
        for _ in 0..3 {
            layers.push(layer(nh, 1.0));
            layers.push(layer(nl, 1.0));
        }
        layers.push(layer(nh, 1.0));
        layers.push(layer(nl, 2.0));
        layers.push(layer(nh, 1.0));
        for _ in 0..3 {
            layers.push(layer(nl, 1.0));
            layers.push(layer(nh, 1.0));
        }
        ThinFilm { layers }
    }

    /// The wavelength of the cavity's peak near 0.55 µm at `degrees` (air on both sides),
    /// unpolarised, by golden-section search.
    fn peak(degrees: f64) -> f64 {
        let coating = Coating::Stack(Arc::new(cavity()));
        let t = |w: f64| {
            coating
                .response(&Incidence {
                    wavelength: w,
                    cos_incidence: degrees.to_radians().cos(),
                    ..normal(1.0, 1.0)
                })
                .expect("defined")
                .transmittance
        };
        // The peak is narrow: a scan first, then the search around its best.
        let best = (0..=2000)
            .map(|k| 0.51 + 0.05 * f64::from(k) / 2000.0)
            .max_by(|a, b| t(*a).total_cmp(&t(*b)))
            .expect("not empty");
        let (mut a, mut b) = (best - 5e-5, best + 5e-5);
        let ratio = (5f64.sqrt() - 1.0) / 2.0;
        for _ in 0..60 {
            let (c, d) = (b - ratio * (b - a), a + ratio * (b - a));
            if t(c) > t(d) {
                b = d;
            } else {
                a = c;
            }
        }
        (a + b) / 2.0
    }

    #[test]
    fn the_angle_shift_follows_a_stack_of_quarter_waves() {
        // The formula against the characteristic-matrix method: the effective index from
        // the peak's move at 10°, then the peak predicted at 5°, 15° and 20°. n from
        // (λ/λ₀)² = 1 − sin²θ/n².
        let straight = peak(0.0);
        assert!((straight - 0.55).abs() < 1e-6, "{straight}");
        let ratio = peak(10.0) / straight;
        let n = (10f64.to_radians().sin().powi(2) / (1.0 - ratio * ratio)).sqrt();
        assert!(
            (1.46..2.35).contains(&n),
            "between the layers' indices: {n}"
        );
        let shift = AngleShift {
            angle: 0.0,
            effective_index: n,
        };
        for degrees in [5.0, 15.0, 20.0] {
            let moved = peak(degrees);
            // Light at the moved peak reads the curve at the straight peak.
            let read = shift.wavelength(moved, f64::to_radians(degrees).sin());
            assert!(
                (read / straight - 1.0).abs() < 2e-4,
                "{degrees}°: read at {read}, peak at {straight}"
            );
            // The move itself is far larger than that error.
            assert!(degrees < 15.0 || (straight - moved) / straight > 5e-3);
        }
    }

    #[test]
    fn a_curve_moves_with_the_angle_of_incidence() {
        // A step of T at 0.5 µm known at 0°, n = 1.8: at 20° it is at 0.5 √(1 − sin²20°/1.8²).
        let curve = CoatingCurve::new(vec![
            (0.40, 0.0, 1.0),
            (0.50, 0.0, 1.0),
            (0.5001, 0.99, 0.01),
            (0.60, 0.99, 0.01),
        ])
        .expect("valid");
        let sin = 20f64.to_radians().sin();
        let edge = 0.5 * (1.0 - (sin / 1.8).powi(2)).sqrt();
        let shifted = curve
            .clone()
            .with_angle_shift(AngleShift {
                angle: 0.0,
                effective_index: 1.8,
            })
            .expect("valid");
        let coating = Coating::Curve(Arc::new(shifted));
        let t = |w: f64, from: f64, sin_from: f64| {
            coating
                .response(&Incidence {
                    wavelength: w,
                    cos_incidence: (1.0 - sin_from * sin_from).sqrt(),
                    index_from: from,
                    ..normal(1.0, 1.5)
                })
                .expect("in range")
                .transmittance
        };
        assert_eq!(t(edge - 1e-4, 1.0, sin), 1.0);
        assert!((t(edge + 2e-4, 1.0, sin) - 0.01).abs() < 1e-12);
        // The same ray met from inside the glass (n sin θ is kept) reads the same.
        assert_eq!(t(edge - 1e-4, 1.5, sin / 1.5), 1.0);
        // At its own angle nothing moves; without an index it never does.
        assert_eq!(t(0.5, 1.0, 0.0), 1.0);
        assert_eq!(curve.at_incidence(0.4999, sin).expect("in range").1, 1.0);
        assert!(
            curve
                .with_angle_shift(AngleShift {
                    angle: 0.0,
                    effective_index: 1.0,
                })
                .is_err()
        );
    }

    #[test]
    fn polarization_bounds_hold_a_stack_s_own_s_and_p() {
        // The quarter-wave mirror at 45°, where s and p differ strongly: both lie within
        // what their average allows, and the bounds are the two values' own limits.
        let (nh, nl) = (2.35, 1.46);
        let mut layers = Vec::new();
        for _ in 0..4 {
            layers.push((Complex::real(nh), 0.55 / (4.0 * nh)));
            layers.push((Complex::real(nl), 0.55 / (4.0 * nl)));
        }
        let mut widest: f64 = 0.0;
        for k in 0..200 {
            let incidence = Incidence {
                wavelength: 0.4 + 0.0015 * f64::from(k),
                cos_incidence: core::f64::consts::FRAC_1_SQRT_2,
                ..normal(1.0, 1.46)
            };
            let (_, s) = stack_one(&layers, &incidence, false);
            let (_, p) = stack_one(&layers, &incidence, true);
            let (low, high) = polarization_bounds(0.5 * (s + p));
            assert!(low - 1e-12 <= s.min(p) && s.max(p) <= high + 1e-12);
            widest = widest.max((s - p).abs());
        }
        assert!(widest > 0.2, "s and p differ: {widest}");
        assert_eq!(polarization_bounds(1.0), (1.0, 1.0));
        assert_eq!(polarization_bounds(0.0), (0.0, 0.0));
        assert_eq!(polarization_bounds(0.5), (0.0, 1.0));
    }
}

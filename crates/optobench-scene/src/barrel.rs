//! An ideal objective's barrel (M22a): drawn, it shows which way the objective faces and
//! where its back aperture is. It also clips (M22, decided with the user 2026-12-03): its
//! outside stops the light that meets it, [`Barrel::walls`], and light passes the front
//! only through the front lens, [`Barrel::clear_front_radius`]. What passes the pupil and
//! the front lens is still decided by the ideal objective; inside it nothing is vignetted.
//!
//! In the objective's local frame the pupil plane is z = 0 and the front plane is
//! z = `pupil_distance`, +z towards the sample. The proportions follow a maker's drawing of
//! a water objective, the Nikon CFI75 Apo LWD 25×/1.10 W (in the user's corpus, 2026-12-03):
//!
//! - a thread 5 mm long above the shoulder, 0.84 of the body's diameter (M32 on Ø 38);
//! - the body, then a lower barrel of 0.94 of its diameter (Ø 35.6), the body taking 0.7
//!   of the length above the nose (46 of 66);
//! - a nose cone at about 40° to the front plane, down to a front of 2.2 times the front
//!   lens (Ø 13.6 and Ø 6.1);
//! - the front lens as wide as the design's cone of light at the front plane: n sin θ = NA
//!   over the working distance in water gives Ø 6.0 there.

use optobench_trace::objective::IdealObjective;

/// The thread's length above the shoulder (mm).
pub const THREAD_LENGTH: f64 = 5.0;
/// The thread's diameter as a share of the body's.
pub const THREAD_SHARE: f64 = 0.84;
/// The lower barrel's diameter as a share of the body's.
pub const LOWER_SHARE: f64 = 0.94;
/// The body's share of the length from the shoulder to the nose.
pub const BODY_SHARE: f64 = 0.7;
/// The nose cone's angle to the front plane (degrees).
pub const NOSE_ANGLE_DEG: f64 = 40.0;
/// The nose's front diameter as a multiple of the front lens's, by default.
pub const FRONT_SHARE: f64 = 2.2;
/// The wavelength the front lens is sized at: the d line (µm).
const D_LINE: f64 = 0.5876;
/// How much wider the clear front lens and back opening are than the design's cone of
/// light: the maker's drawing gives Ø 6.1 where the cone is Ø 6.0 (above). It keeps the
/// marginal rays of other wavelengths, which a dispersive immersion spreads by a few
/// tenths of a percent, from being clipped at the edge.
pub const CLEAR_SHARE: f64 = 6.1 / 6.0;

/// A piece of the barrel's outside, in the objective's frame (mm), that stops light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wall {
    /// A flat ring square to the axis at `z`.
    Ring {
        /// Where it is.
        z: f64,
        /// Its hole's radius.
        inner: f64,
        /// Its outer radius.
        outer: f64,
    },
    /// A cylinder or a cone from `z` along +z.
    Side {
        /// Where it starts.
        z: f64,
        /// Its radius there.
        start_radius: f64,
        /// Its radius at its end.
        end_radius: f64,
        /// Its length.
        length: f64,
    },
}

/// The barrel's sizes, in the objective's local frame (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Barrel {
    /// Where the shoulder is (z).
    pub shoulder: f64,
    /// Where the front is (z): the pupil distance.
    pub front: f64,
    /// The body's diameter.
    pub diameter: f64,
    /// The nose's diameter at the front.
    pub front_diameter: f64,
    /// The front lens's diameter: the design's cone of light at the front plane.
    pub front_lens: f64,
    /// The back aperture's diameter, 2 f · NA, at the pupil plane (z = 0).
    pub back_aperture: f64,
}

impl Barrel {
    /// The barrel of `objective` with a body of `diameter`, its shoulder at `shoulder`, and
    /// its nose's front `front_diameter` (default from the front lens).
    pub fn of(
        objective: &IdealObjective,
        diameter: f64,
        shoulder: f64,
        front_diameter: Option<f64>,
    ) -> Self {
        let front_lens = 2.0 * front_lens_radius(objective);
        let lower = LOWER_SHARE * diameter;
        let front_diameter = front_diameter
            .unwrap_or(FRONT_SHARE * front_lens)
            .max(front_lens)
            .min(lower);
        Barrel {
            shoulder,
            front: objective.pupil_distance,
            diameter,
            front_diameter,
            front_lens: front_lens.min(front_diameter),
            back_aperture: 2.0 * objective.pupil_radius(),
        }
    }

    /// The clear front lens's radius: the light from the sample enters, and the light to it
    /// leaves, within it.
    pub fn clear_front_radius(&self) -> f64 {
        (0.5 * self.front_lens * CLEAR_SHARE).min(0.5 * self.front_diameter)
    }

    /// The outside that stops light, from the outline: the thread's top around the back
    /// opening (as wide as the back aperture, with [`CLEAR_SHARE`]), the thread, the
    /// shoulder, the body, the lower barrel, the nose cone and the front around the clear
    /// front lens.
    pub fn walls(&self) -> Vec<Wall> {
        let outline = self.outline();
        // Without the front lens itself, the last piece.
        let edge = &outline[..outline.len() - 1];
        let last = edge.len() - 2;
        let thread = THREAD_SHARE * 0.5 * self.diameter;
        let mut walls = Vec::new();
        for (k, w) in edge.windows(2).enumerate() {
            let ((z0, r0), (z1, r1)) = (w[0], w[1]);
            if (z1 - z0).abs() <= 1e-12 {
                let inner = match k {
                    0 => (0.5 * self.back_aperture * CLEAR_SHARE).min(0.98 * thread),
                    _ if k == last => self.clear_front_radius(),
                    _ => r0.min(r1),
                };
                let outer = r0.max(r1);
                if outer > inner {
                    walls.push(Wall::Ring {
                        z: z0,
                        inner,
                        outer,
                    });
                }
            } else if z1 > z0 {
                walls.push(Wall::Side {
                    z: z0,
                    start_radius: r0,
                    end_radius: r1,
                    length: z1 - z0,
                });
            }
        }
        walls
    }

    /// The outer outline from the thread's top to the axis at the front, as (z, radius)
    /// points: the thread's top with the back aperture's opening, the thread, the shoulder,
    /// the body, the lower barrel, the nose cone, the front and the front lens.
    pub fn outline(&self) -> Vec<(f64, f64)> {
        let radius = 0.5 * self.diameter;
        let thread = THREAD_SHARE * radius;
        let lower = LOWER_SHARE * radius;
        let front = 0.5 * self.front_diameter;
        let length = (self.front - self.shoulder).max(1e-3);
        let nose = ((lower - front).max(0.0) * NOSE_ANGLE_DEG.to_radians().tan()).min(0.5 * length);
        let body_end = self.shoulder + BODY_SHARE * (length - nose);
        let top = self.shoulder - THREAD_LENGTH;
        let opening = (0.5 * self.back_aperture).min(0.98 * thread);
        vec![
            (top, opening),
            (top, thread),
            (self.shoulder, thread),
            (self.shoulder, radius),
            (body_end, radius),
            (body_end, lower),
            (self.front - nose, lower),
            (self.front, front),
            (self.front, 0.5 * self.front_lens),
            (self.front, 0.0),
        ]
    }
}

/// The height at the front plane of the design's marginal ray: n sin θ = NA in each design
/// layer (immersion, cover glass), summed over their thicknesses. A layer whose index is
/// below the NA, or unknown at the d line, is taken at 0.999 of grazing.
pub fn front_lens_radius(objective: &IdealObjective) -> f64 {
    objective
        .design_layers
        .iter()
        .map(|layer| {
            let n = layer
                .medium
                .material()
                .refractive_index(D_LINE)
                .unwrap_or(1.0);
            let sine = (objective.na / n).min(0.999);
            layer.thickness * sine / (1.0 - sine * sine).sqrt()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use optobench_trace::objective::DesignLayer;

    /// A water objective of NA 1.10 with a 2.043 mm working distance and f = 200 / 25.
    fn water() -> IdealObjective {
        IdealObjective {
            focal_length: 8.0,
            na: 1.1,
            pupil_distance: 72.957,
            design_layers: vec![DesignLayer {
                thickness: 2.043,
                medium: 1.333.into(),
            }],
            design_sample: 1.333.into(),
        }
    }

    #[test]
    fn the_cone_of_light_sizes_the_front_lens() {
        // Hand: sin θ = 1.1 / 1.333, tan θ = sin θ / √(1 − sin² θ); the lens is
        // 2 · 2.043 · tan θ wide. The maker's drawing (corpus, Nikon CFI75 Apo LWD
        // 25×/1.10 W) gives Ø 6.1, a regression and not a reference.
        let o = water();
        let s: f64 = 1.1 / 1.333;
        let expected = 2.0 * 2.043 * s / (1.0 - s * s).sqrt();
        let barrel = Barrel::of(&o, 38.0, 0.0, None);
        assert!((barrel.front_lens - expected).abs() < 1e-12);
        assert!((barrel.front_lens - 6.0).abs() < 0.05);
        assert!((barrel.front_diameter - FRONT_SHARE * expected).abs() < 1e-12);
        // The back aperture: 2 f NA = 17.6 mm.
        assert!((barrel.back_aperture - 17.6).abs() < 1e-12);
        // A cover glass adds its own share at its own angle.
        let mut covered = water();
        covered.design_layers.push(DesignLayer {
            thickness: 0.17,
            medium: 1.5255.into(),
        });
        let c: f64 = 1.1 / 1.5255;
        let more = 0.17 * c / (1.0 - c * c).sqrt();
        assert!((2.0 * front_lens_radius(&covered) - expected - 2.0 * more).abs() < 1e-12);
    }

    #[test]
    fn the_outline_runs_from_the_thread_to_the_front_lens() {
        let o = water();
        let barrel = Barrel::of(&o, 38.0, 0.0, None);
        let outline = barrel.outline();
        assert_eq!(outline.first(), Some(&(-THREAD_LENGTH, 8.8)));
        assert_eq!(outline[1], (-THREAD_LENGTH, 0.84 * 19.0));
        assert_eq!(outline[3], (0.0, 19.0));
        let front = 0.5 * barrel.front_diameter;
        let nose = (0.94 * 19.0 - front) * 40f64.to_radians().tan();
        assert!((outline[6].0 - (72.957 - nose)).abs() < 1e-12);
        assert!((outline[4].0 - 0.7 * (72.957 - nose)).abs() < 1e-12);
        assert_eq!(outline[7], (72.957, front));
        assert_eq!(outline.last(), Some(&(72.957, 0.0)));
        // From the back to the front, never wider than the body, narrowing at the nose:
        // the drawing is not symmetric.
        assert!(outline.windows(2).all(|w| w[1].0 >= w[0].0));
        assert!(outline.iter().all(|p| p.1 <= 19.0));
        // The walls that clip follow it: the thread's top around the back opening, the
        // thread, the shoulder, the body, the step, the lower barrel, the nose cone and the
        // front around the clear front lens; nothing over the front lens.
        let walls = barrel.walls();
        assert_eq!(walls.len(), 8, "{walls:?}");
        assert_eq!(
            walls[0],
            Wall::Ring {
                z: -THREAD_LENGTH,
                inner: 8.8 * CLEAR_SHARE,
                outer: 0.84 * 19.0
            }
        );
        let Wall::Side {
            z,
            start_radius,
            end_radius,
            length,
        } = walls[6]
        else {
            panic!("the nose is a side: {:?}", walls[6]);
        };
        assert_eq!(
            (z, start_radius, end_radius),
            (outline[6].0, outline[6].1, front)
        );
        assert!((z + length - 72.957).abs() < 1e-12);
        let clear = 0.5 * barrel.front_lens * CLEAR_SHARE;
        assert!((barrel.clear_front_radius() - clear).abs() < 1e-15);
        assert_eq!(
            walls[7],
            Wall::Ring {
                z: 72.957,
                inner: clear,
                outer: front
            }
        );
        // The sides run on from one to the next.
        let sides: Vec<(f64, f64)> = walls
            .iter()
            .filter_map(|w| match *w {
                Wall::Side { z, length, .. } => Some((z, z + length)),
                Wall::Ring { .. } => None,
            })
            .collect();
        assert!(sides.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 1e-12));
        // A front diameter wider than the lower barrel is held to it.
        let wide = Barrel::of(&o, 38.0, 0.0, Some(50.0));
        assert!((wide.front_diameter - 0.94 * 38.0).abs() < 1e-12);
    }
}

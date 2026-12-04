//! The scene as a wireframe in 3D, for views that draw it with their own camera (the
//! user interface; M8): per item, polylines in the scene frame (mm). B-rep faces draw as
//! their boundary loops, thinned; lens surfaces as their rim and two cross-cuts; proxy
//! tubes as their end circles and four lines.

use optobench_math::Vec3;
use optobench_scene::{Built, Owner};
use optobench_trace::nonsequential::{Region, Shape};

/// Points on a rim circle.
const RIM: usize = 48;

fn circle(radius: f64, z: impl Fn(f64) -> Option<f64>) -> Vec<Vec3> {
    (0..=RIM)
        .filter_map(|i| {
            let a = core::f64::consts::TAU * i as f64 / RIM as f64;
            let (x, y) = (radius * a.cos(), radius * a.sin());
            Some(Vec3::new(x, y, z(radius)?))
        })
        .collect()
}

/// An objective's barrel (M22a): a circle at each corner of its outline, the outline itself
/// at four angles, and the back aperture as a circle in the pupil plane (z = 0).
pub(crate) fn barrel_lines(barrel: &optobench_scene::barrel::Barrel) -> Vec<Vec<Vec3>> {
    let outline = barrel.outline();
    let mut lines: Vec<Vec<Vec3>> = outline
        .iter()
        .filter(|(_, r)| *r > 0.0)
        .map(|&(z, r)| circle(r, |_| Some(z)))
        .collect();
    for a in [0.0_f64, 0.25, 0.5, 0.75] {
        let (c, s) = (
            (a * core::f64::consts::TAU).cos(),
            (a * core::f64::consts::TAU).sin(),
        );
        lines.push(
            outline
                .iter()
                .map(|&(z, r)| Vec3::new(r * c, r * s, z))
                .collect(),
        );
    }
    lines.push(circle(0.5 * barrel.back_aperture, |_| Some(0.0)));
    lines
}

/// The polylines of every face, grouped by owner (in `built.owners` order), each loop
/// thinned to at most `max_points` points. An objective with a barrel is drawn as its
/// barrel (M22a), not as its planes.
pub fn wireframe(built: &Built, max_points: usize) -> Vec<(Owner, Vec<Vec<Vec3>>)> {
    let mut items: Vec<(Owner, Vec<Vec<Vec3>>)> =
        built.owners.iter().map(|o| (*o, Vec::new())).collect();
    for (owner, placement, barrel) in &built.barrels {
        if let Some(item) = items.get_mut(*owner) {
            item.1.extend(
                barrel_lines(barrel)
                    .into_iter()
                    .map(|l| l.into_iter().map(|p| placement.apply_point(p)).collect()),
            );
        }
    }
    for face in &built.system.faces {
        // A drawn barrel stands for its objective's planes and walls.
        if built.barrels.iter().any(|b| b.0 == face.owner) {
            continue;
        }
        let to_scene = |p: Vec3| face.placement.apply_point(p);
        let lines: Vec<Vec<Vec3>> = match &face.shape {
            Shape::Brep(brep) => brep
                .loops
                .iter()
                .map(|polyline| {
                    let step = polyline.len().div_ceil(max_points.max(2)).max(1);
                    polyline
                        .iter()
                        .step_by(step)
                        .chain(polyline.first())
                        .copied()
                        .collect()
                })
                .collect(),
            Shape::Cone {
                start_radius,
                end_radius,
                length,
            } => {
                let mut lines = vec![
                    circle(*start_radius, |_| Some(0.0)),
                    circle(*end_radius, |_| Some(*length)),
                ];
                for a in [0.0_f64, 0.25, 0.5, 0.75] {
                    let (c, s) = (
                        (a * core::f64::consts::TAU).cos(),
                        (a * core::f64::consts::TAU).sin(),
                    );
                    lines.push(vec![
                        Vec3::new(start_radius * c, start_radius * s, 0.0),
                        Vec3::new(end_radius * c, end_radius * s, *length),
                    ]);
                }
                lines
            }
            Shape::Cylinder { radius, length } => {
                let mut lines = vec![
                    circle(*radius, |_| Some(0.0)),
                    circle(*radius, |_| Some(*length)),
                ];
                for a in [0.0_f64, 0.25, 0.5, 0.75] {
                    let (x, y) = (
                        radius * (a * core::f64::consts::TAU).cos(),
                        radius * (a * core::f64::consts::TAU).sin(),
                    );
                    lines.push(vec![Vec3::new(x, y, 0.0), Vec3::new(x, y, *length)]);
                }
                lines
            }
            Shape::Profile(surface) => {
                let sag = |r: f64| surface.sag(r);
                let (outer, hole, square) = match face.region {
                    Region::Disk { radius } => (radius, 0.0, None),
                    Region::Annulus { inner, outer } => (outer, inner, None),
                    Region::Rectangle {
                        half_width,
                        half_height,
                    } => (
                        half_width.hypot(half_height),
                        0.0,
                        Some((half_width, half_height)),
                    ),
                    Region::SquareWithHole {
                        half_size,
                        hole_radius,
                    } => (
                        half_size * core::f64::consts::SQRT_2,
                        hole_radius,
                        Some((half_size, half_size)),
                    ),
                    Region::Wall { x, y, hole_radius } => {
                        // A flat wall: its edge, not centred, and its opening.
                        let corners = [(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)];
                        let pick =
                            |(low, high): (f64, f64), k: i32| if k == 0 { low } else { high };
                        let mut wall = vec![
                            corners
                                .iter()
                                .map(|&(i, j)| to_scene(Vec3::new(pick(x, i), pick(y, j), 0.0)))
                                .collect::<Vec<_>>(),
                        ];
                        if hole_radius > 0.0 {
                            wall.push(
                                circle(hole_radius, |_| Some(0.0))
                                    .into_iter()
                                    .map(to_scene)
                                    .collect(),
                            );
                        }
                        if let Some(item) = items.get_mut(face.owner) {
                            item.1.extend(wall);
                        }
                        continue;
                    }
                };
                let mut lines = Vec::new();
                match square {
                    None => lines.push(circle(outer, sag)),
                    Some((w, h)) => {
                        let corners = [(-w, -h), (w, -h), (w, h), (-w, h), (-w, -h)];
                        let edge: Vec<Vec3> = corners
                            .iter()
                            .filter_map(|&(x, y)| Some(Vec3::new(x, y, sag(f64::hypot(x, y))?)))
                            .collect();
                        lines.push(edge);
                    }
                }
                if hole > 0.0 {
                    lines.push(circle(hole, sag));
                }
                // Two cross-cuts through the axis show the surface's profile.
                let reach = square.map_or(outer, |(w, h)| w.min(h));
                for axis in [Vec3::X, Vec3::Y] {
                    let cut: Vec<Vec3> = (0..=24)
                        .filter_map(|k| {
                            let s = -reach + 2.0 * reach * k as f64 / 24.0;
                            if s.abs() < hole {
                                return None;
                            }
                            Some(axis * s + Vec3::new(0.0, 0.0, sag(s.abs())?))
                        })
                        .collect();
                    if cut.len() > 1 {
                        lines.push(cut);
                    }
                }
                lines
            }
        };
        if let Some(item) = items.get_mut(face.owner) {
            item.1.extend(
                lines
                    .into_iter()
                    .map(|l| l.into_iter().map(to_scene).collect()),
            );
        }
    }
    items
}

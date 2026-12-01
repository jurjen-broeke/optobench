//! Light in a sample (M11a2): the direct beam from the traced rays and the diffuse light
//! it feeds, on a grid of rings about the sample's axis.
//!
//! - The direct (ballistic) fluence rate per cell is the power the rays carry through the
//!   cell times the length they travel in it, over its volume (the track-length
//!   estimator), from each ray segment walked in short pieces with Beer–Lambert decay.
//! - The power scattered out of the direct beam along each piece is the diffuse light's
//!   source there ([`crate::diffusion`]); the diffuse light then spreads with D =
//!   1/(3 (µa + µs (1 − g))). Taken literally (the ballistic beam, [`Primary::Ballistic`]),
//!   this puts all the scattered light into the diffuse light where it first scatters,
//!   within 1/µt of the surface, and with g ≈ 0.9 far too much of it leaves again
//!   through the surface. By default the delta-Eddington approximation is used instead
//!   ([`Primary::DeltaEddington`]; W. M. Star, ch. 6 §6.3.7.1 in A. J. Welch and M. J. C.
//!   van Gemert, Optical-Thermal Response of Laser-Irradiated Tissue, 2nd ed., 2011,
//!   after J. H. Joseph, W. J. Wiscombe and J. A. Weinman, J. Atmos. Sci. 33, 2452
//!   (1976)): the forward-scattered fraction f = g of each scattering is kept in the
//!   primary beam, which then decays at µa + µs (1 − g) and feeds the diffuse light at
//!   µs (1 − g); D and µ_eff are unchanged. The primary is then a mathematical part of
//!   the light, not the measurable ballistic beam (which the traced rays still carry for
//!   the PSF). The rays' powers come from the trace (Fresnel losses and all); in turbid
//!   layers the forward-scattered part is added back to them as they go. Rays split off at
//!   faces start from their own traced power.
//! - The absorbed power density is µa (Φ_direct + Φ_diffuse) (W/mm³): the heat source of
//!   M11d.
//!
//! The diffusion domain is the run of turbid layers (those that scatter), which must touch
//! one another; its top and bottom faces lose light to the clear media beyond them by the
//! partial-current condition of their index step. Light reaching the grid's edge is lost
//! (the side is taken as dark); rays outside the grid's radius are not counted.

use optobench_scene::{ElementKind, Scene, SceneTrace};

use crate::diffusion::{Boundary, DiffuseLight, Diffusion, RzGrid};

/// What the primary (direct) light is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primary {
    /// The ballistic beam, decaying at µa + µs; all scattered light diffuse.
    Ballistic,
    /// The delta-Eddington primary with f = g, decaying at µa + µs (1 − g).
    DeltaEddington,
}

/// How finely to grid a sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightSettings {
    /// The grid's radius (mm); by default half the sample's diameter.
    pub radius: Option<f64>,
    /// Rings across the radius.
    pub rings: usize,
    /// Slices through the turbid layers.
    pub slices: usize,
    /// What the primary light is (see the module notes).
    pub primary: Primary,
}

impl Default for LightSettings {
    fn default() -> Self {
        Self {
            radius: None,
            rings: 100,
            slices: 200,
            primary: Primary::DeltaEddington,
        }
    }
}

/// What one part of the sample absorbs on the grid (W).
#[derive(Debug, Clone, PartialEq)]
pub struct PartLight {
    /// `layer 1`, `layer 2`, …
    pub part: String,
    /// From the direct beam.
    pub direct: f64,
    /// From the diffuse light.
    pub diffuse: f64,
}

/// The light in a sample.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleLight {
    /// The sample's id.
    pub id: String,
    /// The grid, z measured from the sample's first face along its axis.
    pub grid: RzGrid,
    /// Vacuum wavelength (µm).
    pub wavelength: f64,
    /// Direct fluence rate per cell (W/mm²).
    pub direct: Vec<f64>,
    /// Diffuse fluence rate per cell (W/mm²).
    pub diffuse: Vec<f64>,
    /// Absorbed power density per cell (W/mm³).
    pub absorbed: Vec<f64>,
    /// Power scattered out of the direct beam on the grid (W): the diffuse light's source.
    pub scattered: f64,
    /// Absorbed from the direct beam on the grid (W).
    pub direct_absorbed: f64,
    /// The diffuse light's outcome (absorbed, out through top, bottom and side).
    pub diffuse_light: Option<DiffuseLight>,
    /// Per turbid layer (per layer from the Monte Carlo).
    pub parts: Vec<PartLight>,
    /// Where the light came from by Monte Carlo (M15), with its account; `None` for the
    /// diffusion approximation.
    pub monte_carlo: Option<MonteCarloAccount>,
}

/// The account of a Monte Carlo run behind a [`SampleLight`] (W unless said).
#[derive(Debug, Clone, PartialEq)]
pub struct MonteCarloAccount {
    /// Packets walked.
    pub packets: u64,
    /// Power launched into the sample.
    pub launched: f64,
    /// Out through the first face.
    pub reflected: f64,
    /// Out through the last face.
    pub transmitted: f64,
    /// Absorbed beyond the grid.
    pub absorbed_outside: f64,
    /// Russian roulette's net effect (zero on average).
    pub roulette: f64,
    /// The GPU it ran on, if any.
    pub gpu: Option<String>,
}

/// The light in sample `sample` (index into the scene's elements) of a traced scene.
pub fn sample_light(
    scene: &Scene,
    trace: &SceneTrace,
    sample: usize,
    settings: &LightSettings,
) -> Result<SampleLight, String> {
    let element = scene.elements.get(sample).ok_or("no such element")?;
    let ElementKind::Sample {
        layers,
        above,
        below,
        diameter,
        ..
    } = &element.kind
    else {
        return Err(format!("`{}` is not a sample", element.id));
    };
    // One wavelength: that of the rays that reach the sample.
    let mut wavelength: Option<f64> = None;
    for r in &trace.records {
        let w = r.launched.wavelength;
        match wavelength {
            None => wavelength = Some(w),
            Some(v) if (v - w).abs() > 1e-12 => {
                return Err(
                    "the light in a sample is for one wavelength; the scene has several".into(),
                );
            }
            Some(_) => {}
        }
    }
    let wavelength = wavelength.ok_or("no rays were traced")?;
    let surrounding = scene
        .surrounding
        .material()
        .refractive_index(wavelength)
        .map_err(|e| e.to_string())?;
    // Per layer: z range, n, µa, µs, g.
    let mut z = 0.0;
    let mut coefficients = Vec::with_capacity(layers.len());
    for (thickness, medium) in layers {
        let m = medium.material();
        let fail = |e: optobench_materials::MaterialError| e.to_string();
        coefficients.push((
            (z, z + thickness),
            m.refractive_index(wavelength).map_err(fail)?,
            m.absorption_coefficient(wavelength).map_err(fail)?,
            m.scattering_coefficient(wavelength).map_err(fail)?,
            m.anisotropy(wavelength).map_err(fail)?,
        ));
        z += thickness;
    }
    let turbid: Vec<usize> = (0..coefficients.len())
        .filter(|&k| coefficients[k].3 > 0.0)
        .collect();
    let (first, last) = match (turbid.first(), turbid.last()) {
        (Some(&a), Some(&b)) => (a, b),
        _ => (0, coefficients.len() - 1),
    };
    // With no turbid layer the grid spans every layer and there is no diffuse light.
    if let Some(gap) = (first..=last).find(|k| !turbid.is_empty() && coefficients[*k].3 <= 0.0) {
        return Err(format!(
            "`{}`: the diffusion approximation needs the turbid layers to touch; layer {} between them is clear",
            element.id,
            gap + 1
        ));
    }
    let index_of = |m: &Option<optobench_materials::Medium>| -> Result<f64, String> {
        match m {
            Some(m) => m
                .material()
                .refractive_index(wavelength)
                .map_err(|e| e.to_string()),
            None => Ok(surrounding),
        }
    };
    let outside_top = if first == 0 {
        index_of(above)?
    } else {
        coefficients[first - 1].1
    };
    let outside_bottom = if last + 1 == coefficients.len() {
        index_of(below)?
    } else {
        coefficients[last + 1].1
    };
    let grid = RzGrid {
        radius: settings.radius.unwrap_or(diameter / 2.0),
        rings: settings.rings.max(4),
        z: (coefficients[first].0.0, coefficients[last].0.1),
        slices: settings.slices.max(4),
    };
    let layer_at = |zz: f64| -> Option<usize> {
        coefficients
            .iter()
            .position(|c| zz >= c.0.0 && zz < c.0.1)
            .or_else(|| (zz >= z && zz <= z + 1e-12).then(|| coefficients.len() - 1))
    };

    // Walk every ray segment in the sample.
    let frame = element.frame;
    let mut track = vec![0.0; grid.cells()]; // W·mm
    let mut source = vec![0.0; grid.cells()]; // W
    let mut direct_absorbed = 0.0;
    let piece = 0.5 * grid.dr().min(grid.dz());
    for record in &trace.records {
        // The forward-scattered power kept in the primary so far (delta-Eddington).
        let mut kept = 1.0;
        for k in 0..record.points.len().saturating_sub(1) {
            let (a, b) = (
                frame.to_local_point(record.points[k]),
                frame.to_local_point(record.points[k + 1]),
            );
            let length = (b - a).length();
            if length <= 0.0 {
                continue;
            }
            let Some(layer) = layer_at(0.5 * (a.z + b.z)) else {
                continue;
            };
            let (_, _, mu_a, mu_s_true, g) = coefficients[layer];
            // The trace's (ballistic) attenuation, and the primary's.
            let traced = mu_a + mu_s_true;
            let mu_s = match settings.primary {
                Primary::Ballistic => mu_s_true,
                Primary::DeltaEddington => mu_s_true * (1.0 - g),
            };
            let mu_t = mu_a + mu_s;
            let arrival = record.powers.get(k).copied().unwrap_or(record.ray.power);
            let start = arrival * (traced * length).exp() * kept;
            kept *= ((traced - mu_t) * length).exp();
            // The part of the segment inside the grid's z range.
            let (dz_seg, z_a) = (b.z - a.z, a.z);
            let (mut t0, mut t1) = (0.0, 1.0);
            if dz_seg.abs() > 1e-15 {
                let (u, v) = ((grid.z.0 - z_a) / dz_seg, (grid.z.1 - z_a) / dz_seg);
                t0 = f64::max(t0, u.min(v));
                t1 = f64::min(t1, u.max(v));
            } else if !(grid.z.0..=grid.z.1).contains(&z_a) {
                continue;
            }
            if t1 <= t0 {
                continue;
            }
            let span = (t1 - t0) * length;
            let pieces = (span / piece).ceil().max(1.0) as usize;
            let step = span / pieces as f64;
            for m in 0..pieces {
                let s = t0 * length + m as f64 * step;
                let p = start * (-mu_t * s).exp();
                let mid = a + (b - a) * ((s + step / 2.0) / length);
                let Some((i, j)) = grid.cell(mid.x.hypot(mid.y), mid.z) else {
                    continue;
                };
                let cell = grid.index(i, j);
                let (carried, lost) = if mu_t > 0.0 {
                    let lost = p * (1.0 - (-mu_t * step).exp());
                    (lost / mu_t, lost)
                } else {
                    (p * step, 0.0)
                };
                track[cell] += carried;
                if mu_t > 0.0 {
                    source[cell] += lost * mu_s / mu_t;
                    direct_absorbed += lost * mu_a / mu_t;
                }
            }
        }
    }
    let direct: Vec<f64> = (0..grid.cells())
        .map(|c| track[c] / grid.volume(c % grid.rings))
        .collect();
    let scattered: f64 = source.iter().sum();
    let per_slice: Vec<(f64, f64, f64)> = (0..grid.slices)
        .map(|j| {
            let layer = layer_at(grid.z_at(j)).unwrap_or(first);
            let (_, _, mu_a, mu_s, g) = coefficients[layer];
            (mu_a, mu_s, g)
        })
        .collect();
    let diffuse_light = if turbid.is_empty() {
        None
    } else {
        let problem = Diffusion::layered(
            grid,
            &per_slice
                .iter()
                .map(|&(mu_a, mu_s, g)| (mu_a, 1.0 / (3.0 * (mu_a + mu_s * (1.0 - g)))))
                .collect::<Vec<_>>(),
            Boundary::between(coefficients[first].1, outside_top),
            Boundary::between(coefficients[last].1, outside_bottom),
        );
        Some(problem.solve(&source)?)
    };
    let diffuse = diffuse_light
        .as_ref()
        .map_or_else(|| vec![0.0; grid.cells()], |d| d.fluence.clone());
    let absorbed: Vec<f64> = (0..grid.cells())
        .map(|c| per_slice[c / grid.rings].0 * (direct[c] + diffuse[c]))
        .collect();
    let parts = (first..=last)
        .map(|layer| {
            let (mut d, mut f) = (0.0, 0.0);
            for (j, &(mu_a, _, _)) in per_slice.iter().enumerate() {
                if layer_at(grid.z_at(j)) != Some(layer) {
                    continue;
                }
                for i in 0..grid.rings {
                    let c = grid.index(i, j);
                    let v = grid.volume(i) * mu_a;
                    d += v * direct[c];
                    f += v * diffuse[c];
                }
            }
            PartLight {
                part: format!("layer {}", layer + 1),
                direct: d,
                diffuse: f,
            }
        })
        .collect();
    Ok(SampleLight {
        id: element.id.clone(),
        grid,
        wavelength,
        direct,
        diffuse,
        absorbed,
        scattered,
        direct_absorbed,
        diffuse_light,
        parts,
        monte_carlo: None,
    })
}

/// The grid of a Monte Carlo run in sample `sample`: its radius (by default half the
/// sample's diameter) and its whole stack, from the first face to the last.
pub fn monte_carlo_grid(
    scene: &Scene,
    sample: usize,
    settings: &LightSettings,
) -> Result<RzGrid, String> {
    let element = scene.elements.get(sample).ok_or("no such element")?;
    let ElementKind::Sample {
        layers, diameter, ..
    } = &element.kind
    else {
        return Err(format!("`{}` is not a sample", element.id));
    };
    Ok(RzGrid {
        radius: settings.radius.unwrap_or(diameter / 2.0),
        rings: settings.rings.max(4),
        z: (0.0, layers.iter().map(|l| l.0).sum()),
        slices: settings.slices.max(4),
    })
}

/// The light in sample `sample` from a Monte Carlo run (`crate::photon`): the absorbed
/// power density from its absorption, the fluence rate from its track (in `direct`, the
/// whole light; `diffuse` is zero), per layer what was absorbed.
pub fn light_from_transport(
    scene: &Scene,
    sample: usize,
    transport: &crate::photon::Transport,
    wavelength: f64,
    packets: u64,
    gpu: Option<String>,
) -> Result<SampleLight, String> {
    let element = scene.elements.get(sample).ok_or("no such element")?;
    let g = transport.grid;
    let absorbed: Vec<f64> = (0..g.cells())
        .map(|c| transport.absorbed[c] / g.volume(c % g.rings))
        .collect();
    Ok(SampleLight {
        id: element.id.clone(),
        grid: g,
        wavelength,
        direct: transport.fluence(),
        diffuse: vec![0.0; g.cells()],
        absorbed,
        scattered: 0.0,
        direct_absorbed: transport.absorbed.iter().sum(),
        diffuse_light: None,
        parts: transport
            .absorbed_by_layer
            .iter()
            .enumerate()
            .map(|(k, a)| PartLight {
                part: format!("layer {}", k + 1),
                direct: *a,
                diffuse: 0.0,
            })
            .collect(),
        monte_carlo: Some(MonteCarloAccount {
            packets,
            launched: transport.launched,
            reflected: transport.reflected,
            transmitted: transport.transmitted,
            absorbed_outside: transport.absorbed_outside,
            roulette: transport.roulette,
            gpu,
        }),
    })
}

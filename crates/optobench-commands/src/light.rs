//! `illumination` and `leak` (M21d, M21e): the light at the sample, and the excitation light
//! that reaches the detectors.

use optobench_analysis::emission::Amount;
use optobench_analysis::illumination::{BAND_LEVEL, illumination as at_sample};
use optobench_analysis::leak::{LeakSettings, Way, leak as leaks, needed};
use optobench_analysis::light::{Summary, counted, in_band, summary};
use optobench_scene::spectrum::Light;
use optobench_scene::{Detector, DetectorResult, Scene};
use serde_json::{Value, json};

use crate::psf::{detector_of, moved_scene};
use crate::trace::text;
use crate::{CommandError, ErrorCode, Parameters, check_keys};

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::InvalidParameters, message)
}

/// Nanometres, without the digits a change of unit adds.
fn nm(micrometres: f64) -> f64 {
    (micrometres * 1e9).round() / 1e6
}

fn amount(a: Amount) -> Value {
    json!({ "w": a.watts, "photons_per_s": a.photons })
}

fn summary_json(s: &Summary) -> Value {
    json!({
        "power_w": s.amount.watts,
        "photons_per_s": s.amount.photons,
        "mean_wavelength_nm": s.mean.map(nm),
        "peak_wavelength_nm": s.peak.map(nm),
    })
}

/// `band_nm`: [from, to].
fn band(parameters: &Parameters) -> Result<Option<(f64, f64)>, CommandError> {
    match parameters.get("band_nm") {
        None => Ok(None),
        Some(v) => v
            .as_array()
            .filter(|a| a.len() == 2)
            .and_then(|a| Some((a[0].as_f64()? / 1e3, a[1].as_f64()? / 1e3)))
            .filter(|(low, high)| *low > 0.0 && high > low)
            .map(Some)
            .ok_or_else(|| invalid("`band_nm` is [from, to] in nm")),
    }
}

/// Light in JSON: summed up, the share in a band, and what a detector counts of it.
pub(crate) fn light_json(
    light: &Light,
    detector: Option<&Detector>,
    band: Option<(f64, f64)>,
) -> Value {
    let s = summary(light);
    let mut out = summary_json(&s);
    if let Some(band) = band {
        let inside = in_band(light, band);
        out["band_nm"] = json!([nm(band.0), nm(band.1)]);
        out["band_share"] = if s.amount.watts > 0.0 {
            json!(inside / s.amount.watts)
        } else {
            Value::Null
        };
    }
    if let Some(q) = detector.and_then(|d| d.quantum_efficiency.as_ref()) {
        let (counts, outside) = counted(light, &q.curve);
        out["counted"] = amount(counts);
        out["quantum_efficiency_source"] = json!(q.source);
        if outside.watts > 0.0 {
            out["outside_response"] = amount(outside);
        }
    }
    out
}

/// A detector's light in JSON, both ways apart for a passive one.
pub(crate) fn detector_light(
    result: &DetectorResult,
    detector: &Detector,
    band: Option<(f64, f64)>,
) -> Value {
    let along = Light {
        spectra: result.spectra.clone(),
        lines: result.lines.clone(),
    };
    let mut out = light_json(&along, Some(detector), band);
    if let Some(backward) = &result.backward {
        out["backward"] = light_json(backward, Some(detector), band);
    }
    out
}

/// `illumination`: the light at the sample. Parameters `path`; `detector` (its id; default
/// the first passive one, else the first), `band_nm` ([from, to]: the share of the light in
/// it), `dofs`, `data_directory`. Each source is traced alone: what arrives (power, photons,
/// mean and peak wavelength), the greatest and the mean irradiance, the share outside the
/// band of the first filter it passes, and per fluorophore the one-photon excitation rate.
pub(crate) fn illumination(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &["path", "detector", "band_nm", "dofs", "data_directory"],
    )?;
    let (scene, path) = moved_scene(parameters)?;
    let detector = match text(parameters, "detector")? {
        Some(_) => detector_of(parameters, &scene, &path)?,
        None => scene
            .detectors
            .iter()
            .position(|d| d.passive)
            .map_or_else(|| detector_of(parameters, &scene, &path), Ok)?,
    };
    let band = band(parameters)?;
    let arrivals = at_sample(&scene, detector)
        .map_err(|e| CommandError::new(ErrorCode::Failed, format!("{path}: {e}")))?;
    let d = &scene.detectors[detector];
    let mut warnings = scene.notes.clone();
    let sources: Vec<Value> = arrivals
        .iter()
        .map(|a| {
            for rate in &a.rates {
                if rate.saturation.is_some_and(|s| s > 0.1) {
                    warnings.push(format!(
                        "`{}` excites `{}` {:.2} times per lifetime at the greatest irradiance: near 1 it saturates, and the rates are too high",
                        a.source,
                        rate.fluorophore,
                        rate.saturation.unwrap_or(0.0),
                    ));
                }
                if rate.outside > 1e-3 {
                    warnings.push(format!(
                        "{:.1} % of `{}`'s light is at wavelengths `{}`'s cross-section does not cover, and is not counted",
                        100.0 * rate.outside,
                        a.source,
                        rate.fluorophore,
                    ));
                }
            }
            let mut out = light_json(&a.light, None, band);
            out["source"] = json!(a.source);
            out["launched_w"] = json!(a.launched);
            out["share_of_launched"] = json!(a.summary.amount.watts / a.launched);
            out["peak_irradiance_w_per_mm2"] = json!(a.peak_irradiance);
            out["mean_irradiance_w_per_mm2"] = json!(a.mean_irradiance);
            if a.outside_curves > 0.0 {
                out["outside_curves_w"] = json!(a.outside_curves);
            }
            out["exciter"] = match &a.exciter {
                None => Value::Null,
                Some(e) => json!({
                    "id": e.id,
                    "level": BAND_LEVEL,
                    "bands_nm": e.bands
                        .iter()
                        .map(|(low, high)| json!([
                            nm(*low),
                            if high.is_finite() { json!(nm(*high)) } else { json!("inf") },
                        ]))
                        .collect::<Vec<_>>(),
                    "share_outside": e.outside,
                }),
            };
            out["excitation"] = a
                .rates
                .iter()
                .map(|r| {
                    json!({
                        "fluorophore": r.fluorophore,
                        "peak_rate_per_s": r.peak,
                        "mean_rate_per_s": r.mean,
                        "saturation": r.saturation,
                        "share_outside": r.outside,
                    })
                })
                .collect();
            out
        })
        .collect();
    Ok(json!({
        "scene": path,
        "detector": d.id,
        "passive": d.passive,
        "sources": sources,
        "warnings": warnings,
    }))
}

fn positive(parameters: &Parameters, key: &str) -> Result<Option<f64>, CommandError> {
    parameters
        .get(key)
        .map(|v| {
            v.as_f64()
                .filter(|x| *x > 0.0 && x.is_finite())
                .ok_or_else(|| invalid(format!("`{key}` is a number above 0")))
        })
        .transpose()
}

fn way_json(way: &Way, detector: &Detector) -> Value {
    let mut out = light_json(&way.light, Some(detector), None);
    out["od"] = json!(way.density);
    out["od_is_lower_bound"] = json!(way.floored > 0.0);
    out["floor_share"] = json!(way.floored);
    out["blocking"] = way
        .blocking
        .iter()
        .map(|b| json!({ "id": b.id, "by": if b.reflected { "reflecting" } else { "passing" }, "od": b.density }))
        .collect();
    out
}

fn source_of(scene: &Scene, parameters: &Parameters) -> Result<Vec<usize>, CommandError> {
    match text(parameters, "source")? {
        None => Ok((0..scene.sources.len()).collect()),
        Some(id) => scene
            .sources
            .iter()
            .position(|s| s.id == id)
            .map(|k| vec![k])
            .ok_or_else(|| invalid(crate::trace::no_source(scene, id))),
    }
}

/// `leak`: the excitation light on the detectors. Parameters `path`; `source` (an id;
/// default every source, each traced alone), `cutoff` (reflections below this share of the
/// launched power are not followed; default 1e-12), `rings` (of directions for light a
/// sample scatters back, 1 to 12, default 3), `signal_w` (the wanted light on the detector)
/// with `ratio` (how many times the leak it should be, default 10) for the optical density
/// still needed, `dofs`, `data_directory`. Per detector: the light on main paths, by
/// reflection and scattered back by the sample (its `diffuse_reflectance`), each with its
/// OD from the launched power, which elements held it back, and whether it rests on a
/// curve's floor.
pub(crate) fn leak(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            "path",
            "source",
            "cutoff",
            "rings",
            "signal_w",
            "ratio",
            "dofs",
            "data_directory",
        ],
    )?;
    let (scene, path) = moved_scene(parameters)?;
    let mut settings = LeakSettings::default();
    if let Some(cutoff) = positive(parameters, "cutoff")? {
        if cutoff >= 1.0 {
            return Err(invalid("`cutoff` is a share below 1"));
        }
        settings.cutoff = cutoff;
    }
    if let Some(rings) = parameters.get("rings") {
        settings.rings = rings
            .as_u64()
            .filter(|n| (1..=12).contains(n))
            .ok_or_else(|| invalid("`rings` is a whole number from 1 to 12"))?
            as usize;
    }
    let signal = positive(parameters, "signal_w")?;
    let ratio = positive(parameters, "ratio")?;
    if ratio.is_some() && signal.is_none() {
        return Err(invalid("`ratio` goes with `signal_w`"));
    }
    let ratio = ratio.unwrap_or(10.0);
    let mut sources = Vec::new();
    let mut warnings = scene.notes.clone();
    for index in source_of(&scene, parameters)? {
        let l = leaks(&scene, index, &settings)
            .map_err(|e| CommandError::new(ErrorCode::Failed, format!("{path}: {e}")))?;
        let detectors: Vec<Value> = l
            .detectors
            .iter()
            .filter_map(|d| {
                let own = scene.detectors.iter().find(|x| x.id == d.detector)?;
                // What is aimed at the detector is not counted as a leak.
                let total = d.reflected.summary.amount.watts + d.scattered.summary.amount.watts;
                let mut out = json!({
                    "detector": d.detector,
                    "leak_w": total,
                    "leak_od": (total > 0.0).then(|| -(total / l.launched).log10()),
                    "direct": way_json(&d.direct, own),
                    "reflected": way_json(&d.reflected, own),
                    "scattered": way_json(&d.scattered, own),
                });
                if let Some(signal) = signal {
                    out["needed_od"] = json!(needed(total, signal, ratio));
                }
                Some(out)
            })
            .collect();
        let mut value = json!({
            "source": l.source,
            "launched_w": l.launched,
            "detectors": detectors,
            "scattering": l.scattering.iter().map(|s| json!({
                "sample": s.sample,
                "layer": s.layer,
                "source": s.source,
                "entering_w": s.entering,
                "back_w": s.back,
                "followed_w": s.followed,
                "outside_w": s.outside,
            })).collect::<Vec<_>>(),
            "rays": l.rays,
            "below_cutoff_w": l.below_cutoff,
        });
        if l.outside_curves > 0.0 {
            value["outside_curves_w"] = json!(l.outside_curves);
        }
        if let Some(warning) = crate::trace::unfollowed_warning(l.unfollowed, l.launched) {
            value["unfollowed_w"] = json!(l.unfollowed);
            warnings.push(format!("`{}`: {warning}", l.source));
        }
        // Light not followed that is more than a tenth of a leak could have changed it.
        let largest = l
            .detectors
            .iter()
            .map(|d| d.reflected.summary.amount.watts + d.scattered.summary.amount.watts)
            .fold(0.0, f64::max);
        if l.below_cutoff > 0.0 && l.below_cutoff >= 0.1 * largest {
            let times = if largest > 0.0 {
                format!("{:.3} times the largest leak", l.below_cutoff / largest)
            } else {
                "and no leak was found".to_owned()
            };
            warnings.push(format!(
                "`{}`: {:.3e} W was reflected below the cutoff and not followed (`below_cutoff_w`), {times}; part of it may reach the detectors: lower `cutoff` (now {:e})",
                l.source, l.below_cutoff, settings.cutoff
            ));
        }
        sources.push(value);
    }
    Ok(json!({
        "scene": path,
        "cutoff": settings.cutoff,
        "sources": sources,
        "warnings": warnings,
    }))
}

//! `fluorescence`, `separation` and `combinations` (M21f, M21g).

use std::sync::Arc;

use optobench_analysis::emission::Amount;
use optobench_analysis::fluorescence::{FluorescenceSettings, signal_to_noise, signals};
use optobench_analysis::leak::LeakSettings;
use optobench_analysis::separation::{
    Goal, Limit, Path, Quantity, SeparationSettings, Slot, combinations as ranked, count,
    separation as separated,
};
use optobench_io::curves;
use optobench_scene::Purpose;
use serde_json::{Value, json};

use crate::light::light_json;
use crate::materials::data_directory;
use crate::psf::moved_scene;
use crate::trace::text;
use crate::{CommandError, ErrorCode, Parameters, check_keys};

/// The most combinations run unless `most` says otherwise.
const MOST: usize = 200;

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::InvalidParameters, message)
}

fn amount(a: Amount) -> Value {
    json!({ "w": a.watts, "photons_per_s": a.photons })
}

fn whole(
    parameters: &Parameters,
    key: &str,
    range: (u64, u64),
    default: usize,
) -> Result<usize, CommandError> {
    match parameters.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .filter(|n| (range.0..=range.1).contains(n))
            .map(|n| n as usize)
            .ok_or_else(|| {
                invalid(format!(
                    "`{key}` is a whole number from {} to {}",
                    range.0, range.1
                ))
            }),
    }
}

fn number(parameters: &Parameters, key: &str) -> Result<Option<f64>, CommandError> {
    parameters
        .get(key)
        .map(|v| {
            v.as_f64()
                .filter(|x| *x >= 0.0 && x.is_finite())
                .ok_or_else(|| invalid(format!("`{key}` is a number, 0 or more")))
        })
        .transpose()
}

/// How finely: `slices`, `cells`, `rings`, `cutoff`.
fn settings(parameters: &Parameters) -> Result<(FluorescenceSettings, LeakSettings), CommandError> {
    let f = FluorescenceSettings::default();
    let mut l = LeakSettings::default();
    if let Some(cutoff) = number(parameters, "cutoff")? {
        if !(cutoff > 0.0 && cutoff < 1.0) {
            return Err(invalid("`cutoff` is a share above 0 and below 1"));
        }
        l.cutoff = cutoff;
    }
    Ok((
        FluorescenceSettings {
            slices: whole(parameters, "slices", (1, 200), f.slices)?,
            cells: whole(parameters, "cells", (1, 50), f.cells)?,
            rings: whole(parameters, "rings", (1, 40), f.rings)?,
        },
        l,
    ))
}

const SETTINGS: &[&str] = &["slices", "cells", "rings", "cutoff"];

/// `fluorescence`: one-photon fluorescence on the detectors. Parameters `path`; `sources`
/// (ids that are on; default all), `slices`, `cells`, `rings` (how finely emitters are placed
/// and traced; default 8, 5, 5), `cutoff` (the leak's), `dark_per_s` (dark counts of every
/// detector, default 0), `exposure_s` (default 1), `dofs`, `data_directory`. Per source and
/// fluorophore: excited, emitted, collected, arriving and counted, with the share each step
/// lets through; per detector the crosstalk matrix, and per fluorophore its signal against
/// the other dyes, the leak and the dark counts, S / √(S + B).
pub(crate) fn fluorescence(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            &[
                "path",
                "sources",
                "dark_per_s",
                "exposure_s",
                "dofs",
                "data_directory",
            ],
            SETTINGS,
        ]
        .concat(),
    )?;
    let (scene, path) = moved_scene(parameters)?;
    let fail = |e: String| CommandError::new(ErrorCode::Failed, format!("{path}: {e}"));
    let on: Vec<usize> = match parameters.get("sources") {
        None => (0..scene.sources.len()).collect(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| invalid("`sources` is a list of ids"))?
            .iter()
            .map(|id| {
                scene
                    .sources
                    .iter()
                    .position(|s| id == s.id.as_str())
                    .ok_or_else(|| invalid(format!("no source {id}")))
            })
            .collect::<Result<_, _>>()?,
    };
    let (f, l) = settings(parameters)?;
    let dark = number(parameters, "dark_per_s")?.unwrap_or(0.0);
    let exposure = number(parameters, "exposure_s")?.unwrap_or(1.0);
    let s = signals(&scene, &on, &f, &l).map_err(fail)?;
    let mut warnings: Vec<String> = scene.notes.clone();
    for x in &s.fluorescence {
        if x.outside > 1e-3 {
            warnings.push(format!(
                "{:.1} % of `{}`'s light is at wavelengths `{}`'s cross-section does not cover, and is not counted",
                100.0 * x.outside,
                x.source,
                x.fluorophore,
            ));
        }
    }
    let ratio = |a: f64, b: f64| if b > 0.0 { json!(a / b) } else { Value::Null };
    let each: Vec<Value> = s
        .fluorescence
        .iter()
        .map(|x| {
            json!({
                "source": x.source,
                "fluorophore": x.fluorophore,
                "excitations_per_s": x.excited,
                "emitted": amount(x.emitted),
                "collected": amount(x.collected),
                "collected_share": ratio(x.collected.photons, x.emitted.photons),
                "detectors": x.detectors.iter().map(|d| {
                    let own = scene.detectors.iter().find(|o| o.id == d.detector);
                    let mut value = light_json(&d.light, own, None);
                    value["detector"] = json!(d.detector);
                    value["share_of_emitted"] = ratio(d.arriving.photons, x.emitted.photons);
                    value["share_of_collected"] = ratio(d.arriving.photons, x.collected.photons);
                    value["counted_share"] = d.counted.map_or(Value::Null, |c| ratio(c.photons, d.arriving.photons));
                    value
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    let detectors: Vec<Value> = s
        .detectors
        .iter()
        .map(|d| {
            let all: f64 = d.dyes.iter().map(|x| x.1).sum();
            json!({
                "detector": d.detector,
                "counts": if d.counted { "counted" } else { "arriving (no quantum efficiency)" },
                "leak_per_s": d.leak,
                "dark_per_s": dark,
                "fluorophores": d.dyes.iter().map(|(id, signal)| {
                    let background = all - signal + d.leak + dark;
                    json!({
                        "fluorophore": id,
                        "signal_per_s": signal,
                        "share": ratio(*signal, all),
                        "background_per_s": background,
                        "signal_to_background": ratio(*signal, background),
                        "signal_to_noise": signal_to_noise(*signal, background, exposure),
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "scene": path,
        "exposure_s": exposure,
        "fluorescence": each,
        "detectors": detectors,
        "warnings": warnings,
    }))
}

fn purpose(p: Purpose) -> &'static str {
    match p {
        Purpose::Image => "image",
        Purpose::Stimulate => "stimulate",
    }
}

fn path_json(p: &Path) -> Value {
    json!({
        "id": p.id,
        "purpose": purpose(p.purpose),
        "sample": p.sample,
        "received": p.received.iter().map(|r| {
            let mut value = light_json(&r.light, None, None);
            value["depth_mm"] = json!(r.depth);
            value["ray_radius_mm"] = json!(r.ray_radius);
            value["diffraction_radius_mm"] = json!(r.diffraction_radius);
            value["irradiance_w_per_mm2"] = json!(r.irradiance);
            value
        }).collect::<Vec<_>>(),
        "actuators": p.uptake.iter().map(|u| json!({
            "actuator": u.actuator,
            "share": u.share,
            "power_w": u.power,
            "share_outside": u.outside,
        })).collect::<Vec<_>>(),
        "fluorophores": p.dyes.iter().map(|d| json!({
            "fluorophore": d.fluorophore,
            "excitations_per_s": d.excited,
            "detectors": d.on_detectors.iter().map(|(id, n)| json!({ "detector": id, "per_s": n })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "leak": p.leak.iter().map(|(id, n)| json!({ "detector": id, "per_s": n })).collect::<Vec<_>>(),
    })
}

fn separation_settings(parameters: &Parameters) -> Result<SeparationSettings, CommandError> {
    let (fluorescence, leak) = settings(parameters)?;
    let depths = match parameters.get("depths_mm") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .and_then(|a| a.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>())
            .filter(|d| !d.is_empty() && d.iter().all(|z| *z >= 0.0))
            .ok_or_else(|| invalid("`depths_mm` is a list of depths, 0 or more"))?,
    };
    Ok(SeparationSettings {
        depths,
        sample: text(parameters, "sample")?.map(str::to_owned),
        fluorescence,
        leak,
    })
}

/// `separation`: each light path alone. Parameters `path`; `sample` (id; default the first),
/// `depths_mm` (from its first face; default its layers' faces and middles), `slices`,
/// `cells`, `rings`, `cutoff` (as `fluorescence`), `dofs`, `data_directory`. Per path: the
/// light received in the sample by depth (power, photons, spot, irradiance), what each
/// actuator takes up, what each fluorophore is excited by and brings to the detectors, and
/// the path's own light on the detectors. Paths together are their sums.
pub(crate) fn separation(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            &["path", "sample", "depths_mm", "dofs", "data_directory"],
            SETTINGS,
        ]
        .concat(),
    )?;
    let (scene, path) = moved_scene(parameters)?;
    let settings = separation_settings(parameters)?;
    let paths = separated(&scene, &settings).map_err(|e| {
        CommandError::new(
            ErrorCode::Failed,
            format!("{path}: {e}{}", crate::trace::notes_said(&scene)),
        )
    })?;
    Ok(json!({
        "scene": path,
        "paths": paths.iter().map(path_json).collect::<Vec<_>>(),
        "warnings": scene.notes,
    }))
}

/// A quantity: `{ "of": "signal", "fluorophore": …, "detector": … }` and so on.
fn quantity(value: &Value, what: &str) -> Result<Quantity, CommandError> {
    let field = |key: &str| {
        value[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| invalid(format!("{what}: missing `{key}`")))
    };
    Ok(match field("of")?.as_str() {
        "signal" => Quantity::Signal {
            fluorophore: field("fluorophore")?,
            detector: field("detector")?,
        },
        "leak" => Quantity::Leak {
            detector: field("detector")?,
        },
        "crosstalk" => Quantity::Crosstalk {
            fluorophore: field("fluorophore")?,
            detector: field("detector")?,
        },
        "uptake" => Quantity::Uptake {
            actuator: field("actuator")?,
            path: field("light_path")?,
        },
        "signal-to-noise" => Quantity::SignalToNoise {
            fluorophore: field("fluorophore")?,
            detector: field("detector")?,
        },
        other => {
            return Err(invalid(format!(
                "{what}: `of` = `{other}` is not known; use \"signal\", \"leak\", \"crosstalk\", \"uptake\" or \"signal-to-noise\""
            )));
        }
    })
}

/// `combinations`: which filters keep the light paths apart best. Parameters `path`; `slots`
/// ({ "<element>": ["<curve>", …] }: filters and beamsplitters by id, a cube's as
/// `<cube>_exciter`, each with imported curves to try), `goal` ({ "of": "signal", "leak",
/// "crosstalk", "uptake" or "signal-to-noise", with "fluorophore", "detector", "actuator",
/// "light_path" as it needs, "want": "most" or "least" }), `limits` (a list of the same with
/// "least" and/or "most" as numbers), `most` (the most combinations to run, default 200),
/// `count_only` (true: only how many there are), and `separation`'s `sample`, `slices`,
/// `cells`, `rings`, `cutoff`, with `dofs` and `data_directory`. Every combination is traced
/// for itself and all are returned, those that keep the limits first, best goal first.
pub(crate) fn combinations(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            &[
                "path",
                "slots",
                "goal",
                "limits",
                "most",
                "count_only",
                "sample",
                "dofs",
                "data_directory",
            ],
            SETTINGS,
        ]
        .concat(),
    )?;
    let (scene, path) = moved_scene(parameters)?;
    let fail = |e: String| CommandError::new(ErrorCode::Failed, format!("{path}: {e}"));
    let wanted = parameters
        .get("slots")
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty())
        .ok_or_else(|| {
            invalid("`slots` is an object: an element's id to the curves to try there")
        })?;
    let root = data_directory(parameters)?;
    let mut slots = Vec::new();
    for (element, names) in wanted {
        let names = names
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid(format!("`slots.{element}` is a list of curves")))?;
        let candidates = names
            .iter()
            .map(|n| {
                let name = n
                    .as_str()
                    .ok_or_else(|| invalid(format!("`slots.{element}` is a list of names")))?;
                let curve = curves::load(&root, name).map_err(fail)?;
                Ok((name.to_owned(), Arc::new(curve.named(name))))
            })
            .collect::<Result<Vec<_>, CommandError>>()?;
        slots.push(Slot {
            element: element.clone(),
            candidates,
        });
    }
    let n = count(&slots);
    if parameters.get("count_only") == Some(&json!(true)) {
        return Ok(json!({ "scene": path, "count": n }));
    }
    let most = whole(parameters, "most", (1, 1_000_000), MOST)?;
    if n > most {
        return Err(invalid(format!(
            "{n} combinations, more than {most}: raise `most` to run them, or try fewer curves"
        )));
    }
    let goal = parameters
        .get("goal")
        .ok_or_else(|| invalid("missing parameter `goal`"))?;
    let want = match goal["want"].as_str() {
        Some("most") => true,
        Some("least") => false,
        _ => return Err(invalid("`goal.want` is \"most\" or \"least\"")),
    };
    let goal = Goal {
        quantity: quantity(goal, "`goal`")?,
        most: want,
    };
    let limits = match parameters.get("limits") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| invalid("`limits` is a list"))?
            .iter()
            .map(|l| {
                let bound = |key: &str| -> Result<Option<f64>, CommandError> {
                    match &l[key] {
                        Value::Null => Ok(None),
                        v => v
                            .as_f64()
                            .map(Some)
                            .ok_or_else(|| invalid(format!("a limit's `{key}` is a number"))),
                    }
                };
                let limit = Limit {
                    quantity: quantity(l, "a limit")?,
                    least: bound("least")?,
                    most: bound("most")?,
                };
                if limit.least.is_none() && limit.most.is_none() {
                    return Err(invalid("a limit has `least`, `most` or both"));
                }
                Ok(limit)
            })
            .collect::<Result<Vec<_>, CommandError>>()?,
    };
    let settings = separation_settings(parameters)?;
    let found = ranked(&scene, &slots, &goal, &limits, &settings).map_err(fail)?;
    Ok(json!({
        "scene": path,
        "count": n,
        "slots": slots.iter().map(|s| s.element.clone()).collect::<Vec<_>>(),
        "combinations": found.iter().map(|c| json!({
            "choice": slots.iter().zip(&c.choice).map(|(s, name)| (s.element.clone(), json!(name))).collect::<serde_json::Map<_, _>>(),
            "goal": c.goal,
            "limits": c.limits,
            "kept": c.kept,
        })).collect::<Vec<_>>(),
    }))
}

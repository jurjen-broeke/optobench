//! `curve-properties` and the graph kind `curve`: what a filter's curve in the library is
//! worth (M21a, `optobench_analysis::curve`).

use optobench_analysis::curve::{
    Blocking, CurveProperties, CurveSettings, Edge, blocking, density, properties, reflectance,
};
use optobench_analysis::graph::{self as graphs, CurveQuantity, Graph};
use optobench_io::curves;
use optobench_trace::coating::{CoatingCurve, at_floor, polarization_bounds};
use serde_json::{Value, json};

use crate::materials::{data_directory, text};
use crate::{CommandError, ErrorCode, Parameters, check_keys};

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::InvalidParameters, message)
}

fn failed(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::Failed, message)
}

/// Nanometres, without the digits a change of unit adds.
fn nm(micrometres: f64) -> f64 {
    (micrometres * 1e9).round() / 1e6
}

/// [from, to] in nm as µm.
fn range_of(value: &Value, key: &str) -> Result<(f64, f64), CommandError> {
    value
        .as_array()
        .filter(|a| a.len() == 2)
        .and_then(|a| Some((a[0].as_f64()? / 1e3, a[1].as_f64()? / 1e3)))
        .filter(|(low, high)| *low > 0.0 && high > low)
        .ok_or_else(|| invalid(format!("`{key}`: a range is [from, to] in nm")))
}

/// `key`: a range, or a list of them.
fn ranges(parameters: &Parameters, key: &str) -> Result<Vec<(f64, f64)>, CommandError> {
    match parameters.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(list)) if list.iter().all(Value::is_array) => {
            list.iter().map(|v| range_of(v, key)).collect()
        }
        Some(v) => Ok(vec![range_of(v, key)?]),
    }
}

fn fraction(parameters: &Parameters, key: &str, default: f64) -> Result<f64, CommandError> {
    match parameters.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|f| *f > 0.0 && *f < 1.0)
            .ok_or_else(|| invalid(format!("`{key}` is between 0 and 1"))),
    }
}

fn edge_json(edge: Option<Edge>) -> Value {
    match edge {
        None => Value::Null,
        Some(e) => json!({
            "wavelength_nm": nm(e.wavelength),
            "width_10_90_nm": e.steepness.map(nm),
        }),
    }
}

fn properties_json(p: &CurveProperties) -> Value {
    json!({
        "range_nm": [nm(p.range.0), nm(p.range.1)],
        "class": p.class.name(),
        "threshold": p.threshold,
        "threshold_lowered": p.threshold_lowered,
        "bands": p.bands.iter().map(|b| json!({
            "low": edge_json(b.low),
            "high": edge_json(b.high),
            "centre_nm": b.centre().map(nm),
            "width_nm": b.width().map(nm),
            "peak": b.peak.0,
            "peak_nm": nm(b.peak.1),
            "mean": b.mean,
            "kept_above_nm": b.kept.map(|k| [nm(k.0), nm(k.1)]),
        })).collect::<Vec<_>>(),
        "ripples_nm": p.ripples.iter().map(|r| [nm(r.0), nm(r.1)]).collect::<Vec<_>>(),
        "floor": p.floor,
        "floor_density": p.floor.map(density),
    })
}

fn blocking_json(b: &Blocking) -> Value {
    json!({
        "range_nm": [nm(b.range.0), nm(b.range.1)],
        "least_density": b.least.0,
        "least_at_nm": nm(b.least.1),
        "least_is_lower_bound": b.least_is_bound,
        "density_of_mean": b.of_mean,
        "floor_share": b.floor_share,
    })
}

/// The curve the parameters name: `name`, or the average of the pair `s` and `p`. With
/// what it is called, its records and, for a pair, both curves.
struct Chosen {
    label: String,
    curve: CoatingCurve,
    records: Vec<Value>,
    pair: Option<(CoatingCurve, CoatingCurve)>,
}

fn chosen(parameters: &Parameters) -> Result<Chosen, CommandError> {
    let root = data_directory(parameters)?;
    let load = |name: &str| -> Result<(CoatingCurve, Value), CommandError> {
        Ok((
            curves::load(&root, name).map_err(failed)?,
            curves::record(&root, name).map_err(failed)?,
        ))
    };
    match (
        text(parameters, "name")?,
        text(parameters, "s")?,
        text(parameters, "p")?,
    ) {
        (Some(name), None, None) => {
            let (curve, record) = load(name)?;
            Ok(Chosen {
                label: name.to_owned(),
                curve,
                records: vec![record],
                pair: None,
            })
        }
        (None, Some(s), Some(p)) => {
            let ((s_curve, s_record), (p_curve, p_record)) = (load(s)?, load(p)?);
            for (name, record, wanted) in [(s, &s_record, "s"), (p, &p_record, "p")] {
                if record["polarization"] != wanted {
                    return Err(invalid(format!(
                        "curve `{name}` is not imported as {wanted}-polarised (`polarization`)"
                    )));
                }
            }
            if s_record["angle_of_incidence_deg"] != p_record["angle_of_incidence_deg"] {
                return Err(invalid(format!(
                    "curves `{s}` and `{p}` are for different angles of incidence"
                )));
            }
            let curve = CoatingCurve::average(&s_curve, &p_curve).ok_or_else(|| {
                invalid(format!(
                    "curves `{s}` and `{p}` share no wavelengths, or move differently with the angle"
                ))
            })?;
            Ok(Chosen {
                label: format!("{s}, {p}"),
                curve,
                records: vec![s_record, p_record],
                pair: Some((s_curve, p_curve)),
            })
        }
        _ => Err(invalid(
            "give `name` (a curve), or `s` and `p` (the pair of a curve for polarised light)",
        )),
    }
}

/// `curve-properties`: a filter's curve (`name`, or the pair `s` and `p`) measured over
/// `range_nm` (default [350, 900]): its class, bands, edges, floor. Optionally `threshold`
/// (the T of an edge, default 0.5), `above` (the T a band's guaranteed part keeps, default
/// 0.9), `ripple_nm` (default 2), `blocking_nm` and `reflectance_nm` (a range or a list of
/// them), `wavelengths_nm` (T, R and OD there, with the bounds for polarised light where
/// only an average is known), `angle_deg` (the curve at another angle of incidence in air;
/// the curve needs an effective index) and `data_directory`.
pub(crate) fn curve_properties(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            "name",
            "s",
            "p",
            "range_nm",
            "threshold",
            "above",
            "ripple_nm",
            "blocking_nm",
            "reflectance_nm",
            "wavelengths_nm",
            "angle_deg",
            "data_directory",
        ],
    )?;
    let Chosen {
        label,
        mut curve,
        records,
        mut pair,
    } = chosen(parameters)?;
    let known_angle = records[0]["angle_of_incidence_deg"].as_f64();
    let mut warnings: Vec<String> = Vec::new();
    for record in &records {
        for w in record["warnings"].as_array().into_iter().flatten() {
            warnings.extend(w.as_str().map(str::to_owned));
        }
    }
    let angle = match parameters.get("angle_deg") {
        None => known_angle,
        Some(v) => {
            let angle = v
                .as_f64()
                .filter(|a| (0.0..90.0).contains(a))
                .ok_or_else(|| invalid("`angle_deg` is from 0 to 90"))?;
            let sin = angle.to_radians().sin();
            let moved = |c: &CoatingCurve| {
                c.seen_at(sin).ok_or_else(|| {
                    invalid(format!(
                        "`{label}` does not move with the angle: import it with `effective_index`"
                    ))
                })
            };
            curve = moved(&curve)?;
            pair = match pair {
                None => None,
                Some((s, p)) => Some((moved(&s)?, moved(&p)?)),
            };
            // The formula moves a curve; it does not split s from p.
            if pair.is_none() && angle > 30.0 && known_angle.is_none_or(|k| k < angle - 5.0) {
                warnings.push(format!(
                    "moved to {angle}° from {}°: s and p part there, which the move does not show",
                    known_angle.unwrap_or(0.0)
                ));
            }
            Some(angle)
        }
    };
    let mut settings = CurveSettings::default();
    if let Some(v) = parameters.get("range_nm") {
        settings.range = range_of(v, "range_nm")?;
    }
    settings.threshold = fraction(parameters, "threshold", settings.threshold)?;
    settings.above = fraction(parameters, "above", settings.above)?;
    if let Some(v) = parameters.get("ripple_nm") {
        settings.ripple = v
            .as_f64()
            .filter(|r| *r >= 0.0 && r.is_finite())
            .ok_or_else(|| invalid("`ripple_nm` is 0 or more"))?
            / 1e3;
    }
    let measured = properties(&curve, &settings).map_err(failed)?;
    // Where only the average of s and p is known, a polarised beam is bounded. An s or a p
    // curve alone is what it says; a file that does not say is taken as an average.
    let average = pair.is_none() && !matches!(records[0]["polarization"].as_str(), Some("s" | "p"));
    let floor = measured.floor;
    let rows = match parameters.get("wavelengths_nm") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| invalid("`wavelengths_nm` is a list of numbers"))?
            .iter()
            .map(|w| {
                let w = w
                    .as_f64()
                    .ok_or_else(|| invalid("`wavelengths_nm` is a list of numbers"))?;
                let at =
                    |c: &CoatingCurve| c.at(w / 1e3).map_err(|e| failed(format!("{w} nm: {e}")));
                let (r, t) = at(&curve)?;
                let known = if t > 0.0 { Some(t) } else { floor };
                let mut row = json!({
                    "wavelength_nm": w,
                    "transmittance": t,
                    "reflectance": r,
                    "density": known.map(density),
                    "density_is_lower_bound": t <= 0.0 || floor.is_some_and(|f| at_floor(t, f)),
                });
                if average {
                    let (t_bounds, r_bounds) = (polarization_bounds(t), polarization_bounds(r));
                    row["polarized_transmittance"] = json!([t_bounds.0, t_bounds.1]);
                    row["polarized_reflectance"] = json!([r_bounds.0, r_bounds.1]);
                }
                if let Some((s, p)) = &pair {
                    for (key, c) in [("s", s), ("p", p)] {
                        let (r, t) = at(c)?;
                        row[key] = json!({ "transmittance": t, "reflectance": r });
                    }
                }
                Ok(row)
            })
            .collect::<Result<_, CommandError>>()?,
    };
    let blocked = ranges(parameters, "blocking_nm")?
        .into_iter()
        .map(|r| {
            blocking(&curve, r)
                .map(|b| blocking_json(&b))
                .map_err(failed)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let reflected = ranges(parameters, "reflectance_nm")?
        .into_iter()
        .map(|r| {
            let (mean, least) = reflectance(&curve, r).map_err(failed)?;
            Ok(json!({
                "range_nm": [nm(r.0), nm(r.1)],
                "mean": mean,
                "least": least.0,
                "least_at_nm": nm(least.1),
            }))
        })
        .collect::<Result<Vec<_>, CommandError>>()?;
    let mut result = properties_json(&measured);
    result["name"] = json!(label);
    result["angle_of_incidence_deg"] = json!(angle);
    result["polarization"] = match &pair {
        Some(_) => json!("s and p"),
        None => records[0]["polarization"].clone(),
    };
    result["design"] = json!(records.iter().all(|r| r["design"] == true));
    result["cone_half_angle_deg"] = records[0]["cone_half_angle_deg"].clone();
    result["reflectance_from"] = records[0]["reflectance"].clone();
    result["wavelengths"] = json!(rows);
    result["blocking"] = json!(blocked);
    result["reflectance"] = json!(reflected);
    result["warnings"] = json!(warnings);
    Ok(result)
}

/// The graph kind `curve`: `curves` (a list of names), `quantity` (`transmittance`, default,
/// `reflectance` or `density`), `range_nm` (default [350, 900]).
pub(crate) fn graph(parameters: &Parameters) -> Result<Graph, CommandError> {
    let root = data_directory(parameters)?;
    let names = parameters
        .get("curves")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
        .ok_or_else(|| invalid("`curves` is a list of the library's curves"))?;
    let list = names
        .iter()
        .map(|n| {
            let name = n
                .as_str()
                .ok_or_else(|| invalid("`curves` is a list of names"))?;
            Ok((name.to_owned(), curves::load(&root, name).map_err(failed)?))
        })
        .collect::<Result<Vec<_>, CommandError>>()?;
    let quantity = match text(parameters, "quantity")? {
        None | Some("transmittance") => CurveQuantity::Transmittance,
        Some("reflectance") => CurveQuantity::Reflectance,
        Some("density") => CurveQuantity::Density,
        Some(_) => {
            return Err(invalid(
                "`quantity` is \"transmittance\", \"reflectance\" or \"density\"",
            ));
        }
    };
    let range = match parameters.get("range_nm") {
        None => CurveSettings::default().range,
        Some(v) => range_of(v, "range_nm")?,
    };
    Ok(graphs::curves(&list, quantity, range))
}

//! Commands for the parts library: `import-part`, `parts`, `import-curve` and `curves`.

use std::path::Path;

use optobench_io::library;
use optobench_io::sidecar::PartMatch;
use optobench_library::{AdjusterKind, Glass, Outline, Part, PartType, Reach};
use serde_json::{Value, json};

use crate::materials::{data_directory, flag, required};
use crate::{CommandError, ErrorCode, Parameters, check_keys};

/// A length for JSON: infinite (flat) as `"inf"`.
pub(crate) fn length(value: f64) -> Value {
    if value.is_finite() {
        json!(value)
    } else if value > 0.0 {
        json!("inf")
    } else {
        json!("-inf")
    }
}

/// A mount's adjusters as JSON (mm for slides, degrees for tilts).
fn adjusters_json(part: &Part) -> Value {
    json!(
        part.adjusters
            .iter()
            .map(|a| {
                let mut value = json!({
                    "name": a.name,
                    "kind": a.kind.as_str(),
                    "axis": [a.axis.x, a.axis.y, a.axis.z],
                    "unit": match a.kind {
                        AdjusterKind::Slide => "mm",
                        AdjusterKind::Tilt => "deg",
                    },
                });
                if let Some(p) = a.pivot {
                    value["pivot"] = json!([p.x, p.y, p.z]);
                }
                match a.reach {
                    Reach::Unlimited => value["range"] = Value::Null,
                    Reach::Range { low, high } => value["range"] = json!([low, high]),
                    Reach::Travel(travel) => {
                        value["range"] = json!([-0.5 * travel, 0.5 * travel]);
                        value["travel"] = json!(travel);
                    }
                }
                value
            })
            .collect::<Vec<_>>()
    )
}

/// A part as JSON.
pub(crate) fn part_json(part: &Part, file: Option<&Path>) -> Value {
    if part.part_type == PartType::Mount {
        let mut value = json!({
            "key": part.key(),
            "part": part.number,
            "vendor": part.vendor,
            "type": part.part_type.as_str(),
            "source": part.source,
            "adjusters": adjusters_json(part),
        });
        if let Some(file) = file {
            value["file"] = json!(file.to_string_lossy());
        }
        return value;
    }
    if let Some(objective) = &part.objective {
        let mut value = json!({
            "key": part.key(),
            "part": part.number,
            "vendor": part.vendor,
            "type": part.part_type.as_str(),
            "source": part.source,
            "magnification": objective.magnification,
            "na": objective.na,
            "tube_lens_mm": objective.tube_lens,
            "focal_length_mm": objective.focal_length(),
            "back_aperture_mm": 2.0 * objective.focal_length() * objective.na,
            "working_distance_mm": objective.working_distance,
            "immersion": immersion_word(objective.immersion.as_ref()),
        });
        if let Some(p) = objective.parfocal_distance {
            value["parfocal_distance_mm"] = json!(p);
        }
        if let Some(file) = file {
            value["file"] = json!(file.to_string_lossy());
        }
        return value;
    }
    if let Some(cube) = &part.cube {
        let mut value = json!({
            "key": part.key(),
            "part": part.number,
            "vendor": part.vendor,
            "type": part.part_type.as_str(),
            "source": part.source,
            "side_mm": cube.side,
            "height_mm": cube.height,
            "axis_height_mm": cube.axis_height,
            "port_diameter_mm": cube.port_diameter,
            "exciter_seat_mm": cube.exciter_seat,
            "emitter_seat_mm": cube.emitter_seat,
            "emission_tilt_deg": cube.emission_tilt,
        });
        if let Some(file) = file {
            value["file"] = json!(file.to_string_lossy());
        }
        return value;
    }
    let mut value = json!({
        "key": part.key(),
        "part": part.number,
        "vendor": part.vendor,
        "type": part.part_type.as_str(),
        "source": part.source,
        "radii_mm": part.surfaces.iter().map(|s| length(s.radius)).collect::<Vec<_>>(),
        "thickness_mm": part.thickness,
        "glass": part.glass.iter().map(|g| match g {
            Glass::Named(name) => json!(name),
            Glass::Index(n) => json!(n),
            Glass::Model { nd, vd } => json!({ "nd": nd, "vd": vd }),
        }).collect::<Vec<_>>(),
        "products": part.products,
    });
    match part.outline {
        Some(Outline::Round { diameter }) => value["diameter_mm"] = json!(diameter),
        Some(Outline::Rectangular { width, height }) => {
            value["size_mm"] = json!([width, height]);
        }
        None => {}
    }
    // The curve a filter's response is, by name.
    if let Some(optobench_library::CoatingSpec::Curve(name)) = part
        .coating
        .as_ref()
        .or_else(|| part.coatings.iter().find(|c| c.covers_part()))
    {
        value["curve"] = json!(name);
    }
    if let Some(file) = file {
        value["file"] = json!(file.to_string_lossy());
    }
    value
}

/// An immersion in a word, for names and lists: `air` without one, a name as written
/// (lower case), `oil` for a model glass, else the index.
pub(crate) fn immersion_word(immersion: Option<&Glass>) -> String {
    match immersion {
        None => "air".into(),
        Some(Glass::Named(name)) => name.to_lowercase(),
        Some(Glass::Model { .. }) => "oil".into(),
        Some(Glass::Index(n)) if (*n - 1.0).abs() < 1e-9 => "air".into(),
        Some(Glass::Index(n)) => format!("n{n}"),
    }
}

/// An objective's default library name from its magnification, NA and immersion:
/// `25x-1.10-water` (M22a).
pub(crate) fn objective_name(spec: &optobench_library::ObjectiveSpec) -> String {
    let magnification = format!("{:.2}", spec.magnification);
    let magnification = magnification.trim_end_matches('0').trim_end_matches('.');
    format!(
        "{magnification}x-{:.2}-{}",
        spec.na,
        immersion_word(spec.immersion.as_ref())
    )
}

/// A medium given to a command: a name, an index or `{ "nd": …, "vd": … }`.
fn glass_parameter(value: &Value, key: &str) -> Result<Glass, CommandError> {
    let invalid = || {
        CommandError::new(
            ErrorCode::InvalidParameters,
            format!("`{key}` is a material's name, an index or {{ \"nd\": …, \"vd\": … }}"),
        )
    };
    match value {
        Value::String(name) => Ok(Glass::Named(name.clone())),
        Value::Number(n) => n.as_f64().map(Glass::Index).ok_or_else(invalid),
        Value::Object(o) => match (
            o.get("nd").and_then(Value::as_f64),
            o.get("vd").and_then(Value::as_f64),
        ) {
            (Some(nd), Some(vd)) if o.len() == 2 => Ok(Glass::Model { nd, vd }),
            _ => Err(invalid()),
        },
        _ => Err(invalid()),
    }
}

/// `part-from-objective`: an objective's part file from its values (M22a), stored in the
/// parts library when `import` is true. Parameters `magnification`, `na`, `tube_lens` (mm),
/// `working_distance` (mm) and `source` (where the values come from); optionally
/// `immersion`, `cover_glass` (`{ "thickness": …, "material": … }`), `sample_medium`,
/// `parfocal_distance`, `pupil_distance`, `diameter`, `front_diameter` (mm), `vendor`
/// (default `own`), `part` (default from the magnification, NA and immersion,
/// `25x-1.10-water`), `import`, `replace` and `data_directory`.
pub(crate) fn part_from_objective(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            "magnification",
            "na",
            "tube_lens",
            "working_distance",
            "immersion",
            "cover_glass",
            "sample_medium",
            "parfocal_distance",
            "pupil_distance",
            "diameter",
            "front_diameter",
            "vendor",
            "part",
            "source",
            "import",
            "replace",
            "data_directory",
        ],
    )?;
    let invalid = |m: String| CommandError::new(ErrorCode::InvalidParameters, m);
    let number = |key: &str| -> Result<Option<f64>, CommandError> {
        parameters
            .get(key)
            .map(|v| {
                v.as_f64()
                    .filter(|x| *x > 0.0 && x.is_finite())
                    .ok_or_else(|| invalid(format!("`{key}` must be a positive number")))
            })
            .transpose()
    };
    let needed = |key: &str| -> Result<f64, CommandError> {
        number(key)?.ok_or_else(|| invalid(format!("missing parameter `{key}`")))
    };
    let cover_glass = match parameters.get("cover_glass") {
        None => None,
        Some(v) => {
            let thickness = v["thickness"]
                .as_f64()
                .filter(|t| *t > 0.0)
                .ok_or_else(|| {
                    invalid("`cover_glass` is { \"thickness\": …, \"material\": … }".into())
                })?;
            Some((thickness, glass_parameter(&v["material"], "cover_glass")?))
        }
    };
    let spec = optobench_library::ObjectiveSpec {
        magnification: needed("magnification")?,
        na: needed("na")?,
        tube_lens: needed("tube_lens")?,
        working_distance: needed("working_distance")?,
        immersion: parameters
            .get("immersion")
            .map(|v| glass_parameter(v, "immersion"))
            .transpose()?,
        cover_glass,
        sample_medium: parameters
            .get("sample_medium")
            .map(|v| glass_parameter(v, "sample_medium"))
            .transpose()?,
        parfocal_distance: number("parfocal_distance")?,
        pupil_distance: number("pupil_distance")?,
        diameter: number("diameter")?,
        front_diameter: number("front_diameter")?,
    };
    let name = match parameters.get("part") {
        None => objective_name(&spec),
        Some(v) => v
            .as_str()
            .ok_or_else(|| invalid("`part` is text".into()))?
            .to_owned(),
    };
    let vendor = match parameters.get("vendor") {
        None => "own",
        Some(v) => v
            .as_str()
            .ok_or_else(|| invalid("`vendor` is text".into()))?,
    };
    let part_file =
        library::objective_part_text(vendor, &name, required(parameters, "source")?, &spec)
            .map_err(invalid)?;
    let mut result = json!({
        "part_file": part_file,
        "key": format!("{}/{name}", vendor.to_lowercase()),
        "focal_length_mm": spec.focal_length(),
        "back_aperture_mm": 2.0 * spec.focal_length() * spec.na,
    });
    if flag(parameters, "import")? {
        let root = data_directory(parameters)?;
        let (part, file) = library::import_text(&root, &part_file, flag(parameters, "replace")?)
            .map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
        result["stored"] = json!(true);
        result["part"] = part_json(&part, Some(&file));
    }
    Ok(result)
}

/// Library elements of a traced sidecar, with their geometry check.
pub(crate) fn matches_json(parts: &[PartMatch]) -> Value {
    json!(
        parts
            .iter()
            .map(|m| json!({
                "element": m.element,
                "part": m.part,
                "automatic": m.automatic,
                "bodies": m.bodies.iter().map(|b| {
                    let mut body = json!({ "solid": b.solid, "glass": b.glass + 1 });
                    match &b.comparison {
                        Some(c) => {
                            body["reversed"] = json!(c.reversed);
                            body["differences"] = json!(c.differences.iter().map(|d| json!({
                                "quantity": d.quantity,
                                "part_mm": length(d.part),
                                "step_mm": length(d.step),
                            })).collect::<Vec<_>>());
                        }
                        None => {
                            body["differences"] = json!([]);
                            body["note"] = json!("no prescription could be read from this body's faces; not checked");
                        }
                    }
                    body
                }).collect::<Vec<_>>(),
                "missing_glasses": m.missing.iter().map(|g| g + 1).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()
    )
}

/// `import-part`: check a part file and copy it into the parts library in the data
/// directory. Parameters `path`, optionally `replace` (overwrite a different file for the
/// same part) and `data_directory`.
pub(crate) fn import_part(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &["path", "replace", "data_directory"])?;
    let path = Path::new(required(parameters, "path")?);
    let replace = flag(parameters, "replace")?;
    let root = data_directory(parameters)?;
    let (part, file) = library::import(&root, path, replace)
        .map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
    Ok(json!({ "stored": true, "part": part_json(&part, Some(&file)) }))
}

/// `part-from-step`: a lens's prescription read from its STEP file (bare glass, or mounted:
/// its housing and rings are left out): the radii in order, the centre thicknesses, which
/// gaps are glass and which air, the diameter, and what it is (singlet, cemented or
/// air-spaced doublet, triplet). With `vendor`, `part`, `source` (its spec sheet) and
/// `glass` (a name or index per glass body, in order), and optionally `clear_aperture`
/// (mm, from the spec sheet; layouts need it), it also gives the part file, and
/// with `import` stores it in the parts library (`replace` to overwrite). Parameter
/// `path`; optionally those and `data_directory`.
pub(crate) fn part_from_step(parameters: &Parameters) -> Result<Value, CommandError> {
    use optobench_library::prescription::Gap;
    check_keys(
        parameters,
        &[
            "path",
            "vendor",
            "part",
            "source",
            "glass",
            "clear_aperture",
            "import",
            "replace",
            "data_directory",
        ],
    )?;
    let path = Path::new(required(parameters, "path")?);
    let failed =
        |e: String| CommandError::new(ErrorCode::Failed, format!("{}: {e}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|e| failed(e.to_string()))?;
    let (prescription, products) = library::prescription_from_step(&text).map_err(failed)?;
    let micron = |x: f64| (x * 1e3).round() / 1e3;
    let mut result = json!({
        "kind": prescription.kind(),
        "radii_mm": prescription.radii.iter().map(|r| length(micron(*r))).collect::<Vec<_>>(),
        "thickness_mm": prescription.thickness.iter().map(|t| micron(*t)).collect::<Vec<_>>(),
        "gaps": prescription.gaps.iter().map(|g| match g {
            Gap::Glass(n) => json!(format!("glass {}", n + 1)),
            Gap::Air => json!("air"),
        }).collect::<Vec<_>>(),
        "glasses": prescription.glasses(),
        "diameter_mm": prescription.diameter.map(micron),
        "left_out": prescription.left_out,
        "products": products,
    });
    let given = ["vendor", "part", "source", "glass"]
        .iter()
        .filter(|k| parameters.contains_key(**k))
        .count();
    if given == 0 {
        return Ok(result);
    }
    if given < 4 {
        return Err(CommandError::new(
            ErrorCode::InvalidParameters,
            "a part file needs `vendor`, `part`, `source` (its spec sheet) and `glass` (one per glass body)",
        ));
    }
    let glasses: Vec<toml::Value> = parameters["glass"]
        .as_array()
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidParameters,
                "`glass` is a list of names or indices",
            )
        })?
        .iter()
        .map(|g| match g {
            Value::String(s) => Ok(toml::Value::String(s.clone())),
            Value::Number(n) => n.as_f64().map(toml::Value::Float).ok_or(()),
            _ => Err(()),
        })
        .collect::<Result<_, ()>>()
        .map_err(|()| {
            CommandError::new(
                ErrorCode::InvalidParameters,
                "`glass` is a list of names or indices",
            )
        })?;
    let clear_aperture = match parameters.get("clear_aperture") {
        None => None,
        Some(v) => Some(v.as_f64().filter(|c| *c > 0.0).ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidParameters,
                "`clear_aperture` is a diameter in mm",
            )
        })?),
    };
    let part_file = library::lens_part_text(
        required(parameters, "vendor")?,
        required(parameters, "part")?,
        required(parameters, "source")?,
        &prescription,
        &glasses,
        &products,
        clear_aperture,
    )
    .map_err(|e| CommandError::new(ErrorCode::InvalidParameters, e))?;
    result["part_file"] = json!(part_file);
    if flag(parameters, "import")? {
        let root = data_directory(parameters)?;
        let (part, file) = library::import_text(&root, &part_file, flag(parameters, "replace")?)
            .map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
        result["stored"] = json!(true);
        result["part"] = part_json(&part, Some(&file));
    }
    Ok(result)
}

/// `parts`: every part in the parts library.
pub(crate) fn parts(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &["data_directory"])?;
    let root = data_directory(parameters)?;
    let list = library::list(&root).map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
    Ok(json!({
        "directory": library::parts_directory(&root).to_string_lossy(),
        "parts": list.iter().map(|(p, f)| part_json(p, Some(f))).collect::<Vec<_>>(),
    }))
}

/// `import-curve`: read a measured R/T table (a spreadsheet `.xlsx`, as vendors publish
/// them, or delimited text) and store it in the parts library, or every table of a ZIP
/// archive (a vendor's filter set). Parameter `path`; optionally `name` (the curve's name,
/// or a prefix for an archive's curves; default: named after the files), `sheet`
/// (default the first), `columns` (default: from a
/// header row naming the wavelength, else `["wavelength", "transmittance"]`; also
/// `reflectance` and `skip`), `wavelength_unit` (`nm` or `um`; default from the header,
/// else nm), `percent` (default: from the header, else from the values), `reflectance` (without a reflectance column: `complement`, default, R = 1 − T,
/// or `zero` for absorbing filters), `kind` (`filter`, default, `detector`, `source` or
/// `actuator`), `polarization` (`average`, `s` or `p`; default what the file says),
/// `angle_of_incidence_deg` (likewise), `effective_index` with `effective_index_source`
/// (the curve then moves with the angle of incidence), `source` (where it came from),
/// `redistribute` (default false), `replace` and `data_directory`.
pub(crate) fn import_curve(parameters: &Parameters) -> Result<Value, CommandError> {
    use optobench_io::curves::{self, Column, Options};
    check_keys(
        parameters,
        &[
            "path",
            "name",
            "columns",
            "wavelength_unit",
            "percent",
            "reflectance",
            "sheet",
            "kind",
            "polarization",
            "angle_of_incidence_deg",
            "effective_index",
            "effective_index_source",
            "source",
            "redistribute",
            "replace",
            "data_directory",
        ],
    )?;
    let invalid = |message: String| CommandError::new(ErrorCode::InvalidParameters, message);
    let path = Path::new(required(parameters, "path")?);
    let name = match parameters.get("name") {
        None => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return Err(invalid("`name` must be text".into())),
    };
    let mut options = Options::default();
    if let Some(columns) = parameters.get("columns") {
        options.columns = Some(
            columns
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|c| c.as_str().and_then(Column::parse))
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| {
                    invalid("`columns` lists wavelength, transmittance, reflectance or skip".into())
                })?,
        );
    }
    options.nanometres = match parameters.get("wavelength_unit") {
        None => None,
        Some(v) => match v.as_str() {
            Some("nm") => Some(true),
            Some("um") => Some(false),
            _ => return Err(invalid("`wavelength_unit` is \"nm\" or \"um\"".into())),
        },
    };
    options.percent = match parameters.get("percent") {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(invalid("`percent` is true or false".into())),
    };
    options.reflectance_zero = match parameters.get("reflectance") {
        None => false,
        Some(v) => match v.as_str() {
            Some("complement") => false,
            Some("zero") => true,
            _ => {
                return Err(invalid(
                    "`reflectance` is \"complement\" or \"zero\"".into(),
                ));
            }
        },
    };
    options.sheet = match parameters.get("sheet") {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err(invalid("`sheet` must be text".into())),
    };
    if let Some(v) = parameters.get("kind") {
        options.kind = v.as_str().and_then(curves::Kind::parse).ok_or_else(|| {
            invalid("`kind` is \"filter\", \"detector\", \"source\" or \"actuator\"".into())
        })?;
    }
    if let Some(v) = parameters.get("polarization") {
        options.polarization = Some(
            v.as_str()
                .and_then(curves::CurvePolarization::parse)
                .ok_or_else(|| invalid("`polarization` is \"average\", \"s\" or \"p\"".into()))?,
        );
    }
    let number = |key: &str| match parameters.get(key) {
        None => Ok(None),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| invalid(format!("`{key}` must be a number"))),
    };
    options.angle_of_incidence = number("angle_of_incidence_deg")?;
    options.effective_index = match (
        number("effective_index")?,
        parameters.get("effective_index_source"),
    ) {
        (None, None) => None,
        (Some(n), Some(Value::String(from))) if !from.trim().is_empty() => Some((n, from.clone())),
        _ => {
            return Err(invalid(
                "`effective_index` needs `effective_index_source`: where the value comes from"
                    .into(),
            ));
        }
    };
    let source = match parameters.get("source") {
        None => "",
        Some(Value::String(s)) => s,
        Some(_) => return Err(invalid("`source` must be text".into())),
    };
    let root = data_directory(parameters)?;
    let records = curves::import(
        &root,
        path,
        name,
        &options,
        source,
        flag(parameters, "redistribute")?,
        flag(parameters, "replace")?,
    )
    .map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
    // One table gives one curve; an archive (a filter set) one per table.
    Ok(match <[Value; 1]>::try_from(records) {
        Ok([record]) if !path.to_string_lossy().to_lowercase().ends_with(".zip") => {
            json!({ "stored": true, "curve": record })
        }
        Ok(one) => json!({ "stored": true, "curves": one }),
        Err(many) => json!({ "stored": true, "curves": many }),
    })
}

/// `curves`: every R/T curve in the parts library.
pub(crate) fn curves(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &["data_directory"])?;
    let root = data_directory(parameters)?;
    let list =
        optobench_io::curves::list(&root).map_err(|e| CommandError::new(ErrorCode::Failed, e))?;
    Ok(json!({
        "directory": optobench_io::curves::curves_directory(&root).to_string_lossy(),
        "curves": list,
    }))
}

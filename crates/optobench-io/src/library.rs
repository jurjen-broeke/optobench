//! The parts library in the user's data directory: part files and their import
//! (docs/design.md, Sidecar and library formats, "Parts library").
//!
//! ```text
//! <data directory>/optobench/library/parts/<vendor>/<part number>.toml
//! ```
//!
//! `<vendor>` is the vendor in lower case. The user builds the library from spec sheets
//! or imports part files, and moves it between installations; nothing is bundled.
//!
//! A part file:
//!
//! ```toml
//! format = "optobench/1"
//! kind = "part"
//! part = "LA1951-ML"
//! vendor = "Thorlabs"
//! type = "lens"                     # or "filter" (flat plate), "mirror"
//! source = "https://www.thorlabs.com/..."   # the spec sheet the numbers came from
//! diameter = 25.4                   # or size = [width, height] for a rectangular part
//! clear_aperture = 22.9             # optional
//! surfaces = [ { radius = 13.1 }, { radius = "inf" } ]   # optional conic; a filter: optional
//! thickness = [11.7]                # centre thicknesses (a mirror: its substrate, optional)
//! glass = ["N-BK7"]                 # names (bundled or imported) or indices
//! coating = "uncoated"              # optional: see `coatings`; on a filter a curve is the
//!                                   # whole part's response (first surface; others ideal)
//! coatings = ["ideal", "uncoated"]  # optional instead: surface by surface
//! products = ["ttn189114-e0w"]      # optional: other names of its STEP product
//! notes = "..."                     # optional
//! ```
//!
//! A STEP product named after the part number or one of `products` is the part: a
//! sidecar tags its glass bodies automatically (see `sidecar`).
//!
//! A mount (M14 open question, 2026-11-14) is a part file of `type = "mount"` with its
//! adjusters and their ranges from its spec sheet, and nothing optical:
//!
//! ```toml
//! format = "optobench/1"
//! kind = "part"
//! part = "CXY1A"
//! vendor = "Thorlabs"
//! type = "mount"
//! source = "Thorlabs CXY1A specifications: ±1 mm in X and Y"
//! adjusters = [ { name = "x", kind = "slide", axis = "x", range = [-1, 1] },
//!               { name = "y", kind = "slide", axis = "y", range = [-1, 1] } ]
//! notes = "..."                     # optional
//! ```
//!
//! An adjuster is `name`, `kind` ("slide", mm, or "tilt", degrees), `axis` ("x", "y",
//! "z" or [x, y, z]) in the frame of the element the mount holds, optionally a tilt's
//! `pivot` (that frame; default the element's own pivot), and `range` = [low, high] or
//! `travel` (the whole travel, the part placed in its middle), or neither (unlimited).
//! Designs name it by its key, `mount = "thorlabs/CXY1A"` (see `mounts`).

//! A filter cube's housing (M21b) is a part file of `type = "cube"`, its sizes (mm) from its
//! drawing or STEP file (`source`), and nothing optical; a `[[cube]]` names it:
//!
//! ```toml
//! type = "cube"
//! side = 50.0                       # the square footprint, across the ports
//! height = 55.0
//! axis_height = 30.0                # the optical axes above the base
//! port_diameter = 23.0
//! exciter_seat = 16.0               # from the axes' crossing to the filter's nearer face
//! emitter_seat = 16.0
//! emission_tilt_deg = 0             # optional: the emission seat's tilt, when it is used
//! ```

//!
//! An objective (M22a) is a part file of `type = "objective"` with its values as its maker
//! gives them, and nothing optical besides; a layout's `kind = "objective"` names it by
//! `library = "<vendor>/<part>"`:
//!
//! ```toml
//! type = "objective"
//! source = "the maker's drawing"
//! magnification = 25
//! na = 1.1
//! tube_lens = 200                   # required: the tube lens its magnification is for
//! working_distance = 2.043
//! immersion = "water"               # optional: a name, an index or { nd = …, vd = … }
//! cover_glass = { thickness = 0.17, material = 1.5255 }   # optional
//! sample_medium = "water"           # optional
//! parfocal_distance = 75            # optional, and pupil_distance, diameter,
//!                                   # front_diameter as a layout's objective has them
//! ```

use std::fs;
use std::path::{Path, PathBuf};

use optobench_library::{
    Adjuster, AdjusterKind, CoatingSpec, CubeShape, Glass, Library, ObjectiveSpec, Outline, Part,
    PartSurface, PartType, Reach,
};
use optobench_materials::Medium;
use optobench_math::Vec3;
use toml::{Table, Value};

use crate::scene_file::{FileError, Item, MaterialLookup, check_header, check_keys, error};

/// The `kind` of a part file.
pub const KIND: &str = "part";

/// `<root>/optobench/library/parts`.
pub fn parts_directory(root: &Path) -> PathBuf {
    root.join("optobench").join("library").join("parts")
}

/// Reads a part file.
pub fn parse(text: &str) -> Result<Part, FileError> {
    check_header(text)?;
    let root: Table = text
        .parse()
        .map_err(|e: toml::de::Error| error(format!("not valid TOML: {e}")))?;
    let item = Item {
        table: &root,
        context: format!(
            "part `{}`",
            root.get("part").and_then(Value::as_str).unwrap_or("?")
        ),
    };
    let format = item.text("format")?;
    if format != crate::format_tag() {
        return Err(error(format!(
            "format `{format}` is not the one this release reads ({})",
            crate::format_tag()
        )));
    }
    if item.text("kind")? != KIND {
        return Err(error("a part file has kind = \"part\""));
    }
    if root.get("type").and_then(Value::as_str) == Some("mount") {
        return parse_mount(&root, &item);
    }
    if root.get("type").and_then(Value::as_str) == Some("cube") {
        return parse_cube(&root, &item);
    }
    if root.get("type").and_then(Value::as_str) == Some("objective") {
        return parse_objective(&root, &item);
    }
    check_keys(
        &root,
        &[
            "format",
            "kind",
            "part",
            "vendor",
            "type",
            "source",
            "diameter",
            "size",
            "clear_aperture",
            "surfaces",
            "thickness",
            "glass",
            "coating",
            "coatings",
            "products",
            "notes",
        ],
        &item.context,
    )?;
    let part_type = match item.text("type")? {
        "lens" => PartType::Lens,
        "filter" => PartType::Filter,
        "mirror" => PartType::Mirror,
        other => {
            return Err(error(format!(
                "{}: type `{other}` is not known; use \"lens\", \"filter\", \"mirror\", \"mount\", \"cube\" or \"objective\"",
                item.context
            )));
        }
    };
    let outline = match (root.get("diameter"), root.get("size")) {
        (Some(_), None) => Some(Outline::Round {
            diameter: item.positive("diameter")?,
        }),
        (None, Some(_)) => {
            let (width, height) = item.pair("size")?;
            Some(Outline::Rectangular { width, height })
        }
        _ => {
            return Err(error(format!(
                "{}: give `diameter` (round) or `size` = [width, height]",
                item.context
            )));
        }
    };
    let surfaces = match root.get("surfaces") {
        None if part_type == PartType::Filter => vec![PartSurface::FLAT; 2],
        None => return Err(error(format!("{}: missing `surfaces`", item.context))),
        Some(value) => value
            .as_array()
            .ok_or_else(|| error(format!("{}: `surfaces` must be a list", item.context)))?
            .iter()
            .map(|s| {
                let table = s.as_table().ok_or_else(|| {
                    error(format!(
                        "{}: each surface is {{ radius = …, conic = … }}",
                        item.context
                    ))
                })?;
                let context = format!("{} surface", item.context);
                check_keys(table, &["radius", "conic"], &context)?;
                let surface = Item { table, context };
                Ok(PartSurface {
                    radius: surface.radius(surface.get("radius")?)?,
                    conic: surface.optional_number("conic", 0.0)?,
                })
            })
            .collect::<Result<Vec<_>, FileError>>()?,
    };
    let thickness = match root.get("thickness") {
        None if part_type == PartType::Mirror => Vec::new(),
        _ => item.numbers("thickness", None)?,
    };
    let glass = match root.get("glass") {
        None if part_type == PartType::Mirror => Vec::new(),
        None => return Err(error(format!("{}: missing `glass`", item.context))),
        Some(value) => value
            .as_array()
            .ok_or_else(|| error(format!("{}: `glass` must be a list", item.context)))?
            .iter()
            .map(|g| match g {
                Value::String(name) => Ok(Glass::Named(name.clone())),
                Value::Float(n) => Ok(Glass::Index(*n)),
                Value::Integer(n) => Ok(Glass::Index(*n as f64)),
                _ => Err(error(format!(
                    "{}: a glass is a name or an index",
                    item.context
                ))),
            })
            .collect::<Result<Vec<_>, FileError>>()?,
    };
    let coating = match root.get("coating") {
        None => None,
        Some(value) => Some(crate::coatings::parse(value, &item.context)?),
    };
    let coatings = match root.get("coatings") {
        None => Vec::new(),
        Some(value) => crate::coatings::parse_list(value, surfaces.len(), &item.context)?,
    };
    if coating
        .iter()
        .chain(&coatings)
        .any(|c| matches!(c, CoatingSpec::Bands { .. }))
    {
        return Err(error(format!(
            "{}: a part is a real one; an ideal filter (`pass_um`) is written in a design",
            item.context
        )));
    }
    let products = match root.get("products") {
        None => Vec::new(),
        Some(value) => value
            .as_array()
            .and_then(|a| {
                a.iter()
                    .map(|p| p.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| error(format!("{}: `products` is a list of names", item.context)))?,
    };
    if let Some(notes) = root.get("notes") {
        notes
            .as_str()
            .ok_or_else(|| error(format!("{}: `notes` must be text", item.context)))?;
    }
    let part = Part {
        vendor: item.text("vendor")?.to_owned(),
        number: item.text("part")?.to_owned(),
        part_type,
        source: item.text("source")?.to_owned(),
        outline,
        clear_aperture: match root.get("clear_aperture") {
            None => None,
            Some(_) => Some(item.positive("clear_aperture")?),
        },
        surfaces,
        thickness,
        glass,
        coating,
        coatings,
        products,
        adjusters: Vec::new(),
        cube: None,
        objective: None,
    };
    named(part, &item.context)
}

/// Checks the vendor and part number are file names, and the part as a whole.
fn named(part: Part, context: &str) -> Result<Part, FileError> {
    for (what, name) in [("vendor", part.vendor.as_str()), ("part", &part.number)] {
        if !valid_name(name) {
            return Err(error(format!(
                "{context}: `{what}` may use letters, digits, `-`, `_`, `.` and `+`, starting with a letter or digit",
            )));
        }
    }
    part.check().map_err(|e| error(format!("{context}: {e}")))?;
    Ok(part)
}

/// The sizes of a cube (a part file's, or a `[[cube]]`'s `housing`).
pub(crate) const CUBE_SIZES: &[&str] = &[
    "side",
    "height",
    "axis_height",
    "port_diameter",
    "exciter_seat",
    "emitter_seat",
    "emission_tilt_deg",
];

/// Reads a cube's sizes.
pub(crate) fn cube_shape(item: &Item) -> Result<CubeShape, FileError> {
    let shape = CubeShape {
        side: item.positive("side")?,
        height: item.positive("height")?,
        axis_height: item.positive("axis_height")?,
        port_diameter: item.positive("port_diameter")?,
        exciter_seat: item.positive("exciter_seat")?,
        emitter_seat: item.positive("emitter_seat")?,
        emission_tilt: item.optional_number("emission_tilt_deg", 0.0)?,
    };
    shape
        .check()
        .map_err(|e| error(format!("{}: {e}", item.context)))?;
    Ok(shape)
}

/// A part file of `type = "cube"`.
fn parse_cube(root: &Table, item: &Item) -> Result<Part, FileError> {
    let keys: Vec<&str> = [
        "format", "kind", "part", "vendor", "type", "source", "notes",
    ]
    .iter()
    .chain(CUBE_SIZES)
    .copied()
    .collect();
    check_keys(root, &keys, &item.context)?;
    if item.text("source")?.trim().is_empty() {
        return Err(error(format!(
            "{}: say where the sizes come from (`source`, its drawing or STEP file)",
            item.context
        )));
    }
    let part = Part {
        vendor: item.text("vendor")?.to_owned(),
        number: item.text("part")?.to_owned(),
        part_type: PartType::Cube,
        source: item.text("source")?.to_owned(),
        outline: None,
        clear_aperture: None,
        surfaces: Vec::new(),
        thickness: Vec::new(),
        glass: Vec::new(),
        coating: None,
        coatings: Vec::new(),
        products: Vec::new(),
        adjusters: Vec::new(),
        cube: Some(cube_shape(item)?),
        objective: None,
    };
    named(part, &item.context)
}

/// An objective's values in a part file, besides its name and source (M22a).
pub(crate) const OBJECTIVE_VALUES: &[&str] = &[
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
];

/// A medium in a part file: a name, an index or `{ nd = …, vd = … }`.
fn glass_of(value: &Value, context: &str) -> Result<Glass, FileError> {
    match value {
        Value::String(name) => Ok(Glass::Named(name.clone())),
        Value::Float(n) => Ok(Glass::Index(*n)),
        Value::Integer(n) => Ok(Glass::Index(*n as f64)),
        Value::Table(table) => {
            check_keys(table, &["nd", "vd"], context)?;
            let number = |key: &str| {
                table
                    .get(key)
                    .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            };
            match (number("nd"), number("vd")) {
                (Some(nd), Some(vd)) => Ok(Glass::Model { nd, vd }),
                _ => Err(error(format!(
                    "{context}: a model glass is {{ nd = …, vd = … }}"
                ))),
            }
        }
        _ => Err(error(format!(
            "{context}: a material is a name, an index or {{ nd = …, vd = … }}"
        ))),
    }
}

/// A medium as a part file or design writes it.
fn glass_value(glass: &Glass) -> Value {
    match glass {
        Glass::Named(name) => Value::String(name.clone()),
        Glass::Index(n) => Value::Float(*n),
        Glass::Model { nd, vd } => {
            let mut table = Table::new();
            table.insert("nd".into(), Value::Float(*nd));
            table.insert("vd".into(), Value::Float(*vd));
            Value::Table(table)
        }
    }
}

/// A part file of `type = "objective"`.
fn parse_objective(root: &Table, item: &Item) -> Result<Part, FileError> {
    let keys: Vec<&str> = [
        "format", "kind", "part", "vendor", "type", "source", "notes",
    ]
    .iter()
    .chain(OBJECTIVE_VALUES)
    .copied()
    .collect();
    check_keys(root, &keys, &item.context)?;
    let context = &item.context;
    if item.text("source")?.trim().is_empty() {
        return Err(error(format!(
            "{context}: say where the values come from (`source`, its spec sheet)"
        )));
    }
    if !root.contains_key("tube_lens") {
        return Err(error(format!(
            "{context}: missing `tube_lens`, the tube lens its magnification is for (mm): 200 for Nikon, Leica and Thorlabs, 180 for Olympus (Evident), 165 for Zeiss"
        )));
    }
    let optional = |key: &str| -> Result<Option<f64>, FileError> {
        root.get(key).map(|_| item.positive(key)).transpose()
    };
    let medium = |key: &str| -> Result<Option<Glass>, FileError> {
        root.get(key)
            .map(|v| glass_of(v, &format!("{context} `{key}`")))
            .transpose()
    };
    let cover_glass = match root.get("cover_glass") {
        None => None,
        Some(value) => {
            let table = value.as_table().ok_or_else(|| {
                error(format!(
                    "{context}: `cover_glass` is {{ thickness = …, material = … }}"
                ))
            })?;
            let context = format!("{context} `cover_glass`");
            check_keys(table, &["thickness", "material"], &context)?;
            let cover = Item {
                table,
                context: context.clone(),
            };
            Some((
                cover.positive("thickness")?,
                glass_of(cover.get("material")?, &context)?,
            ))
        }
    };
    let spec = ObjectiveSpec {
        magnification: item.positive("magnification")?,
        na: item.positive("na")?,
        tube_lens: item.positive("tube_lens")?,
        working_distance: item.positive("working_distance")?,
        immersion: medium("immersion")?,
        cover_glass,
        sample_medium: medium("sample_medium")?,
        parfocal_distance: optional("parfocal_distance")?,
        pupil_distance: optional("pupil_distance")?,
        diameter: optional("diameter")?,
        front_diameter: optional("front_diameter")?,
    };
    if let Some(notes) = root.get("notes") {
        notes
            .as_str()
            .ok_or_else(|| error(format!("{context}: `notes` must be text")))?;
    }
    let part = Part {
        vendor: item.text("vendor")?.to_owned(),
        number: item.text("part")?.to_owned(),
        part_type: PartType::Objective,
        source: item.text("source")?.to_owned(),
        outline: None,
        clear_aperture: None,
        surfaces: Vec::new(),
        thickness: Vec::new(),
        glass: Vec::new(),
        coating: None,
        coatings: Vec::new(),
        products: Vec::new(),
        adjusters: Vec::new(),
        cube: None,
        objective: Some(spec),
    };
    named(part, context)
}

/// An objective's values as a design's objective entry writes them (`magnification` with
/// `tube_lens`, never `focal_length`).
pub(crate) fn objective_table(spec: &ObjectiveSpec) -> Table {
    let mut table = Table::new();
    let mut number = |key: &str, value: Option<f64>| {
        if let Some(v) = value {
            table.insert(key.into(), Value::Float(v));
        }
    };
    number("magnification", Some(spec.magnification));
    number("na", Some(spec.na));
    number("tube_lens", Some(spec.tube_lens));
    number("working_distance", Some(spec.working_distance));
    number("parfocal_distance", spec.parfocal_distance);
    number("pupil_distance", spec.pupil_distance);
    number("diameter", spec.diameter);
    number("front_diameter", spec.front_diameter);
    if let Some(g) = &spec.immersion {
        table.insert("immersion".into(), glass_value(g));
    }
    if let Some((thickness, material)) = &spec.cover_glass {
        let mut cover = Table::new();
        cover.insert("thickness".into(), Value::Float(*thickness));
        cover.insert("material".into(), glass_value(material));
        table.insert("cover_glass".into(), Value::Table(cover));
    }
    if let Some(g) = &spec.sample_medium {
        table.insert("sample_medium".into(), glass_value(g));
    }
    table
}

/// An objective's part file: `vendor` and `part` its name, `source` where its values come
/// from. Checked by reading it back.
pub fn objective_part_text(
    vendor: &str,
    part: &str,
    source: &str,
    spec: &ObjectiveSpec,
) -> Result<String, String> {
    let mut root = Table::new();
    root.insert("format".into(), Value::String(crate::format_tag()));
    root.insert("kind".into(), Value::String(KIND.into()));
    root.insert("part".into(), Value::String(part.into()));
    root.insert("vendor".into(), Value::String(vendor.into()));
    root.insert("type".into(), Value::String("objective".into()));
    root.insert("source".into(), Value::String(source.into()));
    // One `key = value` line each, tables inline (`Value`'s own form).
    let mut text = String::new();
    for key in ["format", "kind", "part", "vendor", "type", "source"] {
        text.push_str(&format!("{key} = {}\n", root[key]));
    }
    let values = objective_table(spec);
    for key in OBJECTIVE_VALUES {
        if let Some(v) = values.get(*key) {
            text.push_str(&format!("{key} = {v}\n"));
        }
    }
    parse(&text).map_err(|e| e.to_string())?;
    Ok(text)
}

/// A part file of `type = "mount"`.
fn parse_mount(root: &Table, item: &Item) -> Result<Part, FileError> {
    let context = &item.context;
    check_keys(
        root,
        &[
            "format",
            "kind",
            "part",
            "vendor",
            "type",
            "source",
            "adjusters",
            "notes",
        ],
        context,
    )?;
    if let Some(notes) = root.get("notes") {
        notes
            .as_str()
            .ok_or_else(|| error(format!("{context}: `notes` must be text")))?;
    }
    let source = item.text("source")?;
    if source.trim().is_empty() {
        return Err(error(format!(
            "{context}: say where the ranges come from (`source`, its spec sheet)"
        )));
    }
    let list = root
        .get("adjusters")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            error(format!(
                "{context}: `adjusters` is a list of {{ name, kind, axis, range or travel }}"
            ))
        })?;
    let adjusters = list
        .iter()
        .map(|a| {
            let table = a
                .as_table()
                .ok_or_else(|| error(format!("{context}: each adjuster is a table")))?;
            adjuster(table, context)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let part = Part {
        vendor: item.text("vendor")?.to_owned(),
        number: item.text("part")?.to_owned(),
        part_type: PartType::Mount,
        source: source.to_owned(),
        outline: None,
        clear_aperture: None,
        surfaces: Vec::new(),
        thickness: Vec::new(),
        glass: Vec::new(),
        coating: None,
        coatings: Vec::new(),
        products: Vec::new(),
        adjusters,
        cube: None,
        objective: None,
    };
    named(part, context)
}

/// One adjuster of a mount part file.
fn adjuster(table: &Table, context: &str) -> Result<Adjuster, FileError> {
    let name = table.get("name").and_then(Value::as_str).unwrap_or("?");
    let context = format!("{context} adjuster `{name}`");
    check_keys(
        table,
        &["name", "kind", "axis", "pivot", "range", "travel"],
        &context,
    )?;
    let a = Item {
        table,
        context: context.clone(),
    };
    let kind = match a.text("kind")? {
        "slide" => AdjusterKind::Slide,
        "tilt" => AdjusterKind::Tilt,
        other => {
            return Err(error(format!(
                "{context}: kind `{other}` is not known; use \"slide\" (mm) or \"tilt\" (degrees)"
            )));
        }
    };
    let axis = match table.get("axis") {
        Some(Value::String(axis)) => match axis.as_str() {
            "x" => Vec3::X,
            "y" => Vec3::Y,
            "z" => Vec3::Z,
            _ => {
                return Err(error(format!(
                    "{context}: `axis` is \"x\", \"y\", \"z\" or [x, y, z]"
                )));
            }
        },
        Some(_) => a.vector("axis")?,
        None => return Err(error(format!("{context}: missing `axis`"))),
    };
    let pivot = match table.get("pivot") {
        None => None,
        Some(_) => Some(a.vector("pivot")?),
    };
    let reach = match (table.get("range"), table.get("travel")) {
        (Some(_), Some(_)) => {
            return Err(error(format!(
                "{context}: give `range` or `travel`, not both"
            )));
        }
        (None, None) => Reach::Unlimited,
        (None, Some(_)) => Reach::Travel(a.positive("travel")?),
        (Some(_), None) => {
            let (low, high) = a.pair("range")?;
            Reach::Range { low, high }
        }
    };
    let adjuster = Adjuster {
        name: a.text("name")?.to_owned(),
        kind,
        axis,
        pivot,
        reach,
    };
    adjuster
        .check()
        .map_err(|e| error(format!("{context}: {e}")))?;
    Ok(adjuster)
}

/// A vendor or part number that is safe as a file name.
fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
        && name.as_bytes()[0].is_ascii_alphanumeric()
}

/// Where a part's file belongs in the library.
pub fn part_path(root: &Path, part: &Part) -> PathBuf {
    parts_directory(root)
        .join(part.vendor.to_lowercase())
        .join(format!("{}.toml", part.number))
}

/// Every part in the library under `root`, each with its file. A missing library is an
/// empty one; a file that does not read, or sits in the wrong place, is an error naming it.
pub fn list(root: &Path) -> Result<Vec<(Part, PathBuf)>, String> {
    let directory = parts_directory(root);
    let mut found = Vec::new();
    let Ok(vendors) = fs::read_dir(&directory) else {
        return Ok(found);
    };
    let mut vendors: Vec<PathBuf> = vendors
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    vendors.sort();
    for vendor in vendors {
        let mut files: Vec<PathBuf> = fs::read_dir(&vendor)
            .map_err(|e| format!("{}: {e}", vendor.display()))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for file in files {
            let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let part = parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            let expected = part_path(root, &part);
            if expected != file {
                return Err(format!(
                    "{}: part `{}` belongs at {}",
                    file.display(),
                    part.key(),
                    expected.display()
                ));
            }
            found.push((part, file));
        }
    }
    Ok(found)
}

/// The library under `root` (empty when there is none).
pub fn load(root: &Path) -> Result<Library, String> {
    let parts = list(root)?.into_iter().map(|(part, _)| part).collect();
    Library::new(parts).map_err(|e| format!("{}: {e}", parts_directory(root).display()))
}

/// A lens's prescription from its STEP file (bare glass or mounted; see
/// `optobench_library::prescription`), with the names of the file's products (for the
/// part's `products`, so a sidecar recognises it).
pub fn prescription_from_step(
    text: &str,
) -> Result<(optobench_library::prescription::Prescription, Vec<String>), String> {
    let model = crate::step::read(text).map_err(|e| format!("not a STEP file we read: {e}"))?;
    let (bodies, _) = crate::sidecar::placed_bodies(&model);
    let list: Vec<(
        Vec<&optobench_surfaces::brep::BrepFace>,
        optobench_math::Transform,
    )> = bodies
        .iter()
        .map(|b| (b.faces.iter().map(|f| &*f.geometry).collect(), b.placement))
        .collect();
    let prescription = optobench_library::prescription::prescription(&list)?;
    let mut products: Vec<String> = bodies.iter().map(|b| b.product.clone()).collect();
    products.sort();
    products.dedup();
    Ok((prescription, products))
}

/// A lens part file from a prescription: `glasses` names (or indexes) each glass body in
/// order; air gaps are `standard-air`; `clear_aperture` from the spec sheet. Radii and
/// thicknesses rounded to 1 µm.
pub fn lens_part_text(
    vendor: &str,
    number: &str,
    source: &str,
    prescription: &optobench_library::prescription::Prescription,
    glasses: &[toml::Value],
    products: &[String],
    clear_aperture: Option<f64>,
) -> Result<String, String> {
    use optobench_library::prescription::Gap;
    if glasses.len() != prescription.glasses() {
        return Err(format!(
            "it has {} glass bodies: give {} glasses",
            prescription.glasses(),
            prescription.glasses()
        ));
    }
    let micron = |x: f64| (x * 1e3).round() / 1e3;
    let radius = |r: f64| {
        if r.is_finite() {
            format!("{{ radius = {} }}", micron(r))
        } else {
            "{ radius = \"inf\" }".to_owned()
        }
    };
    let glass: Vec<String> = prescription
        .gaps
        .iter()
        .map(|g| match g {
            Gap::Glass(n) => glasses[*n].to_string(),
            Gap::Air => "\"standard-air\"".to_owned(),
        })
        .collect();
    let mut text = format!(
        "format = \"{}\"\nkind = \"{KIND}\"\npart = {}\nvendor = {}\ntype = \"lens\"\nsource = {}\n",
        crate::format_tag(),
        toml::Value::String(number.to_owned()),
        toml::Value::String(vendor.to_owned()),
        toml::Value::String(source.to_owned()),
    );
    if let Some(d) = prescription.diameter {
        text.push_str(&format!("diameter = {}\n", micron(d)));
    }
    if let Some(c) = clear_aperture {
        text.push_str(&format!("clear_aperture = {}\n", micron(c)));
    }
    text.push_str(&format!(
        "surfaces = [{}]\nthickness = [{}]\nglass = [{}]\n",
        prescription
            .radii
            .iter()
            .map(|r| radius(*r))
            .collect::<Vec<_>>()
            .join(", "),
        prescription
            .thickness
            .iter()
            .map(|t| micron(*t).to_string())
            .collect::<Vec<_>>()
            .join(", "),
        glass.join(", "),
    ));
    let names: Vec<&String> = products
        .iter()
        .filter(|p| !p.eq_ignore_ascii_case(number))
        .collect();
    if !names.is_empty() {
        text.push_str(&format!(
            "products = [{}]\n",
            names
                .iter()
                .map(|p| toml::Value::String((*p).clone()).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    text.push_str(&format!(
        "notes = \"Prescription read from its STEP file ({}); glasses as given\"\n",
        prescription.kind()
    ));
    parse(&text).map_err(|e| e.0)?;
    Ok(text)
}

/// Imports a part file's text into the library under `root` (see [`import`]).
pub fn import_text(root: &Path, text: &str, replace: bool) -> Result<(Part, PathBuf), String> {
    let scratch = std::env::temp_dir().join(format!(
        "optobench-part-{}-{}.toml",
        std::process::id(),
        sha256_short(text)
    ));
    fs::write(&scratch, text).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let done = import(root, &scratch, replace);
    let _ = fs::remove_file(&scratch);
    done
}

fn sha256_short(text: &str) -> String {
    crate::sha256::sha256_hex(text.as_bytes())[..12].to_owned()
}

/// Imports a part file into the library under `root`, unchanged. Importing the same file
/// again is harmless; a different file for a part already there needs `replace`.
pub fn import(root: &Path, path: &Path, replace: bool) -> Result<(Part, PathBuf), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let part = parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let library = load(root)?;
    let destination = part_path(root, &part);
    if let Some(existing) = library.get(&part.key()) {
        let existing_path = part_path(root, existing);
        let same = fs::read_to_string(&existing_path).is_ok_and(|t| t == text);
        if !same && !replace {
            return Err(format!(
                "part `{}` is already in the library ({}); pass `replace` to overwrite it",
                part.key(),
                existing_path.display()
            ));
        }
        if existing_path != destination {
            fs::remove_file(&existing_path)
                .map_err(|e| format!("{}: {e}", existing_path.display()))?;
        }
    }
    // A clash of STEP product names with another part is refused before writing.
    let others: Vec<Part> = library
        .parts()
        .iter()
        .filter(|p| !p.has_key(&part.key()))
        .cloned()
        .chain([part.clone()])
        .collect();
    Library::new(others)?;
    let parent = destination.parent().unwrap_or(root);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    fs::write(&destination, &text).map_err(|e| format!("{}: {e}", destination.display()))?;
    Ok((part, destination))
}

/// The medium of a part's glass. A name is looked up as written, then in lower case
/// (imported materials have lower-case names; spec sheets write `N-BK7`).
pub fn glass(glass: &Glass, lookup: &MaterialLookup) -> Result<Medium, String> {
    match glass {
        Glass::Index(n) => Ok((*n).into()),
        Glass::Model { nd, vd } => optobench_materials::ModelGlass::new(*nd, *vd)
            .map(Medium::new)
            .ok_or_else(|| format!("a model glass has nd above 1 and vd above 0 ({nd}, {vd})")),
        Glass::Named(name) => lookup(name).or_else(|first| {
            let lower = name.to_lowercase();
            if lower == *name {
                Err(first)
            } else {
                lookup(&lower).map_err(|_| first)
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENS: &str = "format = \"optobench/1\"\nkind = \"part\"\npart = \"PC-30\"\nvendor = \"Example\"\ntype = \"lens\"\nsource = \"hand-written test part\"\ndiameter = 25.4\nclear_aperture = 22.9\nsurfaces = [{ radius = 30 }, { radius = \"inf\" }]\nthickness = [5]\nglass = [\"N-BK7\"]\nproducts = [\"pc-lens\"]\n";

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("optobench-library-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("scratch");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn part_files_are_read_strictly() {
        let part = parse(LENS).expect("valid");
        assert_eq!(part.key(), "example/PC-30");
        assert_eq!(part.glass, vec![Glass::Named("N-BK7".into())]);
        assert!(part.surfaces[1].radius.is_infinite());
        let filter = parse(
            "format = \"optobench/1\"\nkind = \"part\"\npart = \"F1\"\nvendor = \"Example\"\ntype = \"filter\"\nsource = \"s\"\nsize = [25, 36]\nthickness = [1.1]\nglass = [1.52]\n",
        )
        .expect("a filter needs no surfaces");
        assert_eq!(filter.surfaces, vec![PartSurface::FLAT; 2]);
        for (change, message) in [
            ("glass = [\"N-BK7\"]", "missing `glass`"),
            ("diameter = 25.4", "give `diameter`"),
            ("type = \"lens\"", "missing `type`"),
            ("thickness = [5]", "missing `thickness`"),
        ] {
            let text = LENS.replace(&format!("{change}\n"), "");
            let e = parse(&text).expect_err("rejected");
            assert!(e.0.contains(message), "{change}: {}", e.0);
        }
        let e = parse(&LENS.replace("clear_aperture", "clear_apperture")).expect_err("typo");
        assert!(e.0.contains("did you mean `clear_aperture`"), "{}", e.0);
        let e = parse(&LENS.replace("PC-30", "../PC-30")).expect_err("not a file name");
        assert!(e.0.contains("letters, digits"), "{}", e.0);
        let e = parse(&LENS.replace("thickness = [5]", "thickness = [5, 2]")).expect_err("count");
        assert!(e.0.contains("thicknesses"), "{}", e.0);
    }

    #[test]
    fn import_list_and_replace() {
        let scratch = Scratch::new("import");
        let root = &scratch.0;
        assert!(load(root).expect("no library yet").parts().is_empty());
        let file = root.join("pc-30.toml");
        fs::write(&file, LENS).expect("written");
        let (part, stored) = import(root, &file, false).expect("imported");
        assert_eq!(
            stored,
            parts_directory(root).join("example").join("PC-30.toml")
        );
        assert_eq!(fs::read_to_string(&stored).expect("stored"), LENS);
        // The same file again is harmless; a changed one needs `replace`.
        import(root, &file, false).expect("same file");
        fs::write(&file, LENS.replace("[5]", "[5.1]")).expect("written");
        let e = import(root, &file, false).expect_err("needs replace");
        assert!(e.contains("replace"), "{e}");
        import(root, &file, true).expect("replaced");
        let library = load(root).expect("loads");
        assert_eq!(library.parts().len(), 1);
        assert_eq!(
            library.get(&part.key()).expect("there").thickness,
            vec![5.1]
        );
        // A second part claiming the same STEP product is refused.
        fs::write(&file, LENS.replace("PC-30", "PC-31")).expect("written");
        let e = import(root, &file, false).expect_err("product clash");
        assert!(e.contains("pc-lens"), "{e}");
        // A file in the wrong place is reported.
        fs::write(
            parts_directory(root).join("example").join("wrong.toml"),
            LENS,
        )
        .expect("written");
        let e = load(root).expect_err("misplaced");
        assert!(e.contains("belongs at"), "{e}");
    }

    #[test]
    fn glass_names_fall_back_to_lower_case() {
        let lookup = |name: &str| -> Result<Medium, String> {
            if name == "n-bk7" {
                Ok(1.5168.into())
            } else {
                Err(format!("no material `{name}`"))
            }
        };
        assert!(glass(&Glass::Named("N-BK7".into()), &lookup).is_ok());
        let e = glass(&Glass::Named("N-SF6".into()), &lookup).expect_err("unknown");
        assert!(e.contains("`N-SF6`"), "{e}");
    }
}

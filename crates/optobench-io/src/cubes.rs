//! Filter cubes in table layouts (M21b): an exciter, a beamsplitter and an emitter placed as
//! one.
//!
//! ```toml
//! [[cube]]
//! id = "GFP"
//! hole = [6, 4]                     # where the optical axes cross, on the coated face
//! height = 75.0
//! axis = [0, 0, 1]                  # towards the sample: the port both lights use
//! excitation_port = [-1, 0, 0]      # the port the excitation comes in by
//! emission_port = [0, 0, -1]        # the port the emission leaves by: of these two one is
//!                                   # opposite `axis` and one square to it (optional where
//!                                   # the excitation is the reflected one)
//! exciter = { curve = "ff01-466-40" }             # each optional, with the keys of an
//! beamsplitter = { curve = "ff495-di03" }         # element of kind "filter" or
//! emitter = { library = "semrock/FF01-525-50" }   # "beamsplitter" (see `plates`)
//! library = "thorlabs/DFM1"         # optional: a part of type "cube"; or its sizes here:
//! # housing = { side = 50, height = 55, axis_height = 30, port_diameter = 23,
//! #             exciter_seat = 16, emitter_seat = 16 }
//! tilted_emission = true            # optional, default false: the emitter on the part's
//!                                   # tilted seat (against reflections)
//! dof = [ { name = "GFP_x", kind = "slide", axis = [1, 0, 0], range = [-2, 2] } ]
//!                                   # optional: the whole cube's, axes in the scene's
//!                                   # frame; tilts turn about its centre unless `pivot`
//! ```
//!
//! A cube becomes the elements `<id>_exciter`, `<id>_beamsplitter` and `<id>_emitter` and,
//! with a housing, the proxy `<id>` with openings at the ports used, all in the group `<id>`
//! (or the cube's own `group`), before anything else reads the file. Without a housing it
//! has no walls and its filters' nearer faces are [`SEAT`] from the centre. The beamsplitter
//! stands at 45° with its coated face at the centre, towards the two ports that light is
//! reflected between; the filters are square to their beams, each first face towards the
//! centre. The emission tilt turns the emitter about the normal of the plane of the ports.

use optobench_library::{Library, PartType};
use optobench_math::{Rotation, Vec3, radians_from_degrees};
use optobench_scene::layout::frame_along;
use toml::{Table, Value};

use crate::library::{CUBE_SIZES, cube_shape};
use crate::scene_file::{FileError, Item, check_keys, error, items};

/// From a cube's centre to its filters' nearer faces, without a housing to say (mm).
pub const SEAT: f64 = 15.0;

const KEYS: &[&str] = &[
    "id",
    "hole",
    "height",
    "axis",
    "excitation_port",
    "emission_port",
    "exciter",
    "beamsplitter",
    "emitter",
    "library",
    "housing",
    "tilted_emission",
    "dof",
    "group",
    "notes",
];

/// The parts of a cube that are elements.
pub const OPTICS: &[&str] = &["exciter", "beamsplitter", "emitter"];

fn vector(v: Vec3) -> Value {
    Value::Array([v.x, v.y, v.z].map(Value::Float).to_vec())
}

fn push(root: &mut Table, table: &str, entry: Table) -> Result<(), FileError> {
    match root
        .entry(table)
        .or_insert_with(|| Value::Array(Vec::new()))
    {
        Value::Array(list) => {
            list.push(Value::Table(entry));
            Ok(())
        }
        _ => Err(error(format!(
            "`{table}` must be a list of [[{table}]] tables"
        ))),
    }
}

/// The library keys of the cubes of a design: their housings' and their optics'.
pub fn library_keys(root: &Table) -> Vec<String> {
    let mut out = Vec::new();
    for cube in root
        .get("cube")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
    {
        let optics = OPTICS.iter().filter_map(|k| cube.get(*k)?.as_table());
        for table in core::iter::once(cube).chain(optics) {
            if let Some(key) = table.get("library").and_then(Value::as_str) {
                out.push(key.to_owned());
            }
        }
    }
    out
}

/// A unit vector of `key`.
fn unit(item: &Item, key: &str) -> Result<Vec3, FileError> {
    item.vector(key)?.normalized().ok_or_else(|| {
        error(format!(
            "{}: `{key}` is a direction, not zero",
            item.context
        ))
    })
}

/// Turns every `[[cube]]` into its elements, housing and group.
pub(crate) fn expand(root: &mut Table, library: &Library) -> Result<(), FileError> {
    if !root.contains_key("cube") {
        return Ok(());
    }
    if root.get("layout").and_then(Value::as_str) != Some("table") {
        return Err(error(
            "[[cube]] belongs to table layouts (layout = \"table\"): a cube's light leaves along two axes",
        ));
    }
    let pitch = root
        .get("table")
        .and_then(Value::as_table)
        .and_then(|t| t.get("pitch"))
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .filter(|p| *p > 0.0)
        .ok_or_else(|| error("a table layout needs a [table] with `pitch`"))?;
    let source = root.clone();
    root.remove("cube");
    for item in items(&source, "cube")? {
        cube(root, &item, pitch, library)?;
    }
    Ok(())
}

fn cube(root: &mut Table, item: &Item, pitch: f64, library: &Library) -> Result<(), FileError> {
    let context = &item.context;
    check_keys(item.table, KEYS, context)?;
    let id = item.text("id")?;
    let hole = item.pair("hole")?;
    let centre = Vec3::new(hole.0 * pitch, hole.1 * pitch, item.number("height")?);

    // The ports: the sample's, one opposite it and one square to it.
    let sample = unit(item, "axis")?;
    let excitation = unit(item, "excitation_port")?;
    let opposite = |v: Vec3| v.dot(sample) < -1.0 + 1e-9;
    let square = |v: Vec3| v.dot(sample).abs() < 1e-9;
    let emission = match item.table.get("emission_port") {
        Some(_) => unit(item, "emission_port")?,
        None if square(excitation) => -sample,
        None => {
            return Err(error(format!(
                "{context}: the excitation goes straight through, so say which side the emission leaves by: `emission_port`"
            )));
        }
    };
    let side = match (square(excitation), opposite(emission)) {
        (true, true) => excitation,
        (false, false) if opposite(excitation) && square(emission) => emission,
        _ => {
            return Err(error(format!(
                "{context}: of `excitation_port` and `emission_port` one is opposite `axis` and one square to it"
            )));
        }
    };
    // The normal of the plane of the ports, upwards where it has an up.
    let mut across = sample.cross(side);
    if across.z < -1e-9
        || (across.z.abs() <= 1e-9
            && (across.x < -1e-9 || (across.x.abs() <= 1e-9 && across.y < 0.0)))
    {
        across = -across;
    }

    // The housing, from the library or written here.
    let part_shape = match item.table.get("library") {
        None => None,
        Some(value) => {
            let key = value.as_str().ok_or_else(|| {
                error(format!(
                    "{context}: `library` is \"<vendor>/<part number>\""
                ))
            })?;
            let part = library.get(key).ok_or_else(|| {
                error(format!(
                    "{context}: part `{key}` is not in the parts library (see the `parts` command)"
                ))
            })?;
            match part.cube {
                Some(shape) if part.part_type == PartType::Cube => Some(shape),
                _ => {
                    return Err(error(format!(
                        "{context}: part `{key}` is a {}, not a cube",
                        part.part_type.as_str()
                    )));
                }
            }
        }
    };
    let shape = match (part_shape, item.table.get("housing")) {
        (Some(_), Some(_)) => {
            return Err(error(format!(
                "{context}: give `library` or `housing`, not both"
            )));
        }
        (Some(shape), None) => Some(shape),
        (None, Some(value)) => {
            let table = value
                .as_table()
                .ok_or_else(|| error(format!("{context}: `housing` is a table of sizes")))?;
            let context = format!("{context} housing");
            check_keys(table, CUBE_SIZES, &context)?;
            Some(cube_shape(&Item { table, context })?)
        }
        (None, None) => None,
    };
    let tilted = match item.table.get("tilted_emission") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| error(format!("{context}: `tilted_emission` is true or false")))?,
    };
    let tilt = match (tilted, shape) {
        (false, _) => 0.0,
        (true, Some(shape)) if shape.emission_tilt != 0.0 => shape.emission_tilt,
        (true, _) => {
            return Err(error(format!(
                "{context}: `tilted_emission` needs a housing with `emission_tilt_deg`"
            )));
        }
    };

    let group = match item.table.get("group") {
        None => id,
        Some(_) if item.table.contains_key("dof") => {
            return Err(error(format!(
                "{context}: in a group, the group's DOFs move it; no `dof` here"
            )));
        }
        Some(_) => item.text("group")?,
    };
    let place = |entry: &mut Table, at: Vec3, axis: Vec3| {
        entry.insert(
            "hole".into(),
            Value::Array(vec![Value::Float(at.x / pitch), Value::Float(at.y / pitch)]),
        );
        entry.insert("height".into(), Value::Float(at.z));
        entry.insert("axis".into(), vector(axis));
        entry.insert("group".into(), Value::String(group.to_owned()));
    };
    let turned = |v: Vec3| {
        Rotation::from_axis_angle(across, radians_from_degrees(tilt)).map_or(v, |r| r.apply(v))
    };
    let mut added = 0;
    for &name in OPTICS {
        let Some(value) = item.table.get(name) else {
            continue;
        };
        let table = value
            .as_table()
            .ok_or_else(|| error(format!("{context}: `{name}` is a table of keys")))?;
        if let Some(key) = ["id", "kind", "dof", "hole", "height", "axis", "group"]
            .iter()
            .find(|k| table.contains_key(**k))
        {
            return Err(error(format!(
                "{context}: `{name}` is placed by the cube; no `{key}` in it"
            )));
        }
        let mut entry = table.clone();
        entry.insert("id".into(), Value::String(format!("{id}_{name}")));
        let kind = if name == "beamsplitter" {
            name
        } else {
            "filter"
        };
        entry.insert("kind".into(), Value::String(kind.into()));
        match name {
            "beamsplitter" => {
                let axis = -(sample + side);
                place(&mut entry, centre, axis);
                if !["size", "diameter", "long_side"]
                    .iter()
                    .any(|k| entry.contains_key(*k))
                {
                    let frame = frame_along(centre, axis)
                        .ok_or_else(|| error(format!("{context}: degenerate axes")))?;
                    let along = frame.to_local_vector(across.cross(axis));
                    let long = if along.x.abs() >= along.y.abs() {
                        "x"
                    } else {
                        "y"
                    };
                    if along.x.abs().min(along.y.abs()) > 1e-6 * along.length() {
                        return Err(error(format!(
                            "{context}: the plane of its ports must be horizontal or vertical"
                        )));
                    }
                    entry.insert("long_side".into(), Value::String(long.into()));
                }
            }
            "exciter" => {
                let seat = shape.map_or(SEAT, |s| s.exciter_seat);
                place(&mut entry, centre + excitation * seat, excitation);
            }
            _ => {
                let seat = shape.map_or(SEAT, |s| s.emitter_seat);
                place(&mut entry, centre + emission * seat, turned(emission));
            }
        }
        push(root, "element", entry)?;
        added += 1;
    }
    if let Some(shape) = shape {
        // In the housing's own frame: z towards the sample, x and y as the layout lays them.
        let frame = frame_along(centre, sample)
            .ok_or_else(|| error(format!("{context}: degenerate axes")))?;
        let up = frame.to_local_vector(across);
        let [half, below, above] = [
            shape.side / 2.0,
            shape.axis_height,
            shape.height - shape.axis_height,
        ];
        let (mut low, mut high) = ([half; 3], [half; 3]);
        let k = if up.x.abs() > 1.0 - 1e-6 {
            0
        } else if up.y.abs() > 1.0 - 1e-6 {
            1
        } else {
            return Err(error(format!(
                "{context}: the plane of its ports must be horizontal or vertical"
            )));
        };
        let upright = if k == 0 { up.x } else { up.y } > 0.0;
        (low[k], high[k]) = if upright {
            (below, above)
        } else {
            (above, below)
        };
        let mut openings = [0.0; 6];
        for port in [sample, excitation, emission] {
            let p = frame.to_local_vector(port);
            let parts = [-p.x, p.x, -p.y, p.y, -p.z, p.z];
            if let Some(wall) = parts.iter().position(|c| *c > 1.0 - 1e-6) {
                openings[wall] = shape.port_diameter;
            }
        }
        let mut entry = Table::new();
        entry.insert("id".into(), Value::String(id.to_owned()));
        entry.insert("kind".into(), Value::String("housing".into()));
        place(&mut entry, centre, sample);
        let list = |v: &[f64]| Value::Array(v.iter().copied().map(Value::Float).collect());
        entry.insert("low".into(), list(&low));
        entry.insert("high".into(), list(&high));
        entry.insert("openings".into(), list(&openings));
        push(root, "proxy", entry)?;
        added += 1;
    }
    if added == 0 {
        return Err(error(format!(
            "{context}: give at least one of `exciter`, `beamsplitter`, `emitter`, `library` or `housing`"
        )));
    }
    if let Some(dofs) = item.table.get("dof") {
        let mut dofs = dofs
            .as_array()
            .cloned()
            .ok_or_else(|| error(format!("{context}: `dof` is a list of tables")))?;
        for dof in dofs.iter_mut().filter_map(Value::as_table_mut) {
            if dof.get("kind").and_then(Value::as_str) == Some("tilt") {
                dof.entry("pivot").or_insert_with(|| vector(centre));
            }
        }
        let mut entry = Table::new();
        entry.insert("id".into(), Value::String(id.to_owned()));
        entry.insert("dof".into(), Value::Array(dofs));
        push(root, "group", entry)?;
    }
    Ok(())
}

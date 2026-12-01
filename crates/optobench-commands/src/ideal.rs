//! Which items of a design are ideal filters (M21i): typed bands, not real parts. Every
//! result worked out from the design names them (`ideal_filters`).

use toml::{Table, Value};

/// The largest file read as a design (bytes): designs are small, data files may not be.
const LARGEST: u64 = 16 << 20;

/// Whether a value holds an ideal filter's coating anywhere in it.
fn holds(value: &Value) -> bool {
    match value {
        Value::Table(t) => t.contains_key("pass_um") || t.values().any(holds),
        Value::Array(a) => a.iter().any(holds),
        _ => false,
    }
}

/// The ids of the ideal filters in the design at `path`; none when it is not a design.
pub(crate) fn filters(path: &str) -> Vec<String> {
    let path = std::path::Path::new(path);
    let readable = path
        .extension()
        .is_some_and(|e| e == optobench_io::EXTENSION)
        && std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
    if !readable {
        return Vec::new();
    }
    let Some(root) = std::fs::read_to_string(path)
        .ok()
        .filter(|text| text.contains("pass_um"))
        .and_then(|text| text.parse::<Table>().ok())
    else {
        return Vec::new();
    };
    let entries = |table: &str| {
        root.get(table)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let id = |entry: &Value| {
        entry
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_owned()
    };
    let mut out: Vec<String> = entries("element")
        .iter()
        .filter(|e| holds(e))
        .map(id)
        .collect();
    for cube in entries("cube") {
        for optic in optobench_io::cubes::OPTICS {
            if cube.get(*optic).is_some_and(holds) {
                out.push(format!("{}_{optic}", id(&cube)));
            }
        }
    }
    out
}

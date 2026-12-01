//! `cube-set`: which curves of an imported filter set go where in a `[[cube]]` (M21b).

use optobench_io::curves::{self, Kind};
use optobench_trace::coating::CoatingCurve;
use serde_json::{Value, json};

use crate::materials::{data_directory, text};
use crate::{CommandError, ErrorCode, Parameters, check_keys};

/// Curves for at least this angle of incidence are beamsplitters' (degrees).
const TILTED: f64 = 30.0;

/// The range filters are told apart in (µm), as `curve-properties` measures by default.
const RANGE: (f64, f64) = (0.35, 0.9);

/// The share of the light a filter passes (flat spectrum, over [`RANGE`] where both curves
/// are known, every 0.5 nm) that the beamsplitter reflects; `None` where it passes none.
fn reflected_share(filter: &CoatingCurve, beamsplitter: &CoatingCurve) -> Option<f64> {
    let (f, b) = (filter.range(), beamsplitter.range());
    let low = RANGE.0.max(f.0).max(b.0);
    let high = RANGE.1.min(f.1).min(b.1);
    let steps = ((high - low) / 5e-4).floor();
    if steps < 1.0 {
        return None;
    }
    let (mut passed, mut reflected) = (0.0, 0.0);
    for k in 0..=steps as usize {
        let w = (low + k as f64 * 5e-4).min(high);
        let (_, t) = filter.at(w).ok()?;
        let (r, _) = beamsplitter.at(w).ok()?;
        passed += t;
        reflected += t * r;
    }
    (passed > 0.0).then(|| reflected / passed)
}

/// `cube-set`: parameters `set` (the name a ZIP of curves was imported under, in any case) and
/// optionally `data_directory`. Lists the set's curves as `beamsplitters` (those for 30° or
/// more), `exciters` and `emitters`: a filter whose light the beamsplitter reflects more
/// than it transmits is an exciter (`reflected_share`, flat spectrum, 350 to 900 nm). With
/// one of each, or none of a filter, `cube` holds the keys a `[[cube]]` takes; where there
/// are several, `choose` names what is to be chosen.
pub(crate) fn cube_set(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &["set", "data_directory"])?;
    let invalid = |m: String| CommandError::new(ErrorCode::InvalidParameters, m);
    let failed = |m: String| CommandError::new(ErrorCode::Failed, m);
    let set = text(parameters, "set")?
        .ok_or_else(|| invalid("missing parameter `set`".into()))?
        .to_owned();
    let root = data_directory(parameters)?;
    let records = curves::list(&root).map_err(failed)?;
    let in_set = |r: &&Value| {
        r["sets"].as_array().is_some_and(|s| {
            s.iter()
                .any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(&set)))
        })
    };
    let members: Vec<&Value> = records
        .iter()
        .filter(in_set)
        .filter(|r| curves::kind_of(r) == Kind::Filter)
        .collect();
    if members.is_empty() {
        let mut known: Vec<&str> = records
            .iter()
            .flat_map(|r| r["sets"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        known.sort_unstable();
        known.dedup();
        return Err(invalid(format!(
            "no curves of a set `{set}`; imported sets: {}",
            if known.is_empty() {
                "none".to_owned()
            } else {
                known.join(", ")
            }
        )));
    }
    let name = |r: &Value| r["name"].as_str().unwrap_or_default().to_owned();
    let angle = |r: &Value| r["angle_of_incidence_deg"].as_f64();
    let (tilted, straight): (Vec<&Value>, Vec<&Value>) = members
        .iter()
        .partition(|r| angle(r).is_some_and(|a| a >= TILTED));
    let beamsplitters: Vec<String> = tilted.iter().map(|r| name(r)).collect();
    let mut exciters = Vec::new();
    let mut emitters = Vec::new();
    let mut unsorted = Vec::new();
    let mut warnings: Vec<String> = straight
        .iter()
        .filter(|r| angle(r).is_none())
        .map(|r| {
            format!(
                "`{}` does not say its angle of incidence; taken as a filter's",
                name(r)
            )
        })
        .collect();
    match beamsplitters.as_slice() {
        [one] => {
            let beamsplitter = curves::load(&root, one).map_err(failed)?;
            for r in &straight {
                let filter = curves::load(&root, &name(r)).map_err(failed)?;
                match reflected_share(&filter, &beamsplitter) {
                    Some(share) => {
                        let list = if share > 0.5 {
                            &mut exciters
                        } else {
                            &mut emitters
                        };
                        list.push(json!({ "name": name(r), "reflected_share": share }));
                    }
                    None => unsorted.push(name(r)),
                }
            }
        }
        _ => {
            unsorted = straight.iter().map(|r| name(r)).collect();
            warnings.push(format!(
                "{} curves for {TILTED}° or more: exciters and emitters are told apart by one beamsplitter",
                beamsplitters.len()
            ));
        }
    }
    let mut choose = Vec::new();
    let mut cube = serde_json::Map::new();
    let filter_names = |list: &[Value]| -> Vec<String> { list.iter().map(&name).collect() };
    for (key, names) in [
        ("exciter", filter_names(&exciters)),
        ("beamsplitter", beamsplitters.clone()),
        ("emitter", filter_names(&emitters)),
    ] {
        match names.as_slice() {
            [] => {}
            [one] => {
                cube.insert(key.into(), json!({ "curve": one }));
            }
            _ => choose.push(key),
        }
    }
    Ok(json!({
        "set": set,
        "beamsplitters": beamsplitters,
        "exciters": exciters,
        "emitters": emitters,
        "unsorted": unsorted,
        "cube": cube,
        "choose": choose,
        "warnings": warnings,
    }))
}

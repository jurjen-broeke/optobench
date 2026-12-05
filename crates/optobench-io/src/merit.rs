//! What alignment should achieve: the `[[merit]]` tables of a layout or sidecar, read by
//! the `optimize` command (`optobench_optimize`).
//!
//! ```toml
//! [[merit]]
//! kind = "centring"                 # or "focus", "pointing", "collimation", "diameter",
//!                                   # "power", "backscatter" (at a returning detector:
//!                                   # the light coming back, % of the launched power)
//! detector = "screen"
//! target = [0, 0]                   # centring: mm in the detector's frame; pointing: mrad
//! weight = 1.0                      # optional; residuals are mm, mrad or a fraction
//!
//! [[merit]]
//! kind = "focus"                    # focus, centring, pointing, collimation and diameter
//! detector = "camera"               # measure the sources' direct light; with `emission`,
//! emission = "gfp"                  # the light of that dye instead, from where `source`
//! source = "laser"                  # (optional; default the first that does) excites it
//!
//! [[merit]]
//! kind = "diameter"                 # the direct beam's diameter (2√2 × its RMS radius:
//! detector = "screen"               # an even disc's edge, a Gaussian's 1/e²)
//! target = 5.0                      # mm, required
//!
//! [[merit]]
//! kind = "signal"                   # the fluorescence a detector counts (photons/s), as
//! detector = "camera"               # high as it goes (M22c); fluorophore optional (default
//! fluorophore = "gfp"               # every dye); residual: its value where the design
//!                                   # stands over its value now
//!
//! [[merit]]
//! kind = "irradiance"               # the light going into a sample across depth_mm (from
//! sample = "S"                      # its first face; default 0) as concentrated as it
//! depth_mm = 0.1                    # goes: P / (π ⟨r²⟩) from its RMS radius; no detector;
//!                                   # residual √(at the start / now)
//!
//! [[merit]]
//! kind = "backfill"                 # an objective's back aperture filled (M24): the beam's
//! objective = "OBJ"                 # diameter in its pupil plane (2√2 × RMS radius) over
//! source = "laser"                  # 2 f NA, in %; source optional (default every one);
//! target = 100.0                    # target optional (default 100); no detector
//!
//! [[merit]]
//! kind = "headroom"                 # adjusters near the middle of their ranges (no detector):
//! weight = 0.01                     # (value − middle) / half range per free DOF with a
//!                                   # range; default weight 0.01, so it decides only where
//!                                   # the optics leave a choice
//! ```

use optobench_optimize::{Emission, Merit, Term};
use toml::{Table, Value};

use crate::scene_file::{FileError, Item, check_keys, error, items};

/// One merit term from a table (a file's `[[merit]]` or a command's parameter).
pub(crate) fn term(item: &Item) -> Result<Merit, FileError> {
    let kind = item.text("kind")?;
    if kind == "headroom" {
        check_keys(item.table, &["kind", "weight"], &item.context)?;
        let weight = item.optional_number("weight", 0.01)?;
        if !(weight > 0.0 && weight.is_finite()) {
            return Err(error(format!(
                "{}: `weight` must be positive",
                item.context
            )));
        }
        return Ok(Merit {
            term: Term::Headroom,
            detector: String::new(),
            weight,
            emission: None,
        });
    }
    let weight = || -> Result<f64, FileError> {
        let weight = item.optional_number("weight", 1.0)?;
        if weight > 0.0 && weight.is_finite() {
            Ok(weight)
        } else {
            Err(error(format!(
                "{}: `weight` must be positive",
                item.context
            )))
        }
    };
    // Maximised, compared with the design as it stands (M22c).
    if kind == "signal" {
        check_keys(
            item.table,
            &["kind", "detector", "fluorophore", "weight"],
            &item.context,
        )?;
        return Ok(Merit {
            term: Term::Signal {
                fluorophore: match item.table.get("fluorophore") {
                    None => None,
                    Some(_) => Some(item.text("fluorophore")?.to_owned()),
                },
                per: 0.0,
            },
            detector: item.text("detector")?.to_owned(),
            weight: weight()?,
            emission: None,
        });
    }
    if kind == "irradiance" {
        check_keys(
            item.table,
            &["kind", "sample", "depth_mm", "weight"],
            &item.context,
        )?;
        let depth = item.optional_number("depth_mm", 0.0)?;
        if !(depth >= 0.0 && depth.is_finite()) {
            return Err(error(format!(
                "{}: `depth_mm` is a depth into the sample, not negative",
                item.context
            )));
        }
        return Ok(Merit {
            term: Term::Irradiance {
                sample: item.text("sample")?.to_owned(),
                depth,
                per: 0.0,
            },
            detector: String::new(),
            weight: weight()?,
            emission: None,
        });
    }
    if kind == "backfill" {
        check_keys(
            item.table,
            &["kind", "objective", "source", "target", "weight"],
            &item.context,
        )?;
        let target = item.optional_number("target", 100.0)?;
        if !(target > 0.0 && target.is_finite()) {
            return Err(error(format!(
                "{}: `target` is the wanted fill in %, above 0",
                item.context
            )));
        }
        return Ok(Merit {
            term: Term::Backfill {
                objective: item.text("objective")?.to_owned(),
                source: match item.table.get("source") {
                    None => None,
                    Some(_) => Some(item.text("source")?.to_owned()),
                },
                target,
            },
            detector: String::new(),
            weight: weight()?,
            emission: None,
        });
    }
    let targeted = matches!(kind, "centring" | "pointing" | "diameter");
    let mut keys = vec!["kind", "detector", "weight"];
    if targeted {
        keys.push("target");
    }
    // Measured on a dye's light, from where a source excites it.
    let on_light = matches!(
        kind,
        "focus" | "centring" | "pointing" | "collimation" | "diameter"
    );
    if on_light {
        keys.extend(["emission", "source"]);
    }
    check_keys(item.table, &keys, &item.context)?;
    let target = if kind == "diameter" {
        (item.positive("target")?, 0.0)
    } else if item.table.contains_key("target") {
        item.pair("target")?
    } else {
        (0.0, 0.0)
    };
    let term = match kind {
        "focus" => Term::Focus,
        "centring" => Term::Centring { target },
        "pointing" => Term::Pointing {
            target: (target.0 * 1e-3, target.1 * 1e-3),
        },
        "collimation" => Term::Collimation,
        "diameter" => Term::Diameter { target: target.0 },
        "power" => Term::Power,
        "backscatter" => Term::Backscatter,
        other => {
            return Err(error(format!(
                "{}: merit kind `{other}` is not known; use \"focus\", \"centring\", \"pointing\", \"collimation\", \"diameter\", \"power\", \"backscatter\", \"signal\", \"irradiance\", \"backfill\" or \"headroom\"",
                item.context
            )));
        }
    };
    let weight = item.optional_number("weight", 1.0)?;
    if !(weight > 0.0 && weight.is_finite()) {
        return Err(error(format!(
            "{}: `weight` must be positive",
            item.context
        )));
    }
    let emission = match item.table.get("emission") {
        None if item.table.contains_key("source") => {
            return Err(error(format!(
                "{}: `source` says which source excites the dye of `emission`; give `emission` too",
                item.context
            )));
        }
        None => None,
        Some(_) => Some(Emission {
            fluorophore: item.text("emission")?.to_owned(),
            source: match item.table.get("source") {
                None => None,
                Some(_) => Some(item.text("source")?.to_owned()),
            },
        }),
    };
    Ok(Merit {
        term,
        detector: item.text("detector")?.to_owned(),
        weight,
        emission,
    })
}

/// The `[[merit]]` tables of a file's top-level table.
pub fn read(root: &Table) -> Result<Vec<Merit>, FileError> {
    items(root, "merit")?
        .iter()
        .enumerate()
        .map(|(i, item)| {
            term(&Item {
                table: item.table,
                context: format!("[[merit]] number {}", i + 1),
            })
        })
        .collect()
}

/// The `[[merit]]` tables of a file's text.
pub fn parse(text: &str) -> Result<Vec<Merit>, FileError> {
    let root: Table = text
        .parse()
        .map_err(|e: toml::de::Error| error(format!("not valid TOML: {e}")))?;
    read(&root)
}

/// Merit terms from JSON-like values already converted to TOML tables (the `optimize`
/// command's `merit` parameter).
pub fn from_tables(tables: &[Value]) -> Result<Vec<Merit>, FileError> {
    tables
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let table = v
                .as_table()
                .ok_or_else(|| error(format!("merit number {} must be an object", i + 1)))?;
            term(&Item {
                table,
                context: format!("merit number {}", i + 1),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merit_tables_are_read_strictly() {
        let merit = parse(
            "[[merit]]\nkind = \"centring\"\ndetector = \"d\"\ntarget = [1, 2]\n\
             [[merit]]\nkind = \"pointing\"\ndetector = \"d\"\ntarget = [0.5, 0]\nweight = 2\n\
             [[merit]]\nkind = \"focus\"\ndetector = \"d\"\n",
        )
        .expect("valid");
        assert_eq!(merit[0].term, Term::Centring { target: (1.0, 2.0) });
        assert_eq!(
            merit[1].term,
            Term::Pointing {
                target: (0.5e-3, 0.0)
            }
        );
        assert_eq!(merit[1].weight, 2.0);
        assert_eq!(merit[2].term, Term::Focus);
        for (text, message) in [
            (
                "[[merit]]\nkind = \"focus\"\ndetector = \"d\"\ntarget = [0, 0]\n",
                "unknown key `target`",
            ),
            (
                "[[merit]]\nkind = \"sharpness\"\ndetector = \"d\"\n",
                "not known",
            ),
            ("[[merit]]\nkind = \"power\"\n", "missing `detector`"),
            (
                "[[merit]]\nkind = \"power\"\ndetector = \"d\"\nweight = 0\n",
                "positive",
            ),
        ] {
            let e = parse(text).expect_err("rejected");
            assert!(e.0.contains(message), "{text}: {}", e.0);
        }
    }
}

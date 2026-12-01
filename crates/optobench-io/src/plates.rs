//! Filters and beamsplitters in layouts (M21b): flat plates with a coating that states what
//! the whole part does.
//!
//! ```toml
//! [[element]]
//! id = "EX"
//! kind = "filter"
//! at = 50.0                         # or hole, height, axis
//! curve = "ff01-466-40"             # an imported R/T curve: the whole filter's, met once
//! thickness = 2.0                   # the values shown for a filter are its defaults
//! diameter = 25.0
//! clear_aperture = 21.0
//! material = "fused-silica"
//!
//! [[element]]
//! id = "BS"
//! kind = "beamsplitter"
//! hole = [4, 0]
//! height = 75.0
//! axis = [1, -1, 0]                 # its normal, from the coated face into the plate
//! curve = "ff495-di03"              # or reflectance = 0.5 (transmittance: the rest, or given)
//! size = [35.6, 25.2]               # along its own x and y; default 25.2 × 35.6, its
//!                                   # longer side along x where the axis is horizontal and
//!                                   # along y where it is not (the plane a 45° tilt is
//!                                   # taken to lie in), or as `long_side = "x"` says
//! clear_aperture = [28.48, 20.16]   # an ellipse's axes; default 80 % of the size
//! thickness = 1.05
//! ```
//!
//! Either takes a library part of `type = "filter"` instead (`library`, `reversed`), and
//! `coating` or `coatings` in place of `curve`. The frame's origin is on the coated face and
//! +z points into the plate. A curve, or a constant reflectance and transmittance, is the
//! whole part's response: it is met at the first face and the second face adds nothing.
//! Both branches at a beamsplitter's first face are main paths. Values the design does not
//! give are listed (`ElementKind::Plate::assumed`).
//!
//! In a planar layout a beamsplitter either turns the axis (`fold`, degrees: the axis goes
//! on along the reflected light) or leaves it straight (`reflects`, degrees the reflected
//! light is turned by).

use optobench_library::{CoatingSpec, Outline, Part, PartSurface, PartType};
use optobench_math::Frame;
use optobench_scene::{ElementKind, PlateOutline};
use optobench_trace::nonsequential::Clear;
use toml::Value;

use crate::scene_file::{
    FileError, Item, Lookups, element_coatings, error, medium, resolve_coatings,
    with_element_coatings,
};

/// A filter's defaults (mm): thickness, diameter and clear aperture.
pub const FILTER: (f64, f64, f64) = (2.0, 25.0, 21.0);

/// A beamsplitter's defaults: thickness, shorter and longer side (mm), and its clear
/// aperture's axes as a share of its sides.
pub const BEAMSPLITTER: (f64, f64, f64, f64) = (1.05, 25.2, 35.6, 0.8);

/// The substrate where the design gives none.
pub const SUBSTRATE: &str = "fused-silica";

/// The keys of a filter or beamsplitter beyond those that place it.
pub(crate) const KEYS: &[&str] = &[
    "id",
    "kind",
    "library",
    "reversed",
    "curve",
    "coating",
    "coatings",
    "thickness",
    "material",
    "diameter",
    "size",
    "clear_aperture",
    "dof",
];

/// The keys only a beamsplitter has.
pub(crate) const SPLITTER_KEYS: &[&str] = &["reflectance", "transmittance", "long_side"];

/// What the coating keys say: the shorthands `curve`, and `reflectance` and
/// `transmittance`, besides `coating` and `coatings`.
fn coatings(item: &Item, part: Option<&Part>) -> Result<[CoatingSpec; 2], FileError> {
    let context = &item.context;
    let given: Vec<&str> = ["curve", "coating", "coatings", "reflectance"]
        .into_iter()
        .filter(|k| item.table.contains_key(*k))
        .collect();
    if given.len() > 1 {
        return Err(error(format!(
            "{context}: give one of `{}`",
            given.join("`, `")
        )));
    }
    if item.table.contains_key("transmittance") && given.iter().any(|k| *k != "reflectance") {
        return Err(error(format!(
            "{context}: `transmittance` goes with `reflectance`, not with `{}`",
            given[0]
        )));
    }
    let whole = if let Some(Value::Table(pair)) = item.table.get("curve") {
        Some(crate::coatings::pair_of(pair, context)?)
    } else if let Some(curve) = item.table.get("curve") {
        let name = curve
            .as_str()
            .ok_or_else(|| error(format!("{context}: `curve` names an imported curve")))?;
        Some(CoatingSpec::Curve(name.to_owned()))
    } else if item.table.contains_key("reflectance") || item.table.contains_key("transmittance") {
        let table = ["reflectance", "transmittance"]
            .into_iter()
            .filter_map(|k| Some((k.to_owned(), item.table.get(k)?.clone())))
            .collect();
        Some(crate::coatings::parse(&Value::Table(table), context)?)
    } else {
        None
    };
    let pair = |list: Vec<CoatingSpec>| -> Result<[CoatingSpec; 2], FileError> {
        <[CoatingSpec; 2]>::try_from(list)
            .map_err(|_| error(format!("{context}: a plate has two faces")))
    };
    if let Some(whole) = whole {
        return Ok([whole, CoatingSpec::Ideal]);
    }
    if let Some(part) = part {
        return pair(with_element_coatings(item, part)?.surface_coatings());
    }
    match element_coatings(item, 2)? {
        Some(list) if item.table.contains_key("coating") && list[0].covers_part() => {
            Ok([list[0].clone(), CoatingSpec::Ideal])
        }
        // A beamsplitter's one coating is on its first face.
        Some(list)
            if item.table.contains_key("coating")
                && item.table.get("kind").and_then(Value::as_str) == Some("beamsplitter") =>
        {
            Ok([list[0].clone(), CoatingSpec::Uncoated])
        }
        Some(list) => pair(list),
        None => Err(error(format!(
            "{context}: give what it does: `curve`, `library`, `coating`, `coatings`{}",
            if item.table.get("kind").and_then(Value::as_str) == Some("beamsplitter") {
                ", or `reflectance`"
            } else {
                ""
            }
        ))),
    }
}

/// Whether a rectangular beamsplitter's longer side is along its own x.
fn long_side_is_x(item: &Item, frame: &Frame) -> Result<bool, FileError> {
    match item.table.get("long_side").map(Value::as_str) {
        None => Ok(frame.axes()[2].z.abs() < 1e-9),
        Some(Some("x")) => Ok(true),
        Some(Some("y")) => Ok(false),
        Some(_) => Err(error(format!(
            "{}: `long_side` is \"x\" or \"y\"",
            item.context
        ))),
    }
}

/// Reads a filter or (`splits`) a beamsplitter placed at `frame`.
pub(crate) fn plate(
    item: &Item,
    part: Option<&Part>,
    splits: bool,
    frame: &Frame,
    lookups: &Lookups,
) -> Result<ElementKind, FileError> {
    let context = &item.context;
    let word = if splits { "beamsplitter" } else { "filter" };
    let mut assumed = Vec::new();
    if let Some(part) = part {
        if part.part_type != PartType::Filter {
            return Err(error(format!(
                "{context}: part `{}` is a {}, not a filter",
                part.key(),
                part.part_type.as_str()
            )));
        }
        if part.surfaces.len() != 2 || part.surfaces.iter().any(|s| *s != PartSurface::FLAT) {
            return Err(error(format!(
                "{context}: part `{}` has more than one glass; give it as kind = \"lens\"",
                part.key()
            )));
        }
    }
    let specs = coatings(item, part)?;

    let thickness = match (item.table.get("thickness"), part) {
        (Some(_), _) => item.positive("thickness")?,
        (None, Some(part)) => part.thickness[0],
        (None, None) => {
            let t = if splits { BEAMSPLITTER.0 } else { FILTER.0 };
            assumed.push(format!("thickness {t} mm"));
            t
        }
    };
    let material = match (item.table.get("material"), part) {
        (Some(m), _) => medium(m, lookups.materials, context)?,
        (None, Some(part)) => crate::library::glass(&part.glass[0], lookups.materials)
            .map_err(|e| error(format!("{context} (part `{}`): {e}", part.key())))?,
        (None, None) => {
            assumed.push(format!("material {SUBSTRATE}"));
            (lookups.materials)(SUBSTRATE).map_err(|e| error(format!("{context}: {e}")))?
        }
    };

    let given_outline = match (item.table.get("diameter"), item.table.get("size")) {
        (Some(_), Some(_)) => {
            return Err(error(format!(
                "{context}: give `diameter` (round) or `size` (rectangular)"
            )));
        }
        (Some(_), None) => Some(PlateOutline::Round {
            diameter: item.positive("diameter")?,
        }),
        (None, Some(_)) => {
            if item.table.contains_key("long_side") {
                return Err(error(format!(
                    "{context}: `size` is along its own x and y; no `long_side` with it"
                )));
            }
            let (width, height) = item.pair("size")?;
            if !(width > 0.0 && height > 0.0) {
                return Err(error(format!("{context}: `size` must be positive")));
            }
            Some(PlateOutline::Rectangular { width, height })
        }
        (None, None) => None,
    };
    // A rectangle's sides, a beamsplitter's longer one in the plane of its tilt.
    let laid = |short: f64, long: f64| -> Result<PlateOutline, FileError> {
        let (width, height) = if long_side_is_x(item, frame)? {
            (long, short)
        } else {
            (short, long)
        };
        Ok(PlateOutline::Rectangular { width, height })
    };
    let outline = match (given_outline, part.and_then(|p| p.outline)) {
        (Some(outline), _) => outline,
        (None, Some(Outline::Round { diameter })) => PlateOutline::Round { diameter },
        (None, Some(Outline::Rectangular { width, height })) if splits => {
            laid(width.min(height), width.max(height))?
        }
        (None, Some(Outline::Rectangular { width, height })) => {
            PlateOutline::Rectangular { width, height }
        }
        (None, None) if splits => {
            let (_, short, long, _) = BEAMSPLITTER;
            assumed.push(format!("size {short} × {long} mm"));
            laid(short, long)?
        }
        (None, None) => {
            assumed.push(format!("diameter {} mm", FILTER.1));
            PlateOutline::Round { diameter: FILTER.1 }
        }
    };

    let round = |diameter: f64| Clear::Round {
        radius: diameter / 2.0,
    };
    let clear = match item.table.get("clear_aperture") {
        Some(Value::Array(_)) => {
            let (width, height) = item.pair("clear_aperture")?;
            Clear::Ellipse {
                half_width: width / 2.0,
                half_height: height / 2.0,
            }
        }
        Some(_) => round(item.positive("clear_aperture")?),
        None => match part.and_then(|p| p.clear_aperture) {
            Some(diameter) => round(diameter),
            None if splits => {
                let share = BEAMSPLITTER.3;
                assumed.push(format!(
                    "clear aperture an ellipse, its axes {:.0} % of the sides",
                    100.0 * share
                ));
                let (w, h) = outline.half();
                Clear::Ellipse {
                    half_width: share * w,
                    half_height: share * h,
                }
            }
            None => {
                assumed.push(format!("clear aperture {} mm", FILTER.2));
                round(FILTER.2)
            }
        },
    };
    let (w, h) = outline.half();
    let fits = match clear {
        Clear::Round { radius } => radius > 0.0 && radius <= w.min(h),
        Clear::Ellipse {
            half_width,
            half_height,
        } => half_width > 0.0 && half_height > 0.0 && half_width <= w && half_height <= h,
    };
    if !fits {
        return Err(error(format!(
            "{context}: the {word}'s clear aperture must be positive and within its outline{}",
            if assumed.iter().any(|a| a.starts_with("clear aperture")) {
                "; give `clear_aperture`"
            } else {
                ""
            }
        )));
    }
    let resolved = resolve_coatings(&specs, lookups, context)?;
    let [first, second] = <[_; 2]>::try_from(resolved)
        .map_err(|_| error(format!("{context}: a plate has two faces")))?;
    Ok(ElementKind::Plate {
        outline,
        clear,
        thickness,
        material,
        coatings: [first, second],
        splits,
        assumed,
    })
}

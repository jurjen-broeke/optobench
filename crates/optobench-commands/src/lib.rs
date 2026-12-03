//! The command registry: every command takes JSON parameters and returns a JSON result.
//!
//! This is the single entry point the CLI, the desktop UI, a later MCP server and a
//! SolidCraft plugin all call, the same pattern as SolidCraft's `run(command, args)`.
//! See `docs/design.md`, section Architecture.
//!
//! Layer L5: commands may read and write files through `optobench-io`.
//!
//! Conventions:
//! - Command ids are lowercase ASCII words joined by `-`, written in full
//!   (`export-placements`, never `exp-place`). They pass `cargo xtask naming`.
//! - Parameters are a JSON object (or `null` for none). Parsing is strict: an unknown key
//!   is an error, as for `.optobench` files (docs/design.md, Format tag and versions).
//! - A failure is a [`CommandError`], written as `{"error": {"code": ..., "message": ...}}`.

#![forbid(unsafe_code)]

mod cube_set;
mod curve_properties;
mod edit;
mod embed;
mod emission;
mod excitation;
mod field;
mod fluence;
mod fluorophores;
mod graph;
mod heating;
mod ideal;
mod irises;
mod light;
mod materials;
mod moves;
mod optimize;
mod parts;
mod paths;
mod psf;
mod sweep;
mod tolerance;
mod trace;
mod transport;

use serde_json::{Map, Value, json};

/// The parameters a command receives: a JSON object.
pub type Parameters = Map<String, Value>;

/// The function behind a command.
pub type Handler = fn(&Parameters) -> Result<Value, CommandError>;

/// One command in the registry.
#[derive(Debug, Clone, Copy)]
pub struct Command {
    /// The id callers use, e.g. `version`.
    pub id: &'static str,
    /// Its name on buttons and in menus, in title case (`Import Part`).
    pub label: &'static str,
    /// Its icon: an id in the user interface's icon set.
    pub icon: &'static str,
    /// Whether it only reads, or also writes files.
    pub effect: Effect,
    /// One line for help texts and `commands`.
    pub summary: &'static str,
    /// Runs the command.
    pub handler: Handler,
}

/// What a command may change, as SolidCraft's plugin proposal marks its entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Reads files and returns a result; changes nothing.
    Read,
    /// May write files (a report, an imported part, an embedded design).
    Write,
}

impl Effect {
    /// Its name in `commands`.
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Read => "read",
            Effect::Write => "write",
        }
    }
}

/// Why a command failed. The code is stable for callers; the message is for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// No command has the requested id.
    UnknownCommand,
    /// The parameters are not an object, have an unknown key, or a value is invalid.
    InvalidParameters,
    /// The command ran and could not complete.
    Failed,
}

impl ErrorCode {
    /// The code as written in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::UnknownCommand => "unknown_command",
            ErrorCode::InvalidParameters => "invalid_parameters",
            ErrorCode::Failed => "failed",
        }
    }
}

/// A failed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    /// What kind of failure.
    pub code: ErrorCode,
    /// What went wrong, for people.
    pub message: String,
}

impl CommandError {
    /// Creates an error.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// The error as JSON: `{"error": {"code": ..., "message": ...}}`.
    pub fn to_json(&self) -> Value {
        json!({ "error": { "code": self.code.as_str(), "message": self.message } })
    }
}

impl core::fmt::Display for CommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for CommandError {}

/// The commands of this release. New commands arrive with their milestones.
const STANDARD: &[Command] = &[
    Command {
        id: "version",
        label: "Version",
        icon: "info",
        effect: Effect::Read,
        summary: "the application and file-format versions",
        handler: version,
    },
    Command {
        id: "commands",
        label: "Commands",
        icon: "list",
        effect: Effect::Read,
        summary: "every available command with its summary",
        handler: commands,
    },
    Command {
        id: "materials",
        label: "Materials",
        icon: "glass",
        effect: Effect::Read,
        summary: "bundled materials and those imported into the data directory",
        handler: materials::materials,
    },
    Command {
        id: "trace",
        label: "Trace",
        icon: "trace",
        effect: Effect::Read,
        summary: "trace a .optobench layout: detectors, clipping, power ledger, layout view",
        handler: trace::trace,
    },
    Command {
        id: "export-placements",
        label: "Export Placements",
        icon: "export",
        effect: Effect::Write,
        summary: "from a layout: element poses for CAD and a matching sidecar skeleton",
        handler: trace::export_placements,
    },
    Command {
        id: "view",
        label: "View",
        icon: "view",
        effect: Effect::Read,
        summary: "the scene as a 3D wireframe: items with their role and polylines, sources, bounds",
        handler: trace::view,
    },
    Command {
        id: "bodies",
        label: "Bodies",
        icon: "bodies",
        effect: Effect::Read,
        summary: "every placed body of a STEP file: path, product, name, fingerprint",
        handler: trace::bodies,
    },
    Command {
        id: "import-fluorophore",
        label: "Import Fluorophore",
        icon: "import-fluorophore",
        effect: Effect::Write,
        summary: "import a fluorescent protein from FPbase JSON the user downloaded, terms shown first, as a design's fluorophore",
        handler: fluorophores::import_fluorophore,
    },
    Command {
        id: "import-material",
        label: "Import Material",
        icon: "import-glass",
        effect: Effect::Write,
        summary: "import a downloaded refractiveindex.info material file, licence shown first",
        handler: materials::import_material,
    },
    Command {
        id: "parts",
        label: "Parts",
        icon: "part",
        effect: Effect::Read,
        summary: "the parts in the user's parts library",
        handler: parts::parts,
    },
    Command {
        id: "import-part",
        label: "Import Part",
        icon: "import-part",
        effect: Effect::Write,
        summary: "check a part file and copy it into the parts library",
        handler: parts::import_part,
    },
    Command {
        id: "part-from-step",
        label: "Lens from STEP",
        icon: "import-part",
        effect: Effect::Write,
        summary: "read a lens's radii, thicknesses and glasses' places from its STEP file, and with its glasses make it a library part",
        handler: parts::part_from_step,
    },
    Command {
        id: "part-from-objective",
        label: "Objective to Library",
        icon: "import-part",
        effect: Effect::Write,
        summary: "make an objective's library part from its magnification, NA, tube lens and working distance, and store it",
        handler: parts::part_from_objective,
    },
    Command {
        id: "curves",
        label: "Curves",
        icon: "curve",
        effect: Effect::Read,
        summary: "the measured R/T curves in the user's parts library",
        handler: parts::curves,
    },
    Command {
        id: "import-curve",
        label: "Import Curve",
        icon: "import-curve",
        effect: Effect::Write,
        summary: "import a filter's R/T table, or a detector's, source's or actuator's spectrum, into the parts library",
        handler: parts::import_curve,
    },
    Command {
        id: "curve-properties",
        label: "Curve Properties",
        icon: "curve",
        effect: Effect::Read,
        summary: "what a filter's curve is worth: its kind, bands, edges, blocking and reflectance, over a stated range",
        handler: curve_properties::curve_properties,
    },
    Command {
        id: "cube-set",
        label: "Cube from a Filter Set",
        icon: "curve",
        effect: Effect::Read,
        summary: "which curves of an imported filter set are a cube's exciter, beamsplitter and emitter",
        handler: cube_set::cube_set,
    },
    Command {
        id: "illumination",
        label: "Illumination",
        icon: "excitation",
        effect: Effect::Read,
        summary: "the light at the sample per source: power, spectrum, irradiance, the share outside its exciter's band and excitation rates",
        handler: light::illumination,
    },
    Command {
        id: "leak",
        label: "Leak",
        icon: "emission",
        effect: Effect::Read,
        summary: "the excitation light that reaches the detectors, by reflection and scattered back by the sample, and what held it back",
        handler: light::leak,
    },
    Command {
        id: "fluorescence",
        label: "Fluorescence",
        icon: "emission",
        effect: Effect::Read,
        summary: "one-photon fluorescence on the detectors: each dye's signal, crosstalk, leak and signal to noise",
        handler: paths::fluorescence,
    },
    Command {
        id: "separation",
        label: "Separation",
        icon: "emission",
        effect: Effect::Read,
        summary: "each light path alone: its light in the sample, on actuators, dyes and detectors",
        handler: paths::separation,
    },
    Command {
        id: "combinations",
        label: "Filter Combinations",
        icon: "curve",
        effect: Effect::Read,
        summary: "every combination of candidate filters, ranked by how well it keeps the light paths apart",
        handler: paths::combinations,
    },
    Command {
        id: "embed",
        label: "Embed for Sharing",
        icon: "embed",
        effect: Effect::Write,
        summary: "embed the library parts, curves and materials a design uses, so it traces without them",
        handler: embed::embed,
    },
    Command {
        id: "focus",
        label: "Focus",
        icon: "focus",
        effect: Effect::Read,
        summary: "where the light reaching a detector focuses: axial crossings by ray height, paraxial, marginal and best focus",
        handler: trace::focus,
    },
    Command {
        id: "gaussian",
        label: "Gaussian Beam",
        icon: "gaussian",
        effect: Effect::Read,
        summary: "a Gaussian source's beam radius, curvature and waist at every element and detector, and an objective's pupil fill",
        handler: trace::gaussian,
    },
    Command {
        id: "graph",
        label: "Graph",
        icon: "graph",
        effect: Effect::Write,
        summary: "a result as a graph (PSF profiles and section, focus, spot diagram, irradiance), compared with saved results or a reference; written as SVG, CSV and JSON",
        handler: graph::graph,
    },
    Command {
        id: "psf",
        label: "PSF",
        icon: "psf",
        effect: Effect::Read,
        summary: "the vectorial point-spread function behind an objective, through the layers in front of it: peak, Strehl ratio, widths, axial and lateral profiles",
        handler: psf::psf,
    },
    Command {
        id: "field",
        label: "Field",
        icon: "field",
        effect: Effect::Read,
        summary: "carry a beam as a field from a plane to a detector through ideal lenses and mechanics (diffraction), into a fibre and on as rays",
        handler: field::field,
    },
    Command {
        id: "fluence",
        label: "Fluence",
        icon: "fluence",
        effect: Effect::Read,
        summary: "the light in a sample: the direct beam and the diffuse light it scatters (diffusion approximation), absorbed power by layer and its density",
        handler: fluence::fluence,
    },
    Command {
        id: "excitation",
        label: "Excitation",
        icon: "excitation",
        effect: Effect::Read,
        summary: "a fluorophore excited at a laser's focus: one- and two-photon rates, excitations and photons emitted, saturation, the pulse widened along the path",
        handler: excitation::command,
    },
    Command {
        id: "heating",
        label: "Heating",
        icon: "heating",
        effect: Effect::Read,
        summary: "the temperature rise of a sample from the light it absorbs: steady or in time, parked or scanned, with perfusion",
        handler: heating::command,
    },
    Command {
        id: "emission",
        label: "Emission",
        icon: "emission",
        effect: Effect::Read,
        summary: "the photon budget of an emitter in a sample: collected by the objective, lost in the sample and at each element and filter, counted by the detectors",
        handler: emission::emission,
    },
    Command {
        id: "tolerance",
        label: "Tolerance",
        icon: "tolerance",
        effect: Effect::Read,
        summary: "tolerances one at a time (sensitivity) or all at once (Monte Carlo): criteria after compensation, yield, the ranking",
        handler: tolerance::command,
    },
    Command {
        id: "sweep",
        label: "Sweep",
        icon: "sweep",
        effect: Effect::Read,
        summary: "trace over a degree of freedom's values (a scan mirror's angle): detectors and the chief ray's path per value",
        handler: sweep::sweep,
    },
    Command {
        id: "edit",
        label: "Edit",
        icon: "edit",
        effect: Effect::Write,
        summary: "change a layout or sidecar in place (set, add, remove entries and DOFs), keeping its comments; refused if the design would no longer read",
        handler: edit::edit,
    },
    Command {
        id: "optimize",
        label: "Optimise",
        icon: "optimise",
        effect: Effect::Write,
        summary: "the DOF values that best meet a design's merit (focus, centring, pointing, collimation, power)",
        handler: optimize::optimize,
    },
    Command {
        id: "check-moves",
        label: "Check Moves",
        icon: "check-moves",
        effect: Effect::Read,
        summary: "after a move report's moves are made in CAD and exported again: is every part where it should be",
        handler: moves::check_moves,
    },
    Command {
        id: "clearance",
        label: "Clearance",
        icon: "check-moves",
        effect: Effect::Read,
        summary: "how far each free degree of freedom can move each way before its parts overlap another part or reach the end of what guides them",
        handler: moves::clearance,
    },
    Command {
        id: "cad-moves",
        label: "CAD Moves",
        icon: "check-moves",
        effect: Effect::Read,
        summary: "for degree-of-freedom values: each CAD part's move, or the parameters and joints its bindings change",
        handler: moves::cad_moves,
    },
];

/// The set of commands callers can run.
#[derive(Debug, Clone)]
pub struct Registry {
    commands: &'static [Command],
}

impl Registry {
    /// The commands of this release.
    pub fn standard() -> Self {
        Self { commands: STANDARD }
    }

    /// Every command, in a stable order.
    pub fn commands(&self) -> &[Command] {
        self.commands
    }

    /// The command with this id, if any.
    pub fn get(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.id == id)
    }

    /// Runs a command. `parameters` must be a JSON object, or `null` for none.
    pub fn run(&self, id: &str, parameters: &Value) -> Result<Value, CommandError> {
        let command = self.get(id).ok_or_else(|| {
            CommandError::new(
                ErrorCode::UnknownCommand,
                format!("unknown command `{id}`; run `commands` for the list"),
            )
        })?;
        let empty = Parameters::new();
        let parameters = match parameters {
            Value::Null => &empty,
            Value::Object(map) => map,
            _ => {
                return Err(CommandError::new(
                    ErrorCode::InvalidParameters,
                    "parameters must be a JSON object",
                ));
            }
        };
        let mut result = (command.handler)(parameters)?;
        // A result that rests on an ideal filter says so, whatever the command.
        if let (Some(path), Some(object)) = (
            parameters.get("path").and_then(Value::as_str),
            result.as_object_mut(),
        ) {
            let ideal = ideal::filters(path);
            if !ideal.is_empty() {
                object.insert("ideal_filters".into(), Value::from(ideal));
            }
        }
        Ok(result)
    }
}

/// Rejects any key not in `allowed`, so a typo is never silently ignored.
pub fn check_keys(parameters: &Parameters, allowed: &[&str]) -> Result<(), CommandError> {
    match parameters.keys().find(|k| !allowed.contains(&k.as_str())) {
        None => Ok(()),
        Some(key) if allowed.is_empty() => Err(CommandError::new(
            ErrorCode::InvalidParameters,
            format!("unknown parameter `{key}`; this command takes no parameters"),
        )),
        Some(key) => Err(CommandError::new(
            ErrorCode::InvalidParameters,
            format!(
                "unknown parameter `{key}`; valid parameters: {}",
                allowed.join(", ")
            ),
        )),
    }
}

fn version(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &[])?;
    Ok(json!({
        "application": "optobench",
        "version": env!("CARGO_PKG_VERSION"),
        "file_format": optobench_io::format_tag(),
    }))
}

fn commands(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(parameters, &[])?;
    let list: Vec<Value> = STANDARD
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "label": c.label,
                "icon": c.icon,
                "effect": c.effect.as_str(),
                "summary": c.summary,
            })
        })
        .collect();
    Ok(json!({ "commands": list }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_reports_the_file_format() {
        let result = Registry::standard().run("version", &Value::Null);
        assert_eq!(
            result
                .ok()
                .and_then(|v| v["file_format"].as_str().map(str::to_owned)),
            Some("optobench/1".to_owned())
        );
    }

    #[test]
    fn commands_lists_every_registered_id() {
        let registry = Registry::standard();
        let result = registry.run("commands", &json!({})).unwrap_or_default();
        let listed: Vec<&str> = result["commands"]
            .as_array()
            .map(|a| a.iter().filter_map(|c| c["id"].as_str()).collect())
            .unwrap_or_default();
        let ids: Vec<&str> = registry.commands().iter().map(|c| c.id).collect();
        assert_eq!(listed, ids);
    }

    #[test]
    fn unknown_command_is_an_error() {
        let error = Registry::standard()
            .run("no-such-command", &Value::Null)
            .err();
        assert_eq!(error.map(|e| e.code), Some(ErrorCode::UnknownCommand));
    }

    #[test]
    fn unknown_parameter_is_an_error() {
        let error = Registry::standard()
            .run("version", &json!({ "verbose": true }))
            .err();
        assert_eq!(error.map(|e| e.code), Some(ErrorCode::InvalidParameters));
    }

    #[test]
    fn parameters_must_be_an_object() {
        let error = Registry::standard().run("version", &json!([1, 2])).err();
        assert_eq!(error.map(|e| e.code), Some(ErrorCode::InvalidParameters));
    }

    #[test]
    fn errors_serialize_with_code_and_message() {
        let error = CommandError::new(ErrorCode::Failed, "no detector");
        assert_eq!(
            error.to_json(),
            json!({ "error": { "code": "failed", "message": "no detector" } })
        );
    }

    #[test]
    fn ids_are_unique_lowercase_words_joined_by_hyphens() {
        let registry = Registry::standard();
        let ids: Vec<&str> = registry.commands().iter().map(|c| c.id).collect();
        for (i, id) in ids.iter().enumerate() {
            assert!(!ids[..i].contains(id), "duplicate command id `{id}`");
            assert!(
                id.split('-')
                    .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase())),
                "command id `{id}` is not lowercase words joined by `-`"
            );
        }
    }
}

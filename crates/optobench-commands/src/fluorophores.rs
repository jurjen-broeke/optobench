//! `import-fluorophore`: a fluorescent protein from FPbase, imported from the JSON the user
//! downloaded from its API (`optobench_io::fpbase`), into a design as a `[[fluorophore]]`.

use std::path::Path;

use optobench_io::{dye_tables, fpbase};
use serde_json::{Value, json};

use crate::materials::{data_directory, flag, required, text};
use crate::{CommandError, ErrorCode, Parameters, check_keys};

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::InvalidParameters, message)
}

fn failed(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::Failed, message)
}

fn read_file(path: &str) -> Result<Vec<u8>, CommandError> {
    std::fs::read(path).map_err(|e| failed(format!("{path}: {e}")))
}

/// The parameters of a fluorophore from tables only.
const TABLE_KEYS: &[&str] = &[
    "emission",
    "excitation_column",
    "emission_column",
    "quantum_yield",
    "extinction_coefficient",
    "lifetime_ns",
    "source",
];

/// `import-fluorophore` from tables.
fn from_tables(
    parameters: &Parameters,
    spectra_path: &str,
    spectra: &[u8],
) -> Result<Value, CommandError> {
    let tables: Vec<&str> = [
        "spectra",
        "name",
        "id",
        "append_to",
        "accept_licence",
        "data_directory",
    ]
    .iter()
    .chain(TABLE_KEYS)
    .copied()
    .collect();
    check_keys(parameters, &tables)?;
    let id = required(parameters, "id")?;
    let source = required(parameters, "source")?;
    if source.trim().is_empty() {
        return Err(invalid(
            "`source` says where the spectra and numbers come from",
        ));
    }
    let number = |key: &str| -> Result<Option<f64>, CommandError> {
        parameters
            .get(key)
            .map(|v| {
                v.as_f64()
                    .filter(|x| *x > 0.0 && x.is_finite())
                    .ok_or_else(|| invalid(format!("`{key}` is a number above 0")))
            })
            .transpose()
    };
    let quantum_yield = number("quantum_yield")?
        .filter(|q| *q <= 1.0)
        .ok_or_else(|| {
            invalid("`quantum_yield` (above 0, at most 1) is needed: a table has none")
        })?;
    let name = text(parameters, "name")?;
    let emission_path = text(parameters, "emission")?;
    let emission = emission_path.map(read_file).transpose()?;
    let (excitation_column, emission_column) = (
        text(parameters, "excitation_column")?,
        text(parameters, "emission_column")?,
    );
    let read = |bytes: &[u8], path: &str, wanted, column| {
        dye_tables::read(&String::from_utf8_lossy(bytes), wanted, column, name)
            .map_err(|e| failed(format!("{path}: {e}")))
    };
    let excitation_spectrum = read(
        spectra,
        spectra_path,
        dye_tables::Wanted::Excitation,
        excitation_column,
    )?;
    let emission_spectrum = read(
        emission.as_deref().unwrap_or(spectra),
        emission_path.unwrap_or(spectra_path),
        dye_tables::Wanted::Emission,
        emission_column,
    )?;
    // A plain table has one spectrum: the same one is not both.
    if emission.is_none() && excitation_spectrum.1 == emission_spectrum.1 {
        return Err(invalid(format!(
            "{spectra_path} holds one spectrum (`{}`): give the emission's file as `emission`",
            excitation_spectrum.1
        )));
    }
    let dye = dye_tables::Dye {
        excitation: Some(excitation_spectrum),
        emission: Some(emission_spectrum),
    };
    let extinction = number("extinction_coefficient")?;
    let entry = dye.entry(&dye_tables::Given {
        id,
        source,
        quantum_yield,
        extinction,
        lifetime: number("lifetime_ns")?,
    });
    let described = |s: &Option<(Vec<(f64, f64)>, String)>| {
        s.as_ref().map_or(Value::Null, |(points, column)| {
            json!({
                "column": column,
                "points": points.len(),
                "range_um": [points.first().map(|p| p.0), points.last().map(|p| p.0)],
                "peak_um": points.iter().copied().fold((0.0, 0.0), |a, p| if p.1 > a.1 { p } else { a }).0,
            })
        })
    };
    let summary = json!({
        "id": id,
        "source": source,
        "quantum_yield": quantum_yield,
        "extinction_coefficient": extinction,
        "excitation": described(&dye.excitation),
        "emission": described(&dye.emission),
        "missing": if extinction.is_none() { vec!["extinction coefficient"] } else { Vec::new() },
    });
    if !flag(parameters, "accept_licence")? {
        return Ok(json!({
            "stored": false,
            "notice": [
                "The spectra are under their source's own terms, which optobench does not know. For FPbase's:",
                fpbase::NOTICE[0],
                fpbase::NOTICE[1],
                fpbase::NOTICE[4],
            ],
            "fluorophore": summary,
            "entry": entry,
            "next": "Read the source's terms. To import, run again with \"accept_licence\": true (and \"append_to\" a design to add the entry to it).",
        }));
    }
    // The files unchanged, with where they came from.
    let root = data_directory(parameters)?;
    let sha256 = optobench_io::sha256_hex(spectra);
    let directory = root
        .join("optobench")
        .join("sources")
        .join("fluorophores")
        .join(&sha256[..16]);
    std::fs::create_dir_all(&directory)
        .map_err(|e| failed(format!("{}: {e}", directory.display())))?;
    let mut files = Vec::new();
    for (path, bytes) in
        core::iter::once((spectra_path, spectra)).chain(emission_path.zip(emission.as_deref()))
    {
        let file = Path::new(path)
            .file_name()
            .ok_or_else(|| failed(format!("{path}: no file name")))?;
        let to = directory.join(file);
        std::fs::write(&to, bytes).map_err(|e| failed(format!("{}: {e}", to.display())))?;
        files.push(
            json!({ "file": file.to_string_lossy(), "sha256": optobench_io::sha256_hex(bytes) }),
        );
    }
    let record = json!({ "source": source, "files": files, "fluorophore": summary });
    let to = directory.join("provenance.json");
    std::fs::write(&to, format!("{record:#}\n"))
        .map_err(|e| failed(format!("{}: {e}", to.display())))?;
    let appended = match text(parameters, "append_to")? {
        None => None,
        Some(design) => {
            append(design, id, &entry)?;
            Some(design)
        }
    };
    Ok(json!({
        "stored": true,
        "provenance": record,
        "fluorophore": summary,
        "entry": entry,
        "appended_to": appended,
    }))
}

/// Adds a `[[fluorophore]]` entry to a design, before its `[resolved]` section.
fn append(design: &str, id: &str, entry: &str) -> Result<(), CommandError> {
    let original = std::fs::read_to_string(design).map_err(|e| failed(format!("{design}: {e}")))?;
    let root_table: toml::Table = original
        .parse()
        .map_err(|e| failed(format!("{design}: not valid TOML: {e}")))?;
    let taken = root_table
        .get("fluorophore")
        .and_then(|v| v.as_array())
        .is_some_and(|list| {
            list.iter()
                .any(|f| f.get("id").and_then(|i| i.as_str()) == Some(id))
        });
    if taken {
        return Err(invalid(format!(
            "{design} already has a fluorophore `{id}`; pass another `id`"
        )));
    }
    let (body, resolved) =
        optobench_io::resolved::split(&original).map_err(|e| failed(format!("{design}: {e}")))?;
    let mut text = body.trim_end().to_owned();
    text.push_str("\n\n");
    text.push_str(entry);
    if let Some(resolved) = resolved {
        text.push('\n');
        text.push_str(resolved);
    }
    std::fs::write(design, text).map_err(|e| failed(format!("{design}: {e}")))
}

/// `import-fluorophore`: parameters `spectra` (the file saved from
/// `https://www.fpbase.org/api/proteins/spectra/?name__iexact=<name>&format=json`), and
/// optionally `protein` (the file from `/api/proteins/?name__iexact=<name>&format=json`,
/// for the lifetime and the primary reference), `name` (which protein, when a file holds
/// several), `state` (default `default`), `id` (the fluorophore's id in the design;
/// default the protein's slug), `append_to` (a layout or sidecar to add the entry to),
/// `two_photon` (a two-photon excitation spectrum the user exported from FPbase's website,
/// which its API does not give: a table with a header, or JSON pairs) with
/// `two_photon_column` (default the column named like `2P`), `two_photon_values`
/// (`relative`, default; `gm`; `action-gm`) and, for a relative spectrum,
/// `two_photon_peak_gm` (published, at `two_photon_peak_wavelength_nm` if given, else at
/// the spectrum's greatest value), `two_photon_peak_action` and `two_photon_peak_source`;
/// `accept_licence` and `data_directory`. Without `accept_licence: true` nothing is stored
/// or written: the result shows FPbase's terms, the protein's reference and the entry.
///
/// `spectra` may instead be a table (`optobench_io::dye_tables`): the CSV FPbase's website
/// exports, or delimited text. Then `id`, `source` (where the spectra and numbers come from)
/// and `quantum_yield` are required; optionally `emission` (a file, when the emission is in
/// another than the excitation), `name` (the dye, among a table's several),
/// `excitation_column`, `emission_column`, `extinction_coefficient` (at the peak; without it
/// the excitation is written as a comment) and `lifetime_ns`, with `append_to`,
/// `accept_licence` (the source's own terms) and `data_directory`.
pub(crate) fn import_fluorophore(parameters: &Parameters) -> Result<Value, CommandError> {
    check_keys(
        parameters,
        &[
            "spectra",
            "protein",
            "name",
            "state",
            "id",
            "append_to",
            "two_photon",
            "two_photon_column",
            "two_photon_values",
            "two_photon_peak_gm",
            "two_photon_peak_wavelength_nm",
            "two_photon_peak_action",
            "two_photon_peak_source",
            "accept_licence",
            "data_directory",
        ]
        .iter()
        .chain(TABLE_KEYS)
        .copied()
        .collect::<Vec<_>>(),
    )?;
    let spectra_path = required(parameters, "spectra")?;
    let spectra = read_file(spectra_path)?;
    // A table rather than the API's JSON.
    let start = spectra
        .iter()
        .find(|b| !b.is_ascii_whitespace() && !matches!(b, 0xef | 0xbb | 0xbf));
    let rows = String::from_utf8_lossy(&spectra)
        .lines()
        .filter(|l| l.trim().starts_with(|c: char| c.is_ascii_digit()))
        .count();
    if !matches!(start, Some(b'[' | b'{')) && rows >= 2 {
        return from_tables(parameters, spectra_path, &spectra);
    }
    if let Some(key) = TABLE_KEYS.iter().find(|k| parameters.contains_key(**k)) {
        return Err(invalid(format!(
            "`{key}` goes with a table of spectra; FPbase's JSON has its own values"
        )));
    }
    let protein_path = text(parameters, "protein")?;
    let protein_bytes = protein_path.map(read_file).transpose()?;
    let state = text(parameters, "state")?.unwrap_or("default");
    let mut protein = fpbase::read(
        &spectra,
        protein_bytes.as_deref(),
        text(parameters, "name")?,
        state,
    )
    .map_err(|e| failed(format!("{spectra_path}: {e}")))?;
    let two_photon_path = text(parameters, "two_photon")?;
    let two_photon_bytes = two_photon_path.map(read_file).transpose()?;
    if let (Some(path), Some(bytes)) = (two_photon_path, &two_photon_bytes) {
        let (rows, column) = fpbase::read_two_photon(
            bytes,
            text(parameters, "two_photon_column")?,
            Some(protein.name.as_str()),
        )
        .map_err(|e| failed(format!("{path}: {e}")))?;
        let values = match text(parameters, "two_photon_values")? {
            None | Some("relative") => fpbase::TwoPhotonValues::Relative,
            Some("gm") => fpbase::TwoPhotonValues::Absorption,
            Some("action-gm") => fpbase::TwoPhotonValues::Action,
            Some(other) => {
                return Err(invalid(format!(
                    "`two_photon_values` `{other}` is not known; use \"relative\", \"gm\" or \"action-gm\""
                )));
            }
        };
        let peak = match parameters.get("two_photon_peak_gm") {
            None => None,
            Some(v) => Some(fpbase::Peak {
                value: v
                    .as_f64()
                    .ok_or_else(|| invalid("`two_photon_peak_gm` must be a number"))?,
                wavelength: match parameters.get("two_photon_peak_wavelength_nm") {
                    None => None,
                    Some(w) => Some(
                        w.as_f64().filter(|w| *w > 0.0).ok_or_else(|| {
                            invalid("`two_photon_peak_wavelength_nm` must be a positive number")
                        })? / 1000.0,
                    ),
                },
                source: text(parameters, "two_photon_peak_source")?
                    .ok_or_else(|| {
                        invalid("say where the peak comes from (`two_photon_peak_source`)")
                    })?
                    .to_owned(),
            }),
        };
        let file = std::path::Path::new(path)
            .file_name()
            .map_or(path.to_owned(), |f| f.to_string_lossy().into_owned());
        let file = format!("{file}, column {column}");
        protein.two_photon = Some(
            fpbase::TwoPhoton::new(
                rows,
                values,
                peak,
                flag(parameters, "two_photon_peak_action")?,
                &file,
                &optobench_io::sha256_hex(bytes),
            )
            .map_err(invalid)?,
        );
    } else if [
        "two_photon_column",
        "two_photon_values",
        "two_photon_peak_gm",
        "two_photon_peak_wavelength_nm",
        "two_photon_peak_action",
        "two_photon_peak_source",
    ]
    .iter()
    .any(|k| parameters.contains_key(*k))
    {
        return Err(invalid(
            "the two-photon parameters need the `two_photon` file",
        ));
    }
    let id = match text(parameters, "id")? {
        Some(id) => id.to_owned(),
        None if !protein.slug.is_empty() => protein.slug.clone(),
        None => protein.name.to_lowercase().replace(' ', "-"),
    };
    let sha256 = optobench_io::sha256_hex(&spectra);
    let entry = protein.entry(&id, &sha256);
    let mut missing = Vec::new();
    for (what, absent) in [
        ("quantum yield", protein.quantum_yield.is_none()),
        ("extinction coefficient", protein.extinction.is_none()),
        ("excitation spectrum", protein.excitation.is_none()),
        ("emission spectrum", protein.emission.is_none()),
        (
            "lifetime (give the `protein` file)",
            protein.lifetime.is_none(),
        ),
        (
            "primary reference (give the `protein` file)",
            protein.doi.is_none(),
        ),
    ] {
        if absent {
            missing.push(what);
        }
    }
    let summary = json!({
        "protein": protein.name,
        "slug": protein.slug,
        "state": protein.state,
        "doi": protein.doi,
        "quantum_yield": protein.quantum_yield,
        "extinction_coefficient": protein.extinction,
        "lifetime_ns": protein.lifetime,
        "two_photon_spectrum": protein.two_photon.as_ref().map(|t| json!({
            "file": t.file,
            "rows": t.spectrum.len(),
            "range_um": [t.spectrum.first().map(|r| r.0), t.spectrum.last().map(|r| r.0)],
            "values": match t.values {
                fpbase::TwoPhotonValues::Relative => "relative",
                fpbase::TwoPhotonValues::Absorption => "gm",
                fpbase::TwoPhotonValues::Action => "action-gm",
            },
            "greatest": t.spectrum.iter().cloned().fold((0.0, 0.0), |a, r| if r.1 > a.1 { r } else { a }),
            "peak_gm": t.peak.as_ref().map(|p| p.value),
            "peak_wavelength_um": t.peak.as_ref().and_then(|p| p.wavelength),
            "action": t.action,
            "peak_source": t.peak.as_ref().map(|p| p.source.clone()),
        })),
        "missing": missing,
        "two_photon_note": "FPbase's API gives no two-photon data: export the protein's two-photon excitation spectrum from the website and pass it as `two_photon`; a relative spectrum needs `two_photon_peak_gm` with `two_photon_peak_source`. Emission after two-photon excitation follows the one-photon emission spectrum.",
    });
    if !flag(parameters, "accept_licence")? {
        return Ok(json!({
            "stored": false,
            "notice": fpbase::NOTICE,
            "fluorophore": summary,
            "entry": entry,
            "next": "Read FPbase's terms and the protein's reference. To import, run again with \"accept_licence\": true \
                     (and \"append_to\" a design to add the entry to it).",
        }));
    }
    let root = data_directory(parameters)?;
    let record = fpbase::import(
        &root,
        &protein,
        (Path::new(spectra_path), &spectra),
        protein_path
            .zip(protein_bytes.as_deref())
            .map(|(p, b)| (Path::new(p), b)),
        two_photon_path
            .zip(two_photon_bytes.as_deref())
            .map(|(p, b)| (Path::new(p), b)),
    )
    .map_err(failed)?;
    let mut appended = None;
    if let Some(design) = text(parameters, "append_to")? {
        if protein.quantum_yield.is_none() {
            return Err(invalid(format!(
                "`{}` has no quantum yield on FPbase for state `{state}`; add the entry by hand with one",
                protein.name
            )));
        }
        append(design, &id, &entry)?;
        appended = Some(design.to_owned());
    }
    Ok(json!({
        "stored": true,
        "provenance": record,
        "fluorophore": summary,
        "entry": entry,
        "appended_to": appended,
    }))
}

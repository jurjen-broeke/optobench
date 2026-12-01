//! Measured R/T curves in the user's parts library: import of vendor tables (CSV as a
//! spreadsheet exports it) and lookup by name (docs/design.md, "Parts library").
//!
//! ```text
//! <data directory>/optobench/library/curves/<name>.csv    wavelength_um,reflectance,transmittance
//!                                                         (other kinds: wavelength_um,value)
//! <data directory>/optobench/library/curves/<name>.json   where it came from and how it was read
//! ```
//!
//! Tables are delimited text (CSV, tab- or space-separated) or spreadsheets (`.xlsx`, as
//! vendors publish them; see `xlsx`). Columns and units come from a header row when one
//! names the wavelength. A curve is used as `coating = { curve = "<name>" }` in part,
//! layout and sidecar files.
//! Imports are marked `redistribute = false` unless the user says otherwise: vendor data
//! stays on the user's machine.
//!
//! A table is of one [`Kind`]: a filter's R and T (the default), a detector's quantum
//! efficiency, a source's spectrum or an actuator's action spectrum. Only a filter's can
//! be a coating. The record says what the table is worth: its floor, the angle, cone and
//! polarisation it is for, and whether it is a design or measured, where the file says.

use std::fs;
use std::path::{Path, PathBuf};

use optobench_materials::Spectrum;
use optobench_trace::coating::{AngleShift, CoatingCurve};
use serde_json::{Value, json};

use crate::sha256::sha256_hex;
use crate::store::check_name;

/// `<root>/optobench/library/curves`.
pub fn curves_directory(root: &Path) -> PathBuf {
    root.join("optobench").join("library").join("curves")
}

/// What a table is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Reflectance and transmittance of a filter, beamsplitter or coating.
    #[default]
    Filter,
    /// A detector's quantum efficiency, from 0 to 1.
    Detector,
    /// A light source's spectrum, relative.
    Source,
    /// An actuator's action spectrum (an opsin's), relative.
    Actuator,
}

impl Kind {
    /// From its name in the import parameters and the record.
    pub fn parse(name: &str) -> Option<Self> {
        [Kind::Filter, Kind::Detector, Kind::Source, Kind::Actuator]
            .into_iter()
            .find(|k| k.name() == name)
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Filter => "filter",
            Kind::Detector => "detector",
            Kind::Source => "source",
            Kind::Actuator => "actuator",
        }
    }

    /// Whether its values are relative: any scale, not fractions.
    fn relative(self) -> bool {
        matches!(self, Kind::Source | Kind::Actuator)
    }
}

/// The light a curve is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurvePolarization {
    /// The average of s and p.
    Average,
    /// s-polarised.
    S,
    /// p-polarised.
    P,
}

impl CurvePolarization {
    /// From its name.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "average" | "a" | "avg" | "unpolarized" | "unpolarised" | "random" => {
                Some(CurvePolarization::Average)
            }
            "s" => Some(CurvePolarization::S),
            "p" => Some(CurvePolarization::P),
            _ => None,
        }
    }

    /// Its name in the record.
    pub fn name(self) -> &'static str {
        match self {
            CurvePolarization::Average => "average",
            CurvePolarization::S => "s",
            CurvePolarization::P => "p",
        }
    }
}

/// What a column of the table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// Wavelength.
    Wavelength,
    /// Transmittance.
    Transmittance,
    /// Reflectance.
    Reflectance,
    /// Anything else, ignored.
    Skip,
}

impl Column {
    /// From its name in the import parameters.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "wavelength" => Column::Wavelength,
            "transmittance" => Column::Transmittance,
            "reflectance" => Column::Reflectance,
            "skip" => Column::Skip,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Column::Wavelength => "wavelength",
            Column::Transmittance => "transmittance",
            Column::Reflectance => "reflectance",
            Column::Skip => "skip",
        }
    }
}

/// How to read a table. Left as `None`, the columns and units come from a header row
/// such as `Wavelength (nm) | Optical Density | % Transmission`, as vendors write them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    /// The columns, in order (more columns in the file are ignored); `None`: from the
    /// header, else wavelength then transmittance.
    pub columns: Option<Vec<Column>>,
    /// Whether wavelengths are in nm (else µm); `None`: from the header, else nm.
    pub nanometres: Option<bool>,
    /// Whether R and T are percentages; `None`: from the header (`%`), else from the
    /// values (any above 1.5).
    pub percent: Option<bool>,
    /// Without a reflectance column, R = 0 (for absorbing filters) instead of R = 1 − T.
    pub reflectance_zero: bool,
    /// The sheet of a spreadsheet; `None`: the first.
    pub sheet: Option<String>,
    /// What the table is.
    pub kind: Kind,
    /// The polarisation it is for; `None`: from the file, when it says.
    pub polarization: Option<CurvePolarization>,
    /// The angle of incidence it is for (degrees); `None`: from the file, when it says.
    pub angle_of_incidence: Option<f64>,
    /// The coating's effective index, with which the curve moves with the angle of
    /// incidence (`AngleShift`), and where that value comes from.
    pub effective_index: Option<(f64, String)>,
}

/// A table as read, with what had to be adjusted.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// (wavelength µm, R, T), increasing in wavelength. Kinds other than a filter have
    /// their value in T, and R = 0.
    pub points: Vec<(f64, f64, f64)>,
    /// The columns as used.
    pub columns: Vec<Column>,
    /// Whether wavelengths were read as nm.
    pub nanometres: bool,
    /// Whether R and T were read as percentages.
    pub percent: bool,
    /// The header row the columns came from, if they did.
    pub header: Option<Vec<String>>,
    /// The spreadsheet's sheet, for spreadsheets.
    pub sheet: Option<String>,
    /// Other text in the table (a vendor's description and disclaimer), up to 20 cells.
    pub notes: Vec<String>,
    /// Lines that were not data (headers, notes).
    pub skipped_lines: usize,
    /// Values outside 0..1 (measurement noise), clipped into it.
    pub clipped_values: usize,
    /// Rows whose R + T exceeded 1, where R was lowered to 1 − T.
    pub lowered_reflectance: usize,
    /// Rows dropped because their wavelength repeated an earlier one.
    pub repeated_wavelengths: usize,
    /// The angle of incidence the curve was measured or designed for (degrees), when the
    /// file says (`AOI: 45`).
    pub angle_of_incidence: Option<f64>,
    /// The half-angle of the cone of light it is for (degrees), when the file says
    /// (`CHA: 0`).
    pub cone_half_angle: Option<f64>,
    /// The polarisation it is for, when the file says (`Polarization: A`).
    pub polarization: Option<CurvePolarization>,
    /// Whether the file calls it a design (`Theoretical Spectrum`).
    pub design: bool,
}

/// The number a note gives after `label` (`AOI: 45`).
fn note_number(notes: &[String], labels: &[&str]) -> Option<f64> {
    notes.iter().find_map(|n| {
        let lower = n.to_lowercase();
        labels.iter().find_map(|label| {
            let rest = if label.contains(' ') {
                lower.split(label).nth(1)?
            } else {
                lower.strip_prefix(label)?
            };
            let digits: String = rest
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            digits.parse::<f64>().ok()
        })
    })
}

/// The cells of one line of delimited text: split on commas, semicolons or tabs (outside
/// double quotes), else on spaces.
pub(crate) fn cells(line: &str) -> Vec<String> {
    if !line.contains([',', ';', '\t']) {
        return line.split_whitespace().map(str::to_owned).collect();
    }
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' | ';' | '\t' if !quoted => out.push(core::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_owned());
    out
}

/// Columns and units from a header row naming a wavelength.
fn header_columns(row: &[String], kind: Kind) -> Option<(Vec<Column>, Option<bool>, Option<bool>)> {
    let lower: Vec<String> = row.iter().map(|c| c.to_lowercase()).collect();
    let wavelength = lower.iter().position(|c| c.contains("wavelength"))?;
    // A kind other than a filter: its value is the first column after the wavelength's.
    let value = (kind != Kind::Filter)
        .then(|| (wavelength + 1..lower.len()).find(|&i| !lower[i].is_empty()))
        .flatten();
    let columns: Vec<Column> = lower
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == wavelength {
                Column::Wavelength
            } else if kind != Kind::Filter {
                if Some(i) == value {
                    Column::Transmittance
                } else {
                    Column::Skip
                }
            } else if c.contains("transmi") {
                Column::Transmittance
            } else if c.contains("reflect") {
                Column::Reflectance
            } else {
                Column::Skip
            }
        })
        .collect();
    if !columns
        .iter()
        .any(|c| matches!(c, Column::Transmittance | Column::Reflectance))
    {
        return None;
    }
    let w = &lower[wavelength];
    let nanometres = if w.contains("nm") {
        Some(true)
    } else if w.contains("µm") || w.contains("um)") || w.contains("micron") {
        Some(false)
    } else {
        None
    };
    let value_headers: Vec<&String> = columns
        .iter()
        .zip(&lower)
        .filter(|(c, _)| matches!(c, Column::Transmittance | Column::Reflectance))
        .map(|(_, text)| text)
        .collect();
    let percent = if value_headers.iter().any(|t| t.contains('%')) {
        Some(true)
    } else if value_headers
        .iter()
        .any(|t| t.contains("0 to 1") || t.contains("fraction"))
    {
        Some(false)
    } else {
        None
    };
    Some((columns, nanometres, percent))
}

/// Reads a table of wavelength against R and/or T from delimited text.
pub fn read_table(text: &str, options: &Options) -> Result<Table, String> {
    // Some vendors describe the columns as `Wavelength (nm) <tab> Transmission (0 to 1)`.
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_owned()).collect();
    let rows: Vec<Vec<String>> = lines
        .iter()
        .map(|line| cells(&line.replace("<tab>", "\t")))
        .collect();
    read_lines(&rows, Some(&lines), options)
}

/// Reads a table from a file's contents: a spreadsheet (`.xlsx`, a ZIP archive) or
/// delimited text.
pub fn read_file(bytes: &[u8], options: &Options) -> Result<Table, String> {
    if bytes.starts_with(b"PK\x03\x04") {
        let (sheet, rows) = crate::xlsx::read_sheet(bytes, options.sheet.as_deref())?;
        let mut table = read_rows(&rows, options)?;
        table.sheet = Some(sheet);
        Ok(table)
    } else {
        read_table(&String::from_utf8_lossy(bytes), options)
    }
}

/// Reads a table from rows of cells.
pub fn read_rows(rows: &[Vec<String>], options: &Options) -> Result<Table, String> {
    read_lines(rows, None, options)
}

/// Reads a table from rows of cells, with the text lines they came from (for notes).
fn read_lines(
    rows: &[Vec<String>],
    lines: Option<&[String]>,
    options: &Options,
) -> Result<Table, String> {
    let found_header = if options.columns.is_none() {
        rows.iter()
            .take(100)
            .enumerate()
            .filter_map(|(i, r)| header_columns(r, options.kind).map(|h| (i, h)))
            // A title may say "wavelength" too: a header has numbers in its columns below it.
            .find(|(i, (columns, _, _))| {
                let numbers = |row: &&Vec<String>| {
                    columns
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| **c != Column::Skip)
                        .all(|(k, _)| row.get(k).is_some_and(|c| c.trim().parse::<f64>().is_ok()))
                };
                rows[i + 1..].iter().filter(numbers).take(2).count() == 2
            })
    } else {
        None
    };
    let columns = match (&options.columns, &found_header) {
        (Some(c), _) => c.clone(),
        (None, Some((_, (c, _, _)))) => c.clone(),
        (None, None) => vec![Column::Wavelength, Column::Transmittance],
    };
    let header_row = found_header.as_ref().map(|(i, _)| *i);
    let nanometres = options
        .nanometres
        .or(found_header.as_ref().and_then(|(_, (_, n, _))| *n))
        .unwrap_or(true);
    let index = |column: Column| columns.iter().position(|c| *c == column);
    let wavelength = index(Column::Wavelength).ok_or("the columns need a `wavelength`")?;
    let transmittance = index(Column::Transmittance);
    let reflectance = index(Column::Reflectance);
    if transmittance.is_none() && reflectance.is_none() {
        return Err("the columns need a `transmittance` or a `reflectance`".into());
    }
    let parse = |c: &str| c.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let mut data: Vec<(f64, Option<f64>, Option<f64>)> = Vec::new();
    let mut skipped_lines = 0;
    let mut notes: Vec<String> = Vec::new();
    for (row, cells) in rows.iter().enumerate() {
        let number = |i: Option<usize>| -> Option<Option<f64>> {
            match i {
                None => Some(None),
                Some(i) => cells.get(i).and_then(|c| parse(c)).map(Some),
            }
        };
        let is_data = match (
            number(Some(wavelength)),
            number(transmittance),
            number(reflectance),
        ) {
            (Some(Some(w)), Some(t), Some(r)) if w > 0.0 => {
                data.push((w, t, r));
                true
            }
            _ => {
                skipped_lines += 1;
                false
            }
        };
        if Some(row) == header_row {
            continue;
        }
        // A line that is not data is one note; on a data line, each text cell is one.
        let texts: Vec<String> = if is_data {
            cells
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty() && parse(c).is_none())
                .map(str::to_owned)
                .collect()
        } else if let Some(line) = lines.and_then(|l| l.get(row)) {
            // One cell (perhaps quoted): its text; several: the line as written.
            let filled: Vec<&String> = cells.iter().filter(|c| !c.trim().is_empty()).collect();
            match filled[..] {
                [] => Vec::new(),
                [one] => vec![one.trim().to_owned()],
                _ => vec![line.clone()],
            }
        } else {
            let line = cells
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            vec![line].into_iter().filter(|l| !l.is_empty()).collect()
        };
        for text in texts {
            if notes.len() < 20 && !notes.contains(&text) {
                notes.push(text);
            }
        }
    }
    if data.len() < 2 {
        return Err("fewer than two rows of numbers in the columns given".into());
    }
    let percent = options
        .percent
        .or(found_header.as_ref().and_then(|(_, (_, _, p))| *p))
        .unwrap_or_else(|| {
            data.iter()
                .flat_map(|&(_, t, r)| [t, r])
                .flatten()
                .any(|v| v > 1.5)
        });
    // Dividing keeps round numbers round (700 nm is 0.7 µm, 70 % is 0.7).
    let percent = percent && !options.kind.relative();
    let scale = if percent { 100.0 } else { 1.0 };
    let unit = if nanometres { 1000.0 } else { 1.0 };
    let mut clipped_values = 0;
    let most = if options.kind.relative() {
        f64::INFINITY
    } else {
        1.0
    };
    let mut clip = |v: f64| {
        if !(0.0..=most).contains(&v) {
            clipped_values += 1;
        }
        v.clamp(0.0, most)
    };
    let mut points: Vec<(f64, f64, f64)> = data
        .into_iter()
        .map(|(w, t, r)| {
            let t = t.map(|t| clip(t / scale));
            let r = r.map(|r| clip(r / scale));
            let (r, t) = match (r, t) {
                (_, Some(t)) if options.kind != Kind::Filter => (0.0, t),
                (Some(r), Some(t)) => (r, t),
                (None, Some(t)) if options.reflectance_zero => (0.0, t),
                (None, Some(t)) => (1.0 - t, t),
                (Some(r), None) => (r, 1.0 - r),
                (None, None) => (0.0, 0.0),
            };
            (w / unit, r, t)
        })
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let before = points.len();
    points.dedup_by(|b, a| (a.0 - b.0).abs() <= 1e-12 * a.0);
    let repeated_wavelengths = before - points.len();
    let mut lowered_reflectance = 0;
    for p in &mut points {
        if options.kind == Kind::Filter && p.1 + p.2 > 1.0 {
            p.1 = 1.0 - p.2;
            lowered_reflectance += 1;
        }
    }
    // What the curve is for, when the notes say (`AOI: 45`, `CHA: 0`, `Polarization: A`).
    let angle_of_incidence = note_number(&notes, &["aoi", "angle of incidence"]);
    let cone_half_angle = note_number(&notes, &["cha", "cone half angle"]);
    let polarization = notes.iter().find_map(|n| {
        let lower = n.to_lowercase();
        let rest = lower
            .strip_prefix("polarization")
            .or_else(|| lower.strip_prefix("polarisation"))?;
        CurvePolarization::parse(rest.trim_matches(|c: char| !c.is_alphanumeric()))
    });
    let design = notes
        .iter()
        .any(|n| n.to_lowercase().starts_with("theoretical"));
    Ok(Table {
        points,
        angle_of_incidence,
        cone_half_angle,
        polarization,
        design,
        header: header_row.map(|i| rows[i].clone()),
        columns,
        nanometres,
        percent,
        sheet: None,
        notes,
        skipped_lines,
        clipped_values,
        lowered_reflectance,
        repeated_wavelengths,
    })
}

/// A curve name from a file name: lower case, other characters as `-`.
pub fn name_from_file(file: &str) -> String {
    let stem = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name: String = stem
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_owned()
}

/// Imports a file into the library under `root`: a table (delimited text or a
/// spreadsheet) as one curve, or a ZIP archive of tables (a vendor's filter set) as one
/// curve per table. Each curve is stored as `<name>.csv` with what was read as
/// `<name>.json`. `name` names a single table's curve, or prefixes an archive's curves
/// (`<name>-<file>`); without it, curves are named after their files. A different file
/// under a name already taken needs `replace`. `source` says where it came from.
pub fn import(
    root: &Path,
    path: &Path,
    name: Option<&str>,
    options: &Options,
    source: &str,
    redistribute: bool,
    replace: bool,
) -> Result<Vec<Value>, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let archive = if bytes.starts_with(b"PK\x03\x04") {
        let archive =
            crate::zip::Archive::new(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let spreadsheet = archive.names().any(|n| n == "xl/workbook.xml");
        (!spreadsheet).then_some(archive)
    } else {
        None
    };
    let original = path.to_string_lossy().into_owned();
    let Some(archive) = archive else {
        let name = match name {
            Some(n) => n.to_owned(),
            None => name_from_file(&original),
        };
        return import_bytes(
            root,
            &bytes,
            &original,
            &name,
            options,
            source,
            redistribute,
            replace,
            None,
        )
        .map(|r| vec![r]);
    };
    let set = name_from_file(&original);
    let members: Vec<String> = archive
        .names()
        .filter(|n| {
            let lower = n.to_lowercase();
            !n.ends_with('/')
                && !n.starts_with("__MACOSX")
                && !Path::new(n)
                    .file_name()
                    .is_some_and(|f| f.to_string_lossy().starts_with('.'))
                && [".txt", ".csv", ".tsv", ".dat", ".xlsx"]
                    .iter()
                    .any(|x| lower.ends_with(x))
        })
        .map(str::to_owned)
        .collect();
    if members.is_empty() {
        return Err(format!("{}: the archive holds no tables", path.display()));
    }
    members
        .iter()
        .map(|member| {
            let contents = archive
                .read(member)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let file = name_from_file(member);
            let curve = match name {
                Some(prefix) => format!("{prefix}-{file}"),
                None => file,
            };
            import_bytes(
                root,
                &contents,
                &format!("{original}!{member}"),
                &curve,
                options,
                source,
                redistribute,
                replace,
                Some(&set),
            )
        })
        .collect()
}

/// Imports one table's bytes as curve `name`.
#[allow(clippy::too_many_arguments)]
fn import_bytes(
    root: &Path,
    bytes: &[u8],
    original: &str,
    name: &str,
    options: &Options,
    source: &str,
    redistribute: bool,
    replace: bool,
    set: Option<&str>,
) -> Result<Value, String> {
    check_name(name).map_err(|e| format!("{original}: {e}"))?;
    let path = Path::new(original);
    let table = read_file(bytes, options).map_err(|e| format!("{}: {e}", path.display()))?;
    let kind = options.kind;
    let angle_of_incidence = options.angle_of_incidence.or(table.angle_of_incidence);
    let polarization = options.polarization.or(table.polarization);
    let mut floor = None;
    if kind == Kind::Filter {
        let curve = CoatingCurve::new(table.points.clone())
            .map_err(|e| format!("{}: {e:?}", path.display()))?;
        floor = curve.floor();
        if let Some((effective_index, _)) = &options.effective_index {
            let angle = angle_of_incidence.ok_or_else(|| {
                format!(
                    "{}: an effective index needs the angle of incidence the curve is for",
                    path.display()
                )
            })?;
            curve
                .with_angle_shift(AngleShift {
                    angle: angle.to_radians(),
                    effective_index: *effective_index,
                })
                .map_err(|_| {
                    format!(
                        "{}: the angle is from 0 to 90° and the effective index above 1",
                        path.display()
                    )
                })?;
        }
    } else {
        if options.effective_index.is_some() {
            return Err(format!(
                "{}: an effective index belongs to a filter",
                path.display()
            ));
        }
        if table.points.iter().all(|p| p.2 <= 0.0) {
            return Err(format!("{}: every value is zero", path.display()));
        }
    }
    // A table that says it is something else than it was imported as.
    let mut warnings: Vec<String> = Vec::new();
    if kind == Kind::Filter {
        let said = table
            .notes
            .iter()
            .map(String::as_str)
            .chain(table.header.iter().flatten().map(String::as_str))
            .chain(path.file_name().and_then(|n| n.to_str()))
            .find_map(|text| {
                let lower = text.to_lowercase();
                [
                    "camera",
                    "detector",
                    "quantum efficiency",
                    "photomultiplier",
                ]
                .into_iter()
                .find(|word| lower.contains(word))
            });
        if let Some(word) = said {
            warnings.push(format!(
                "the file mentions \"{word}\" but was imported as a filter (R = 1 − T); for a detector's quantum efficiency import it with kind = \"detector\""
            ));
        }
    }
    // Several columns of values, and none named: the first is taken, and said so.
    if let (true, true, Some(header)) = (
        kind != Kind::Filter,
        options.columns.is_none(),
        &table.header,
    ) {
        let taken = table
            .columns
            .iter()
            .position(|c| *c == Column::Transmittance)
            .and_then(|k| header.get(k));
        let others: Vec<&str> = header
            .iter()
            .filter(|h| {
                !h.trim().is_empty()
                    && Some(*h) != taken
                    && !h.to_lowercase().contains("wavelength")
            })
            .map(String::as_str)
            .collect();
        if let (Some(taken), false) = (taken, others.is_empty()) {
            warnings.push(format!(
                "the file has several columns of values; `{taken}` was taken, not `{}`: choose with `columns`",
                others.join("`, `")
            ));
        }
    }
    let directory = curves_directory(root);
    let csv_path = directory.join(format!("{name}.csv"));
    let json_path = directory.join(format!("{name}.json"));
    let sha256 = sha256_hex(bytes);
    // The sets the curve came in: a dichroic can be part of several.
    let mut sets: Vec<String> = set.map(str::to_owned).into_iter().collect();
    if let Ok(existing) = fs::read_to_string(&json_path) {
        let old = serde_json::from_str::<Value>(&existing).ok();
        let same = old.as_ref().is_some_and(|v| v["sha256"] == sha256);
        if let Some(old) = old.filter(|_| same) {
            let earlier = old["sets"].as_array().cloned().unwrap_or_default();
            // Records before 0.10 hold one `set`.
            for name in earlier
                .iter()
                .chain([&old["set"]])
                .filter_map(Value::as_str)
            {
                if !sets.iter().any(|s| s == name) {
                    sets.push(name.to_owned());
                }
            }
            sets.sort();
        }
        if !same && !replace {
            return Err(format!(
                "a curve `{name}` is already in the library ({}); pass `replace` to overwrite it",
                csv_path.display()
            ));
        }
    }
    fs::create_dir_all(&directory).map_err(|e| format!("{}: {e}", directory.display()))?;
    let mut csv = String::from(if kind == Kind::Filter {
        "wavelength_um,reflectance,transmittance\n"
    } else {
        "wavelength_um,value\n"
    });
    for (w, r, t) in &table.points {
        csv.push_str(&if kind == Kind::Filter {
            format!("{w},{r},{t}\n")
        } else {
            format!("{w},{t}\n")
        });
    }
    fs::write(&csv_path, csv).map_err(|e| format!("{}: {e}", csv_path.display()))?;
    let (first, last) = (table.points[0].0, table.points[table.points.len() - 1].0);
    let record = json!({
        "name": name,
        "kind": kind.name(),
        "source": source,
        "original_path": original,
        "sets": sets,
        "angle_of_incidence_deg": angle_of_incidence,
        "cone_half_angle_deg": table.cone_half_angle,
        "polarization": polarization.map(CurvePolarization::name),
        "design": table.design,
        "floor": floor,
        "effective_index": options.effective_index.as_ref().map(|(n, _)| *n),
        "effective_index_source": options.effective_index.as_ref().map(|(_, s)| s),
        "sha256": sha256,
        "sheet": table.sheet,
        "header": table.header,
        "columns": table.columns.iter().map(|c| c.name()).collect::<Vec<_>>(),
        "wavelength_unit": if table.nanometres { "nm" } else { "um" },
        "percent": table.percent,
        "reflectance": if kind != Kind::Filter {
            "none"
        } else if table.columns.contains(&Column::Reflectance) {
            "measured"
        } else if options.reflectance_zero {
            "0"
        } else {
            "1 - transmittance"
        },
        "notes": table.notes,
        "warnings": warnings,
        "rows": table.points.len(),
        "range_um": [first, last],
        "skipped_lines": table.skipped_lines,
        "clipped_values": table.clipped_values,
        "lowered_reflectance": table.lowered_reflectance,
        "repeated_wavelengths": table.repeated_wavelengths,
        "redistribute": redistribute,
    });
    let pretty = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?;
    fs::write(&json_path, pretty).map_err(|e| format!("{}: {e}", json_path.display()))?;
    Ok(record)
}

/// The kind of table a record is of (records before 0.10 are filters').
pub fn kind_of(record: &Value) -> Kind {
    record["kind"]
        .as_str()
        .and_then(Kind::parse)
        .unwrap_or_default()
}

/// How a record's curve moves with the angle of incidence, if it does.
pub fn shift_of(record: &Value) -> Option<AngleShift> {
    Some(AngleShift {
        angle: record["angle_of_incidence_deg"].as_f64()?.to_radians(),
        effective_index: record["effective_index"].as_f64()?,
    })
}

fn stored_text(root: &Path, name: &str) -> Result<(PathBuf, String), String> {
    check_name(name).map_err(|e| e.to_string())?;
    let path = curves_directory(root).join(format!("{name}.csv"));
    let text = fs::read_to_string(&path).map_err(|_| {
        format!("no curve `{name}` in the library (see the `curves` command and `import-curve`)")
    })?;
    Ok((path, text))
}

/// The R/T curve stored under `name`; an error if it is of another kind than a filter.
pub fn load(root: &Path, name: &str) -> Result<CoatingCurve, String> {
    let (path, text) = stored_text(root, name)?;
    let record = record(root, name).unwrap_or(Value::Null);
    let kind = kind_of(&record);
    if kind != Kind::Filter {
        return Err(format!(
            "curve `{name}` is a {}'s, not a filter's R and T",
            kind.name()
        ));
    }
    let options = Options {
        columns: Some(vec![
            Column::Wavelength,
            Column::Reflectance,
            Column::Transmittance,
        ]),
        nanometres: Some(false),
        percent: Some(false),
        ..Options::default()
    };
    let wrong = |e: String| format!("{}: {e}", path.display());
    let table = read_table(&text, &options).map_err(wrong)?;
    let mut curve = CoatingCurve::new(table.points).map_err(|e| wrong(format!("{e:?}")))?;
    if let Some(angle) = record["angle_of_incidence_deg"].as_f64() {
        curve = curve.for_angle(angle.to_radians());
    }
    match shift_of(&record) {
        Some(shift) => curve
            .with_angle_shift(shift)
            .map_err(|e| wrong(format!("{e:?}"))),
        None => Ok(curve),
    }
}

/// The spectrum of kind `kind` (not a filter) stored under `name`.
pub fn load_spectrum(root: &Path, name: &str, kind: Kind) -> Result<Spectrum, String> {
    let (path, text) = stored_text(root, name)?;
    let found = kind_of(&record(root, name)?);
    if found != kind || kind == Kind::Filter {
        return Err(format!(
            "curve `{name}` is a {}'s, not a {}'s",
            found.name(),
            kind.name()
        ));
    }
    let options = Options {
        columns: Some(vec![Column::Wavelength, Column::Transmittance]),
        nanometres: Some(false),
        percent: Some(false),
        kind,
        ..Options::default()
    };
    let table = read_table(&text, &options).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Spectrum::Table(
        table.points.into_iter().map(|(w, _, v)| (w, v)).collect(),
    ))
}

/// The points of the spectrum of kind `kind` stored under `name` (wavelength µm, value).
pub fn load_points(root: &Path, name: &str, kind: Kind) -> Result<Vec<(f64, f64)>, String> {
    match load_spectrum(root, name, kind)? {
        Spectrum::Table(points) => Ok(points),
        Spectrum::Constant(_) => Err(format!("curve `{name}` is no table")),
    }
}

/// The record of the curve stored under `name`: where it came from and how it was read.
pub fn record(root: &Path, name: &str) -> Result<Value, String> {
    check_name(name).map_err(|e| e.to_string())?;
    let path = curves_directory(root).join(format!("{name}.json"));
    let text =
        fs::read_to_string(&path).map_err(|_| format!("no curve `{name}` in the library"))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Every curve's record, sorted by name.
pub fn list(root: &Path) -> Result<Vec<Value>, String> {
    let Ok(entries) = fs::read_dir(curves_directory(root)) else {
        return Ok(Vec::new());
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| {
            let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreadsheet_tables_are_read() {
        // Header lines, tab separators, nm and percent, descending order, a value above
        // 100 % from noise.
        let text = "Bandpass filter\nWavelength (nm)\tTransmission (%)\n\
                    700\t1.0\n600\t50.0\n500\t100.4\n";
        let table = read_table(text, &Options::default()).expect("reads");
        assert!(table.percent);
        assert_eq!(table.skipped_lines, 2);
        assert_eq!(table.clipped_values, 1);
        assert_eq!(table.points.len(), 3);
        let (w, r, t) = table.points[0];
        assert!((w - 0.5).abs() < 1e-15 && (t - 1.0).abs() < 1e-15 && r.abs() < 1e-15);
        let (w, r, t) = table.points[1];
        assert!((w - 0.6).abs() < 1e-15 && (t - 0.5).abs() < 1e-15 && (r - 0.5).abs() < 1e-15);
        // Comma separated, µm, fractions, with a measured reflectance column first.
        let text = "um,R,T\n0.4,0.9,0.05\n0.8,0.05,0.97\n";
        let options = Options {
            columns: Some(vec![
                Column::Wavelength,
                Column::Reflectance,
                Column::Transmittance,
            ]),
            nanometres: Some(false),
            ..Options::default()
        };
        let table = read_table(text, &options).expect("reads");
        assert!(!table.percent);
        // 0.05 + 0.97 > 1: R lowered to 1 − T.
        assert_eq!(table.lowered_reflectance, 1);
        assert!((table.points[1].1 - 0.03).abs() < 1e-12);
        // An absorbing filter: R = 0.
        let options = Options {
            reflectance_zero: true,
            ..Options::default()
        };
        let table = read_table("500 0.2\n600 0.8\n", &options).expect("spaces");
        assert_eq!(table.points[0].1, 0.0);
        assert!(read_table("500,0.5\n", &Options::default()).is_err());
    }

    /// A ZIP archive of stored (uncompressed) entries, laid out as APPNOTE.TXT describes.
    fn stored_zip(entries: &[(&str, String)]) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (name, text) in entries {
            let (data, crc) = (text.as_bytes(), crate::zip::crc32(text.as_bytes()));
            let offset = out.len() as u32;
            let sizes = [crc, data.len() as u32, data.len() as u32];
            out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            sizes
                .iter()
                .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            directory.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
            directory.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            sizes
                .iter()
                .for_each(|v| directory.extend_from_slice(&v.to_le_bytes()));
            directory.extend_from_slice(&(name.len() as u16).to_le_bytes());
            directory.extend_from_slice(&[0; 12]);
            directory.extend_from_slice(&offset.to_le_bytes());
            directory.extend_from_slice(name.as_bytes());
        }
        let start = out.len() as u32;
        out.extend_from_slice(&directory);
        out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        let count = (entries.len() as u16).to_le_bytes();
        out.extend_from_slice(&count);
        out.extend_from_slice(&count);
        out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn vendor_spreadsheets_are_read_from_their_header() {
        // The layout vendors use: notes in columns A and B, a header row naming the
        // columns, wavelength (nm) descending, optical density, % transmission; text in
        // the shared string table.
        let strings = [
            "Wavelength (nm)",
            "Optical Density",
            "% Transmission",
            "Item #",
            "F1 &amp; co",
        ];
        let shared = format!(
            "<?xml version=\"1.0\"?><sst xmlns=\"x\">{}</sst>",
            strings
                .iter()
                .map(|s| format!("<si><t>{s}</t></si>"))
                .collect::<String>()
        );
        let row = |r: usize, w: f64, t: f64| {
            format!(
                "<row r=\"{r}\"><c r=\"C{r}\"><v>{w}</v></c><c r=\"D{r}\"><v>1</v></c><c r=\"E{r}\"><v>{t}</v></c></row>"
            )
        };
        let sheet = format!(
            "<worksheet><sheetData><row r=\"1\"><c r=\"C1\" t=\"s\"><v>0</v></c><c r=\"D1\" t=\"s\"><v>1</v></c><c r=\"E1\" t=\"s\"><v>2</v></c></row>\
             <row r=\"2\"><c r=\"A2\" t=\"s\"><v>3</v></c><c r=\"B2\" t=\"s\"><v>4</v></c></row>{}{}{}</sheetData></worksheet>",
            row(3, 600.0, 2.0),
            row(4, 550.0, 90.0),
            row(5, 500.0, 2.0)
        );
        let workbook = "<workbook xmlns:r=\"r\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>".to_owned();
        let relations = "<Relationships><Relationship Id=\"rId1\" Target=\"worksheets/sheet1.xml\"/></Relationships>".to_owned();
        let file = stored_zip(&[
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", relations),
            ("xl/sharedStrings.xml", shared),
            ("xl/worksheets/sheet1.xml", sheet),
        ]);
        let table = read_file(&file, &Options::default()).expect("reads");
        assert_eq!(table.sheet.as_deref(), Some("Data"));
        assert_eq!(
            table.columns,
            vec![
                Column::Skip,
                Column::Skip,
                Column::Wavelength,
                Column::Skip,
                Column::Transmittance
            ]
        );
        assert!(table.nanometres && table.percent);
        // A row without data is one note, its cells joined.
        assert_eq!(table.notes, vec!["Item # F1 & co".to_owned()]);
        assert_eq!(table.points.len(), 3);
        let (w, r, t) = table.points[1];
        assert!((w - 0.55).abs() < 1e-15 && (t - 0.9).abs() < 1e-15 && (r - 0.1).abs() < 1e-15);
        let error = read_file(
            &file,
            &Options {
                sheet: Some("Other".into()),
                ..Options::default()
            },
        )
        .expect_err("no such sheet");
        assert!(error.contains("`Data`"), "{error}");
        // Delimited text with the same header, the description quoted with commas in it.
        let csv = "\"Filter, mounted\"\nWavelength (µm),% Transmission\n0.5,2\n0.55,90\n";
        let table = read_table(csv, &Options::default()).expect("reads");
        assert!(!table.nanometres && table.percent);
        assert_eq!(table.notes, vec!["Filter, mounted".to_owned()]);
    }

    /// A table in the layout one vendor uses for filter spectra: description lines, an
    /// `AOI:` line, and a `Data format:` line with `<tab>` between the column names.
    fn vendor_text(name: &str, aoi: u32) -> String {
        format!(
            "Theoretical Spectrum of {name} Optical Filter\r\nHowever, note that designs may change.\r\n\
             Specifications:\r\nAOI: {aoi}\r\nPolarization: A\r\n\
             Data format:  Wavelength (nm) <tab> Transmission (0 to 1)\r\n\r\n\
             400.0\t0.001\r\n500.0\t0.95\r\n600.0\t0.002\r\n"
        )
    }

    #[test]
    fn filter_spectra_in_text_with_a_described_format() {
        let table = read_table(&vendor_text("F-500", 45), &Options::default()).expect("reads");
        assert_eq!(
            table.columns,
            vec![Column::Wavelength, Column::Transmittance]
        );
        // "(0 to 1)": fractions, even though no value is above 1.5 either way.
        assert!(table.nanometres && !table.percent);
        assert_eq!(table.angle_of_incidence, Some(45.0));
        assert_eq!(table.points.len(), 3);
        assert!((table.points[1].2 - 0.95).abs() < 1e-15);
        // Note lines are kept whole, commas included.
        assert!(
            table
                .notes
                .iter()
                .any(|n| n == "However, note that designs may change.")
        );
        assert_eq!(name_from_file("Set/Di03-R488_561.txt"), "di03-r488_561");
        assert_eq!(name_from_file("FF03-525/50 (x).txt"), "50--x-");
    }

    #[test]
    fn a_filter_set_archive_imports_every_table() {
        let root = std::env::temp_dir().join(format!("optobench-set-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch");
        let archive = stored_zip(&[
            ("SET-1/FF01-500_20.txt", vendor_text("FF01-500/20", 0)),
            ("SET-1/Di01-R450.txt", vendor_text("Di01-R450", 45)),
            (
                "__MACOSX/SET-1/._FF01-500_20.txt",
                "resource fork".to_owned(),
            ),
            ("SET-1/.DS_Store", "finder".to_owned()),
        ]);
        let file = root.join("SET-1.zip");
        fs::write(&file, archive).expect("written");
        let records = import(
            &root,
            &file,
            None,
            &Options::default(),
            "test",
            false,
            false,
        )
        .expect("imports the set");
        let names: Vec<&str> = records.iter().filter_map(|r| r["name"].as_str()).collect();
        assert_eq!(names, vec!["ff01-500_20", "di01-r450"]);
        assert!(records.iter().all(|r| r["sets"] == json!(["set-1"])));
        assert_eq!(records[1]["angle_of_incidence_deg"], 45.0);
        assert_eq!(records[1]["polarization"], "average");
        assert_eq!(records[1]["kind"], "filter");
        assert_eq!(records[1]["design"], true);
        // The same file in another set: the curve is in both.
        let again = root.join("SET-2.zip");
        fs::write(
            &again,
            stored_zip(&[("SET-2/Di01-R450.txt", vendor_text("Di01-R450", 45))]),
        )
        .expect("written");
        let both = import(
            &root,
            &again,
            None,
            &Options::default(),
            "test",
            false,
            false,
        )
        .expect("imports the second set");
        assert_eq!(both[0]["sets"], json!(["set-1", "set-2"]));
        assert!(load(&root, "di01-r450").is_ok());
        // With a name, it prefixes the set's curves.
        let records = import(
            &root,
            &file,
            Some("lab"),
            &Options::default(),
            "test",
            false,
            false,
        )
        .expect("imports again");
        assert_eq!(records[0]["name"], "lab-ff01-500_20");
        let empty = root.join("empty.zip");
        fs::write(&empty, stored_zip(&[("readme.md", "no tables".to_owned())])).expect("written");
        assert!(
            import(
                &root,
                &empty,
                None,
                &Options::default(),
                "test",
                false,
                false
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_and_load_round_trip() {
        let root = std::env::temp_dir().join(format!("optobench-curves-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch");
        let file = root.join("filter.csv");
        fs::write(&file, "nm,T\n400,10\n500,90\n").expect("written");
        let record = import(
            &root,
            &file,
            Some("test-filter"),
            &Options::default(),
            "test",
            false,
            false,
        )
        .expect("imported")
        .remove(0);
        assert_eq!(record["reflectance"], "1 - transmittance");
        assert_eq!(record["redistribute"], false);
        let curve = load(&root, "test-filter").expect("loads");
        let response = optobench_trace::Coating::Curve(std::sync::Arc::new(curve))
            .response(&optobench_trace::coating::Incidence {
                wavelength: 0.45,
                cos_incidence: 1.0,
                index_from: 1.0,
                index_to: 1.5,
                from_outside: true,
            })
            .expect("in range");
        // Halfway between 0.1 and 0.9 in optical density: √(0.1 · 0.9).
        assert!((response.transmittance - 0.3).abs() < 1e-12);
        // A different file under the same name needs `replace`.
        fs::write(&file, "nm,T\n400,20\n500,90\n").expect("written");
        assert!(
            import(
                &root,
                &file,
                Some("test-filter"),
                &Options::default(),
                "test",
                false,
                false
            )
            .is_err()
        );
        import(
            &root,
            &file,
            Some("test-filter"),
            &Options::default(),
            "test",
            false,
            true,
        )
        .expect("replaced");
        assert_eq!(list(&root).expect("lists").len(), 1);
        assert!(load(&root, "other").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detectors_and_sources_are_kept_apart_from_filters() {
        let root = std::env::temp_dir().join(format!("optobench-kinds-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch");
        // Made-up values, in the layout of a spectra viewer's export: `%` lines, tabs.
        let camera = root.join("Camera X.txt");
        fs::write(
            &camera,
            "% Camera X\r\n% Source: https://example.org/x.pdf\r\n\r\n400.0\t0.5\r\n500.0\t0.8\r\n",
        )
        .expect("written");
        let bring = |kind: Kind, name: &str, file: &Path| {
            let options = Options {
                kind,
                ..Options::default()
            };
            import(&root, file, Some(name), &options, "test", false, false).map(|r| r[0].clone())
        };
        // As a filter: taken, with a warning that names what the file says.
        let wrong = bring(Kind::Filter, "wrong", &camera).expect("imports");
        assert!(
            wrong["warnings"][0]
                .as_str()
                .is_some_and(|w| w.contains("camera") && w.contains("detector"))
        );
        let right = bring(Kind::Detector, "camera", &camera).expect("imports");
        assert_eq!(right["warnings"], json!([]));
        assert_eq!(right["reflectance"], "none");
        assert_eq!(
            right["notes"][1], "% Source: https://example.org/x.pdf",
            "the file's own source is kept"
        );
        let spectrum = load_spectrum(&root, "camera", Kind::Detector).expect("a detector's");
        assert!((spectrum.at(0.45).expect("in range") - 0.65).abs() < 1e-12);
        assert!(load(&root, "camera").is_err_and(|e| e.contains("detector")));
        assert!(load_spectrum(&root, "camera", Kind::Source).is_err());
        assert!(load_spectrum(&root, "wrong", Kind::Detector).is_err());
        // A source's values are relative: kept as they are, percent or not, its value
        // the column after the wavelength.
        let lamp = root.join("lamp.csv");
        fs::write(
            &lamp,
            "Wavelength (um),Counts,Error\n0.46,1200,3\n0.47,55000,4\n0.48,-2,4\n",
        )
        .expect("written");
        let record = bring(Kind::Source, "lamp", &lamp).expect("imports");
        assert_eq!(record["percent"], false);
        assert_eq!(record["clipped_values"], 1);
        let Ok(Spectrum::Table(rows)) = load_spectrum(&root, "lamp", Kind::Source) else {
            panic!("a table");
        };
        assert_eq!(rows, vec![(0.46, 1200.0), (0.47, 55000.0), (0.48, 0.0)]);
        // A quantum efficiency in percent.
        let table = read_table(
            "Wavelength (nm),QE (%)\n500,80\n600,1.2\n",
            &Options {
                kind: Kind::Detector,
                ..Options::default()
            },
        )
        .expect("reads");
        assert!(table.percent && (table.points[0].2 - 0.8).abs() < 1e-15);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_effective_index_is_stored_with_its_source() {
        let root = std::env::temp_dir().join(format!("optobench-index-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch");
        let file = root.join("band.csv");
        fs::write(&file, "nm,T\n400,0.1\n500,0.9\n600,0.1\n").expect("written");
        let mut options = Options {
            effective_index: Some((1.8, "made up".into())),
            ..Options::default()
        };
        let bring = |o: &Options| import(&root, &file, None, o, "test", false, false);
        assert!(
            bring(&options).is_err_and(|e| e.contains("angle of incidence")),
            "the angle the curve is for is not known"
        );
        options.angle_of_incidence = Some(0.0);
        let record = bring(&options).expect("imports")[0].clone();
        assert_eq!(record["effective_index"], 1.8);
        assert_eq!(record["effective_index_source"], "made up");
        let curve = load(&root, "band").expect("loads");
        assert_eq!(curve.angle_shift(), shift_of(&record));
        options.effective_index = Some((0.9, "too low".into()));
        assert!(bring(&options).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_title_with_the_word_wavelength_is_no_header() {
        let text = "% Channel A (405nm) LED Single Wavelength (Some pE-1)\n% Source: www.example.com\n% By: A, B Ltd.\n\n400.0\t0\n400.1\t0.5\n400.2\t1\n";
        let options = Options {
            kind: Kind::Source,
            ..Options::default()
        };
        let table = read_table(text, &options).expect("read");
        assert!(table.header.is_none());
        let expected = [(0.4, 0.0), (0.4001, 0.5), (0.4002, 1.0)];
        assert_eq!(table.points.len(), expected.len());
        for (p, (w, v)) in table.points.iter().zip(expected) {
            assert!((p.0 - w).abs() < 1e-12 && (p.2 - v).abs() < 1e-12, "{p:?}");
        }
        // With a true header below the title, that one.
        let headed = text.replace("\n\n400.0", "\nWavelength (nm)\tPower\n400.0");
        let table = read_table(&headed, &options).expect("read");
        assert_eq!(table.points.len(), 3);
        assert!(table.header.is_some_and(|h| h[1] == "Power"));
    }
}

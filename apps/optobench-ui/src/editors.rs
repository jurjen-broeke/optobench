//! Editors for a design's entries (M8c): every key of an `[[element]]`, `[[source]]`,
//! `[[detector]]`, `[[proxy]]` or `[[merit]]` as written in the file, its degrees of
//! freedom, and the defaults for new entries. Editors return `edit` operations; the
//! document sends them through the command registry, which writes the file only if the
//! design still reads.

use std::collections::HashMap;

use egui::{RichText, Ui};
use serde_json::{Value, json};

use crate::camera::V3;
use crate::theme::DARK;

/// Which entry an editor changes: `{ "table": …, "id": … }`, or `"index"` for merit terms.
pub fn selector(table: &str, entry: &Value, index: usize) -> Value {
    match entry["id"].as_str() {
        Some(id) => json!({ "table": table, "id": id }),
        None => json!({ "table": table, "index": index }),
    }
}

/// Values being typed or dragged, until they are committed.
#[derive(Default)]
pub struct Drafts {
    numbers: HashMap<String, f64>,
    texts: HashMap<String, String>,
    /// Values of forms that are not in the design yet (a test dye's), kept as typed.
    kept: HashMap<String, f64>,
}

impl Drafts {
    /// Forgets what was being edited (after the file changed).
    pub fn clear(&mut self) {
        self.numbers.clear();
        self.texts.clear();
    }

    /// A form's value kept as typed, if one was.
    pub fn kept(&self, path: &str) -> Option<f64> {
        self.kept.get(path).copied()
    }

    /// Keeps a form's value as typed.
    pub fn keep(&mut self, path: &str, value: f64) {
        self.kept.insert(path.to_owned(), value);
    }

    /// Sets a text being typed or chosen, as a test would by hand.
    #[cfg(test)]
    pub fn set_text(&mut self, path: &str, text: &str) {
        self.texts.insert(path.to_owned(), text.to_owned());
    }
}

/// The choices for keys that take one of a few words.
fn choices(table: &str, key: &str) -> Option<&'static [&'static str]> {
    match (table, key) {
        ("element", "kind") => Some(&["lens", "mirror", "filter", "beamsplitter"]),
        ("source", "kind") => Some(&[
            "collimated",
            "gaussian",
            "point",
            "fiber",
            "led",
            "isotropic",
        ]),
        ("merit", "kind") => Some(&[
            "focus",
            "centring",
            "pointing",
            "collimation",
            "diameter",
            "power",
            "backscatter",
        ]),
        ("proxy", "kind") => Some(&["plate", "tube"]),
        ("light_path", "purpose") => Some(&["image", "stimulate"]),
        _ => None,
    }
}

/// The keys of an entry in the order to show them: id and kind first, then by name; the
/// degrees of freedom are edited apart.
fn keys(entry: &Value) -> Vec<String> {
    let mut keys: Vec<String> = entry
        .as_object()
        .map(|m| m.keys().filter(|k| *k != "dof").cloned().collect())
        .unwrap_or_default();
    let rank = |k: &str| match k {
        "id" => 0,
        "kind" => 1,
        _ => 2,
    };
    keys.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
    keys
}

/// A step for dragging a number: about a hundredth of its size, at least 0.01.
fn speed(x: f64) -> f64 {
    (x.abs() * 0.01).max(0.01)
}

/// A number field; returns the new value when the change is finished (drag released,
/// typing done).
fn number(ui: &mut Ui, drafts: &mut Drafts, path: &str, current: f64) -> Option<f64> {
    let mut value = *drafts.numbers.get(path).unwrap_or(&current);
    let response = ui.add(
        egui::DragValue::new(&mut value)
            .speed(speed(current))
            .max_decimals(6),
    );
    if response.changed() {
        drafts.numbers.insert(path.to_owned(), value);
    }
    let done = response.drag_stopped()
        || response.lost_focus()
        || (response.changed() && !response.dragged() && !response.has_focus());
    if done {
        if let Some(v) = drafts.numbers.remove(path) {
            if v.to_bits() != current.to_bits() {
                return Some(v);
            }
        }
    }
    None
}

/// A text field committed when typing is done; `None` while unchanged.
fn text(ui: &mut Ui, drafts: &mut Drafts, path: &str, current: &str, wide: f32) -> Option<String> {
    let draft = drafts
        .texts
        .entry(path.to_owned())
        .or_insert_with(|| current.to_owned());
    let response = ui.add(egui::TextEdit::singleline(draft).desired_width(wide));
    if response.lost_focus() {
        let typed = drafts.texts.remove(path).unwrap_or_default();
        if typed != current {
            return Some(typed);
        }
    } else if !response.has_focus() && draft != current {
        // The file changed under a field nobody is typing in.
        *draft = current.to_owned();
    }
    None
}

/// The editor for one value; returns the new value when it was changed.
fn field(
    ui: &mut Ui,
    drafts: &mut Drafts,
    path: &str,
    table: &str,
    key: &str,
    value: &Value,
    context: &Context,
) -> Option<Value> {
    if let (Some(options), Some(current)) = (choices(table, key), value.as_str()) {
        // A sidecar's bodies are lenses, filters and mirrors.
        let options = match options {
            [first @ .., "beamsplitter"] if context.sidecar => first,
            all => all,
        };
        let mut chosen = None;
        egui::ComboBox::from_id_salt(path)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for option in options {
                    if ui.selectable_label(*option == current, *option).clicked() {
                        chosen = Some(json!(option));
                    }
                }
            });
        return chosen.filter(|c| c != value);
    }
    // A filter's or beamsplitter's curve: one of the imported filters'; an actuator's, one
    // of the imported action spectra.
    let kind = match table {
        "element" => Some("filter"),
        "actuator" => Some("actuator"),
        _ => None,
    };
    if let (Some(kind), true, Some(current)) = (kind, key == "curve", value.as_str()) {
        let mut chosen = None;
        egui::ComboBox::from_id_salt(path)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for name in context.curves_of(kind) {
                    if ui.selectable_label(name == current, name).clicked() {
                        chosen = Some(json!(name));
                    }
                }
            });
        return chosen.filter(|c| c != value);
    }
    if let (true, Some(current)) = (key == "detector", value.as_str()) {
        let mut chosen = None;
        egui::ComboBox::from_id_salt(path)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for id in &context.detectors {
                    if ui.selectable_label(id == current, id).clicked() {
                        chosen = Some(json!(id));
                    }
                }
            });
        return chosen.filter(|c| c != value);
    }
    match value {
        Value::Number(n) => {
            let current = n.as_f64().unwrap_or(0.0);
            number(ui, drafts, path, current).map(|v| {
                // Whole numbers stay whole where they were (pixels, rings, holes).
                if n.is_i64() && v.fract() == 0.0 {
                    json!(v as i64)
                } else {
                    json!(v)
                }
            })
        }
        Value::Bool(b) => {
            let mut on = *b;
            ui.checkbox(&mut on, "").changed().then(|| json!(on))
        }
        Value::String(s) => text(ui, drafts, path, s, 140.0).map(Value::String),
        Value::Array(items) if items.iter().all(Value::is_number) => {
            let mut changed = None;
            let names = component_names(key, items.len());
            ui.horizontal(|ui| {
                for (k, item) in items.iter().enumerate() {
                    if let Some(name) = names.get(k) {
                        ui.label(RichText::new(*name).color(DARK.text_dim).size(11.0));
                    }
                    let component = format!("{path}/{k}");
                    if let Some(v) = field(ui, drafts, &component, table, "", item, context) {
                        let mut new = items.clone();
                        new[k] = v;
                        changed = Some(Value::Array(new));
                    }
                }
            });
            changed
        }
        // Anything else (surfaces, references): its JSON, edited as text.
        other => {
            let shown = serde_json::to_string(other).unwrap_or_default();
            text(ui, drafts, path, &shown, 200.0)
                .and_then(|typed| serde_json::from_str::<Value>(&typed).ok())
        }
    }
}

/// What the editors need to know about the design.
#[derive(Default)]
pub struct Context {
    /// The detectors' ids, for merit terms.
    pub detectors: Vec<String>,
    /// Whether the file is a sidecar (CAD).
    pub sidecar: bool,
    /// A table layout's hole pitch (mm).
    pub pitch: Option<f64>,
    /// The groups items are in, and those the file declares.
    pub groups: Vec<String>,
    /// Where each item and source with an id stands (mm, scene frame), for aiming
    /// mirrors.
    pub places: Vec<(String, V3)>,
    /// The mounts an item can be given: the file's `[[mount]]` tables, then the parts
    /// library's.
    pub mounts: Vec<Mount>,
    /// The space found around free DOFs (`clearance`'s entries, by name), and whether a
    /// search is running.
    pub clearances: std::collections::BTreeMap<String, Value>,
    pub finding: bool,
    /// The imported curves by kind: (`filter`, `source`, `detector`, `actuator`, names).
    pub curves: Vec<(String, String)>,
    /// The sources' ids, those turned off too, for light paths (M22c).
    pub sources: Vec<String>,
    /// The design's `[[fluorophore]]` entries, for a sample's dyes (M22c).
    pub fluorophores: Vec<Value>,
}

/// A mount an item can name: its id (the file's) or key (the library's), where its
/// ranges come from, and its adjusters (`dof` entries without an item).
#[derive(Debug, Clone, PartialEq)]
pub struct Mount {
    /// What `mount = "…"` names.
    pub name: String,
    /// Its `source`.
    pub source: String,
    /// Its adjusters as written.
    pub adjusters: Vec<Value>,
    /// Whether it comes from the parts library.
    pub library: bool,
}

/// The mounts of a design: its own `[[mount]]` tables first, then the library's (`parts`
/// entries of type `mount`) except those a table of the same id (any case) stands in
/// for.
pub fn mounts_of(design: &Value, library: &[Value]) -> Vec<Mount> {
    let mut own: Vec<Mount> = design["mount"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            Some(Mount {
                name: m["id"].as_str()?.to_owned(),
                source: m["source"].as_str().unwrap_or_default().to_owned(),
                adjusters: m["adjusters"].as_array().cloned().unwrap_or_default(),
                library: false,
            })
        })
        .collect();
    let theirs: Vec<Mount> = library
        .iter()
        .filter_map(|p| {
            let key = p["key"].as_str()?;
            if own.iter().any(|m| m.name.eq_ignore_ascii_case(key)) {
                return None;
            }
            Some(Mount {
                name: key.to_owned(),
                source: p["source"].as_str().unwrap_or_default().to_owned(),
                adjusters: p["adjusters"].as_array().cloned().unwrap_or_default(),
                library: true,
            })
        })
        .collect();
    own.extend(theirs);
    own
}

/// An adjuster in words: `slide along x, −1 to 1 mm`, `tilt about z, unlimited`.
fn adjuster_text(adjuster: &Value) -> String {
    let tilt = adjuster["kind"] == "tilt";
    let axis = match &adjuster["axis"] {
        Value::String(a) => a.clone(),
        Value::Array(v) => {
            let names = ["x", "y", "z"];
            let numbers: Vec<f64> = v.iter().filter_map(Value::as_f64).collect();
            match numbers
                .iter()
                .enumerate()
                .filter(|(_, x)| **x != 0.0)
                .collect::<Vec<_>>()
                .as_slice()
            {
                [(k, x)] => {
                    format!("{}{}", if **x < 0.0 { "−" } else { "" }, names[*k])
                }
                _ => format!("{numbers:?}"),
            }
        }
        _ => "?".into(),
    };
    let unit = if tilt { "°" } else { " mm" };
    let reach = match (&adjuster["range"], adjuster["travel"].as_f64()) {
        (_, Some(t)) => format!("{t}{unit} of travel"),
        (Value::Array(r), _) if r.len() == 2 => format!(
            "{} to {}{unit}",
            r[0].as_f64().unwrap_or(0.0),
            r[1].as_f64().unwrap_or(0.0)
        ),
        _ => "unlimited".into(),
    };
    format!(
        "{} {axis}, {reach}",
        if tilt { "tilt about" } else { "slide along" }
    )
}

/// The mount an item stands in: none, or one of the design's or the library's, and the
/// degrees of freedom it gives (`<id>_<name>`). A stack of mounts (a list) is shown and
/// kept until one mount is chosen in its place.
fn mount_field(
    ui: &mut Ui,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Option<Value> {
    let names: Vec<String> = match &entry["mount"] {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .filter_map(|m| m.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    if context.mounts.is_empty() && names.is_empty() {
        return None;
    }
    let shown = if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(" on ")
    };
    let mut chosen: Option<Option<String>> = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("mount").color(DARK.text_dim))
            .on_hover_text("What it stands in: a mount's adjusters become its degrees of freedom");
        egui::ComboBox::from_id_salt(format!("{base}/mount"))
            .selected_text(&shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(names.is_empty(), "none").clicked() {
                    chosen = Some(None);
                }
                for m in &context.mounts {
                    let on = names.len() == 1 && names[0].eq_ignore_ascii_case(&m.name);
                    let mut response = ui.selectable_label(on, &m.name);
                    if !m.source.is_empty() {
                        response = response.on_hover_text(&m.source);
                    }
                    if response.clicked() {
                        chosen = Some(Some(m.name.clone()));
                    }
                }
            });
    });
    let id = entry["id"].as_str().unwrap_or_default();
    for name in &names {
        match context
            .mounts
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
        {
            Some(m) => {
                for a in &m.adjusters {
                    ui.label(
                        RichText::new(format!(
                            "    {id}_{}: {}",
                            a["name"].as_str().unwrap_or("?"),
                            adjuster_text(a)
                        ))
                        .color(DARK.text_dim)
                        .size(11.0),
                    );
                }
            }
            None => {
                ui.label(
                    RichText::new(format!("    {name}: not in the file or the parts library"))
                        .color(DARK.warning)
                        .size(11.0),
                );
            }
        }
    }
    let mut op = target.clone();
    match chosen? {
        None if !names.is_empty() => {
            op["op"] = json!("unset");
            op["key"] = json!("mount");
            Some(op)
        }
        Some(name) if !(names.len() == 1 && names[0] == name) => {
            op["op"] = json!("set");
            op["key"] = json!("mount");
            op["value"] = json!(name);
            Some(op)
        }
        _ => None,
    }
}

impl Context {
    /// From `view`'s `design`.
    pub fn of(design: &Value) -> Self {
        Self {
            detectors: design["detector"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .filter_map(|d| d["id"].as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            sidecar: design["kind"] == "sidecar",
            pitch: (design["layout"] == "table")
                .then(|| design["table"]["pitch"].as_f64())
                .flatten(),
            groups: groups_of(design),
            places: Vec::new(),
            mounts: Vec::new(),
            clearances: std::collections::BTreeMap::new(),
            finding: false,
            curves: Vec::new(),
            sources: design["source"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .filter_map(|d| d["id"].as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            fluorophores: design["fluorophore"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// As [`Context::of`], with the imported curves (`curves`' records).
    pub fn with_curves(mut self, records: &[Value]) -> Self {
        self.curves = records
            .iter()
            .filter_map(|r| {
                Some((
                    r["kind"].as_str().unwrap_or("filter").to_owned(),
                    r["name"].as_str()?.to_owned(),
                ))
            })
            .collect();
        self
    }

    /// The names of the imported curves of a kind.
    pub fn curves_of(&self, kind: &str) -> Vec<&str> {
        self.curves
            .iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, n)| n.as_str())
            .collect()
    }

    /// As [`Context::of`], with the space found around free DOFs and whether a search runs.
    pub fn with_clearances(mut self, doc: &crate::document::Document) -> Self {
        self.clearances = doc.clearances.clone();
        self.finding = doc.running.iter().any(|c| c == "clearance");
        self
    }

    /// As [`Context::of`], with the mounts items can be given ([`mounts_of`]).
    pub fn with_mounts(mut self, design: &Value, library: &[Value]) -> Self {
        self.mounts = mounts_of(design, library);
        self
    }

    /// As [`Context::of`], with where the scene placed each item and source.
    pub fn with_places(mut self, scene: &crate::document::Scene) -> Self {
        let mut places: Vec<(String, V3)> = scene
            .items
            .iter()
            .filter(|i| !i.id.is_empty())
            .filter_map(|i| Some((i.id.clone(), i.origin?)))
            .chain(scene.sources.iter().map(|s| (s.id.clone(), s.origin)))
            .collect();
        places.dedup_by(|a, b| a.0 == b.0);
        self.places = places;
        self
    }
}

/// A mirror's axis (its normal, towards the light) that reflects light coming from
/// `from` at `at` towards `to`: the outgoing direction minus the incoming one (the law of
/// reflection: the normal halves the turn), scaled so its largest number is 1 and rounded
/// to 1e-9. `None` when the light would go straight on (no mirror does that), or a place
/// is the mirror's own.
pub fn aim(from: V3, at: V3, to: V3) -> Option<V3> {
    let unit = |a: V3, b: V3| {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        (length > 1e-9).then(|| d.map(|x| x / length))
    };
    let incoming = unit(from, at)?;
    let outgoing = unit(at, to)?;
    let normal: V3 = std::array::from_fn(|k| outgoing[k] - incoming[k]);
    let largest = normal.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if largest < 1e-6 {
        return None;
    }
    Some(normal.map(|x| ((x / largest) * 1e9).round() / 1e9 + 0.0))
}

/// The axis of an item that faces light coming from `from` at `at` (a lens, an iris, a
/// screen): along the light, scaled so its largest number is 1 and rounded to 1e-9.
/// `None` when `from` is at its own place.
pub fn facing(from: V3, at: V3) -> Option<V3> {
    let d: V3 = std::array::from_fn(|k| at[k] - from[k]);
    let largest = d.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    (largest > 1e-9).then(|| d.map(|x| ((x / largest) * 1e9).round() / 1e9 + 0.0))
}

/// A layout's element turned into another kind: its kind set, the keys of the old kind
/// taken out and what the new one cannot do without put in, so the design still reads. A
/// filter starts as one that passes everything (give it a `curve`), a beamsplitter as a
/// half-reflecting one.
pub fn element_kind(target: &Value, entry: &Value, kind: &str) -> Vec<Value> {
    if entry["kind"] == kind {
        return Vec::new();
    }
    let op = |op: &str, key: &str, value: Option<Value>| {
        let mut o = target.clone();
        o["op"] = json!(op);
        o["key"] = json!(key);
        if let Some(v) = value {
            o["value"] = v;
        }
        o
    };
    let planar = entry["at"].is_number();
    let plate = |k: &str| matches!(k, "filter" | "beamsplitter");
    // A filter and a beamsplitter take the same part or curve.
    let alike = plate(kind) && entry["kind"].as_str().is_some_and(plate);
    let mut keep = vec![
        "id", "kind", "at", "hole", "height", "axis", "dof", "group", "mount",
    ];
    if alike {
        keep.extend([
            "library", "reversed", "curve", "coating", "coatings", "material",
        ]);
    }
    if planar && matches!(kind, "mirror" | "beamsplitter") {
        keep.push("fold");
    }
    let mut ops = vec![op("set", "kind", Some(json!(kind)))];
    for key in entry.as_object().into_iter().flat_map(|m| m.keys()) {
        if !keep.contains(&key.as_str()) {
            ops.push(op("unset", key, None));
        }
    }
    let responds = alike
        && ["library", "curve", "coating", "coatings"]
            .iter()
            .any(|k| !entry[*k].is_null());
    let mut set = |key: &str, value: Value| ops.push(op("set", key, Some(value)));
    match kind {
        "lens" => {
            set("surfaces", json!([{ "radius": 50.0 }, { "radius": -50.0 }]));
            set("thickness", json!([4.0]));
            set("material", json!([1.5]));
            set("diameter", json!(25.4));
            set("clear_aperture", json!(22.9));
        }
        "mirror" => {
            set("diameter", json!(25.4));
            set("clear_aperture", json!(22.9));
        }
        "filter" => {
            if !responds {
                set("coating", json!("ideal"));
            }
        }
        "beamsplitter" => {
            if !responds {
                set("reflectance", json!(0.5));
            }
            if planar && entry["fold"].is_null() {
                set("reflects", json!(90.0));
            }
        }
        _ => return Vec::new(),
    }
    ops
}

/// A source's light: one wavelength, a line of a width, or an imported spectrum.
fn spectrum_field(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let op = |op: &str, key: &str, value: Option<Value>| {
        let mut o = target.clone();
        o["op"] = json!(op);
        o["key"] = json!(key);
        if let Some(v) = value {
            o["value"] = v;
        }
        o
    };
    let current = entry["spectrum_table"]["curve"].as_str();
    let written = entry["spectrum_table"]["points"].is_array();
    let shown = match (current, written, entry["spectrum"].is_array()) {
        (Some(name), _, _) => name.to_owned(),
        (None, true, _) => "points in the design".to_owned(),
        (None, false, true) => "lines".to_owned(),
        _ => "one wavelength".to_owned(),
    };
    let mut chosen: Option<Option<String>> = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("light").color(DARK.text_dim))
            .on_hover_text("One wavelength (with a line width, for a laser), or a continuous spectrum imported with kind \"source\"");
        egui::ComboBox::from_id_salt(format!("{base}/spectrum"))
            .selected_text(&shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(shown == "one wavelength", "one wavelength")
                    .clicked()
                {
                    chosen = Some(None);
                }
                for name in context.curves_of("source") {
                    if ui.selectable_label(current == Some(name), name).clicked() {
                        chosen = Some(Some(name.to_owned()));
                    }
                }
                ui.separator();
                if ui
                    .selectable_label(false, "Import a spectrum…")
                    .on_hover_text("A table of wavelength and power, kept in your parts library")
                    .clicked()
                {
                    let then: Vec<Value> = ["wavelength_um", "line_width_nm", "spectrum", "pulse"]
                        .into_iter()
                        .filter(|key| !entry[*key].is_null())
                        .map(|key| op("unset", key, None))
                        .chain([op("set", "spectrum_table", Some(json!(IMPORTED)))])
                        .collect();
                    operations.push(json!({ "op": "import-curve", "kind": "source", "then": then }));
                }
            });
    });
    match chosen {
        Some(Some(name)) if current != Some(name.as_str()) => {
            for key in ["wavelength_um", "line_width_nm", "spectrum", "pulse"] {
                if !entry[key].is_null() {
                    operations.push(op("unset", key, None));
                }
            }
            operations.push(op("set", "spectrum_table", Some(json!({ "curve": name }))));
        }
        Some(None) if shown != "one wavelength" => {
            for key in ["spectrum_table", "spectrum"] {
                if !entry[key].is_null() {
                    operations.push(op("unset", key, None));
                }
            }
            operations.push(op("set", "wavelength_um", Some(json!(0.55))));
        }
        _ => {}
    }
    if entry["spectrum_table"].is_null() && entry["spectrum"].is_null() {
        let line = entry["line_width_nm"].as_f64();
        let wavelength = entry["wavelength_um"].as_f64().unwrap_or(0.55);
        ui.horizontal(|ui| {
            ui.label(RichText::new("wavelength").color(DARK.text_dim));
            if let Some(nm) = number(ui, drafts, &format!("{base}/wavelength"), wavelength * 1e3)
                .filter(|nm| *nm > 100.0 && *nm < 20_000.0)
            {
                operations.push(op("set", "wavelength_um", Some(tidy(nm / 1e3))));
            }
            ui.label(RichText::new("nm").color(DARK.text_dim).size(11.0));
            ui.label(RichText::new("line width").color(DARK.text_dim))
                .on_hover_text("A laser's line, the FWHM of a Gaussian (0: one wavelength)");
            if let Some(width) = number(ui, drafts, &format!("{base}/line"), line.unwrap_or(0.0))
                .filter(|w| *w >= 0.0)
            {
                if width > 0.0 {
                    operations.push(op("set", "line_width_nm", Some(tidy(width))));
                } else if line.is_some() {
                    operations.push(op("unset", "line_width_nm", None));
                }
            }
            ui.label(RichText::new("nm").color(DARK.text_dim).size(11.0));
        });
    }
    operations
}

/// A cube's exciter, beamsplitter and emitter, each an imported filter's curve or none.
fn cube_optics(
    ui: &mut Ui,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    egui::Grid::new(format!("{base}/optics"))
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for optic in ["exciter", "beamsplitter", "emitter"] {
                ui.label(RichText::new(optic).color(DARK.text_dim));
                let now = &entry[optic];
                let shown = match (now.is_null(), now["curve"].as_str()) {
                    (true, _) => "none".to_owned(),
                    (false, Some(curve)) => curve.to_owned(),
                    (false, None) => "as written".to_owned(),
                };
                egui::ComboBox::from_id_salt(format!("{base}/{optic}"))
                    .selected_text(&shown)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(now.is_null(), "none").clicked() && !now.is_null() {
                            let mut o = target.clone();
                            o["op"] = json!("unset");
                            o["key"] = json!(optic);
                            operations.push(o);
                        }
                        for name in context.curves_of("filter") {
                            if ui.selectable_label(shown == name, name).clicked() && shown != name {
                                let mut o = target.clone();
                                o["op"] = json!("set");
                                o["key"] = json!(optic);
                                o["value"] = json!({ "curve": name });
                                operations.push(o);
                            }
                        }
                    });
                ui.end_row();
            }
        });
    operations
}

/// A source turned into another kind: its kind set, the old kind's own keys taken out and
/// the new one's put in, as the Add controls start them (a diameter kept as a waist's and
/// the other way).
pub fn source_kind(target: &Value, entry: &Value, kind: &str) -> Vec<Value> {
    const OWN: &[&str] = &[
        "diameter",
        "half_angle_deg",
        "waist_diameter",
        "m_squared",
        "angle_rings",
        "core_diameter",
        "na",
        "size",
    ];
    let new: &[(&str, f64)] = match kind {
        "collimated" => &[("diameter", 4.0)],
        "gaussian" => &[("waist_diameter", 1.0)],
        "point" => &[("half_angle_deg", 5.0)],
        "fiber" => &[("core_diameter", 0.05), ("na", 0.22)],
        "led" => &[("size", 1.0)],
        "isotropic" => &[("half_angle_deg", 30.0)],
        _ => return Vec::new(),
    };
    if entry["kind"] == kind {
        return Vec::new();
    }
    let op = |op: &str, key: &str, value: Option<Value>| {
        let mut o = target.clone();
        o["op"] = json!(op);
        o["key"] = json!(key);
        if let Some(v) = value {
            o["value"] = v;
        }
        o
    };
    let mut ops = vec![op("set", "kind", Some(json!(kind)))];
    for key in OWN {
        if !entry[*key].is_null() {
            ops.push(op("unset", key, None));
        }
    }
    for (key, start) in new {
        let kept = match *key {
            "diameter" => entry["waist_diameter"].as_f64(),
            "waist_diameter" => entry["diameter"].as_f64(),
            _ => None,
        };
        ops.push(op("set", key, Some(json!(kept.unwrap_or(*start)))));
    }
    ops
}

/// A proxy turned into another kind: its kind set and the keys of the old kind replaced
/// by the new one's (a plate's hole and size, a tube's bore and length; on a planar
/// layout a plate's `at` and a tube's `from` and `to`), so the design still reads.
pub fn proxy_kind(target: &Value, entry: &Value, kind: &str) -> Vec<Value> {
    let op = |op: &str, key: &str, value: Option<Value>| {
        let mut o = target.clone();
        o["op"] = json!(op);
        o["key"] = json!(key);
        if let Some(v) = value {
            o["value"] = v;
        }
        o
    };
    let planar = entry["at"].is_number() || entry["from"].is_number();
    let mut ops = vec![op("set", "kind", Some(json!(kind)))];
    let unset = |ops: &mut Vec<Value>, keys: &[&str]| {
        for k in keys {
            if !entry[*k].is_null() {
                ops.push(op("unset", k, None));
            }
        }
    };
    match kind {
        "plate" => {
            unset(&mut ops, &["inner_diameter", "length", "from", "to"]);
            ops.push(op("set", "hole_diameter", Some(json!(5.0))));
            ops.push(op("set", "size", Some(json!(30.0))));
            if planar {
                ops.push(op("set", "at", Some(entry["from"].clone())));
            }
        }
        "tube" => {
            unset(&mut ops, &["hole_diameter", "size", "at", "edge"]);
            // A tube does not open and close.
            for dof in entry["dof"].as_array().into_iter().flatten() {
                if dof["kind"] == "opening" {
                    ops.push(json!({ "op": "remove_dof", "dof": dof["name"] }));
                }
            }
            ops.push(op("set", "inner_diameter", Some(json!(25.4))));
            if planar {
                let at = entry["at"].as_f64().unwrap_or(0.0);
                ops.push(op("set", "from", Some(tidy(at))));
                ops.push(op("set", "to", Some(tidy(at + 50.0))));
            } else {
                ops.push(op("set", "length", Some(json!(50.0))));
            }
        }
        _ => return Vec::new(),
    }
    ops
}

/// Aim, for an item with an axis: where the light comes from (any other item) and, for
/// a mirror, where it should go; returns the `set` of its axis. A mirror's axis halves
/// the turn ([`aim`]), anything else faces along the light ([`facing`]).
#[allow(clippy::too_many_arguments)]
fn aim_editor(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    target: &Value,
    entry: &Value,
    origin: V3,
    mirror: bool,
    context: &Context,
) -> Option<Value> {
    let own = entry["id"].as_str().unwrap_or_default();
    let others: Vec<&(String, V3)> = context.places.iter().filter(|(id, _)| id != own).collect();
    if others.is_empty() {
        return None;
    }
    let mut op = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("aim").color(DARK.text_dim))
            .on_hover_text(if mirror {
                "Set its axis from where the light comes from and where it should go"
            } else {
                "Turn it to face the light from an item"
            });
        let picks: &[(&str, &str)] = if mirror {
            &[("light from", "from"), ("to", "to")]
        } else {
            &[("light from", "from")]
        };
        for &(label, key) in picks {
            ui.label(RichText::new(label).color(DARK.text_dim).size(11.0));
            let path = format!("{base}/aim/{key}");
            let current = drafts.texts.get(&path).cloned().unwrap_or_default();
            egui::ComboBox::from_id_salt(&path)
                .selected_text(if current.is_empty() { "…" } else { &current })
                .width(70.0)
                .show_ui(ui, |ui| {
                    for (id, _) in &others {
                        if ui.selectable_label(*id == current, id.as_str()).clicked() {
                            drafts.texts.insert(path.clone(), id.clone());
                        }
                    }
                });
        }
        let place = |key: &str| {
            let id = drafts.texts.get(&format!("{base}/aim/{key}"))?;
            others.iter().find(|(o, _)| o == id).map(|(_, p)| *p)
        };
        let (from, to) = (place("from"), place("to"));
        let ready = from.is_some() && (to.is_some() || !mirror);
        if ui
            .add_enabled(ready, egui::Button::new("Aim"))
            .on_hover_text(if mirror {
                "Turn it so the light from the first goes to the second"
            } else {
                "Turn it to face the light from that item"
            })
            .clicked()
        {
            let from = from.unwrap_or_default();
            let axis = if mirror {
                aim(from, origin, to.unwrap_or_default())
            } else {
                facing(from, origin)
            };
            match axis {
                Some(axis) => {
                    let mut set = target.clone();
                    set["op"] = json!("set");
                    set["key"] = json!("axis");
                    set["value"] = json!(axis.map(tidy));
                    op = Some(set);
                    drafts.texts.remove(&format!("{base}/aim/note"));
                }
                None => {
                    drafts.texts.insert(
                        format!("{base}/aim/note"),
                        if mirror {
                            "No mirror lets light go straight on, or aims at its own place"
                        } else {
                            "That item stands at its own place"
                        }
                        .into(),
                    );
                }
            }
        }
    });
    if let Some(note) = drafts.texts.get(&format!("{base}/aim/note")) {
        ui.label(RichText::new(note).color(DARK.warning).size(11.0));
    }
    op
}

/// Every group of a design: those items are in and those `[[group]]` declares, sorted.
pub fn groups_of(design: &Value) -> Vec<String> {
    let mut groups: Vec<String> = ["element", "source", "detector", "proxy"]
        .iter()
        .filter_map(|t| design[*t].as_array())
        .flatten()
        .filter_map(|e| e["group"].as_str())
        .chain(
            design["group"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| g["id"].as_str()),
        )
        .map(str::to_owned)
        .collect();
    groups.sort();
    groups.dedup();
    groups
}

/// The group an entry is in: none, one of the design's, or a new one typed.
fn group_field(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Option<Value> {
    let current = entry["group"].as_str();
    let mut op = target.clone();
    let mut chosen: Option<Option<String>> = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("group").color(DARK.text_dim))
            .on_hover_text("Items in a group move together: Move on any of them moves all");
        egui::ComboBox::from_id_salt(format!("{base}/group"))
            .selected_text(current.unwrap_or("none"))
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_none(), "none").clicked() {
                    chosen = Some(None);
                }
                for g in &context.groups {
                    if ui
                        .selectable_label(current == Some(g.as_str()), g)
                        .clicked()
                    {
                        chosen = Some(Some(g.clone()));
                    }
                }
            });
        let path = format!("{base}/group/new");
        if let Some(typed) = text(ui, drafts, &path, "", 90.0) {
            let typed = typed.trim().to_owned();
            if !typed.is_empty() {
                chosen = Some(Some(typed));
            }
        }
        ui.label(
            RichText::new("or a new one")
                .color(DARK.text_dim)
                .size(11.0),
        );
    });
    match chosen? {
        None if current.is_some() => {
            op["op"] = json!("unset");
            op["key"] = json!("group");
            Some(op)
        }
        Some(g) if current != Some(g.as_str()) => {
            op["op"] = json!("set");
            op["key"] = json!("group");
            op["value"] = json!(g);
            Some(op)
        }
        _ => None,
    }
}

/// The names of a list's numbers, by its key: `hole` [column, row], a size [width,
/// height], a vector [x, y, z].
fn component_names(key: &str, count: usize) -> &'static [&'static str] {
    match (key, count) {
        ("hole" | "corner", 2) => &["column", "row"],
        ("size", 2) => &["width", "height"],
        ("pixels", 2) => &["across", "up"],
        ("offset", 2) => &["x", "y"],
        (_, 3) => &["x", "y", "z"],
        _ => &[],
    }
}

/// The unit of a key's numbers, shown after its field.
fn unit(key: &str) -> Option<&'static str> {
    Some(match key {
        "at" | "height" | "diameter" | "clear_aperture" | "focal_length" | "working_distance"
        | "pupil_distance" | "tube_lens" | "parfocal_distance" | "front_diameter"
        | "inner_diameter" | "hole_diameter" | "length" | "waist_diameter" | "core_diameter"
        | "thickness" | "size" | "pitch" | "edge" => "mm",
        "wavelength_um" => "µm",
        "power_w" => "W",
        "magnification" => "×",
        "fold" | "half_angle_deg" => "°",
        _ => return None,
    })
}

/// A number rounded to 1e-9, and whole when it is whole (holes stay `[4, 0]`).
pub fn tidy(v: f64) -> Value {
    let r = (v * 1e9).round() / 1e9;
    if r.fract() == 0.0 && r.abs() < 1e15 {
        json!(r as i64)
    } else {
        json!(r)
    }
}

/// The position of an entry (mm, scene frame): on a table layout X, Y and Z to type,
/// written back as its hole and height; otherwise as the scene placed it, to read.
fn position(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    target: &Value,
    entry: &Value,
    origin: Option<V3>,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let table = context
        .pitch
        .filter(|_| entry["hole"].is_array() && entry["height"].is_number());
    if table.is_none() && origin.is_none() {
        return operations;
    }
    ui.label(RichText::new("Position").strong());
    egui::Grid::new(format!("position-{base}"))
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| match table {
            Some(pitch) => {
                let hole = [
                    entry["hole"][0].as_f64().unwrap_or(0.0),
                    entry["hole"][1].as_f64().unwrap_or(0.0),
                ];
                let height = entry["height"].as_f64().unwrap_or(0.0);
                for (k, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                    ui.label(RichText::new(label).color(DARK.text_dim));
                    let current = if k < 2 { hole[k] * pitch } else { height };
                    let path = format!("{base}/position/{k}");
                    if let Some(v) = number(ui, drafts, &path, current) {
                        let mut op = target.clone();
                        op["op"] = json!("set");
                        if k < 2 {
                            let mut new = hole;
                            new[k] = v / pitch;
                            op["key"] = json!("hole");
                            op["value"] = json!([tidy(new[0]), tidy(new[1])]);
                        } else {
                            op["key"] = json!("height");
                            op["value"] = tidy(v);
                        }
                        operations.push(op);
                    }
                    ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
                    ui.end_row();
                }
            }
            None => {
                let p = origin.unwrap_or([0.0; 3]);
                for (k, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                    ui.label(RichText::new(label).color(DARK.text_dim));
                    ui.label(format!("{:.3}", p[k] + 0.0));
                    ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
                    ui.end_row();
                }
            }
        });
    if table.is_some() {
        ui.label(
            RichText::new("X and Y move it by holes (fractions allowed), Z is its height")
                .color(DARK.text_dim)
                .size(11.0),
        );
    }
    ui.add_space(4.0);
    operations
}

/// The editor of one entry and its degrees of freedom; returns the operations to apply.
///
/// `origin` is where the scene placed it (mm), shown as its position; `lens` a lens's
/// properties from `view`.
#[allow(clippy::too_many_arguments)]
pub fn entry(
    ui: &mut Ui,
    drafts: &mut Drafts,
    table: &str,
    entry: &Value,
    index: usize,
    context: &Context,
    origin: Option<V3>,
    lens: Option<&Value>,
    objective: Option<&Value>,
) -> Vec<Value> {
    let target = selector(table, entry, index);
    let base = format!(
        "{table}/{}",
        entry["id"].as_str().unwrap_or(&index.to_string())
    );
    let mut operations = Vec::new();
    // Its name first.
    if let Some(id) = entry["id"].as_str() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("name").color(DARK.text_dim));
            if let Some(typed) = text(ui, drafts, &format!("{base}/id"), id, 160.0) {
                let mut op = target.clone();
                op["op"] = json!("set");
                op["key"] = json!("id");
                op["value"] = json!(typed.trim());
                operations.push(op);
            }
        });
    }
    // A lens's own editor next: its type, focal length, radii, thickness, glass, size.
    let prescribed = table == "element" && entry["surfaces"].is_array();
    if table == "element" && (prescribed || lens.is_some()) {
        operations.extend(lens_editor(ui, drafts, &base, &target, entry, lens));
    }
    operations.extend(position(ui, drafts, &base, &target, entry, origin, context));
    if ["element", "detector", "proxy"].contains(&table) && entry["axis"].is_array() {
        if let Some(at) = origin {
            let mirror = table == "element" && entry["kind"] == "mirror";
            operations.extend(aim_editor(
                ui, drafts, &base, &target, entry, at, mirror, context,
            ));
        }
    }
    if ["element", "source", "detector", "proxy"].contains(&table) && entry["id"].is_string() {
        operations.extend(group_field(ui, drafts, &base, &target, entry, context));
    }
    if ["element", "source", "detector"].contains(&table) && entry["id"].is_string() {
        operations.extend(mount_field(ui, &base, &target, entry, context));
    }
    if table == "source" && entry["id"].is_string() {
        operations.extend(spectrum_field(ui, drafts, &base, &target, entry, context));
        operations.extend(ray_colour_field(ui, &base, &target, entry));
    }
    let stops =
        !(entry["passive"].as_bool() == Some(true) || entry["returning"].as_bool() == Some(true));
    if table == "detector" && entry["id"].is_string() && stops {
        operations.extend(response_field(ui, &base, &target, entry, context));
    }
    if table == "cube" {
        operations.extend(cube_optics(ui, &base, &target, entry, context));
    }
    if table == "light_path" {
        operations.extend(light_path_editor(ui, &target, entry, context));
    }
    // A term on a detector: on the sources' direct light, or on a dye's.
    let on_light = table == "merit" && on_detector_light(entry);
    if on_light {
        operations.extend(merit_light_field(ui, &base, &target, entry, context));
    }
    // On a table layout the height is the position's Z.
    let shown_as_z = context.pitch.is_some() && entry["hole"].is_array();
    egui::Grid::new(format!("entry-{base}"))
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for key in keys(entry) {
                if (shown_as_z && key == "height")
                    || ["group", "id", "mount"].contains(&key.as_str())
                    || (on_light && ["emission", "source"].contains(&key.as_str()))
                {
                    continue;
                }
                let in_lens_editor = matches!(
                    key.as_str(),
                    "surfaces" | "thickness" | "material" | "diameter" | "clear_aperture"
                );
                if prescribed && in_lens_editor {
                    continue;
                }
                if table == "element" && entry["library"].is_string() && key == "reversed" {
                    continue;
                }
                // Edited above.
                let own = match table {
                    "source" => [
                        "spectrum_table",
                        "wavelength_um",
                        "line_width_nm",
                        "ray_colour",
                    ]
                    .contains(&key.as_str()),
                    "cube" => ["exciter", "beamsplitter", "emitter"].contains(&key.as_str()),
                    "detector" => stops && key == "quantum_efficiency",
                    "light_path" => ["sources", "detectors"].contains(&key.as_str()),
                    _ => false,
                };
                if own {
                    continue;
                }
                ui.label(RichText::new(&key).color(DARK.text_dim));
                let path = format!("{base}/{key}");
                if let Some(value) = field(ui, drafts, &path, table, &key, &entry[&key], context) {
                    if table == "element" && key == "kind" && !context.sidecar {
                        operations.extend(element_kind(
                            &target,
                            entry,
                            value.as_str().unwrap_or(""),
                        ));
                        ui.label("");
                        ui.end_row();
                        continue;
                    }
                    if table == "source" && key == "kind" {
                        operations.extend(source_kind(
                            &target,
                            entry,
                            value.as_str().unwrap_or(""),
                        ));
                        ui.label("");
                        ui.end_row();
                        continue;
                    }
                    if table == "proxy" && key == "kind" {
                        operations.extend(proxy_kind(&target, entry, value.as_str().unwrap_or("")));
                        ui.label("");
                        ui.end_row();
                        continue;
                    }
                    let mut op = target.clone();
                    op["op"] = json!("set");
                    op["key"] = json!(key);
                    op["value"] = value;
                    operations.push(op);
                }
                match unit(&key) {
                    Some(u) => ui.label(RichText::new(u).color(DARK.text_dim).size(11.0)),
                    None => ui.label(""),
                };
                ui.end_row();
            }
        });
    // A sample's dyes (M22c).
    if table == "element" && entry["kind"] == "sample" {
        if let Some(id) = entry["id"].as_str() {
            ui.add_space(6.0);
            operations.extend(fluorescence_editor(ui, drafts, &base, id, entry, context));
        }
    }
    // What an objective's values give (M22a), to read.
    if let Some(o) = objective {
        let shown = |key: &str| o[key].as_f64().map_or("—".into(), |v| format!("{v:.3} mm"));
        egui::Grid::new(format!("objective-{base}"))
            .num_columns(2)
            .spacing([10.0, 2.0])
            .show(ui, |ui| {
                for (label, key, help) in [
                    (
                        "focal length",
                        "focal_length_mm",
                        "the tube lens over the magnification",
                    ),
                    (
                        "back aperture",
                        "back_aperture_mm",
                        "its diameter, 2 f · NA, at the pupil plane",
                    ),
                    (
                        "pupil distance",
                        "pupil_distance_mm",
                        "from the pupil plane to the front; at the shoulder unless the design says",
                    ),
                ] {
                    ui.label(RichText::new(label).color(DARK.text_dim))
                        .on_hover_text(help);
                    ui.label(shown(key));
                    ui.end_row();
                }
            });
    }
    // A detector can be made returning even when the file does not say (M17e).
    if table == "detector" && entry["returning"].is_null() {
        let mut on = false;
        if ui
            .checkbox(&mut on, "returning")
            .on_hover_text("Stops nothing and weighs the light coming back across it (backscatter); placed in the beam, it compares that with the light going through")
            .changed()
        {
            let mut op = target.clone();
            op["op"] = json!("set");
            op["key"] = json!("returning");
            op["value"] = json!(true);
            operations.push(op);
        }
    }
    if WITH_DOFS.contains(&table) && entry["id"].is_string() {
        ui.add_space(6.0);
        operations.extend(dofs(ui, drafts, table, entry, &base, context));
    }
    ui.add_space(4.0);
    let what = if context.sidecar && table == "element" {
        "Untag"
    } else {
        "Remove"
    };
    if ui
        .small_button(format!("{what} {}", entry["id"].as_str().unwrap_or(table)))
        .on_hover_text("Take it out of the design (Undo puts it back)")
        .clicked()
    {
        let mut op = target;
        op["op"] = json!("remove");
        operations.push(op);
    }
    operations
}

/// A light path's sources (those turned off too) and, for an imaging path, its detectors,
/// as check boxes (M22c): none checked means every detector.
fn light_path_editor(ui: &mut Ui, target: &Value, entry: &Value, context: &Context) -> Vec<Value> {
    let mut operations = Vec::new();
    let listed = |key: &str| -> Vec<String> {
        entry[key]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut set = |key: &str, list: Vec<String>| {
        let mut op = target.clone();
        if list.is_empty() {
            op["op"] = json!("unset");
            op["key"] = json!(key);
        } else {
            op["op"] = json!("set");
            op["key"] = json!(key);
            op["value"] = json!(list);
        }
        operations.push(op);
    };
    let sources = listed("sources");
    ui.label(RichText::new("sources on together").color(DARK.text_dim));
    ui.horizontal_wrapped(|ui| {
        for id in &context.sources {
            let mut on = sources.contains(id);
            if ui.checkbox(&mut on, id).changed() {
                let list: Vec<String> = context
                    .sources
                    .iter()
                    .filter(|s| if *s == id { on } else { sources.contains(s) })
                    .cloned()
                    .collect();
                if !list.is_empty() {
                    set("sources", list);
                }
            }
        }
    });
    if entry["purpose"] == "image" {
        let detectors = listed("detectors");
        ui.label(RichText::new("imaged on (none: every detector)").color(DARK.text_dim));
        ui.horizontal_wrapped(|ui| {
            for id in &context.detectors {
                let mut on = detectors.contains(id);
                if ui.checkbox(&mut on, id).changed() {
                    let list: Vec<String> = context
                        .detectors
                        .iter()
                        .filter(|d| if *d == id { on } else { detectors.contains(d) })
                        .cloned()
                        .collect();
                    set("detectors", list);
                }
            }
        });
    }
    operations
}

/// A sample's dyes (M22c): those in it, with their concentration in each layer; the
/// design's other dyes to add to it; a made-up test dye of Gaussian excitation and emission;
/// and a dye imported from a file (the window's `import-dye` request).
fn fluorescence_editor(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    sample: &str,
    entry: &Value,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let layers = entry["layers"].as_array().map_or(1, Vec::len).max(1);
    let set_concentrations = |dye: &str, list: Vec<Value>| {
        if list.is_empty() {
            json!({ "op": "unset", "table": "fluorophore", "id": dye, "key": "concentrations" })
        } else {
            json!({ "op": "set", "table": "fluorophore", "id": dye, "key": "concentrations", "value": list })
        }
    };
    ui.label(RichText::new("Fluorescence").strong());
    let mut others = Vec::new();
    egui::Grid::new(format!("{base}/dyes"))
        .num_columns(4)
        .spacing([8.0, 3.0])
        .show(ui, |ui| {
            for dye in &context.fluorophores {
                let Some(id) = dye["id"].as_str() else {
                    continue;
                };
                let all: Vec<Value> = dye["concentrations"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let here: Vec<(usize, &Value)> = all
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c["sample"] == sample)
                    .collect();
                if here.is_empty() {
                    others.push(id.to_owned());
                    continue;
                }
                for (k, c) in here {
                    let layer = c["layer"].as_u64().unwrap_or(1);
                    let label = if dye["gaussian"].is_object() {
                        format!("{id} (test dye)")
                    } else {
                        id.to_owned()
                    };
                    ui.label(label);
                    ui.label(RichText::new(format!("layer {layer}")).color(DARK.text_dim));
                    let now = c["micromolar"].as_f64().unwrap_or(0.0);
                    if let Some(v) = number(ui, drafts, &format!("{base}/dyes/{id}/{k}"), now) {
                        if v >= 0.0 {
                            let mut list = all.clone();
                            list[k]["micromolar"] = tidy(v);
                            operations.push(set_concentrations(id, list));
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("µM").color(DARK.text_dim).size(11.0));
                        if ui
                            .small_button("Take out")
                            .on_hover_text(
                                "Take this dye out of this layer (it stays in the design)",
                            )
                            .clicked()
                        {
                            let mut list = all.clone();
                            list.remove(k);
                            operations.push(set_concentrations(id, list));
                        }
                    });
                    ui.end_row();
                }
            }
        });
    // The design's other dyes, into the last layer (water under a cover glass) at 1 µM.
    for id in others {
        if ui
            .small_button(format!("Add {id}"))
            .on_hover_text("Put this dye in the sample's last layer at 1 µM; change it above")
            .clicked()
        {
            let dye = context
                .fluorophores
                .iter()
                .find(|d| d["id"] == id.as_str())
                .cloned()
                .unwrap_or_default();
            let mut list: Vec<Value> = dye["concentrations"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            list.push(json!({ "sample": sample, "layer": layers, "micromolar": 1.0 }));
            operations.push(set_concentrations(&id, list));
        }
    }
    // A made-up test dye.
    egui::CollapsingHeader::new("Add a test dye")
        .id_salt(format!("{base}/test-dye"))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Made up, to try a filter set: excitation and emission as Gaussians")
                    .color(DARK.text_dim)
                    .size(11.0),
            );
            let mut value = |ui: &mut Ui, key: &str, label: &str, unit: &str, start: f64| {
                ui.label(RichText::new(label).color(DARK.text_dim));
                let path = format!("{base}/test-dye/{key}");
                let now = drafts.kept(&path).unwrap_or(start);
                if let Some(v) = number(ui, drafts, &path, now) {
                    drafts.keep(&path, v);
                }
                ui.label(RichText::new(unit).color(DARK.text_dim).size(11.0));
                ui.end_row();
                drafts.kept(&path).unwrap_or(start)
            };
            let mut values = Vec::new();
            egui::Grid::new(format!("{base}/test-dye-grid"))
                .num_columns(3)
                .spacing([8.0, 3.0])
                .show(ui, |ui| {
                    for (key, label, unit, start) in TEST_DYE {
                        values.push(value(ui, key, label, unit, *start));
                    }
                });
            if ui
                .button("Add the test dye")
                .on_hover_text("A [[fluorophore]] with `gaussian` excitation and emission, in the sample's last layer")
                .clicked()
            {
                let taken = |id: &str| context.fluorophores.iter().any(|d| d["id"] == id);
                let id = (1..)
                    .map(|k| if k == 1 { "test".to_owned() } else { format!("test{k}") })
                    .find(|id| !taken(id))
                    .unwrap_or_default();
                let v = |k: usize| tidy(values[k]);
                operations.push(json!({
                    "op": "add",
                    "table": "fluorophore",
                    "entry": [
                        ["id", id],
                        ["gaussian", { "excitation_nm": [v(0), v(1)], "emission_nm": [v(2), v(3)] }],
                        ["quantum_yield", v(4)],
                        ["extinction_coefficient", v(5)],
                        ["concentrations", [{ "sample": sample, "layer": layers, "micromolar": v(6) }]],
                    ],
                }));
            }
        });
    if ui
        .small_button("Import a dye…")
        .on_hover_text("An FPbase spectra file (JSON), or a table of spectra, added to the design and to this sample")
        .clicked()
    {
        operations.push(json!({ "op": "import-dye", "sample": sample, "layer": layers }));
    }
    operations
}

/// The test dye's values: key, label, unit and where they start.
const TEST_DYE: &[(&str, &str, &str, f64)] = &[
    ("excitation_peak", "excitation peak", "nm", 488.0),
    ("excitation_width", "excitation FWHM", "nm", 30.0),
    ("emission_peak", "emission peak", "nm", 515.0),
    ("emission_width", "emission FWHM", "nm", 40.0),
    ("quantum_yield", "quantum yield", "", 0.8),
    (
        "extinction",
        "extinction at the peak",
        "L/(mol cm)",
        50000.0,
    ),
    ("micromolar", "concentration", "µM", 1.0),
];

/// In an `import-curve` request's edits, the value the window replaces with the imported
/// curve, `{ curve = "<its name>" }`.
pub const IMPORTED: &str = "<imported curve>";

/// A detector's response (`quantum_efficiency`): none, so it measures the light arriving; an
/// imported curve; or one imported from a file here (the window's `import-curve` request).
fn response_field(
    ui: &mut Ui,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let op = |op: &str, value: Option<Value>| {
        let mut o = target.clone();
        o["op"] = json!(op);
        o["key"] = json!("quantum_efficiency");
        if let Some(v) = value {
            o["value"] = v;
        }
        o
    };
    let written = &entry["quantum_efficiency"];
    let current = written["curve"].as_str();
    let shown = match (current, written["value"].as_f64()) {
        (Some(name), _) => name.to_owned(),
        (None, Some(value)) => format!("constant {value}"),
        _ if written.is_null() => "none: the light arriving".to_owned(),
        _ => "points in the design".to_owned(),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("response").color(DARK.text_dim)).on_hover_text(
            "The quantum efficiency a camera counts photons by; none measures the light arriving",
        );
        egui::ComboBox::from_id_salt(format!("{base}/response"))
            .selected_text(&shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(written.is_null(), "none: the light arriving")
                    .clicked()
                    && !written.is_null()
                {
                    operations.push(op("unset", None));
                }
                for name in context.curves_of("detector") {
                    if ui.selectable_label(current == Some(name), name).clicked()
                        && current != Some(name)
                    {
                        operations.push(op("set", Some(json!({ "curve": name }))));
                    }
                }
                ui.separator();
                if ui
                    .selectable_label(false, "Import a response…")
                    .on_hover_text(
                        "A table of wavelength and quantum efficiency, kept in your parts library",
                    )
                    .clicked()
                {
                    let then = vec![op("set", Some(json!(IMPORTED)))];
                    operations
                        .push(json!({ "op": "import-curve", "kind": "detector", "then": then }));
                }
            });
    });
    operations
}

/// How a source's rays are coloured (`ray_colour`, M22b): by how each ended (the
/// default, not written) or by its wavelength.
/// Whether a merit term is measured on the light reaching a detector, which can be a
/// dye's (`emission`).
pub fn on_detector_light(term: &Value) -> bool {
    matches!(
        term["kind"].as_str(),
        Some("focus" | "centring" | "pointing" | "collimation" | "diameter")
    )
}

/// The light a merit term on a detector is measured on: the sources' direct light, or a
/// dye's (`emission`) from where a source excites it (`source`; the first that does when
/// not given).
fn merit_light_field(
    ui: &mut Ui,
    base: &str,
    target: &Value,
    entry: &Value,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let op = |kind: &str, key: &str, value: Option<&str>| {
        let mut op = target.clone();
        op["op"] = json!(kind);
        op["key"] = json!(key);
        if let Some(v) = value {
            op["value"] = json!(v);
        }
        op
    };
    let dyes: Vec<&str> = context
        .fluorophores
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    let now = entry["emission"].as_str();
    if dyes.is_empty() && now.is_none() {
        return operations;
    }
    let named = |dye: Option<&str>| match dye {
        None => "the sources' direct light".to_owned(),
        Some(d) => format!("dye {d}'s light"),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("light").color(DARK.text_dim)).on_hover_text(
            "The sources' direct light: their main paths, not light reflected off them. A dye's light: what it gives off from the middle of what a source excites, over the cone the objective takes in, at its emission's peak; the same light drawn dashed",
        );
        egui::ComboBox::from_id_salt(format!("{base}/emission"))
            .selected_text(named(now))
            .show_ui(ui, |ui| {
                for dye in std::iter::once(None).chain(dyes.iter().map(|d| Some(*d))) {
                    if ui.selectable_label(now == dye, named(dye)).clicked() && now != dye {
                        match dye {
                            Some(d) => operations.push(op("set", "emission", Some(d))),
                            None => {
                                operations.push(op("unset", "emission", None));
                                if entry["source"].is_string() {
                                    operations.push(op("unset", "source", None));
                                }
                            }
                        }
                    }
                }
            });
    });
    if now.is_some() {
        let source = entry["source"].as_str();
        let named = |s: Option<&str>| s.unwrap_or("the first that excites it").to_owned();
        ui.horizontal(|ui| {
            ui.label(RichText::new("excited by").color(DARK.text_dim));
            egui::ComboBox::from_id_salt(format!("{base}/source"))
                .selected_text(named(source))
                .show_ui(ui, |ui| {
                    let choices = std::iter::once(None)
                        .chain(context.sources.iter().map(|s| Some(s.as_str())));
                    for s in choices {
                        if ui.selectable_label(source == s, named(s)).clicked() && source != s {
                            operations.push(match s {
                                Some(s) => op("set", "source", Some(s)),
                                None => op("unset", "source", None),
                            });
                        }
                    }
                });
        });
    }
    operations
}

fn ray_colour_field(ui: &mut Ui, base: &str, target: &Value, entry: &Value) -> Vec<Value> {
    let mut operations = Vec::new();
    let now = entry["ray_colour"].as_str().unwrap_or("end");
    ui.horizontal(|ui| {
        ui.label(RichText::new("rays coloured by").color(DARK.text_dim))
            .on_hover_text("View › Colour by Wavelength colours every source's rays by wavelength");
        egui::ComboBox::from_id_salt(format!("{base}/ray_colour"))
            .selected_text(if now == "wavelength" {
                "wavelength"
            } else {
                "how they ended"
            })
            .show_ui(ui, |ui| {
                for (value, label) in [("end", "how they ended"), ("wavelength", "wavelength")] {
                    if ui.selectable_label(now == value, label).clicked() && now != value {
                        let mut op = target.clone();
                        if value == "end" {
                            op["op"] = json!("unset");
                            op["key"] = json!("ray_colour");
                        } else {
                            op["op"] = json!("set");
                            op["key"] = json!("ray_colour");
                            op["value"] = json!(value);
                        }
                        operations.push(op);
                    }
                }
            });
    });
    operations
}

/// The breadboard of a table layout (`[table]`): its pitch and size in holes, and the
/// hole at its corner. A board the file does not size is fitted around the items, and
/// can be kept as it is.
pub fn board(ui: &mut Ui, drafts: &mut Drafts, board: &crate::board::Board) -> Vec<Value> {
    let mut operations = Vec::new();
    let set = |key: &str, value: Value| json!({ "op": "set", "section": "table", "key": key, "value": value });
    ui.label(RichText::new("Breadboard").strong().size(14.0));
    egui::Grid::new("breadboard")
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new("pitch").color(DARK.text_dim));
            if let Some(v) = number(ui, drafts, "table/pitch", board.pitch) {
                if v > 0.0 {
                    operations.push(set("pitch", tidy(v)));
                }
            }
            ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
            ui.end_row();
            for (key, current, unit) in [
                ("columns", board.columns, "holes along x"),
                ("rows", board.rows, "holes along y"),
            ] {
                ui.label(RichText::new(key).color(DARK.text_dim));
                if let Some(v) = number(ui, drafts, &format!("table/{key}"), current as f64) {
                    let v = v.round().max(1.0) as i64;
                    if board.given {
                        operations.push(set(key, json!(v)));
                    } else {
                        // Sizing one side keeps the fitted size of the others.
                        operations.push(set("columns", json!(board.columns)));
                        operations.push(set("rows", json!(board.rows)));
                        operations.push(set("corner", json!([board.corner.0, board.corner.1])));
                        operations.push(set(key, json!(v)));
                    }
                }
                ui.label(RichText::new(unit).color(DARK.text_dim).size(11.0));
                ui.end_row();
            }
            ui.label(RichText::new("corner").color(DARK.text_dim));
            ui.horizontal(|ui| {
                for (k, name) in ["column", "row"].into_iter().enumerate() {
                    ui.label(RichText::new(name).color(DARK.text_dim).size(11.0));
                    let current = if k == 0 {
                        board.corner.0
                    } else {
                        board.corner.1
                    };
                    if let Some(v) =
                        number(ui, drafts, &format!("table/corner/{k}"), current as f64)
                    {
                        let mut corner = [board.corner.0, board.corner.1];
                        corner[k] = v.round() as i64;
                        if !board.given {
                            operations.push(set("columns", json!(board.columns)));
                            operations.push(set("rows", json!(board.rows)));
                        }
                        operations.push(set("corner", json!(corner)));
                    }
                }
            });
            ui.label(
                RichText::new("the hole at its corner")
                    .color(DARK.text_dim)
                    .size(11.0),
            );
            ui.end_row();
        });
    let ((x0, x1), (y0, y1)) = board.extent();
    ui.label(
        RichText::new(format!(
            "{:.0} × {:.0} mm, from ({x0:.1}, {y0:.1}) to ({x1:.1}, {y1:.1}) mm",
            x1 - x0,
            y1 - y0
        ))
        .color(DARK.text_dim),
    );
    if !board.given {
        ui.label(
            RichText::new("Not sized in the file: drawn around the items with two holes to spare")
                .color(DARK.text_dim)
                .size(11.0),
        );
        if ui
            .button("Keep this size")
            .on_hover_text("Write these columns, rows and corner into the file's [table]")
            .clicked()
        {
            operations.push(set("columns", json!(board.columns)));
            operations.push(set("rows", json!(board.rows)));
            operations.push(set("corner", json!([board.corner.0, board.corner.1])));
        }
    }
    operations
}

/// A radius as a file writes it: a number, or "inf" for flat.
fn radius_value(r: f64) -> Value {
    if r.is_finite() {
        tidy((r * 1e4).round() / 1e4)
    } else {
        json!("inf")
    }
}

/// A radius as written: a number, or "inf" / "-inf".
fn radius_of(value: &Value) -> f64 {
    match value {
        Value::String(s) if s.starts_with('-') => f64::NEG_INFINITY,
        Value::String(_) => f64::INFINITY,
        v => v.as_f64().unwrap_or(f64::INFINITY),
    }
}

/// A number field with a label and unit in a grid row; the new value when changed.
fn row(
    ui: &mut Ui,
    drafts: &mut Drafts,
    path: &str,
    label: &str,
    help: &str,
    unit: &str,
    current: f64,
) -> Option<f64> {
    ui.label(RichText::new(label).color(DARK.text_dim))
        .on_hover_text(help);
    let changed = number(ui, drafts, path, current);
    ui.label(RichText::new(unit).color(DARK.text_dim).size(11.0));
    ui.end_row();
    changed
}

/// A lens's own editor, in the order a lens is chosen: its type; its focal length,
/// radius, centre thickness and glass, kept consistent (a change to one redesigns the
/// others: the radius follows the focal length, thickness and index; the focal length
/// follows the radius); its diameter and clear aperture, made smaller when the lens's
/// curvature leaves no edge; turned round by Flip. A lens of more glasses (a doublet) is
/// edited radius by radius; a library lens shows its properties and is flipped by
/// `reversed`.
fn lens_editor(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    target: &Value,
    entry: &Value,
    lens: Option<&Value>,
) -> Vec<Value> {
    use crate::lens::{Shape, Singlet};
    let mut operations = Vec::new();
    let set = |key: &str, value: Value| {
        let mut op = target.clone();
        op["op"] = json!("set");
        op["key"] = json!(key);
        op["value"] = value;
        op
    };
    let wavelength = lens.and_then(|l| l["wavelength_um"].as_f64());
    let shown = |key: &str| lens.and_then(|l| l[key].as_f64());
    ui.label(RichText::new("Lens").strong());

    // A library lens: what it is, turned round or not.
    if !entry["surfaces"].is_array() {
        egui::Grid::new(format!("lens-{base}"))
            .num_columns(3)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new("type").color(DARK.text_dim));
                ui.label(lens.and_then(|l| l["shape"].as_str()).unwrap_or("—"));
                ui.label("");
                ui.end_row();
                for (label, key) in [("f", "focal_length_mm"), ("fb", "back_focal_length_mm")] {
                    ui.label(RichText::new(label).color(DARK.text_dim));
                    ui.label(shown(key).map_or("—".into(), |v| format!("{v:.3}")));
                    ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
                    ui.end_row();
                }
            });
        let reversed = entry["reversed"].as_bool().unwrap_or(false);
        if ui
            .button("Flip")
            .on_hover_text("Turn the lens round")
            .clicked()
        {
            operations.push(set("reversed", json!(!reversed)));
        }
        ui.label(
            RichText::new("Its prescription, size and coating come from the parts library")
                .color(DARK.text_dim)
                .size(11.0),
        );
        ui.add_space(4.0);
        return operations;
    }

    let surfaces: Vec<Value> = entry["surfaces"].as_array().cloned().unwrap_or_default();
    let thickness: Vec<Value> = entry["thickness"].as_array().cloned().unwrap_or_default();
    let material: Vec<Value> = entry["material"].as_array().cloned().unwrap_or_default();
    let diameter = entry["diameter"].as_f64().unwrap_or(25.4);
    let clear = entry["clear_aperture"].as_f64().unwrap_or(0.9 * diameter);
    let singlet_now = surfaces.len() == 2 && material.len() == 1;
    // The index: the glass's own number, else what the scene found at the wavelength.
    let n = material
        .first()
        .and_then(Value::as_f64)
        .or_else(|| lens.and_then(|l| l["indices"][0].as_f64()));
    let custom_path = format!("{base}/custom");
    let custom = !singlet_now || drafts.texts.get(&custom_path).is_some_and(|c| c == "yes");

    // Writes a singlet, keeping its diameter where its curvature leaves an edge.
    let write = |operations: &mut Vec<Value>, lens: Singlet, glass: Value| {
        operations.push(set(
            "surfaces",
            json!([{ "radius": radius_value(lens.r1) }, { "radius": radius_value(lens.r2) }]),
        ));
        operations.push(set("thickness", json!([tidy(lens.t)])));
        operations.push(set("material", json!([glass])));
        let largest = lens.max_diameter();
        if diameter > largest && largest > 0.0 {
            operations.push(set("diameter", tidy(largest)));
            operations.push(set(
                "clear_aperture",
                tidy((clear.min(0.9 * largest) * 10.0).floor() / 10.0),
            ));
        }
    };

    // The type.
    let now = singlet_now.then(|| Singlet {
        r1: radius_of(&surfaces[0]["radius"]),
        r2: radius_of(&surfaces[1]["radius"]),
        t: thickness.first().and_then(Value::as_f64).unwrap_or(4.0),
        n: n.unwrap_or(1.5),
    });
    let (shape, flipped) = now.map_or((Shape::Biconvex, false), |l| l.shape());
    let glass = material.first().cloned().unwrap_or(json!(1.5));
    let mut chosen: Option<Option<Shape>> = None;
    let mut achromat_chosen = false;
    let doublet = surfaces.len() == 3 && material.len() == 2;
    ui.horizontal(|ui| {
        ui.label(RichText::new("type").color(DARK.text_dim));
        let shown = if doublet {
            "cemented doublet"
        } else if custom {
            "custom (radius by radius)"
        } else {
            shape.name()
        };
        egui::ComboBox::from_id_salt(format!("{base}/type"))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for s in Shape::ALL {
                    if ui
                        .selectable_label(!custom && s == shape, s.name())
                        .clicked()
                    {
                        chosen = Some(Some(s));
                    }
                }
                if ui
                    .selectable_label(false, "achromat (cemented doublet)")
                    .on_hover_text(
                        "A crown and a flint glass cemented: one focal length for red and blue",
                    )
                    .clicked()
                {
                    achromat_chosen = true;
                }
                if ui
                    .selectable_label(custom && !doublet, "custom (radius by radius)")
                    .clicked()
                {
                    chosen = Some(None);
                }
            });
        if ui
            .button("Flip")
            .on_hover_text("Turn the lens round: its surfaces in the other order")
            .clicked()
        {
            if let Some(l) = now {
                write(&mut operations, l.flipped(), glass.clone());
            } else {
                let back = |v: &Value| {
                    let r = radius_of(&v["radius"]);
                    json!({ "radius": radius_value(if r.is_finite() { -r } else { r }) })
                };
                operations.push(set(
                    "surfaces",
                    json!(surfaces.iter().rev().map(back).collect::<Vec<_>>()),
                ));
                operations.push(set(
                    "thickness",
                    json!(thickness.iter().rev().cloned().collect::<Vec<_>>()),
                ));
                operations.push(set(
                    "material",
                    json!(material.iter().rev().cloned().collect::<Vec<_>>()),
                ));
            }
        }
    });
    match chosen {
        Some(None) => {
            drafts.texts.insert(custom_path.clone(), "yes".into());
        }
        Some(Some(new)) => {
            drafts.texts.remove(&custom_path);
            // Keep the focal length (100 mm for a lens without one), the thickness, glass.
            let base_lens = now.unwrap_or(Singlet {
                r1: 50.0,
                r2: -50.0,
                t: 4.0,
                n: n.unwrap_or(1.5),
            });
            let f = Some(base_lens.focal_length())
                .filter(|f| f.is_finite())
                .unwrap_or(100.0);
            let f = if new == Shape::Meniscus { f.abs() } else { f };
            match base_lens.design(
                new,
                f,
                flipped && !matches!(new, Shape::Biconvex | Shape::Biconcave),
            ) {
                Some(l) => write(&mut operations, l, glass.clone()),
                None => {
                    drafts.texts.insert(
                        format!("{base}/note"),
                        format!("No {} of f {f:.1} mm with this thickness", new.name()),
                    );
                }
            }
        }
        None => {}
    }

    // An achromat: from the lens's focal length (100 mm without one) and two glasses.
    let current_f = shown("focal_length_mm")
        .filter(|f| f.is_finite() && *f > 0.0)
        .or_else(|| {
            now.map(|l| l.focal_length().abs())
                .filter(|f| f.is_finite())
        })
        .unwrap_or(100.0);
    if achromat_chosen {
        drafts.texts.remove(&custom_path);
        operations.extend(write_achromat(
            drafts,
            base,
            &set,
            current_f,
            [
                (
                    DEFAULT_CROWN,
                    json!({ "nd": DEFAULT_CROWN.0, "vd": DEFAULT_CROWN.1 }),
                ),
                (
                    DEFAULT_FLINT,
                    json!({ "nd": DEFAULT_FLINT.0, "vd": DEFAULT_FLINT.1 }),
                ),
            ],
            [6.0, 2.5],
            diameter,
            clear,
        ));
    }
    if doublet && !achromat_chosen {
        operations.extend(achromat_editor(
            ui, drafts, base, &set, &thickness, &material, lens, current_f, diameter, clear,
        ));
    }
    if custom {
        operations.extend(prescription_editor(
            ui, drafts, base, &set, &surfaces, &thickness, &material,
        ));
    } else if let (Some(l), Some(n)) = (now, n) {
        let f = l.focal_length();
        egui::Grid::new(format!("lens-{base}")).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
            // Focal length: the radius follows.
            if let Some(v) = row(ui, drafts, &format!("{base}/f"), "f", "focal length, from the rear principal plane", "mm", (f * 1e4).round() / 1e4) {
                match l.design(shape, v, flipped) {
                    Some(new) => write(&mut operations, new, glass.clone()),
                    None => {
                        drafts.texts.insert(format!("{base}/note"), format!("No {} of f {v:.1} mm with this thickness", shape.name()));
                    }
                }
            }
            // The radius: one for plano and equi lenses (the focal length follows), two
            // for a meniscus.
            let curved = if l.r1.is_finite() { l.r1 } else { l.r2 };
            match shape {
                Shape::Meniscus => {
                    for (k, r) in [(1, l.r1), (2, l.r2)] {
                        if let Some(v) = row(ui, drafts, &format!("{base}/R{k}"), &format!("R{k}"), "radius of curvature, positive when its centre lies further along the light", "mm", r) {
                            if v != 0.0 {
                                let mut new = l;
                                if k == 1 { new.r1 = v } else { new.r2 = v }
                                write(&mut operations, new, glass.clone());
                            }
                        }
                    }
                }
                _ => {
                    if let Some(v) = row(ui, drafts, &format!("{base}/R"), "R", "radius of its curved surface (both, for an equi-convex or -concave lens)", "mm", curved.abs()) {
                        if v > 0.0 {
                            let sign1 = if l.r1.is_finite() { l.r1.signum() } else { 0.0 };
                            let sign2 = if l.r2.is_finite() { l.r2.signum() } else { 0.0 };
                            let new = Singlet {
                                r1: if sign1 == 0.0 { f64::INFINITY } else { sign1 * v },
                                r2: if sign2 == 0.0 { f64::INFINITY } else { sign2 * v },
                                ..l
                            };
                            write(&mut operations, new, glass.clone());
                        }
                    }
                }
            }
            // Thickness: the focal length is kept.
            if let Some(v) = row(ui, drafts, &format!("{base}/t"), "tc", "centre thickness", "mm", l.t) {
                if v > 0.0 {
                    let thicker = Singlet { t: v, ..l };
                    let new = thicker.design(shape, f, flipped).unwrap_or(thicker);
                    write(&mut operations, new, glass.clone());
                }
            }
            // The glass: a name (its index from the scene) or an index; with an index
            // typed, the focal length is kept.
            ui.label(RichText::new("glass").color(DARK.text_dim))
                .on_hover_text("a material name (bundled or imported, e.g. N-BK7) or a refractive index");
            let named = match &glass {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if let Some(typed) = text(ui, drafts, &format!("{base}/glass"), &named, 90.0) {
                let typed = typed.trim().to_owned();
                match typed.parse::<f64>() {
                    Ok(index) if index > 1.0 => {
                        let other = Singlet { n: index, ..l };
                        let new = other.design(shape, f, flipped).unwrap_or(other);
                        write(&mut operations, new, json!(index));
                    }
                    Ok(_) => {}
                    Err(_) => operations.push(set("material", json!([typed]))),
                }
            }
            ui.label(
                RichText::new(match wavelength {
                    Some(w) => format!("n {n:.4} at {w} µm"),
                    None => format!("n {n:.4}"),
                })
                .color(DARK.text_dim)
                .size(11.0),
            );
            ui.end_row();
            ui.label(RichText::new("fb").color(DARK.text_dim)).on_hover_text("back focal length, from the last surface");
            ui.label(shown("back_focal_length_mm").map_or("—".into(), |v| format!("{v:.3}")));
            ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
            ui.end_row();
        });
        ui.label(
            RichText::new(match (shape, flipped) {
                (Shape::PlanoConvex | Shape::PlanoConcave, false) => "curved side first",
                (Shape::PlanoConvex | Shape::PlanoConcave, true) => "flat side first",
                (Shape::Meniscus, false) => "convex side first",
                (Shape::Meniscus, true) => "concave side first",
                _ => "",
            })
            .color(DARK.text_dim)
            .size(11.0),
        );
    } else {
        ui.label(
            RichText::new("The glass's index is not known at this wavelength: type an index, or import the material")
                .color(DARK.warning)
                .size(11.0),
        );
    }
    if let Some(note) = drafts.texts.get(&format!("{base}/note")).cloned() {
        ui.label(RichText::new(note).color(DARK.warning).size(11.0));
    }

    // Its size: no larger than its curvature allows.
    let largest = now.map(|l| l.max_diameter());
    egui::Grid::new(format!("lens-size-{base}"))
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            if let Some(v) = row(
                ui,
                drafts,
                &format!("{base}/diameter"),
                "diameter",
                "mechanical diameter",
                "mm",
                diameter,
            ) {
                let v = match largest {
                    Some(m) if v > m && m > 0.0 => {
                        drafts.texts.insert(
                            format!("{base}/note"),
                            format!(
                                "Ø kept to {m} mm: beyond it the edge would be thinner than {} mm",
                                crate::lens::MIN_EDGE
                            ),
                        );
                        m
                    }
                    _ => v,
                };
                if v > 0.0 {
                    operations.push(set("diameter", tidy(v)));
                    if clear > v {
                        operations.push(set("clear_aperture", tidy(v)));
                    }
                }
            }
            if let Some(v) = row(
                ui,
                drafts,
                &format!("{base}/clear"),
                "clear aperture",
                "the part light may pass, at most the diameter",
                "mm",
                clear,
            ) {
                if v > 0.0 {
                    operations.push(set("clear_aperture", tidy(v.min(diameter))));
                }
            }
        });
    if let Some(m) = largest.filter(|m| *m < 1000.0) {
        ui.label(
            RichText::new(format!(
                "at most Ø{m} mm for an edge of {} mm",
                crate::lens::MIN_EDGE
            ))
            .color(DARK.text_dim)
            .size(11.0),
        );
    }
    if !operations.is_empty() {
        drafts.texts.remove(&format!("{base}/note"));
    }
    ui.add_space(4.0);
    operations
}

/// The glasses an achromat starts from: a crown (nd 1.5168, Vd 64.17) and a dense flint
/// (nd 1.6727, Vd 32.25), typical catalogue values.
pub const DEFAULT_CROWN: (f64, f64) = (1.5168, 64.17);
pub const DEFAULT_FLINT: (f64, f64) = (1.6727, 32.25);

/// Writes an achromat of focal length `f` from two glasses, each (nd, Vd) with what to
/// write as its material, and two thicknesses; its diameter kept where both glasses keep
/// an edge. A note when no achromat comes of it.
#[allow(clippy::too_many_arguments)]
fn write_achromat(
    drafts: &mut Drafts,
    base: &str,
    set: &dyn Fn(&str, Value) -> Value,
    f: f64,
    glasses: [((f64, f64), Value); 2],
    t: [f64; 2],
    diameter: f64,
    clear: f64,
) -> Vec<Value> {
    let [(crown, crown_material), (flint, flint_material)] = glasses;
    let Some(design) = crate::lens::Achromat::design(f, crown, flint, t) else {
        drafts.texts.insert(
            format!("{base}/note"),
            format!(
                "No achromat of f {f:.1} mm from these glasses: their Abbe numbers must differ (crown first, the larger)"
            ),
        );
        return Vec::new();
    };
    let mut operations = vec![
        set(
            "surfaces",
            json!(design.radii.map(|r| json!({ "radius": radius_value(r) }))),
        ),
        set("thickness", json!(t.map(tidy))),
        set("material", json!([crown_material, flint_material])),
    ];
    let largest = design.max_diameter();
    if diameter > largest && largest > 0.0 {
        operations.push(set("diameter", tidy(largest)));
        operations.push(set(
            "clear_aperture",
            tidy((clear.min(0.9 * largest) * 10.0).floor() / 10.0),
        ));
        drafts.texts.insert(
            format!("{base}/note"),
            format!(
                "Ø kept to {largest} mm: beyond it an edge would be thinner than {} mm",
                crate::lens::MIN_EDGE
            ),
        );
    }
    operations
}

/// An achromat's own editor, for a cemented doublet: its focal length and its two
/// glasses by nd and Vd (a named glass's from the scene); a change designs it again,
/// keeping its thicknesses. A glass whose numbers are typed becomes a model glass
/// `{ nd, vd }`; one left as it was keeps its name.
#[allow(clippy::too_many_arguments)]
fn achromat_editor(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    set: &dyn Fn(&str, Value) -> Value,
    thickness: &[Value],
    material: &[Value],
    lens: Option<&Value>,
    f: f64,
    diameter: f64,
    clear: f64,
) -> Vec<Value> {
    // Each glass's numbers: its own { nd, vd }, else what the scene found.
    let numbers = |k: usize| -> Option<(f64, f64)> {
        let m = &material[k];
        if let (Some(nd), Some(vd)) = (m["nd"].as_f64(), m["vd"].as_f64()) {
            return Some((nd, vd));
        }
        let abbe = &lens?["abbe"][k];
        Some((abbe[0].as_f64()?, abbe[1].as_f64()?))
    };
    let t = [
        thickness.first().and_then(Value::as_f64).unwrap_or(6.0),
        thickness.get(1).and_then(Value::as_f64).unwrap_or(2.5),
    ];
    let mut glasses = [
        numbers(0).map(|g| (g, material[0].clone())),
        numbers(1).map(|g| (g, material[1].clone())),
    ];
    let mut target_f = f;
    let mut changed = false;
    ui.label(RichText::new("Achromat").strong()).on_hover_text(
        "Designed from its focal length and two glasses: an equi-convex crown cemented to a flint, one focal length at the F and C lines",
    );
    egui::Grid::new(format!("achromat-{base}"))
        .num_columns(5)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new("f").color(DARK.text_dim))
                .on_hover_text(
                    "focal length at the d line (587.6 nm), from the rear principal plane",
                );
            if let Some(v) = number(
                ui,
                drafts,
                &format!("{base}/achromat/f"),
                (f * 1e4).round() / 1e4,
            ) {
                if v > 0.0 {
                    target_f = v;
                    changed = true;
                }
            }
            ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
            ui.label("");
            ui.label("");
            ui.end_row();
            for (k, name) in ["crown", "flint"].into_iter().enumerate() {
                ui.label(RichText::new(name).color(DARK.text_dim))
                    .on_hover_text(if k == 0 {
                        "the first glass: low dispersion, a high Abbe number"
                    } else {
                        "the second glass: high dispersion, a low Abbe number"
                    });
                match glasses[k].clone() {
                    Some(((nd, vd), _)) => {
                        ui.label(RichText::new("nd").color(DARK.text_dim).size(11.0));
                        let typed_nd = number(ui, drafts, &format!("{base}/achromat/{k}/nd"), nd);
                        ui.label(RichText::new("Vd").color(DARK.text_dim).size(11.0));
                        let typed_vd = number(ui, drafts, &format!("{base}/achromat/{k}/vd"), vd);
                        if typed_nd.is_some() || typed_vd.is_some() {
                            let g = (typed_nd.unwrap_or(nd), typed_vd.unwrap_or(vd));
                            glasses[k] = Some((g, json!({ "nd": tidy(g.0), "vd": tidy(g.1) })));
                            changed = true;
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new("its dispersion is not known: type nd and Vd")
                                .color(DARK.warning)
                                .size(11.0),
                        );
                        if ui.small_button("Use a typical one").clicked() {
                            let g = if k == 0 { DEFAULT_CROWN } else { DEFAULT_FLINT };
                            glasses[k] = Some((g, json!({ "nd": g.0, "vd": g.1 })));
                            changed = true;
                        }
                        ui.label("");
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    match (changed, glasses) {
        (true, [Some(crown), Some(flint)]) => write_achromat(
            drafts,
            base,
            set,
            target_f,
            [crown, flint],
            t,
            diameter,
            clear,
        ),
        _ => Vec::new(),
    }
}

/// A lens's prescription radius by radius (R1…Rn, flat or not), with each glass's centre
/// thickness and material between them; a cemented glass added or taken away.
fn prescription_editor(
    ui: &mut Ui,
    drafts: &mut Drafts,
    base: &str,
    set: &dyn Fn(&str, Value) -> Value,
    surfaces: &[Value],
    thickness: &[Value],
    material: &[Value],
) -> Vec<Value> {
    let mut operations = Vec::new();
    egui::Grid::new(format!("prescription-{base}"))
        .num_columns(4)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for (k, surface) in surfaces.iter().enumerate() {
                let r = radius_of(&surface["radius"]);
                ui.label(RichText::new(format!("R{}", k + 1)).color(DARK.text_dim))
                    .on_hover_text("radius of curvature, positive when its centre lies further along the light");
                let mut flat = !r.is_finite();
                if flat {
                    ui.label("flat");
                } else if let Some(v) = number(ui, drafts, &format!("{base}/R/{k}"), r) {
                    if v != 0.0 {
                        let mut new = surfaces.to_vec();
                        new[k]["radius"] = radius_value(v);
                        operations.push(set("surfaces", json!(new)));
                    }
                }
                if ui.checkbox(&mut flat, "flat").changed() {
                    let mut new = surfaces.to_vec();
                    new[k]["radius"] = if flat { json!("inf") } else { json!(100.0) };
                    operations.push(set("surfaces", json!(new)));
                }
                ui.label(RichText::new("mm").color(DARK.text_dim).size(11.0));
                ui.end_row();
                if k + 1 < surfaces.len() {
                    ui.label(RichText::new(format!("tc{}", k + 1)).color(DARK.text_dim))
                        .on_hover_text("centre thickness of this glass (or air gap)");
                    let tk = thickness.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                    if let Some(v) = number(ui, drafts, &format!("{base}/t/{k}"), tk) {
                        if v > 0.0 {
                            let mut new = thickness.to_vec();
                            new.resize(surfaces.len() - 1, json!(1.0));
                            new[k] = tidy(v);
                            operations.push(set("thickness", json!(new)));
                        }
                    }
                    let glass = material.get(k).cloned().unwrap_or(json!(1.5));
                    let shown = match &glass {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    if let Some(typed) = text(ui, drafts, &format!("{base}/glass/{k}"), &shown, 90.0) {
                        let typed = typed.trim();
                        let value = typed.parse::<f64>().map_or_else(
                            |_| {
                                serde_json::from_str::<Value>(typed)
                                    .ok()
                                    .filter(Value::is_object)
                                    .unwrap_or_else(|| json!(typed))
                            },
                            |n| json!(n),
                        );
                        let mut new = material.to_vec();
                        new.resize(surfaces.len() - 1, json!(1.5));
                        new[k] = value;
                        operations.push(set("material", json!(new)));
                    }
                    ui.label(RichText::new("mm, glass").color(DARK.text_dim).size(11.0))
                        .on_hover_text("a material name or an index; 1 (or standard-air) for an air gap");
                    ui.end_row();
                }
            }
        });
    ui.horizontal(|ui| {
        if ui
            .small_button("Add a cemented glass")
            .on_hover_text("One more surface after the last: a singlet becomes a cemented doublet (three radii)")
            .clicked()
        {
            let mut s = surfaces.to_vec();
            s.push(json!({ "radius": "inf" }));
            let mut t = thickness.to_vec();
            t.push(json!(2.0));
            let mut m = material.to_vec();
            m.push(material.last().cloned().unwrap_or(json!(1.5)));
            operations.push(set("surfaces", json!(s)));
            operations.push(set("thickness", json!(t)));
            operations.push(set("material", json!(m)));
        }
        if surfaces.len() > 2
            && ui
                .small_button("Remove the last glass")
                .on_hover_text("Take away the last surface and the glass before it")
                .clicked()
        {
            let keep = surfaces.len() - 1;
            operations.push(set("surfaces", json!(surfaces[..keep])));
            operations.push(set("thickness", json!(thickness[..keep - 1])));
            operations.push(set("material", json!(material[..keep.saturating_sub(1).min(material.len())])));
        }
    });
    operations
}

/// Whether two values are the same, numbers by value (`75.0` and `75` are).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        _ => a == b,
    }
}

/// One item of a group as the Move tool moves it: its table, entry, index in the table
/// and where the scene placed it (mm).
pub type Member = (String, Value, usize, V3);

/// The edits a Move of a whole group makes on a table layout, its steps in order: every
/// member slides alike; turns turn each member's place about `anchor` (where the item
/// the handles sit on was) and its axis. Holes and heights follow from the places (holes
/// may come out as fractions).
pub fn moved_group(
    members: &[Member],
    pitch: f64,
    anchor: V3,
    steps: &[(crate::moving::Handle, f64)],
) -> Vec<Value> {
    use crate::moving::{Handle, placed, turned};
    let mut operations = Vec::new();
    for (table, entry, index, origin) in members {
        if !entry["hole"].is_array() {
            continue;
        }
        // Where its frame goes: the anchor's path, with the member's offset turned along.
        let start = [
            origin[0] - anchor[0],
            origin[1] - anchor[1],
            origin[2] - anchor[2],
        ];
        let mut offset = start;
        let mut at = anchor;
        let vector = |key: &str, default: [f64; 3]| {
            [0, 1, 2].map(|k| entry[key][k].as_f64().unwrap_or(default[k]))
        };
        let mut axis = vector("axis", [1.0, 0.0, 0.0]);
        // A cube's ports turn with it.
        let mut ports = ["excitation_port", "emission_port"]
            .map(|key| (key, vector(key, [0.0; 3]), entry[key].is_array()));
        for &(handle, amount) in steps {
            match handle {
                Handle::Slide(_) => at = placed(at, at, &[(handle, amount)]),
                Handle::Turn(k) => {
                    offset = turned(offset, [0.0; 3], k, amount);
                    axis = turned(axis, [0.0; 3], k, amount);
                    for port in &mut ports {
                        port.1 = turned(port.1, [0.0; 3], k, amount);
                    }
                }
            }
        }
        let now = [at[0] + offset[0], at[1] + offset[1], at[2] + offset[2]];
        let hole = json!([tidy(now[0] / pitch), tidy(now[1] / pitch)]);
        let mut set = |key: &str, value: Value| {
            if !same(&entry[key], &value) {
                let mut op = selector(table, entry, *index);
                op["op"] = json!("set");
                op["key"] = json!(key);
                op["value"] = value;
                operations.push(op);
            }
        };
        set("hole", hole);
        set("height", tidy(now[2]));
        if entry["axis"].is_array() {
            set("axis", json!(axis.map(tidy)));
        }
        for (key, direction, given) in ports {
            if given {
                set(key, json!(direction.map(tidy)));
            }
        }
    }
    operations
}

/// `members` mirrored across the plane through `anchor` square to scene axis `k`: each
/// one's place on the other side of it (the selected one stays), the `k` part of its
/// axis and of a cube's ports reversed.
pub fn mirrored_group(members: &[Member], pitch: f64, anchor: V3, k: usize) -> Vec<Value> {
    let mut operations = Vec::new();
    for (table, entry, index, origin) in members {
        if !entry["hole"].is_array() {
            continue;
        }
        let mut now = *origin;
        now[k] = 2.0 * anchor[k] - origin[k];
        let flipped = |key: &str| -> Option<Value> {
            let mut v = [0, 1, 2].map(|i| entry[key][i].as_f64());
            v[k] = v[k].map(|x| -x);
            let v = [v[0]?, v[1]?, v[2]?];
            Some(json!(v.map(tidy)))
        };
        let mut set = |key: &str, value: Value| {
            if !same(&entry[key], &value) {
                let mut op = selector(table, entry, *index);
                op["op"] = json!("set");
                op["key"] = json!(key);
                op["value"] = value;
                operations.push(op);
            }
        };
        set("hole", json!([tidy(now[0] / pitch), tidy(now[1] / pitch)]));
        set("height", tidy(now[2]));
        for key in ["axis", "excitation_port", "emission_port"] {
            if let Some(value) = flipped(key) {
                set(key, value);
            }
        }
    }
    operations
}

/// The tables whose entries carry degrees of freedom.
const WITH_DOFS: &[&str] = &["element", "source", "detector", "proxy", "group"];

/// The degrees of freedom of an entry: each with its value and its range (both
/// editable), removed by ×; and buttons to add one. On a table layout and in a sidecar
/// they move along and about the scene's X, Y and Z (the board's axes), or along the
/// item's own axis; on a planar layout along its axis and across it. Slides start with
/// a range of two holes either way on a table, 10 mm elsewhere; tilts 5°.
fn dofs(
    ui: &mut Ui,
    drafts: &mut Drafts,
    table: &str,
    entry: &Value,
    base: &str,
    context: &Context,
) -> Vec<Value> {
    let mut operations = Vec::new();
    let id = entry["id"].as_str().unwrap_or_default();
    ui.label(RichText::new("Degrees of freedom").strong())
        .on_hover_text("What the optimiser may move, and how far");
    let list = entry["dof"].as_array().cloned().unwrap_or_default();
    for dof in &list {
        let name = dof["name"].as_str().unwrap_or("?");
        let tilt = dof["kind"] == "tilt";
        let unit = if tilt { "°" } else { "mm" };
        let current = dof["value"].as_f64().unwrap_or(0.0);
        let range = (dof["range"][0].as_f64(), dof["range"][1].as_f64());
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).color(DARK.text_dim));
            let path = format!("{base}/dof/{name}");
            let mut value = *drafts.numbers.get(&path).unwrap_or(&current);
            let response = ui.add(
                egui::DragValue::new(&mut value)
                    .range(range.0.unwrap_or(f64::NEG_INFINITY)..=range.1.unwrap_or(f64::INFINITY))
                    .speed(0.01)
                    .max_decimals(4)
                    .suffix(format!(" {unit}")),
            );
            if response.changed() {
                drafts.numbers.insert(path.clone(), value);
            }
            if response.drag_stopped() || response.lost_focus() {
                if let Some(v) = drafts.numbers.remove(&path) {
                    if v.to_bits() != current.to_bits() {
                        operations
                            .push(json!({ "op": "set", "dof": name, "key": "value", "value": v }));
                    }
                }
            }
            if ui
                .small_button("×")
                .on_hover_text("Remove this degree of freedom")
                .clicked()
            {
                operations.push(json!({ "op": "remove_dof", "dof": name }));
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let axis = &dof["axis"];
            let along = match axis {
                Value::String(a) => a.clone(),
                Value::Array(v) => format!(
                    "[{}]",
                    v.iter()
                        .map(|x| x.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                _ => "?".into(),
            };
            let frame = if dof["frame"] == "scene" {
                "scene"
            } else {
                "its own"
            };
            let what = if dof["kind"] == "opening" {
                "opening: the change in the hole's diameter, range".to_owned()
            } else {
                format!(
                    "{} {along} ({frame} axes), range",
                    if tilt { "tilt about" } else { "slide along" }
                )
            };
            ui.label(RichText::new(what).color(DARK.text_dim).size(11.0));
            // A rough placement (M18): as far as the space around its part allows.
            let free = dof["range"] == "free";
            if free {
                ui.label(
                    RichText::new("free: as far as the space around it allows")
                        .color(DARK.text_dim)
                        .size(11.0),
                );
            } else {
                for (k, end) in [range.0, range.1].into_iter().enumerate() {
                    let path = format!("{base}/dof/{name}/range/{k}");
                    let shown = end.unwrap_or(if k == 0 { -10.0 } else { 10.0 });
                    if let Some(v) = number(ui, drafts, &path, shown) {
                        let mut new = [range.0.unwrap_or(-10.0), range.1.unwrap_or(10.0)];
                        new[k] = v;
                        if new[0] <= new[1] {
                            operations.push(json!({
                                "op": "set", "dof": name, "key": "range",
                                "value": [tidy(new[0]), tidy(new[1])],
                            }));
                        }
                    }
                }
                ui.label(RichText::new(unit).color(DARK.text_dim).size(11.0));
            }
            let mut ticked = free;
            if ui
                .checkbox(&mut ticked, "free")
                .on_hover_text("A rough placement: limited only by where its part would overlap another or leave the rods it slides on; Optimise places it first, then the adjusters")
                .changed()
            {
                operations.push(json!({
                    "op": "set", "dof": name, "key": "range",
                    "value": if ticked { json!("free") } else { json!([-10, 10]) },
                }));
            }
        });
        // The space found around a free DOF (M19), or a search for it.
        if dof["range"] == "free" {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                match context.clearances.get(name) {
                    Some(found) => {
                        let unit = found["unit"].as_str().unwrap_or("mm");
                        let end = |k: usize| {
                            let v = found["range"][k].as_f64().unwrap_or(f64::NAN);
                            let by = match found["stopped_by"][k].as_str() {
                                None => "nothing in the way".to_owned(),
                                Some(b) if found["end_of_guide"][k] == true => {
                                    format!("at the end of {b}")
                                }
                                Some(b) => format!("stopped by {b}"),
                            };
                            format!("{v:+.2} {unit} ({by})")
                        };
                        ui.label(
                            RichText::new(format!("space: {} to {}", end(0), end(1)))
                                .color(DARK.text_dim)
                                .size(11.0),
                        );
                    }
                    None if context.finding => {
                        ui.label(RichText::new("finding the space…").color(DARK.text_dim).size(11.0));
                    }
                    None => {
                        if ui
                            .small_button("Find the space")
                            .on_hover_text("How far it can go each way before its parts overlap another part or reach the end of the rods they slide on, and which part stops it")
                            .clicked()
                        {
                            operations.push(json!({ "op": "clearance", "dof": name }));
                        }
                    }
                }
            });
        }
    }
    // A group's: slides along the scene's axes, free to start (rough placements: how far
    // its parts may go is the space around them); in the scene's frame, so no `frame`.
    if table == "group" {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Add").color(DARK.text_dim));
            for (label, short, axis) in [
                ("slide X", "slide_X", json!([1, 0, 0])),
                ("slide Y", "slide_Y", json!([0, 1, 0])),
                ("slide Z", "slide_Z", json!([0, 0, 1])),
            ] {
                let name = format!("{}_{short}", id.replace(' ', "_"));
                if list.iter().any(|d| d["name"] == name.as_str()) {
                    continue;
                }
                if ui
                    .small_button(label)
                    .on_hover_text("A free slide for the whole group: as far as the space around its parts allows")
                    .clicked()
                {
                    operations.push(json!({
                        "op": "add_dof", "table": table, "id": id,
                        "dof_entry": [["name", name], ["kind", "slide"], ["axis", axis], ["range", "free"]],
                    }));
                }
            }
        });
        return operations;
    }
    // Buttons to add one.
    let scene_axes = context.sidecar || context.pitch.is_some();
    let slide = context
        .pitch
        .map_or(10.0, |p| tidy(2.0 * p).as_f64().unwrap_or(50.0));
    let options: Vec<(&str, &str, Value, &str, f64, &str)> = if scene_axes {
        vec![
            (
                "slide X",
                "slide_X",
                json!([1, 0, 0]),
                "scene",
                slide,
                "along the board's X",
            ),
            (
                "slide Y",
                "slide_Y",
                json!([0, 1, 0]),
                "scene",
                slide,
                "along the board's Y",
            ),
            (
                "slide Z",
                "slide_Z",
                json!([0, 0, 1]),
                "scene",
                slide,
                "up and down",
            ),
            (
                "along its axis",
                "along",
                json!([0, 0, 1]),
                "local",
                slide,
                "along its own optical axis",
            ),
            (
                "tilt about X",
                "tilt_X",
                json!([1, 0, 0]),
                "scene",
                5.0,
                "about the board's X",
            ),
            (
                "tilt about Y",
                "tilt_Y",
                json!([0, 1, 0]),
                "scene",
                5.0,
                "about the board's Y",
            ),
            (
                "tilt about Z",
                "tilt_Z",
                json!([0, 0, 1]),
                "scene",
                5.0,
                "about the vertical",
            ),
        ]
    } else {
        vec![
            (
                "along its axis",
                "along",
                json!([0, 0, 1]),
                "local",
                slide,
                "along the path",
            ),
            (
                "across x",
                "slide_x",
                json!([1, 0, 0]),
                "local",
                5.0,
                "across the path, sideways",
            ),
            (
                "across y",
                "slide_y",
                json!([0, 1, 0]),
                "local",
                5.0,
                "across the path, up",
            ),
            (
                "tilt x",
                "tilt_x",
                json!([1, 0, 0]),
                "local",
                5.0,
                "about its own x",
            ),
            (
                "tilt y",
                "tilt_y",
                json!([0, 1, 0]),
                "local",
                5.0,
                "about its own y",
            ),
        ]
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Add").color(DARK.text_dim));
        for (label, short, axis, frame, range, help) in options {
            let name = format!("{id}_{short}");
            if list.iter().any(|d| d["name"] == name.as_str()) {
                continue;
            }
            let kind = if short.starts_with("tilt") { "tilt" } else { "slide" };
            let unit = if kind == "tilt" { "°" } else { " mm" };
            if ui
                .small_button(label)
                .on_hover_text(format!("A {kind} {help}, ±{range}{unit} to start (edit its range after)"))
                .clicked()
            {
                operations.push(json!({
                    "op": "add_dof", "table": table, "id": id,
                    "dof_entry": [["name", name], ["kind", kind], ["axis", axis], ["frame", frame], ["range", [-range, range]]],
                }));
            }
        }
        if table == "proxy" && entry["kind"] == "plate" {
            operations.extend(opening_button(ui, entry, &list));
        }
    });
    operations
}

/// The button that lets the optimiser open and close an iris: a DOF of kind `opening`
/// from nearly shut (0.1 mm) to its plate's size and, if its edge is sharp, a soft rim
/// 0.5 mm wide so the power through it changes smoothly as it opens (a sharp edge passes
/// or stops whole rays, which gives the optimiser no slope). Nothing once it has one.
fn opening_button(ui: &mut Ui, entry: &Value, list: &[Value]) -> Vec<Value> {
    let id = entry["id"].as_str().unwrap_or_default();
    if list.iter().any(|d| d["kind"] == "opening") {
        return Vec::new();
    }
    let hole = entry["hole_diameter"].as_f64().unwrap_or(5.0);
    let size = entry["size"].as_f64().unwrap_or(2.0 * hole);
    let mut operations = Vec::new();
    if ui
        .small_button("opening")
        .on_hover_text("Lets the optimiser open or close the iris (the change in its hole's diameter, mm), from nearly shut to its plate's size; a sharp edge gets a soft rim 0.5 mm wide so the light through it changes smoothly")
        .clicked()
    {
        if entry["edge"].as_f64().unwrap_or(0.0) <= 0.0 {
            operations.push(json!({
                "op": "set", "table": "proxy", "id": id, "key": "edge", "value": 0.5,
            }));
        }
        operations.push(json!({
            "op": "add_dof", "table": "proxy", "id": id,
            "dof_entry": [
                ["name", format!("{id}_opening")],
                ["kind", "opening"],
                ["range", [tidy(0.1 - hole), tidy(size - hole)]],
            ],
        }));
    }
    operations
}

/// The group whose `occurrences` list a CAD part (a sidecar's `[[group]]`, M18), if one
/// does.
pub fn group_of_part(design: &Value, occurrence: &str) -> Option<String> {
    design["group"]
        .as_array()?
        .iter()
        .find(|g| {
            g["occurrences"]
                .as_array()
                .is_some_and(|o| o.iter().any(|x| x == occurrence))
        })
        .and_then(|g| g["id"].as_str())
        .map(str::to_owned)
}

/// The `edit` operations that make a CAD part (its occurrence) move with `element`: the
/// element in a group (its own, or a new one, `<element> assembly`) and the part among
/// the group's `occurrences`, out of any other group; with `None`, out of its group.
pub fn move_with(design: &Value, occurrence: &str, element: Option<&str>) -> Vec<Value> {
    let mut operations = Vec::new();
    let groups = design["group"].as_array().cloned().unwrap_or_default();
    let listed =
        |g: &Value| -> Vec<Value> { g["occurrences"].as_array().cloned().unwrap_or_default() };
    // Out of the group that has it, unless that is where it goes.
    let target_group = element.map(|e| {
        design["element"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["id"] == e)
            .and_then(|x| x["group"].as_str())
            .map_or_else(|| format!("{e} assembly"), str::to_owned)
    });
    for g in &groups {
        let id = g["id"].as_str().unwrap_or_default();
        let parts = listed(g);
        if parts.iter().any(|x| x == occurrence) && target_group.as_deref() != Some(id) {
            let rest: Vec<Value> = parts.into_iter().filter(|x| x != occurrence).collect();
            operations.push(if rest.is_empty() {
                json!({ "op": "unset", "table": "group", "id": id, "key": "occurrences" })
            } else {
                json!({ "op": "set", "table": "group", "id": id, "key": "occurrences", "value": rest })
            });
        }
    }
    let (Some(element), Some(group)) = (element, target_group) else {
        return operations;
    };
    let has_group = design["element"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|x| x["id"] == element && x["group"].is_string());
    if !has_group {
        operations.push(json!({
            "op": "set", "table": "element", "id": element, "key": "group", "value": group,
        }));
    }
    match groups.iter().find(|g| g["id"] == group.as_str()) {
        Some(g) => {
            let mut parts = listed(g);
            if !parts.iter().any(|x| x == occurrence) {
                parts.push(json!(occurrence));
                operations.push(json!({
                    "op": "set", "table": "group", "id": group, "key": "occurrences", "value": parts,
                }));
            }
        }
        None => operations.push(json!({
            "op": "add", "table": "group",
            "entry": [["id", group], ["occurrences", [occurrence]]],
        })),
    }
    operations
}

/// The first detector that is not a returning one: where terms other than `backscatter`
/// are measured.
pub fn first_detector(design: &Value) -> Option<String> {
    design["detector"]
        .as_array()?
        .iter()
        .find(|d| d["returning"] != true)
        .and_then(|d| d["id"].as_str())
        .map(str::to_owned)
}

/// The operations that add a `backscatter` term: on `chosen` (a detector the user picked:
/// a returning one in the beam, or a screen behind a part to catch spill), else on the
/// design's first returning detector or, without one, on a new one at the first source,
/// facing along its beam and as wide as it (so the light it weighs is what a mode of the
/// beam's size takes in). `None` without any of these.
pub fn backscatter_term(design: &Value, chosen: Option<&str>) -> Option<Vec<Value>> {
    let is_detector = |id: &str| {
        design["detector"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|d| d["id"] == id)
    };
    let existing = chosen
        .filter(|id| is_detector(id))
        .map(str::to_owned)
        .or_else(|| {
            design["detector"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|d| d["returning"] == true)
                .and_then(|d| d["id"].as_str())
                .map(str::to_owned)
        });
    let mut operations = Vec::new();
    let id = match existing {
        Some(id) => id,
        None => {
            let source = design["source"].get(0)?;
            let width = source["diameter"]
                .as_f64()
                .or_else(|| source["waist_diameter"].as_f64())
                .or_else(|| source["core_diameter"].as_f64())
                .unwrap_or(2.0);
            let id = next_id(design, "R");
            let mut entry = vec![json!(["id", id])];
            for key in ["at", "hole", "height", "axis"] {
                if !source[key].is_null() {
                    entry.push(json!([key, source[key]]));
                }
            }
            entry.push(json!(["size", [tidy(width), tidy(width)]]));
            entry.push(json!(["pixels", [32, 32]]));
            entry.push(json!(["returning", true]));
            operations.push(json!({ "op": "add", "table": "detector", "entry": entry }));
            id
        }
    };
    operations.push(json!({
        "op": "add", "table": "merit",
        "entry": [["kind", "backscatter"], ["detector", id]],
    }));
    Some(operations)
}

/// The next free id with a prefix: `L1`, `L2`, …
pub fn next_id(design: &Value, prefix: &str) -> String {
    let used: Vec<&str> = ["element", "source", "detector", "proxy", "cube"]
        .iter()
        .filter_map(|t| design[*t].as_array())
        .flatten()
        .filter_map(|e| e["id"].as_str())
        .collect();
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !used.contains(&id.as_str()))
        .unwrap_or_else(|| prefix.to_owned())
}

/// The height new items of a table layout get: the first source's, else 50 mm.
pub fn new_height(design: &Value) -> f64 {
    design["source"][0]["height"].as_f64().unwrap_or(50.0)
}

/// Tags a CAD body as a lens or, with the normal of the face clicked (scene frame), a
/// mirror reflecting on that face: an `add` operation for the sidecar. `solid` is the
/// body's item id, `<occurrence>/<body>`.
pub fn tag(design: &Value, solid: &str, mirror_face: Option<(V3, [V3; 3])>) -> Option<Value> {
    let (occurrence, body) = solid.rsplit_once('/')?;
    let reference = json!({ "occurrence": occurrence, "body": body });
    let entry = match mirror_face {
        None => json!([
            ["id", next_id(design, "L")],
            ["kind", "lens"],
            ["body", reference],
            ["material", 1.5],
        ]),
        Some((normal, axes)) => {
            // The face normal in the body's own frame, made unit again (the axes come
            // rounded) and rounded to 1e-4, the precision of the triangles it was read
            // from; `reflect` picks faces within 1°, so this keeps the file legible.
            let local = axes.map(|a| normal[0] * a[0] + normal[1] * a[1] + normal[2] * a[2]);
            let length = local.iter().map(|c| c * c).sum::<f64>().sqrt().max(1e-300);
            let local = local.map(|c| (c / length * 1e4).round() / 1e4 + 0.0);
            json!([
                ["id", next_id(design, "M")],
                ["kind", "mirror"],
                ["body", reference],
                ["reflect", local],
            ])
        }
    };
    Some(json!({ "op": "add", "table": "element", "entry": entry }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::add::{Filling, Piece, Type};

    fn made(kind: Type, filling: &Filling) -> Piece {
        crate::add::piece(kind, &crate::add::starting(kind), filling, &|_| None).expect("a piece")
    }

    /// The operation that adds an item of this type, its answers as they start.
    fn added(design: &Value, kind: Type, hole: Option<(i64, i64)>) -> Value {
        crate::add::operation(design, &made(kind, &Filling::Answers), hole).expect("an op")
    }

    #[test]
    fn irises_and_tubes_are_added_and_turned_into_each_other() {
        let pairs = |op: &Value| op["entry"].as_array().expect("pairs").clone();
        // On a table: an iris is a plate on the hole clicked, facing along x.
        let table = json!({ "layout": "table", "source": [{ "id": "S1", "hole": [0, 0], "height": 75.0 }] });
        let op = added(&table, Type::Iris, Some((3, 0)));
        assert_eq!(op["table"], "proxy");
        let entry = pairs(&op);
        for pair in [
            json!(["id", "I1"]),
            json!(["kind", "plate"]),
            json!(["hole_diameter", 5.0]),
            json!(["hole", [3, 0]]),
            json!(["height", 75.0]),
            json!(["axis", [1, 0, 0]]),
        ] {
            assert!(entry.contains(&pair), "{pair} in {entry:?}");
        }
        // A tube on a table has a length; on a planar layout it runs from, to.
        let op = added(&table, Type::Tube, Some((1, 0)));
        assert!(pairs(&op).contains(&json!(["length", 50.0])));
        let planar = json!({ "layout": "planar", "source": [{ "id": "S1", "at": 0.0 }],
                             "detector": [{ "id": "D1", "at": 100.0 }] });
        let entry = pairs(&added(&planar, Type::Tube, None));
        assert!(entry.contains(&json!(["from", 150.0])) && entry.contains(&json!(["to", 200.0])));
        assert!(!entry.iter().any(|p| p[0] == "axis" || p[0] == "at"));
        // A planar tube made a plate: its bore and run replaced by a hole, size and `at`.
        let target = json!({ "table": "proxy", "id": "T1" });
        let tube = json!({ "id": "T1", "kind": "tube", "inner_diameter": 25.4, "from": 150.0, "to": 200.0 });
        let ops = proxy_kind(&target, &tube, "plate");
        let said = |op: &str, key: &str| ops.iter().any(|o| o["op"] == op && o["key"] == key);
        assert!(said("set", "kind") && said("unset", "inner_diameter") && said("unset", "from"));
        assert!(said("unset", "to") && said("set", "hole_diameter") && said("set", "size"));
        assert!(ops.contains(
            &json!({ "table": "proxy", "id": "T1", "op": "set", "key": "at", "value": 150.0 })
        ));
        // An iris that faces the light: along it, whatever its length.
        assert_eq!(
            facing([0.0, 0.0, 75.0], [0.0, 75.0, 75.0]),
            Some([0.0, 1.0, 0.0])
        );
        assert_eq!(facing([0.0; 3], [-30.0, 30.0, 0.0]), Some([-1.0, 1.0, 0.0]));
        assert_eq!(facing([1.0; 3], [1.0; 3]), None);
    }

    #[test]
    fn elements_turned_into_another_kind_still_trace() {
        // Every kind into every other, in both layouts, through the file and the trace.
        let table = "[table]\npitch = 25.0\n[[source]]\nid = \"S\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n[[element]]\nid = \"E\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\n";
        let planar = "[[source]]\nid = \"S\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\ndiameter = 2.0\nat = 0\n[[element]]\nid = \"E\"\nat = 100\n";
        let kinds = [
            (
                "lens",
                "surfaces = [ { radius = 50 }, { radius = -50 } ]\nthickness = [4]\nmaterial = [1.5]\ndiameter = 25\nclear_aperture = 22\n",
            ),
            ("mirror", "diameter = 25\nclear_aperture = 22\n"),
            ("filter", "coating = \"uncoated\"\ndiameter = 30\n"),
            ("beamsplitter", "reflectance = 0.2\n"),
        ];
        let target = json!({ "table": "element", "id": "E" });
        for (layout, head) in [("table", table), ("planar", planar)] {
            for (from, body) in kinds {
                let more = if layout == "planar" && from == "beamsplitter" {
                    "reflects = 60\n"
                } else {
                    ""
                };
                let text = format!(
                    "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"{layout}\"\n{head}kind = \"{from}\"\n{body}{more}"
                );
                // The entry as the window has it: its keys (values do not matter here).
                let mut entry = json!({ "id": "E", "kind": from });
                let own = text.split("[[element]]").nth(1).expect("there");
                for line in own.lines() {
                    if let Some((key, value)) = line.split_once(" = ") {
                        entry[key] = match value.parse::<f64>() {
                            Ok(n) => json!(n),
                            Err(_) => json!(value.trim_matches('"')),
                        };
                    }
                }
                for (to, _) in kinds {
                    let ops = element_kind(&target, &entry, to);
                    let edited = optobench_io::edit::edit(&text, &ops).expect("edited");
                    let scene = optobench_io::scene_file::parse(&edited, &|name| {
                        assert_eq!(name, "fused-silica");
                        Ok(optobench_materials::Medium::new(
                            optobench_materials::bundled::fused_silica(),
                        ))
                    })
                    .unwrap_or_else(|e| panic!("{from} to {to}: {e}\n{edited}"));
                    assert!(scene.trace().is_ok(), "{from} to {to}");
                }
            }
        }
    }

    #[test]
    fn mounts_come_from_the_file_then_the_library() {
        let design = json!({ "mount": [{ "id": "Example/XY1", "source": "own",
            "adjusters": [{ "name": "x", "kind": "slide", "axis": "x", "range": [-1, 1] }] }] });
        let library = [
            json!({ "key": "example/XY1", "type": "mount", "source": "library", "adjusters": [] }),
            json!({ "key": "example/KM1", "type": "mount", "source": "kinematic",
                    "adjusters": [{ "name": "tip", "kind": "tilt", "axis": [1.0, 0.0, 0.0], "range": [-4.0, 4.0] },
                                  { "name": "coarse", "kind": "tilt", "axis": [0.0, 0.0, -1.0], "range": null },
                                  { "name": "z", "kind": "slide", "axis": [0.0, 0.0, 1.0], "range": [-6.35, 6.35], "travel": 12.7 }] }),
        ];
        let mounts = mounts_of(&design, &library);
        // The file's XY1 stands in for the library's (keys ignore case).
        let names: Vec<&str> = mounts.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Example/XY1", "example/KM1"]);
        assert_eq!(mounts[0].source, "own");
        assert!(!mounts[0].library && mounts[1].library);
        let words: Vec<String> = mounts[1].adjusters.iter().map(adjuster_text).collect();
        assert_eq!(
            words,
            [
                "tilt about x, -4 to 4°",
                "tilt about −z, unlimited",
                "slide along z, 12.7 mm of travel"
            ]
        );
        assert_eq!(
            adjuster_text(&mounts[0].adjusters[0]),
            "slide along x, -1 to 1 mm"
        );
    }

    #[test]
    fn backscatter_is_measured_at_the_laser() {
        // Without a returning detector, one is added at the first source, facing along
        // its beam and as wide as it; terms other than backscatter keep to the others.
        let design = json!({ "layout": "table",
            "source": [{ "id": "S1", "kind": "gaussian", "waist_diameter": 1.5, "hole": [0, 0], "height": 75.0, "axis": [1, 0, 0] }],
            "detector": [{ "id": "D1", "hole": [9, 0] }] });
        let ops = backscatter_term(&design, None).expect("ops");
        assert_eq!(ops.len(), 2);
        let entry = ops[0]["entry"].as_array().expect("pairs");
        for pair in [
            json!(["id", "R1"]),
            json!(["hole", [0, 0]]),
            json!(["height", 75.0]),
            json!(["axis", [1, 0, 0]]),
            json!(["size", [1.5, 1.5]]),
            json!(["returning", true]),
        ] {
            assert!(entry.contains(&pair), "{pair} in {entry:?}");
        }
        assert_eq!(
            ops[1]["entry"],
            json!([["kind", "backscatter"], ["detector", "R1"]])
        );
        // With one, the term goes on it; it is never the first detector of other terms.
        let with = json!({ "detector": [{ "id": "back", "returning": true }, { "id": "D1" }] });
        let ops = backscatter_term(&with, None).expect("ops");
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0]["entry"][1], json!(["detector", "back"]));
        assert_eq!(first_detector(&with).as_deref(), Some("D1"));
        // A detector the user chose takes it, returning or not (a screen catching
        // spill); a choice that is not a detector is passed over.
        let ops = backscatter_term(&with, Some("D1")).expect("ops");
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0]["entry"][1], json!(["detector", "D1"]));
        let ops = backscatter_term(&with, Some("L1")).expect("ops");
        assert_eq!(ops[0]["entry"][1], json!(["detector", "back"]));
        // Neither a source nor a returning detector: nothing to measure on.
        assert!(backscatter_term(&json!({ "detector": [{ "id": "D1" }] }), None).is_none());
    }

    #[test]
    fn a_part_moves_with_one_lens_at_a_time() {
        // L1 already in `rail` with mount:1; mount:2 is free; L2 has no group.
        let design = json!({
            "element": [{ "id": "L1", "group": "rail" }, { "id": "L2" }],
            "group": [{ "id": "rail", "occurrences": ["mount:1"] }],
        });
        assert_eq!(group_of_part(&design, "mount:1").as_deref(), Some("rail"));
        assert_eq!(group_of_part(&design, "mount:2"), None);
        // mount:2 with L1: added to `rail`.
        assert_eq!(
            move_with(&design, "mount:2", Some("L1")),
            [
                json!({ "op": "set", "table": "group", "id": "rail", "key": "occurrences", "value": ["mount:1", "mount:2"] })
            ]
        );
        // mount:1 with L2: out of `rail`, L2 given a new group with it.
        assert_eq!(
            move_with(&design, "mount:1", Some("L2")),
            [
                json!({ "op": "unset", "table": "group", "id": "rail", "key": "occurrences" }),
                json!({ "op": "set", "table": "element", "id": "L2", "key": "group", "value": "L2 assembly" }),
                json!({ "op": "add", "table": "group", "entry": [["id", "L2 assembly"], ["occurrences", ["mount:1"]]] }),
            ]
        );
        // None: out of its group; already where it is asked: nothing.
        assert_eq!(move_with(&design, "mount:1", None).len(), 1);
        assert!(move_with(&design, "mount:1", Some("L1")).is_empty());
    }

    #[test]
    fn a_mirror_is_aimed_by_the_law_of_reflection() {
        // A fold from +y to −x (a hand-built layout's first mirror, 25 mm pitch).
        let axis = aim(
            [175.0, -25.0, 50.0],
            [175.0, 300.0, 50.0],
            [-50.0, 300.0, 50.0],
        );
        assert_eq!(axis, Some([-1.0, -1.0, 0.0]));
        // From −y up to +z: a periscope's lower mirror.
        let axis = aim(
            [-50.0, 125.0, 50.0],
            [-50.0, 25.0, 50.0],
            [-50.0, 25.0, 200.0],
        );
        assert_eq!(axis, Some([0.0, 1.0, 1.0]));
        // A 60° turn in the plane: the normal halves it, so the light leaves at the same
        // angle to it as it came in.
        let to = [100.0 + 50.0 * 0.5, 50.0 * 3f64.sqrt() / 2.0, 0.0];
        let n = aim([0.0, 0.0, 0.0], [100.0, 0.0, 0.0], to).expect("a normal");
        let length = n.iter().map(|x| x * x).sum::<f64>().sqrt();
        let cos_in = -n[0] / length;
        let cos_out = (n[0] * 0.5 + n[1] * 3f64.sqrt() / 2.0) / length;
        assert!((cos_in - cos_out).abs() < 1e-9, "{cos_in} {cos_out}");
        // Straight back: the mirror faces the light.
        assert_eq!(
            aim([0.0; 3], [100.0, 0.0, 0.0], [0.0; 3]),
            Some([-1.0, 0.0, 0.0])
        );
        // Straight on, and a place at the mirror's own: refused.
        assert_eq!(aim([0.0; 3], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]), None);
        assert_eq!(aim([0.0; 3], [100.0, 0.0, 0.0], [100.0, 0.0, 0.0]), None);
    }

    #[test]
    fn new_entries_get_free_ids_and_places_after_the_rest() {
        let planar = json!({ "layout": "planar", "source": [{ "id": "S1", "at": 0.0 }],
                             "element": [{ "id": "L1", "at": 50.0 }, { "id": "M1", "at": 120.0 }] });
        let op = added(&planar, Type::IdealLens, None);
        assert_eq!(op["table"], "element");
        assert_eq!(op["entry"][0], json!(["id", "L2"]));
        assert!(
            op["entry"]
                .as_array()
                .expect("pairs")
                .contains(&json!(["at", 170.0]))
        );
        let table = json!({ "layout": "table", "source": [{ "id": "S1", "hole": [0, 0], "height": 75.0 }],
                            "element": [{ "id": "M1", "hole": [4, 0] }] });
        let op = added(&table, Type::Screen, None);
        let entry = op["entry"].as_array().expect("pairs");
        assert!(entry.contains(&json!(["hole", [6, 0]])));
        assert!(entry.contains(&json!(["height", 75.0])));
        assert_eq!(entry[0], json!(["id", "D1"]));
        // A sidecar is not a layout.
        assert!(
            crate::add::operation(
                &json!({ "kind": "sidecar" }),
                &made(Type::Screen, &Filling::Answers),
                None
            )
            .is_none()
        );
        // Placed on a hole clicked.
        let op = added(&table, Type::FlatMirror, Some((3, -2)));
        assert!(
            op["entry"]
                .as_array()
                .expect("pairs")
                .contains(&json!(["hole", [3, -2]]))
        );
        // A library lens: its key, its place, nothing of its prescription.
        let op = crate::add::operation(
            &table,
            &made(Type::LibraryLens, &Filling::Part("example/AC-30".into())),
            Some((5, 0)),
        )
        .expect("an op");
        let entry = op["entry"].as_array().expect("pairs");
        assert!(entry.contains(&json!(["library", "example/AC-30"])));
        assert!(entry.contains(&json!(["hole", [5, 0]])));
        assert!(!entry.iter().any(|p| p[0] == "surfaces" || p[0] == "kind"));
    }

    #[test]
    fn moves_write_holes_heights_and_axes() {
        use crate::moving::Handle;
        let entry = json!({ "id": "M1", "hole": [4, 0], "height": 75.0, "axis": [-1, 1, 0] });
        let one = [("element".to_owned(), entry, 0, [100.0, 0.0, 75.0])];
        let ops = |steps: &[(Handle, f64)]| moved_group(&one, 25.0, one[0].3, steps);
        let value = |ops: &[Value], key: &str| {
            ops.iter()
                .find(|o| o["key"] == key)
                .map(|o| o["value"].clone())
        };
        let o = ops(&[(Handle::Slide(0), 50.0)]);
        assert_eq!(value(&o, "hole"), Some(json!([6, 0])));
        assert_eq!(o.len(), 1, "only the hole changed");
        assert_eq!(o[0]["id"], "M1");
        let o = ops(&[(Handle::Slide(1), -12.5)]);
        assert_eq!(value(&o, "hole"), Some(json!([4, -0.5])), "fractions kept");
        let o = ops(&[(Handle::Slide(2), 25.0)]);
        assert_eq!(value(&o, "height"), Some(json!(100)));
        // A mirror facing (−1, 1, 0) turned 90° about z faces (−1, −1, 0).
        let o = ops(&[(Handle::Turn(2), 90.0)]);
        assert_eq!(value(&o, "axis"), Some(json!([-1, -1, 0])));
        // A whole move, its steps in order: two holes along x, back one, a quarter turn.
        let o = ops(&[
            (Handle::Slide(0), 50.0),
            (Handle::Slide(0), -25.0),
            (Handle::Turn(2), 90.0),
        ]);
        let keys: Vec<&str> = o.iter().filter_map(|x| x["key"].as_str()).collect();
        assert_eq!(keys, ["hole", "axis"], "the height did not change");
        assert_eq!(value(&o, "hole"), Some(json!([5, 0])));
        // An entry not on the table is left alone.
        let planar = [(
            "element".to_owned(),
            json!({ "id": "L", "at": 5 }),
            0,
            [5.0, 0.0, 0.0],
        )];
        assert!(moved_group(&planar, 25.0, planar[0].3, &[(Handle::Slide(0), 1.0)]).is_empty());
    }

    #[test]
    fn a_cube_turns_with_its_ports() {
        use crate::moving::Handle;
        let cube = json!({ "id": "C", "hole": [4, 0], "height": 75.0, "axis": [0, 0, 1],
                           "excitation_port": [-1, 0, 0] });
        let one = [("cube".to_owned(), cube, 0, [100.0, 0.0, 75.0])];
        // A quarter turn about the vertical: the excitation comes in from −y.
        let ops = moved_group(&one, 25.0, one[0].3, &[(Handle::Turn(2), 90.0)]);
        let set = |key: &str| {
            ops.iter()
                .find(|o| o["key"] == key)
                .map(|o| o["value"].clone())
        };
        assert_eq!(set("excitation_port"), Some(json!([0, -1, 0])));
        assert_eq!(set("axis"), None);
        assert!(ops.iter().all(|o| o["table"] == "cube"));
        // Slid along x by a hole.
        let ops = moved_group(&one, 25.0, one[0].3, &[(Handle::Slide(0), 25.0)]);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0]["value"], json!([5, 0]));
    }

    #[test]
    fn a_group_moves_and_turns_together() {
        use crate::moving::Handle;
        let m = |id: &str, hole: [i64; 2]| -> Member {
            (
                "element".into(),
                json!({ "id": id, "hole": hole, "height": 75.0, "axis": [1, 0, 0] }),
                0,
                [hole[0] as f64 * 25.0, hole[1] as f64 * 25.0, 75.0],
            )
        };
        let members = [m("L1", [2, 0]), m("L2", [4, 0])];
        // Two holes along y and 25 mm up: both alike.
        let ops = moved_group(
            &members,
            25.0,
            members[0].3,
            &[(Handle::Slide(1), 50.0), (Handle::Slide(2), 25.0)],
        );
        let value = |id: &str, key: &str| {
            ops.iter()
                .find(|o| o["id"] == id && o["key"] == key)
                .map(|o| o["value"].clone())
        };
        assert_eq!(value("L1", "hole"), Some(json!([2, 2])));
        assert_eq!(value("L2", "hole"), Some(json!([4, 2])));
        assert_eq!(value("L2", "height"), Some(json!(100)));
        assert_eq!(value("L1", "axis"), None, "not turned");
        // A quarter turn about z at L1: L2 two holes along +y from it, both facing +y.
        let ops = moved_group(&members, 25.0, members[0].3, &[(Handle::Turn(2), 90.0)]);
        let value = |id: &str, key: &str| {
            ops.iter()
                .find(|o| o["id"] == id && o["key"] == key)
                .map(|o| o["value"].clone())
        };
        assert_eq!(value("L1", "hole"), None, "the anchor stays");
        assert_eq!(value("L2", "hole"), Some(json!([2, 2])));
        assert_eq!(value("L2", "axis"), Some(json!([0, 1, 0])));
    }

    #[test]
    fn a_mirror_is_tagged_by_the_face_clicked_in_the_body_frame() {
        let design = json!({ "element": [{ "id": "M1" }] });
        // The body turned 90° about z: its x axis along scene y.
        let axes = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let op = tag(&design, "mirror:2/Mirror", Some(([0.0, 1.0, 0.0], axes))).expect("an op");
        let entry = op["entry"].as_array().expect("pairs");
        assert_eq!(entry[0], json!(["id", "M2"]));
        assert!(entry.contains(&json!(["body", { "occurrence": "mirror:2", "body": "Mirror" }])));
        assert!(entry.contains(&json!(["reflect", [1.0, 0.0, 0.0]])));
        let lens = tag(&design, "lens:1/Lens", None).expect("an op");
        assert!(
            lens["entry"]
                .as_array()
                .expect("pairs")
                .contains(&json!(["kind", "lens"]))
        );
        assert!(tag(&design, "no-slash", None).is_none());
    }
}

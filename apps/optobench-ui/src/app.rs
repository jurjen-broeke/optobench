//! The window: SolidCraft's frame (title bar, workspace tile and ribbon, browser on the
//! left, properties on the right, results along the bottom, the 3D view in the middle)
//! around the workspaces declared in `workspaces`.

use std::path::PathBuf;

use egui::{
    Align, Color32, CornerRadius, Frame, Layout as EguiLayout, Margin, RichText, Sense, Stroke,
    Vec2,
};
use serde_json::{Value, json};

use crate::add::{Category, Class, Filling, Piece, Type};
use crate::camera::Camera;
use crate::document::Document;
use crate::editors;
use crate::theme::{Accent, DARK};
use crate::viewport::{self, Request};
use crate::workspaces::{Action, Control, Item, Layout, Section, Stage, WORKSPACES};

/// What the file dialog is asked for.
pub(crate) enum Choice {
    /// A design to open, starting in this folder.
    Open { folder: Option<PathBuf> },
    /// A curve or a set of them to import, starting in this folder.
    Import { folder: Option<PathBuf> },
    /// Where to save a new design, starting in this folder with this name.
    Save {
        folder: Option<PathBuf>,
        name: String,
    },
    /// A folder (the data directory), starting in this one.
    Folder { folder: Option<PathBuf> },
}

/// Open's shortcut: ⌘O, or Ctrl+O off macOS.
const OPEN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);

/// Asks where: the system's file dialogs, or in tests a fixed answer.
pub(crate) type Chooser = Box<dyn FnMut(Choice) -> Option<PathBuf>>;

/// The system's file dialogs (`rfd`).
fn system_chooser() -> Chooser {
    Box::new(|choice| {
        let start = |dialog: rfd::FileDialog, folder: Option<PathBuf>| match folder {
            Some(f) if f.is_dir() => dialog.set_directory(f),
            _ => dialog,
        };
        match choice {
            Choice::Open { folder } => start(rfd::FileDialog::new(), folder)
                .set_title("Open a design")
                .add_filter("optobench design", &["optobench"])
                .pick_file(),
            Choice::Import { folder } => start(rfd::FileDialog::new(), folder)
                .set_title("Import a curve")
                .add_filter("curves", &["csv", "txt", "tsv", "xlsx", "zip"])
                .pick_file(),
            Choice::Save { folder, name } => start(rfd::FileDialog::new(), folder)
                .set_title("Save the new layout as")
                .add_filter("optobench design", &["optobench"])
                .set_file_name(name)
                .save_file(),
            Choice::Folder { folder } => start(rfd::FileDialog::new(), folder)
                .set_title("The data directory")
                .pick_folder(),
        }
    })
}

/// What `combinations` is asked: which filter is tried as which curves, and by what goal.
#[derive(Default)]
struct CombinationsForm {
    /// The imported filters' curves.
    filters: Vec<String>,
    /// The element tried.
    slot: String,
    /// The curves it is tried as.
    candidates: Vec<String>,
    /// `signal`, `leak`, `crosstalk`, `signal-to-noise` or `uptake`.
    of: String,
    fluorophore: String,
    detector: String,
    actuator: String,
    light_path: String,
    /// More is better.
    most: bool,
}

/// What is asked before an item is placed, and what it has been answered.
struct AddForm {
    kind: Type,
    answers: crate::add::Answers,
    filling: Filling,
    /// Whether a filter is an ideal one, from the answers.
    ideal: bool,
    search: String,
    /// Library parts to choose from.
    parts: Vec<Value>,
    /// Filters to choose from.
    filters: Vec<FilterChoice>,
    /// Imported detectors' responses to choose from.
    responses: Vec<String>,
    /// Imported sets to fill a cube from; the one chosen (`cube-set`'s result), and what is
    /// picked of it where it has several.
    sets: Vec<String>,
    set: Option<Value>,
    picks: std::collections::BTreeMap<String, String>,
    error: Option<String>,
}

impl AddForm {
    /// The names a chosen set offers for an optic it has several of.
    fn offered(&self, optic: &str) -> Vec<String> {
        let set = self.set.as_ref().unwrap_or(&Value::Null);
        set[format!("{optic}s")]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().or_else(|| v["name"].as_str()))
            .map(str::to_owned)
            .collect()
    }

    /// The optics of a chosen set still to be picked from.
    fn choices(&self) -> Vec<String> {
        self.set
            .as_ref()
            .and_then(|s| s["choose"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect()
    }

    /// Whether a cube can be placed: no set, or one with everything picked and something
    /// in it.
    fn cube_ready(&self) -> bool {
        self.set.is_none()
            || (self.choices().iter().all(|c| self.picks.contains_key(c))
                && matches!(self.cube(), Filling::Cube(c) if c.as_object().is_some_and(|o| !o.is_empty())))
    }

    /// What fills a cube: the set's optics and the picks, or nothing (the ideal set).
    fn cube(&self) -> Filling {
        let Some(set) = &self.set else {
            return Filling::Answers;
        };
        let mut cube = set["cube"].clone();
        for (optic, curve) in &self.picks {
            cube[optic.as_str()] = json!({ "curve": curve });
        }
        Filling::Cube(cube)
    }
}

/// An imported filter to choose: a curve or a library part, its class and a few points of
/// its transmittance (nm, T) to draw.
#[derive(Debug, Clone)]
struct FilterChoice {
    name: String,
    part: bool,
    class: Class,
    points: Vec<(f64, f64)>,
}

/// A curve's transmittance over 350 to 900 nm, as far as it goes there, at 100 points.
fn preview(curve: &optobench_trace::coating::CoatingCurve) -> Vec<(f64, f64)> {
    let (low, high) = curve.range();
    let (low, high) = (low.max(0.35), high.min(0.9));
    (0..100)
        .filter_map(|k| {
            let w = low + (high - low) * f64::from(k) / 99.0;
            Some((w * 1e3, curve.at(w).ok()?.1))
        })
        .collect()
}

/// A small drawing of a transmittance curve, 350 to 900 nm, 0 to 1.
fn sparkline(ui: &mut egui::Ui, points: &[(f64, f64)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(90.0, 22.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(2), DARK.hover);
    let line: Vec<egui::Pos2> = points
        .iter()
        .map(|(w, t)| {
            egui::pos2(
                rect.left() + rect.width() * ((w - 350.0) / 550.0) as f32,
                rect.bottom() - 2.0 - (rect.height() - 4.0) * *t as f32,
            )
        })
        .collect();
    if line.len() > 1 {
        ui.painter().add(egui::Shape::line(
            line,
            egui::Stroke::new(1.2, Color32::from_rgb(120, 205, 240)),
        ));
    }
}

/// The filters of a class to choose from, then those not clear from their curves; true
/// when one was clicked (then the form's filling).
fn filter_list(ui: &mut egui::Ui, form: &mut AddForm, class: Class) -> bool {
    let mut chosen = None;
    let of = |wanted: Class| -> Vec<FilterChoice> {
        form.filters
            .iter()
            .filter(|f| f.class == wanted)
            .cloned()
            .collect()
    };
    let (own, unclear) = (of(class), of(Class::Unclear));
    if own.is_empty() {
        ui.label(format!(
            "No imported filter is a {} yet",
            form.kind.name().to_lowercase()
        ));
    }
    ui.add(egui::TextEdit::singleline(&mut form.search).hint_text("search"));
    let search = form.search.to_lowercase();
    egui::ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            for (heading, list) in [(None, own), (Some("Not clear from their curves"), unclear)] {
                if list.is_empty() {
                    continue;
                }
                if let Some(heading) = heading {
                    ui.label(RichText::new(heading).color(DARK.text_dim).size(11.0));
                }
                for f in list {
                    if !f.name.to_lowercase().contains(&search) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        sparkline(ui, &f.points);
                        if ui.button(&f.name).clicked() {
                            chosen = Some(if f.part {
                                Filling::Part(f.name.clone())
                            } else {
                                Filling::Curve(f.name.clone())
                            });
                        }
                    });
                }
            }
        });
    match chosen {
        Some(filling) => {
            form.filling = filling;
            true
        }
        None => false,
    }
}

/// The library parts to choose from; true when one was clicked.
fn part_list(ui: &mut egui::Ui, form: &mut AddForm) -> bool {
    if form.parts.is_empty() {
        let none = if form.kind == Type::LibraryObjective {
            "None yet: add an Ideal objective with Keep in my library, or drop a part file on the window"
        } else {
            "None yet: drop a lens's STEP file, or a part file, on the window to add one"
        };
        ui.label(RichText::new(none).color(DARK.text_dim));
        return false;
    }
    let mut chosen = None;
    ui.add(egui::TextEdit::singleline(&mut form.search).hint_text("search"));
    let search = form.search.to_lowercase();
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for p in &form.parts {
                let key = p["key"].as_str().unwrap_or("?");
                if !key.to_lowercase().contains(&search) {
                    continue;
                }
                let glass = p["glass"].as_array().cloned().unwrap_or_default();
                let air = glass.iter().filter(|g| *g == "standard-air").count();
                let what = match (form.kind, glass.len().saturating_sub(air), air > 0) {
                    (Type::LibraryObjective, _, _) => objective_summary(p),
                    (Type::LibraryMirror, _, _) => "mirror".to_owned(),
                    (_, 1, _) => "singlet".to_owned(),
                    (_, 2, false) => "cemented doublet".to_owned(),
                    (_, 2, true) => "air-spaced doublet".to_owned(),
                    (_, 3, false) => "cemented triplet".to_owned(),
                    (_, n, _) => format!("{n} glasses"),
                };
                let size = p["diameter_mm"]
                    .as_f64()
                    .map_or(String::new(), |d| format!(" · Ø{d}"));
                if ui
                    .button(key)
                    .on_hover_text(p["source"].as_str().unwrap_or(""))
                    .clicked()
                {
                    chosen = Some(key.to_owned());
                }
                ui.label(
                    RichText::new(format!("{what}{size}"))
                        .color(DARK.text_dim)
                        .size(11.0),
                );
            }
        });
    match chosen {
        Some(key) => {
            form.filling = Filling::Part(key);
            true
        }
        None => false,
    }
}

/// A library objective in a line: magnification, NA, immersion, its focal length and
/// back aperture.
fn objective_summary(part: &Value) -> String {
    let number = |key: &str| part[key].as_f64().unwrap_or(f64::NAN);
    format!(
        "{}× / {:.2} {} · f {:.2} mm · back aperture Ø{:.1} mm",
        number("magnification"),
        number("na"),
        part["immersion"].as_str().unwrap_or("air"),
        number("focal_length_mm"),
        number("back_aperture_mm"),
    )
}

/// A dye file being imported for a sample (M22c): FPbase's JSON, or a table of spectra
/// with the values a table does not hold; its terms shown before anything is stored.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DyeImport {
    /// The file.
    pub path: PathBuf,
    /// The sample and layer it goes into, at 1 µM.
    pub sample: String,
    pub layer: u64,
    /// Its id in the design.
    pub id: String,
    /// For a table: its quantum yield, extinction coefficient at the peak (optional) and
    /// where they come from.
    pub quantum_yield: String,
    pub extinction: String,
    pub source: String,
    /// Whether it is a table (not FPbase's JSON).
    pub table: bool,
    /// What `import-fluorophore` showed before the terms were accepted.
    pub preview: Option<Value>,
    /// Why it could not be read.
    pub error: Option<String>,
}

/// A cube's set to choose, and what to pick of it; the set clicked, if one was.
fn cube_choices(ui: &mut egui::Ui, form: &mut AddForm) -> Option<String> {
    let mut clicked = None;
    let now = form
        .set
        .as_ref()
        .and_then(|s| s["set"].as_str())
        .map(str::to_owned);
    ui.label("Filled from");
    if ui
        .radio(
            now.is_none(),
            "an ideal set (450–490, edge 500, 510–540 nm)",
        )
        .clicked()
    {
        form.set = None;
    }
    for set in &form.sets {
        if ui.radio(now.as_ref() == Some(set), set).clicked() {
            clicked = Some(set.clone());
        }
    }
    if form.sets.is_empty() {
        ui.label(
            RichText::new("No set imported yet: drop a vendor's ZIP of curves on the window")
                .color(DARK.text_dim)
                .size(11.0),
        );
    }
    for optic in form.choices() {
        let names = form.offered(&optic);
        ui.horizontal(|ui| {
            ui.label(&optic);
            let pick = form.picks.get(&optic).cloned();
            egui::ComboBox::from_id_salt(("cube", &optic))
                .selected_text(pick.as_deref().unwrap_or("choose"))
                .show_ui(ui, |ui| {
                    for name in &names {
                        if ui
                            .selectable_label(pick.as_ref() == Some(name), name)
                            .clicked()
                        {
                            form.picks.insert(optic.clone(), name.clone());
                        }
                    }
                });
        });
    }
    clicked
}

/// A category's types as a menu; the one chosen, if one was.
fn type_menu(ui: &mut egui::Ui, category: Category, design: &Value) -> Option<Type> {
    let layout = design["layout"].as_str().unwrap_or("");
    let mut chosen = None;
    for kind in category.types() {
        let fits = kind.fits(layout);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
            crate::icons::draw(ui.painter(), rect, kind.icon(), fits);
            if ui
                .add_enabled(fits, egui::Button::new(kind.name()).frame(false))
                .on_hover_text(kind.help())
                .on_disabled_hover_text(kind.help())
                .clicked()
            {
                chosen = Some(kind);
                ui.close();
            }
        });
        ui.label(RichText::new(kind.help()).color(DARK.text_dim).size(10.0));
    }
    chosen
}

/// The application.
pub struct App {
    ctx: egui::Context,
    workspace: usize,
    tab: usize,
    stage: usize,
    doc: Option<Document>,
    camera: Camera,
    view: viewport::Extras,
    selected: Option<usize>,
    hidden: Vec<bool>,
    show_rays: bool,
    /// Whether a table layout's breadboard is drawn.
    show_board: bool,
    /// The Move tool, when it is on (its steps are kept while it is off).
    move_on: bool,
    move_tool: crate::moving::MoveTool,
    fit_pending: bool,
    /// Asks where to open or save a design.
    pub(crate) chooser: Chooser,
    /// Where imported materials, parts and curves are; empty for the platform's default.
    data_directory: String,
    confirm: Option<&'static str>,
    /// Values being typed into the editors.
    drafts: editors::Drafts,
    /// An entry chosen in the browser that is not drawn (a source, a merit term):
    /// its table and id, or index for a merit term.
    focus: Option<(String, String)>,
    /// The scene version the drafts belong to.
    drafts_version: u64,
    /// The last import's outcome (error, text), shown in the results strip.
    notice: Option<(bool, String)>,
    /// A material file waiting for its licence notice to be accepted: path, name, notice.
    licence: Option<(PathBuf, String, Value)>,
    /// A dye being imported for a sample (M22c).
    pub(crate) dye_import: Option<DyeImport>,
    /// See `screenshot`.
    shot: Option<Shot>,
    /// The graph cursor of the last frame (its x quantity and value), shown on graphs
    /// whose x measures the same.
    graph_cursor: Option<(optobench_analysis::graph::Unit, f64)>,
    /// The Graph button's chooser is open.
    graph_dialog: bool,
    /// The kinds ticked in it (kept for next time).
    graph_choice: Vec<&'static str>,
    /// New's chooser is open: planar, or a table with this pitch (mm).
    new_dialog: Option<f64>,
    /// A new item waiting for a hole to be clicked.
    placing: Option<Piece>,
    /// What is asked before an item is placed, while it is asked.
    add_form: Option<AddForm>,
    /// The filters `combinations` is to try, while they are chosen.
    combinations: Option<CombinationsForm>,
    /// The type each category added last.
    last_types: std::collections::BTreeMap<Category, Type>,
    /// The imported filters with their classes, and the list they were made from.
    filter_choices: Option<(Value, Vec<FilterChoice>)>,
    /// A lens's STEP file dropped on the window: its prescription and what is typed to
    /// make it a library part.
    lens_import: Option<LensImport>,
    /// The parts library's mounts, read again after each change to the design.
    library_mounts: Option<Vec<Value>>,
    /// The imported curves (`curves`' records), read with the mounts.
    imported_curves: Option<Vec<Value>>,
    /// The live link to SolidCraft, while it runs.
    live: Option<crate::live::Link>,
    /// SolidCraft's control folder, when not its usual place (tests).
    control_directory: Option<PathBuf>,
    /// DOF values waiting to be confirmed for writing into SolidCraft.
    confirm_write: Option<Value>,
}

/// A lens's STEP file being made a library part.
struct LensImport {
    path: PathBuf,
    found: Value,
    vendor: String,
    part: String,
    source: String,
    glasses: Vec<String>,
    /// Clear aperture (mm): from the spec sheet; a STEP file does not give it.
    clear_aperture: f64,
}

/// An entry of the browser's Optics (M23): an item, or a filter cube with its optics and
/// everything of it that is drawn (its optics and housing).
#[derive(Debug, Clone, PartialEq)]
enum Listed {
    Item(usize),
    Cube {
        id: String,
        optics: Vec<usize>,
        all: Vec<usize>,
    },
}

impl Listed {
    /// The items it shows or hides.
    fn members(&self) -> Vec<usize> {
        match self {
            Listed::Item(i) => vec![*i],
            Listed::Cube { all, .. } => all.clone(),
        }
    }
}

/// The browser's optics by the toolbar's categories (M23), each listed even when empty:
/// lenses under Lenses; filters, beamsplitters and filter cubes under Filters; mirrors under
/// Mirrors; objectives and samples under Microscopy. An item goes by its role, as the Add
/// control that makes it does; a cube's optics go under their cube.
fn browser_optics(scene: &crate::document::Scene) -> Vec<(&'static str, Vec<Listed>)> {
    let mut groups: Vec<(&'static str, Vec<Listed>)> =
        ["Lenses", "Filters", "Mirrors", "Microscopy"]
            .into_iter()
            .map(|t| (t, Vec::new()))
            .collect();
    for (i, item) in scene.items.iter().enumerate() {
        let k = match item.role.as_str() {
            "lens" => 0,
            "filter" | "beamsplitter" => 1,
            "mirror" => 2,
            "objective" | "sample" => 3,
            _ => continue,
        };
        let cube = entry_of(&scene.design, &item.id)
            .filter(|(t, _, _)| t == "cube" && item.kind == "element")
            .and_then(|(_, e, _)| e["id"].as_str().map(str::to_owned));
        let Some(cube) = cube else {
            groups[k].1.push(Listed::Item(i));
            continue;
        };
        let filters = &mut groups[1].1;
        let at = filters
            .iter()
            .position(|l| matches!(l, Listed::Cube { id, .. } if *id == cube));
        let at = at.unwrap_or_else(|| {
            // Its housing, a proxy of the cube's id, shows and hides with it.
            let housing: Vec<usize> = scene
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.kind == "proxy" && it.id == cube)
                .map(|(j, _)| j)
                .collect();
            filters.push(Listed::Cube {
                id: cube.clone(),
                optics: Vec::new(),
                all: housing,
            });
            filters.len() - 1
        });
        if let Listed::Cube { optics, all, .. } = &mut filters[at] {
            optics.push(i);
            all.push(i);
        }
    }
    groups
}

/// A box that shows or hides all of `members` at once (M23): ticked when all are shown,
/// mixed when some are, empty when none; a click shows them all, or hides them all when all
/// were shown, whatever each was set to. Each item's own box still toggles it alone.
fn visibility_box(ui: &mut egui::Ui, hidden: &mut [bool], members: &[usize], what: &str) {
    let shown = members
        .iter()
        .filter(|&&i| !hidden.get(i).copied().unwrap_or(false))
        .count();
    let mut all = !members.is_empty() && shown == members.len();
    let mixed = shown > 0 && shown < members.len();
    let response = ui
        .add_enabled(
            !members.is_empty(),
            egui::Checkbox::new(&mut all, "").indeterminate(mixed),
        )
        .on_hover_text(format!("Show or hide all of {what}"));
    let label = format!("Show or hide {what}");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, !members.is_empty(), all, &label)
    });
    if response.changed() {
        for &i in members {
            if let Some(h) = hidden.get_mut(i) {
                *h = !all;
            }
        }
    }
}

/// Where in the design file an item of the view is written: its table and the entry.
fn entry_of(design: &Value, id: &str) -> Option<(String, Value, usize)> {
    for table in ["element", "detector", "proxy", "source", "cube"] {
        if let Some(list) = design[table].as_array() {
            if let Some((i, e)) = list.iter().enumerate().find(|(_, e)| e["id"] == id) {
                return Some((table.to_owned(), e.clone(), i));
            }
        }
    }
    // A cube's own optics are its entry's.
    let cubes = design["cube"].as_array()?;
    cubes
        .iter()
        .enumerate()
        .find(|(_, c)| {
            c["id"].as_str().is_some_and(|cube| {
                optobench_io::cubes::OPTICS
                    .iter()
                    .any(|o| !c[*o].is_null() && id == format!("{cube}_{o}"))
            })
        })
        .map(|(i, c)| ("cube".to_owned(), c.clone(), i))
}

/// Where the scene placed an item or source of this id (mm).
fn origin_of(scene: &crate::document::Scene, id: &str) -> Option<crate::camera::V3> {
    scene
        .items
        .iter()
        .find(|i| i.id == id)
        .and_then(|i| i.origin)
        .or_else(|| scene.sources.iter().find(|s| s.id == id).map(|s| s.origin))
}

/// What the Move tool moves: the selected entry (an item, or a source chosen in the
/// browser) or, when it is in a group, every member of its group.
struct Movable {
    /// Each member's place in the file and where it stands.
    members: Vec<editors::Member>,
    /// Where the selected one stands: the handles' place, turns' centre.
    anchor: crate::camera::V3,
    /// The members' outlines.
    outline: Vec<Vec<crate::camera::V3>>,
    /// Members that are scene items, and sources, by index.
    items: Vec<usize>,
    sources: Vec<usize>,
    /// The group, if a group is moved.
    group: Option<String>,
}

fn movable(
    scene: &crate::document::Scene,
    selected: Option<usize>,
    focus: Option<&(String, String)>,
) -> Option<Movable> {
    if scene.design["layout"] != "table" {
        return None;
    }
    let id = match (selected.and_then(|i| scene.items.get(i)), focus) {
        (Some(item), _) => item.id.clone(),
        (None, Some((t, id))) if t == "source" => id.clone(),
        _ => return None,
    };
    let (table, entry, index) = entry_of(&scene.design, &id)?;
    // A cube moves as one about where its axes cross: its optics and housing with it.
    if table == "cube" {
        let pitch = scene.design["table"]["pitch"].as_f64()?;
        let centre = [
            entry["hole"][0].as_f64()? * pitch,
            entry["hole"][1].as_f64()? * pitch,
            entry["height"].as_f64()?,
        ];
        let cube = entry["id"].as_str()?.to_owned();
        let mut moving = Movable {
            members: vec![(table, entry, index, centre)],
            anchor: centre,
            outline: Vec::new(),
            items: Vec::new(),
            sources: Vec::new(),
            group: Some(cube.clone()),
        };
        for (i, item) in scene.items.iter().enumerate() {
            let own = entry_of(&scene.design, &item.id)
                .is_some_and(|(t, e, _)| t == "cube" && e["id"] == cube.as_str());
            if own {
                moving.items.push(i);
                moving.outline.extend(item.lines.iter().cloned());
            }
        }
        return Some(moving);
    }
    let group = entry["group"].as_str().map(str::to_owned);
    let ids: Vec<String> = match &group {
        None => vec![id.clone()],
        Some(g) => ["element", "source", "detector", "proxy"]
            .iter()
            .filter_map(|t| scene.design[*t].as_array())
            .flatten()
            .filter(|e| e["group"] == g.as_str())
            .filter_map(|e| e["id"].as_str().map(str::to_owned))
            .collect(),
    };
    let mut moving = Movable {
        members: Vec::new(),
        anchor: [0.0; 3],
        outline: Vec::new(),
        items: Vec::new(),
        sources: Vec::new(),
        group,
    };
    for member in &ids {
        let (table, entry, index) = entry_of(&scene.design, member)?;
        let origin = if let Some(i) = scene.items.iter().position(|it| &it.id == member) {
            moving.items.push(i);
            moving.outline.extend(scene.items[i].lines.iter().cloned());
            scene.items[i].origin?
        } else {
            let j = scene.sources.iter().position(|s| &s.id == member)?;
            let s = &scene.sources[j];
            moving.sources.push(j);
            let tip = [0, 1, 2].map(|k| s.origin[k] + s.axis[k] * 20.0);
            moving.outline.push(vec![s.origin, tip]);
            s.origin
        };
        if *member == id {
            moving.anchor = origin;
        }
        moving.members.push((table, entry, index, origin));
    }
    Some(moving)
}

/// A few words on what operations change, for the runs strip.
fn describe(operations: &[Value]) -> String {
    let Some(first) = operations.first() else {
        return String::new();
    };
    let what = first["id"]
        .as_str()
        .or(first["dof"].as_str())
        .or(first["table"].as_str())
        .unwrap_or("design");
    let key = first["key"]
        .as_str()
        .unwrap_or(first["op"].as_str().unwrap_or(""));
    let more = if operations.len() > 1 {
        format!(" (+{})", operations.len() - 1)
    } else {
        String::new()
    };
    format!("{what} {key}{more}")
}

/// A screenshot to take once the design is ready (see `screenshot`).
struct Shot {
    path: PathBuf,
    trace: bool,
    traced: bool,
    select: Option<String>,
    /// Graphs to draw first (the `graph` command's `of`), the last drawn first.
    graphs: Vec<String>,
    frames: u32,
    viewed: bool,
    requested: bool,
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl App {
    /// A window, opening `path` if given.
    pub fn new(
        path: Option<PathBuf>,
        data_directory: Option<PathBuf>,
        renderer: Option<crate::render::Renderer>,
        ctx: egui::Context,
    ) -> Self {
        let mut app = Self {
            ctx,
            workspace: 0,
            tab: 0,
            stage: 0,
            doc: None,
            camera: Camera::default(),
            view: viewport::Extras {
                renderer,
                ..Default::default()
            },
            selected: None,
            hidden: Vec::new(),
            show_rays: true,
            show_board: true,
            move_on: false,
            move_tool: crate::moving::MoveTool::default(),
            fit_pending: false,
            chooser: system_chooser(),
            data_directory: data_directory
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default(),
            confirm: None,
            drafts: editors::Drafts::default(),
            focus: None,
            drafts_version: 0,
            notice: None,
            licence: None,
            dye_import: None,
            shot: std::env::var_os("OPTOBENCH_UI_SCREENSHOT").map(|p| Shot {
                path: PathBuf::from(p),
                trace: std::env::var_os("OPTOBENCH_UI_TRACE").is_some(),
                traced: false,
                select: std::env::var("OPTOBENCH_UI_SELECT").ok(),
                graphs: std::env::var("OPTOBENCH_UI_GRAPHS")
                    .map(|g| {
                        g.split(',')
                            .map(|k| k.trim().to_owned())
                            .filter(|k| !k.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                frames: 0,
                viewed: false,
                requested: false,
                done: Default::default(),
            }),
            graph_cursor: None,
            graph_dialog: false,
            graph_choice: vec!["spot"],
            new_dialog: None,
            placing: None,
            add_form: None,
            combinations: None,
            last_types: Default::default(),
            filter_choices: None,
            lens_import: None,
            library_mounts: None,
            imported_curves: None,
            live: None,
            control_directory: None,
            confirm_write: None,
        };
        if let Some(path) = path {
            app.open(path);
        }
        if let Some(w) = std::env::var("OPTOBENCH_UI_WORKSPACE")
            .ok()
            .and_then(|w| w.parse::<usize>().ok())
        {
            app.workspace = w.min(WORKSPACES.len() - 1);
        }
        if std::env::var_os("OPTOBENCH_UI_MOVE").is_some() {
            app.move_on = true;
        }
        // A type's form open, by its name (screenshots).
        if let Some(kind) = std::env::var("OPTOBENCH_UI_ADD")
            .ok()
            .and_then(|name| Type::ALL.into_iter().find(|t| t.name() == name))
        {
            app.begin_adding(kind);
        }
        if let Some(stage) = std::env::var("OPTOBENCH_UI_STAGE")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
        {
            app.stage = stage;
        }
        app
    }

    fn open(&mut self, path: PathBuf) {
        // A layout opens in Layout, a sidecar in CAD.
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        self.workspace = if text.contains("kind = \"layout\"") {
            1
        } else {
            0
        };
        self.tab = 0;
        let data = Some(self.data_directory.trim())
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        let ctx = self.ctx.clone();
        self.doc = Some(Document::open(
            path,
            data,
            std::sync::Arc::new(move || ctx.request_repaint()),
        ));
        self.selected = None;
        self.focus = None;
        self.drafts.clear();
        self.hidden.clear();
        self.view.hovered = None;
        self.view.section = None;
        self.fit_pending = true;
    }

    fn accent(&self) -> Accent {
        WORKSPACES[self.workspace].accent
    }

    /// Runs a ribbon control.
    fn activate(&mut self, control: Control) {
        match control {
            Control::Action(action) => match action {
                Action::Open => {
                    let folder = self.folder();
                    if let Some(path) = (self.chooser)(Choice::Open { folder }) {
                        self.dropped(path);
                    }
                }
                Action::Reload => {
                    if let Some(doc) = &self.doc {
                        let path = doc.path.clone();
                        let workspace = self.workspace;
                        self.open(path);
                        self.workspace = workspace;
                    }
                }
                Action::Fit => self.fit_pending = true,
                Action::Top => self.camera.top(),
                Action::Front => self.camera.front(),
                Action::Right => self.camera.right(),
                Action::Isometric => self.camera.isometric(),
                Action::Rays => self.show_rays = !self.show_rays,
                Action::Colours => self.view.by_wavelength = !self.view.by_wavelength,
                Action::Combinations => {
                    let filters = self
                        .quick("curves", json!({}))
                        .and_then(|v| v["curves"].as_array().cloned())
                        .unwrap_or_default()
                        .iter()
                        .filter(|c| c["kind"].as_str().is_none_or(|k| k == "filter"))
                        .filter_map(|c| c["name"].as_str().map(str::to_owned))
                        .collect();
                    self.combinations = Some(CombinationsForm {
                        filters,
                        ..Default::default()
                    });
                }
                Action::Live => self.toggle_live(),
                Action::ApplyLive => {
                    // The optimised values, asked about first.
                    self.confirm_write = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.optimised.as_ref())
                        .and_then(|o| o["dofs"].as_array())
                        .map(|dofs| {
                            Value::Object(
                                dofs.iter()
                                    .filter_map(|d| {
                                        Some((
                                            d["name"].as_str()?.to_owned(),
                                            d["suggested"].clone(),
                                        ))
                                    })
                                    .collect(),
                            )
                        });
                }
                Action::New => self.new_dialog = Some(25.0),
                Action::Undo => {
                    if let Some(doc) = &mut self.doc {
                        doc.undo();
                    }
                }
                Action::Remove => {
                    if let Some(op) = self.removal() {
                        self.selected = None;
                        self.focus = None;
                        self.apply(vec![op]);
                    }
                }
                Action::Add(category) => self.begin_adding(self.last_type(category)),
                Action::TagLens | Action::TagMirror => {
                    if let Ok(op) = self.tagging(action == Action::TagMirror) {
                        self.apply(vec![op]);
                    }
                }
                Action::Apply => {
                    if let Some(doc) = &mut self.doc {
                        doc.apply_optimised();
                    }
                }
                Action::Move => {
                    // Pressed again, Move ends as Escape does: the pending move is dropped.
                    self.move_on = !self.move_on;
                    self.move_tool.drag = None;
                    self.move_tool.pending.clear();
                    // The pitch is the step to start with on a table.
                    if let Some(pitch) = self.design().and_then(|d| d["table"]["pitch"].as_f64()) {
                        if self.move_tool.pitch != Some(pitch) {
                            self.move_tool.step = pitch;
                        }
                    }
                }
            },
            Control::Command("graph") => self.graph_dialog = true,
            Control::Command(id) => {
                let writes = optobench_commands::Registry::standard()
                    .get(id)
                    .is_some_and(|c| c.effect == optobench_commands::Effect::Write);
                // The window's `optimize` writes only the move report and `graph` no
                // file at all, so neither asks first.
                if writes && id != "optimize" && id != "graph" {
                    self.confirm = Some(id);
                } else {
                    self.run(id);
                }
            }
        }
    }

    fn run(&mut self, id: &str) {
        if let Some(doc) = &mut self.doc {
            doc.start(id, json!({}));
        }
    }

    /// Sends edit operations for the open design.
    fn apply(&mut self, operations: Vec<Value>) {
        // Requests that are no edits: the space around a free DOF (M19).
        let (imports, operations): (Vec<Value>, Vec<Value>) = operations
            .into_iter()
            .partition(|o| o["op"] == "import-dye");
        if let Some(request) = imports.first() {
            self.start_dye_import(request);
        }
        let (curves, operations): (Vec<Value>, Vec<Value>) = operations
            .into_iter()
            .partition(|o| o["op"] == "import-curve");
        if let Some(request) = curves.first() {
            self.import_curve_for(request);
        }
        let (searches, operations): (Vec<Value>, Vec<Value>) =
            operations.into_iter().partition(|o| o["op"] == "clearance");
        if let Some(doc) = &mut self.doc {
            for s in searches {
                doc.start("clearance", json!({ "dof": s["dof"] }));
            }
        }
        if operations.is_empty() {
            return;
        }
        let what = describe(&operations);
        if let Some(doc) = &mut self.doc {
            doc.edit(operations, what);
        }
    }

    /// Live on: a link to SolidCraft traces the sidecar against the design open there,
    /// again after each change. Live off: the sidecar's own STEP file again.
    fn toggle_live(&mut self) {
        if self.live.take().is_some() {
            self.end_live(
                "Live: off; reading the sidecar's own STEP file again".into(),
                false,
            );
            return;
        }
        let Some(doc) = &self.doc else { return };
        let mut parameters = json!({
            "path": doc.path.to_string_lossy(),
            "ray_paths": crate::document::RAYS_DRAWN,
        });
        if let Some(data) = &doc.data_directory {
            parameters["data_directory"] = json!(data.to_string_lossy());
        }
        if let Some(control) = &self.control_directory {
            parameters["control_directory"] = json!(control.to_string_lossy());
        }
        let ctx = self.ctx.clone();
        self.live = Some(crate::live::Link::start(
            parameters,
            std::sync::Arc::new(move || ctx.request_repaint()),
        ));
        self.notice = Some((false, "Live: connecting to SolidCraft…".into()));
    }

    /// Back to the sidecar's own STEP file: the scene read again, traced again if it was.
    fn end_live(&mut self, why: String, error: bool) {
        self.live = None;
        self.notice = Some((error, why));
        if let Some(doc) = &mut self.doc {
            doc.live_moves = Value::Null;
            if doc.live_step.take().is_some() {
                doc.start("view", json!({}));
                if doc.trace.is_some() {
                    doc.start("trace", json!({}));
                }
            }
        }
    }

    /// Takes in what the live link sent.
    fn poll_live(&mut self) {
        let Some(link) = &mut self.live else { return };
        let mut ended = None;
        for message in link.poll() {
            match message {
                crate::live::Message::Update(update) => {
                    link.revision = update["revision"].as_u64();
                    let seconds = update["seconds"].as_f64().unwrap_or(0.0);
                    if let Some(doc) = &mut self.doc {
                        doc.accept_live(&update);
                    }
                    self.notice = Some((
                        false,
                        format!(
                            "Live: SolidCraft revision {}, traced in {seconds:.2} s",
                            link.revision.unwrap_or_default()
                        ),
                    ));
                }
                crate::live::Message::Ended(why) => ended = Some(why),
                crate::live::Message::Written(done) => {
                    let n = done["written"]["written"].as_u64().unwrap_or(0);
                    let reset = done["sidecar"].as_array().map_or(0, Vec::len);
                    let text = format!(
                        "Written into SolidCraft: {n} change{}, read back as asked; {reset} value{} in the sidecar set",
                        if n == 1 { "" } else { "s" },
                        if reset == 1 { "" } else { "s" },
                    );
                    self.notice = Some((false, text.clone()));
                    if let Some(doc) = &mut self.doc {
                        doc.messages
                            .push(crate::document::Message { error: false, text });
                        // The sidecar was changed: read it again (the trace follows the
                        // design's change).
                        doc.optimised = None;
                        doc.start("view", json!({}));
                    }
                }
                crate::live::Message::NotWritten(why) => {
                    let text = format!("Not written into SolidCraft: {why}");
                    self.notice = Some((true, text.clone()));
                    if let Some(doc) = &mut self.doc {
                        doc.messages
                            .push(crate::document::Message { error: true, text });
                    }
                }
            }
        }
        if let Some(why) = ended {
            self.end_live(format!("Live: {why}"), true);
        }
    }

    fn design(&self) -> Option<&Value> {
        self.doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .map(|s| &s.design)
    }

    /// The type a category's button adds: the one it added last, else its first.
    fn last_type(&self, category: Category) -> Type {
        self.last_types
            .get(&category)
            .copied()
            .unwrap_or_else(|| category.types()[0])
    }

    /// Adds an item of a type: what it asks for first, if it asks anything.
    fn begin_adding(&mut self, kind: Type) {
        self.last_types.insert(kind.category(), kind);
        self.end_move();
        self.placing = None;
        let mut form = AddForm {
            kind,
            answers: crate::add::starting(kind),
            filling: Filling::Answers,
            ideal: false,
            search: String::new(),
            parts: Vec::new(),
            filters: Vec::new(),
            responses: Vec::new(),
            sets: Vec::new(),
            set: None,
            picks: Default::default(),
            error: None,
        };
        let library = match kind {
            Type::LibraryLens => Some("lens"),
            Type::LibraryMirror => Some("mirror"),
            Type::LibraryObjective => Some("objective"),
            _ => None,
        };
        if let Some(part_type) = library {
            form.parts = self.parts_of(part_type);
        } else if kind.class().is_some() {
            form.filters = self.filters();
        } else if kind == Type::Camera {
            form.responses = self.responses();
        } else if kind == Type::Cube {
            form.sets = self.sets();
        } else if kind.questions().is_empty() {
            match self.make(&form) {
                Ok(piece) => self.start_placing(piece),
                Err(why) => self.notice = Some((true, why)),
            }
            return;
        }
        self.add_form = Some(form);
    }

    /// The piece a form makes.
    fn make(&self, form: &AddForm) -> Result<Piece, String> {
        let wavelength = self
            .design()
            .and_then(|d| {
                let source = &d["source"][0];
                source["spectrum"][0][0]
                    .as_f64()
                    .or_else(|| source["wavelength_um"].as_f64())
            })
            .unwrap_or(0.587_56);
        let root = self.data_root();
        let index = |name: &str| {
            optobench_io::store::material(root.as_deref(), name)
                .ok()?
                .material()
                .refractive_index(wavelength)
                .ok()
        };
        crate::add::piece(form.kind, &form.answers, &form.filling, &index)
    }

    /// Stores an objective the Add form made in the parts library (`part-from-objective`),
    /// under the name typed or one from its magnification; its key, or why not.
    fn store_objective(
        &self,
        answers: &crate::add::Answers,
        piece: &Piece,
    ) -> Result<String, String> {
        let keys: std::collections::BTreeMap<&str, Value> = piece.bench.iter().cloned().collect();
        let mut parameters = json!({
            "source": "typed in optobench's Add form",
            "vendor": answers.get("maker").map_or("own", |m| m.trim()),
            "import": true,
        });
        for key in [
            "magnification",
            "na",
            "tube_lens",
            "working_distance",
            "parfocal_distance",
            "immersion",
        ] {
            if let Some(v) = keys.get(key) {
                parameters[key] = v.clone();
            }
        }
        if let Some(name) = answers.get("library_name").map(|n| n.trim()) {
            if !name.is_empty() {
                parameters["part"] = json!(name);
            }
        }
        if let (Some(p), Some(d)) = (
            parameters.as_object_mut(),
            self.data_parameter().as_object(),
        ) {
            p.extend(d.clone());
        }
        match optobench_commands::Registry::standard().run("part-from-objective", &parameters) {
            Ok(v) => Ok(v["key"].as_str().unwrap_or("?").to_owned()),
            Err(e) => Err(e.message),
        }
    }

    /// Where imported data is.
    fn data_root(&self) -> Option<PathBuf> {
        match self.data_directory.trim() {
            "" => optobench_io::store::default_data_directory(),
            d => Some(PathBuf::from(d)),
        }
    }

    /// Places a piece: on a table layout where a hole is clicked (or Enter), on a planar
    /// one after the last item at once.
    fn start_placing(&mut self, piece: Piece) {
        if self.design().is_some_and(|d| d["layout"] == "table") {
            self.placing = Some(piece);
        } else if let Some(op) = self
            .design()
            .and_then(|d| crate::add::operation(d, &piece, None))
        {
            self.apply(vec![op]);
        }
    }

    /// The parts library's parts of a type.
    fn parts_of(&mut self, part_type: &str) -> Vec<Value> {
        self.quick("parts", json!({}))
            .and_then(|v| v["parts"].as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p["type"] == part_type)
            .collect()
    }

    /// The names of the imported detectors' responses.
    fn responses(&mut self) -> Vec<String> {
        self.quick("curves", json!({}))
            .and_then(|v| v["curves"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter(|c| c["kind"] == "detector")
            .filter_map(|c| c["name"].as_str().map(str::to_owned))
            .collect()
    }

    /// The names of the imported filter sets.
    fn sets(&mut self) -> Vec<String> {
        let curves = self.quick("curves", json!({})).unwrap_or(Value::Null);
        let mut sets: Vec<String> = curves["curves"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|c| c["sets"].as_array().cloned().unwrap_or_default())
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect();
        sets.sort();
        sets.dedup();
        sets
    }

    /// The imported filters (curves, and library parts with one), classed; worked out once
    /// for as long as the library stays the same.
    fn filters(&mut self) -> Vec<FilterChoice> {
        let curves = self.quick("curves", json!({})).unwrap_or(Value::Null);
        let parts = self.parts_of("filter");
        let listed = json!([curves, parts]);
        if let Some((from, choices)) = &self.filter_choices {
            if *from == listed {
                return choices.clone();
            }
        }
        let root = self.data_root();
        let mut choices: Vec<FilterChoice> = Vec::new();
        for c in curves["curves"].as_array().into_iter().flatten() {
            let Some(name) = c["name"].as_str() else {
                continue;
            };
            if c["kind"].as_str().is_some_and(|k| k != "filter") {
                continue;
            }
            let mut parameters = json!({ "name": name });
            if let (Some(p), Some(d)) = (
                parameters.as_object_mut(),
                self.data_parameter().as_object(),
            ) {
                p.extend(d.clone());
            }
            // A curve that cannot be classed is listed as unclear, not left out.
            let class = optobench_commands::Registry::standard()
                .run("curve-properties", &parameters)
                .map_or(Class::Unclear, |p| {
                    Class::of(
                        p["class"].as_str().unwrap_or(""),
                        p["bands"].as_array().map_or(0, Vec::len),
                        c["angle_of_incidence_deg"].as_f64(),
                    )
                });
            let points = root
                .as_deref()
                .and_then(|r| optobench_io::curves::load(r, name).ok())
                .map(|curve| preview(&curve))
                .unwrap_or_default();
            choices.push(FilterChoice {
                name: name.to_owned(),
                part: false,
                class,
                points,
            });
        }
        for p in &parts {
            let Some(key) = p["key"].as_str() else {
                continue;
            };
            let own = p["curve"]
                .as_str()
                .and_then(|c| choices.iter().find(|f| !f.part && f.name == c));
            choices.push(FilterChoice {
                name: key.to_owned(),
                part: true,
                class: own.map_or(Class::Unclear, |f| f.class),
                points: own.map(|f| f.points.clone()).unwrap_or_default(),
            });
        }
        self.filter_choices = Some((listed, choices.clone()));
        choices
    }

    /// What is asked before an item is placed.
    fn add_form(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.add_form.take() else {
            return;
        };
        let (mut open, mut place, mut import) = (true, false, false);
        let mut import_response = false;
        let mut set_chosen: Option<String> = None;
        egui::Window::new(form.kind.name())
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new(form.kind.help()).color(DARK.text_dim));
                ui.add_space(4.0);
                if let Some(class) = form.kind.class() {
                    place |= filter_list(ui, &mut form, class);
                    if ui.button("Import a curve…").clicked() {
                        import = true;
                    }
                    ui.separator();
                    let ideal = if form.kind == Type::Neutral {
                        "By its optical density"
                    } else {
                        "An ideal filter instead"
                    };
                    ui.checkbox(&mut form.ideal, ideal).on_hover_text(
                        "From the values typed, not a real part: results say that it is ideal",
                    );
                    if !form.ideal {
                        return;
                    }
                }
                if form.kind == Type::Camera {
                    if form.responses.is_empty() {
                        ui.label(
                            RichText::new(
                                "No response imported yet: import the camera's quantum efficiency (a table of wavelength and QE)",
                            )
                            .color(DARK.text_dim),
                        );
                    }
                    for name in form.responses.clone() {
                        if ui.button(&name).clicked() {
                            form.filling = Filling::Curve(name);
                            place = true;
                        }
                    }
                    ui.separator();
                    if ui
                        .button("Import a response…")
                        .on_hover_text(
                            "A table of wavelength and quantum efficiency (.csv, .txt, .tsv, .xlsx), kept in your parts library",
                        )
                        .clicked()
                    {
                        import_response = true;
                    }
                    return;
                }
                if matches!(
                    form.kind,
                    Type::LibraryLens | Type::LibraryMirror | Type::LibraryObjective
                ) {
                    place |= part_list(ui, &mut form);
                    return;
                }
                if form.kind == Type::Cube {
                    set_chosen = cube_choices(ui, &mut form);
                } else {
                    egui::Grid::new("add-form")
                        .num_columns(3)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            for q in form.kind.questions() {
                                ui.label(q.label).on_hover_text(q.help);
                                let answer = form.answers.entry(q.key.to_owned()).or_default();
                                if q.choices.is_empty() {
                                    ui.add(
                                        egui::TextEdit::singleline(answer)
                                            .desired_width(150.0)
                                            .id_salt(q.key),
                                    )
                                    .on_hover_text(q.help);
                                } else {
                                    egui::ComboBox::from_id_salt(q.key)
                                        .selected_text(answer.as_str())
                                        .show_ui(ui, |ui| {
                                            for c in q.choices {
                                                ui.selectable_value(answer, (*c).to_owned(), *c);
                                            }
                                        });
                                }
                                ui.label(RichText::new(q.unit).color(DARK.text_dim).size(11.0));
                                ui.end_row();
                            }
                        });
                }
                if let Some(why) = &form.error {
                    ui.label(RichText::new(why).color(Color32::from_rgb(235, 110, 90)));
                }
                ui.add_space(4.0);
                let ready = form.kind != Type::Cube || form.cube_ready();
                if ui.add_enabled(ready, egui::Button::new("Place")).clicked() {
                    place = true;
                    form.filling = if form.kind == Type::Cube {
                        form.cube()
                    } else {
                        Filling::Answers
                    };
                }
            });
        if let Some(set) = set_chosen {
            form.picks.clear();
            form.set = self.quick("cube-set", json!({ "set": set }));
        }
        if import {
            let folder = self.folder();
            if let Some(path) = (self.chooser)(Choice::Import { folder }) {
                self.dropped(path);
                form.filters = self.filters();
            }
        }
        if import_response {
            let folder = self.folder();
            if let Some(path) = (self.chooser)(Choice::Import { folder }) {
                let shown = path.to_string_lossy().into_owned();
                let file = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(out) = self.quick(
                    "import-curve",
                    json!({ "path": shown, "kind": "detector", "source": file }),
                ) {
                    let name = out["curve"]["name"].as_str().unwrap_or_default().to_owned();
                    self.notice = Some(match out["curve"]["warnings"][0].as_str() {
                        Some(warning) => (true, format!("{name}: {warning}")),
                        None => (false, format!("Response {name} imported")),
                    });
                }
                form.responses = self.responses();
            }
        }
        if place {
            match self.make(&form) {
                Ok(piece) => {
                    if form.kind == Type::Objective
                        && form.answers.get("store").is_some_and(|s| s == "yes")
                    {
                        match self.store_objective(&form.answers, &piece) {
                            Ok(key) => {
                                self.notice =
                                    Some((false, format!("Kept in your library as {key}")));
                            }
                            Err(why) => {
                                form.error = Some(why);
                                self.add_form = Some(form);
                                return;
                            }
                        }
                    }
                    self.start_placing(piece);
                    return;
                }
                Err(why) => form.error = Some(why),
            }
        }
        if open {
            self.add_form = Some(form);
        }
    }

    /// Which filters `combinations` tries, and by what goal.
    fn combinations_form(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.combinations.take() else {
            return;
        };
        let Some(scene) = self.doc.as_ref().and_then(|d| d.scene.as_ref()) else {
            return;
        };
        let design = &scene.design;
        let ids = |table: &str| -> Vec<String> {
            design[table]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e["id"].as_str().map(str::to_owned))
                .collect()
        };
        let slots: Vec<String> = scene
            .items
            .iter()
            .filter(|i| matches!(i.role.as_str(), "filter" | "beamsplitter"))
            .map(|i| i.id.clone())
            .collect();
        let (dyes, actuators, paths) = (ids("fluorophore"), ids("actuator"), ids("light_path"));
        let detectors: Vec<String> = design["detector"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["passive"] != true && d["returning"] != true)
            .filter_map(|d| d["id"].as_str().map(str::to_owned))
            .collect();
        let pick = |ui: &mut egui::Ui, label: &str, value: &mut String, options: &[String]| {
            if value.is_empty() {
                value.clone_from(options.first().unwrap_or(&String::new()));
            }
            ui.horizontal(|ui| {
                ui.label(label);
                egui::ComboBox::from_id_salt(label)
                    .selected_text(value.as_str())
                    .show_ui(ui, |ui| {
                        for o in options {
                            ui.selectable_value(value, o.clone(), o);
                        }
                    });
            });
        };
        let (mut open, mut run) = (true, false);
        egui::Window::new("Filter combinations")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if paths.is_empty() {
                    ui.label(
                        RichText::new("The design needs a [[light_path]] to compare")
                            .color(DARK.warning),
                    );
                }
                pick(ui, "filter to try", &mut form.slot, &slots);
                ui.label(RichText::new("as").color(DARK.text_dim));
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for name in &form.filters {
                            let mut on = form.candidates.contains(name);
                            if ui.checkbox(&mut on, name).changed() {
                                if on {
                                    form.candidates.push(name.clone());
                                } else {
                                    form.candidates.retain(|c| c != name);
                                }
                            }
                        }
                    });
                let goals: Vec<String> =
                    ["signal", "signal-to-noise", "crosstalk", "leak", "uptake"]
                        .map(str::to_owned)
                        .to_vec();
                pick(ui, "goal", &mut form.of, &goals);
                match form.of.as_str() {
                    "uptake" => {
                        pick(ui, "actuator", &mut form.actuator, &actuators);
                        pick(ui, "light path", &mut form.light_path, &paths);
                    }
                    "leak" => pick(ui, "detector", &mut form.detector, &detectors),
                    _ => {
                        pick(ui, "fluorophore", &mut form.fluorophore, &dyes);
                        pick(ui, "detector", &mut form.detector, &detectors);
                    }
                }
                ui.horizontal(|ui| {
                    ui.radio_value(&mut form.most, true, "most");
                    ui.radio_value(&mut form.most, false, "least");
                });
                let ready =
                    !form.slot.is_empty() && !form.candidates.is_empty() && !paths.is_empty();
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(format!("Try {} combinations", form.candidates.len())),
                    )
                    .clicked()
                {
                    run = true;
                }
            });
        if run {
            let goal = json!({
                "of": form.of,
                "fluorophore": form.fluorophore,
                "detector": form.detector,
                "actuator": form.actuator,
                "light_path": form.light_path,
                "want": if form.most { "most" } else { "least" },
            });
            let slots = json!({ form.slot.clone(): form.candidates.clone() });
            if let Some(doc) = &mut self.doc {
                doc.start("combinations", json!({ "slots": slots, "goal": goal }));
            }
            return;
        }
        if open {
            self.combinations = Some(form);
        }
    }

    /// Apply in SolidCraft, asked first: the values to write, and what writing does.
    fn confirm_write_window(&mut self, ctx: &egui::Context) {
        let Some(dofs) = self.confirm_write.clone() else {
            return;
        };
        let mut choice = None;
        egui::Window::new("Write into SolidCraft")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("These values are made in the design open in SolidCraft:");
                egui::Grid::new("write-values").num_columns(2).show(ui, |ui| {
                    for (name, value) in dofs.as_object().into_iter().flatten() {
                        ui.label(RichText::new(name).color(DARK.text_dim));
                        ui.label(format!("{:.4}", value.as_f64().unwrap_or(f64::NAN)));
                        ui.end_row();
                    }
                });
                ui.label(
                    RichText::new(
                        "Parts move (or their bound parameters and joints are set), each change one undo step in SolidCraft. Everything is read back; if anything is not as asked, the design is put back as it was. The sidecar's values for those parts are set back to 0.",
                    )
                    .color(DARK.text_dim)
                    .size(11.0),
                );
                ui.horizontal(|ui| {
                    if ui.button("Write").clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => {
                self.confirm_write = None;
                if let Some(link) = &self.live {
                    link.write(dofs);
                    self.notice = Some((false, "Writing into SolidCraft…".into()));
                }
            }
            Some(false) => self.confirm_write = None,
            None => {}
        }
    }

    /// The id of the detector selected in the browser or the view, if one is: where a
    /// `backscatter` term goes.
    fn selected_detector(&self) -> Option<String> {
        let scene = self.doc.as_ref()?.scene.as_ref()?;
        let item = scene.items.get(self.selected?)?;
        (item.kind == "detector").then(|| item.id.clone())
    }

    /// A lens's STEP file dropped: what was found, and the vendor, part number, spec
    /// sheet and glasses that make it a library part.
    fn lens_import_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut import) = self.lens_import.take() else {
            return;
        };
        let mut open = true;
        let mut done = false;
        egui::Window::new("Lens from STEP")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let f = &import.found;
                ui.label(
                    RichText::new(format!(
                        "{}, Ø{} mm{}",
                        f["kind"].as_str().unwrap_or("?"),
                        f["diameter_mm"].as_f64().unwrap_or(0.0),
                        match f["left_out"].as_u64() {
                            Some(0) | None => String::new(),
                            Some(n) => format!(" ({n} mount bodies left out)"),
                        }
                    ))
                    .strong(),
                );
                let show = |v: &Value| match v {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                };
                let radii: Vec<String> = f["radii_mm"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(show)
                    .collect();
                let thickness: Vec<String> = f["thickness_mm"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(show)
                    .collect();
                let gaps: Vec<String> = f["gaps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(show)
                    .collect();
                egui::Grid::new("lens-import")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (k, r) in radii.iter().enumerate() {
                            ui.label(RichText::new(format!("R{}", k + 1)).color(DARK.text_dim));
                            ui.label(format!("{r} mm"));
                            ui.end_row();
                            if let (Some(t), Some(g)) = (thickness.get(k), gaps.get(k)) {
                                ui.label(
                                    RichText::new(format!("tc{}", k + 1)).color(DARK.text_dim),
                                );
                                ui.label(format!("{t} mm, {g}"));
                                ui.end_row();
                            }
                        }
                    });
                ui.separator();
                egui::Grid::new("lens-import-fields")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (label, value) in [
                            ("vendor", &mut import.vendor),
                            ("part number", &mut import.part),
                            ("spec sheet", &mut import.source),
                        ] {
                            ui.label(RichText::new(label).color(DARK.text_dim));
                            ui.text_edit_singleline(value);
                            ui.end_row();
                        }
                        ui.label(RichText::new("clear aperture").color(DARK.text_dim))
                            .on_hover_text("from the spec sheet; a STEP file does not give it");
                        ui.add(
                            egui::DragValue::new(&mut import.clear_aperture)
                                .range(0.1..=1000.0)
                                .speed(0.1)
                                .suffix(" mm"),
                        );
                        ui.end_row();
                        for (k, glass) in import.glasses.iter_mut().enumerate() {
                            ui.label(
                                RichText::new(format!("glass {}", k + 1)).color(DARK.text_dim),
                            )
                            .on_hover_text(
                                "a material name (bundled or imported, e.g. N-BK7) or an index",
                            );
                            ui.text_edit_singleline(glass);
                            ui.end_row();
                        }
                    });
                let ready = !import.vendor.trim().is_empty()
                    && !import.part.trim().is_empty()
                    && !import.source.trim().is_empty()
                    && import.glasses.iter().all(|g| !g.trim().is_empty());
                if ui
                    .add_enabled(ready, egui::Button::new("Import"))
                    .on_hover_text("Write the part file into the parts library")
                    .clicked()
                {
                    done = true;
                }
            });
        if done {
            let glass: Vec<Value> = import
                .glasses
                .iter()
                .map(|g| {
                    g.trim()
                        .parse::<f64>()
                        .map_or_else(|_| json!(g.trim()), |n| json!(n))
                })
                .collect();
            let made = self.quick(
                "part-from-step",
                json!({
                    "path": import.path.to_string_lossy(),
                    "vendor": import.vendor.trim(),
                    "part": import.part.trim(),
                    "source": import.source.trim(),
                    "glass": glass,
                    "clear_aperture": import.clear_aperture,
                    "import": true,
                }),
            );
            if let Some(made) = made {
                let key = made["part"]["key"].as_str().unwrap_or("?").to_owned();
                self.notice = Some((false, format!("Lens imported: {key}; add it with Lens")));
                return;
            }
        }
        if open {
            self.lens_import = Some(import);
        }
    }

    /// The operation that removes the selected entry, if it is in the file.
    fn removal(&self) -> Option<Value> {
        let design = self.design()?;
        if let Some((table, key)) = &self.focus {
            return Some(match table.as_str() {
                "merit" => {
                    json!({ "op": "remove", "table": "merit", "index": key.parse::<usize>().ok()? })
                }
                _ => json!({ "op": "remove", "table": table, "id": key }),
            });
        }
        let item = self
            .doc
            .as_ref()?
            .scene
            .as_ref()?
            .items
            .get(self.selected?)?;
        let (table, entry, _) = entry_of(design, &item.id)?;
        Some(json!({ "op": "remove", "table": table, "id": entry["id"] }))
    }

    /// The operation that tags the selected CAD body, or why it cannot.
    fn tagging(&self, mirror: bool) -> Result<Value, String> {
        let design = self.design().ok_or("open a sidecar first")?;
        if design["kind"] != "sidecar" {
            return Err("tagging is for CAD sidecars".into());
        }
        let item = self
            .selected
            .and_then(|i| self.doc.as_ref()?.scene.as_ref()?.items.get(i))
            .ok_or("select a body in the view or under Mechanics")?;
        if item.kind != "solid" || item.role != "absorber" {
            return Err("select an untagged body (under Mechanics)".into());
        }
        let face = if mirror {
            let normal = self
                .view
                .picked_normal
                .ok_or("click the mirror's reflecting face in the view")?;
            let axes = item.body_axes.ok_or("the body's frame is not known")?;
            Some((normal, axes))
        } else {
            None
        };
        editors::tag(design, &item.id, face).ok_or_else(|| "this body has no occurrence".into())
    }

    /// The data directory parameter, when one is typed.
    fn data_parameter(&self) -> Value {
        match self.data_directory.trim() {
            "" => json!({}),
            d => json!({ "data_directory": d }),
        }
    }

    /// Runs a quick command on the spot (imports of small files) and notes the outcome.
    fn quick(&mut self, command: &str, mut parameters: Value) -> Option<Value> {
        if let (Some(p), Some(d)) = (
            parameters.as_object_mut(),
            self.data_parameter().as_object(),
        ) {
            p.extend(d.clone());
        }
        match optobench_commands::Registry::standard().run(command, &parameters) {
            Ok(v) => Some(v),
            Err(e) => {
                self.notice = Some((true, format!("{command}: {}", e.message)));
                None
            }
        }
    }

    /// A file dropped on the window: a design opens; a part, a curve table or a material
    /// is imported into the data directory.
    fn dropped(&mut self, path: PathBuf) {
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let shown = path.to_string_lossy().into_owned();
        match extension.as_str() {
            "optobench" => {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                if text.contains("kind = \"part\"") {
                    if self
                        .quick("import-part", json!({ "path": shown }))
                        .is_some()
                    {
                        self.notice = Some((false, format!("Part imported: {name}")));
                    }
                } else {
                    self.open(path);
                }
            }
            "step" | "stp" => {
                if let Some(found) = self.quick("part-from-step", json!({ "path": shown })) {
                    let glasses = found["glasses"].as_u64().unwrap_or(1) as usize;
                    // A start: 90 % of the diameter, as spec sheets often give it.
                    let clear_aperture =
                        (found["diameter_mm"].as_f64().unwrap_or(25.4) * 9.0).round() / 10.0;
                    self.lens_import = Some(LensImport {
                        path,
                        found,
                        clear_aperture,
                        vendor: String::new(),
                        part: name.to_uppercase(),
                        source: format!(
                            "{name}: radii from its STEP file, glasses from its spec sheet"
                        ),
                        glasses: vec![String::new(); glasses],
                    });
                }
            }
            "yml" | "yaml" => {
                if let Some(preview) =
                    self.quick("import-material", json!({ "path": shown, "name": name }))
                {
                    self.licence = Some((path, name, preview));
                }
            }
            "xlsx" | "csv" | "txt" | "tsv" | "zip" => {
                if let Some(out) = self.quick("import-curve", json!({ "path": shown })) {
                    let count = out["curves"].as_array().map_or(1, Vec::len);
                    // What an import warns of, such as a camera taken for a filter.
                    let warning = out["curves"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .chain([&out["curve"]])
                        .find_map(|c| c["warnings"][0].as_str());
                    self.notice = Some(match warning {
                        Some(warning) => (true, format!("{name}: {warning}")),
                        None => (false, format!("{count} curve(s) imported from {name}")),
                    });
                }
            }
            other => {
                self.notice = Some((
                    true,
                    format!(
                        "{name}.{other}: drop a design (.optobench), a part, a lens's STEP file, a curve table (.xlsx, .csv, .zip) or a material (.yml)"
                    ),
                ));
            }
        }
    }

    /// Asks for a curve table, imports it as `request`'s kind (a detector's response, a
    /// source's spectrum) and makes `request`'s edits with it.
    fn import_curve_for(&mut self, request: &Value) {
        let folder = self.folder();
        let Some(path) = (self.chooser)(Choice::Import { folder }) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = request["kind"].as_str().unwrap_or("filter");
        let Some(out) = self.quick(
            "import-curve",
            json!({ "path": path.to_string_lossy(), "kind": kind, "source": file }),
        ) else {
            return;
        };
        let name = out["curve"]["name"].as_str().unwrap_or_default().to_owned();
        self.library_mounts = None;
        self.notice = Some(match out["curve"]["warnings"][0].as_str() {
            Some(warning) => (true, format!("{name}: {warning}")),
            None => (false, format!("{name} imported from {file}")),
        });
        let then: Vec<Value> = request["then"]
            .as_array()
            .into_iter()
            .flatten()
            .cloned()
            .map(|mut o| {
                if o["value"] == editors::IMPORTED {
                    o["value"] = json!({ "curve": name });
                }
                o
            })
            .collect();
        self.apply(then);
    }

    /// Asks for a dye file and starts its import into `request`'s sample (M22c).
    fn start_dye_import(&mut self, request: &Value) {
        let folder = self
            .doc
            .as_ref()
            .and_then(|d| d.path.parent().map(std::path::Path::to_path_buf));
        let Some(path) = (self.chooser)(Choice::Import { folder }) else {
            return;
        };
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let id: String = stem
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let table = path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("json"));
        let mut import = DyeImport {
            sample: request["sample"].as_str().unwrap_or_default().to_owned(),
            layer: request["layer"].as_u64().unwrap_or(1),
            id,
            quantum_yield: String::new(),
            extinction: String::new(),
            source: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            table,
            preview: None,
            error: None,
            path,
        };
        if !table {
            self.read_dye(&mut import);
        }
        self.dye_import = Some(import);
    }

    /// The parameters of `import-fluorophore` for a dye import.
    fn dye_parameters(import: &DyeImport) -> Result<Value, String> {
        let mut parameters = json!({
            "spectra": import.path.to_string_lossy(),
            "id": import.id.trim(),
        });
        if import.table {
            let yield_ = import
                .quantum_yield
                .trim()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|q| (0.0..=1.0).contains(q))
                .ok_or("a quantum yield from 0 to 1 is needed")?;
            parameters["quantum_yield"] = json!(yield_);
            parameters["source"] = json!(import.source.trim());
            if !import.extinction.trim().is_empty() {
                let e = import
                    .extinction
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|e| *e > 0.0)
                    .ok_or("the extinction coefficient is a number above 0, or empty")?;
                parameters["extinction_coefficient"] = json!(e);
            }
        }
        Ok(parameters)
    }

    /// Reads a dye file without storing it: its terms and what it holds.
    fn read_dye(&mut self, import: &mut DyeImport) {
        import.preview = None;
        import.error = None;
        let parameters = match Self::dye_parameters(import) {
            Ok(p) => p,
            Err(why) => {
                import.error = Some(why);
                return;
            }
        };
        let mut parameters = parameters;
        if let (Some(p), Some(d)) = (
            parameters.as_object_mut(),
            self.data_parameter().as_object(),
        ) {
            p.extend(d.clone());
        }
        match optobench_commands::Registry::standard().run("import-fluorophore", &parameters) {
            Ok(v) => import.preview = Some(v),
            Err(e) => import.error = Some(e.message),
        }
    }

    /// The dye import's dialog: the values a table needs, the source's terms, and the
    /// import into the design and the sample (M22c).
    fn dye_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut import) = self.dye_import.take() else {
            return;
        };
        let mut done: Option<bool> = None;
        let mut read = false;
        let response = egui::Modal::new(egui::Id::unique("dye-import")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.label(
                RichText::new(format!(
                    "Import a dye into {} layer {}",
                    import.sample, import.layer
                ))
                .strong()
                .size(14.0),
            );
            ui.label(RichText::new(import.path.to_string_lossy()).color(DARK.text_dim));
            egui::Grid::new("dye-import-grid")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("id in the design");
                    ui.text_edit_singleline(&mut import.id);
                    ui.end_row();
                    if import.table {
                        ui.label("quantum yield");
                        ui.text_edit_singleline(&mut import.quantum_yield);
                        ui.end_row();
                        ui.label("extinction at the peak, L/(mol cm)");
                        ui.text_edit_singleline(&mut import.extinction);
                        ui.end_row();
                        ui.label("where these come from");
                        ui.text_edit_singleline(&mut import.source);
                        ui.end_row();
                    }
                });
            if ui.button("Read").clicked() {
                read = true;
            }
            if let Some(why) = &import.error {
                ui.label(RichText::new(why).color(Color32::from_rgb(235, 110, 90)));
            }
            if let Some(preview) = &import.preview {
                ui.label(RichText::new("Terms").color(DARK.text_dim));
                let notice = match &preview["notice"] {
                    Value::Array(lines) => lines
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    Value::String(s) => s.clone(),
                    _ => String::new(),
                };
                ui.label(notice);
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
                let ready = import.preview.is_some();
                let accept = egui::Button::new(
                    RichText::new("Accept the terms and import").color(Color32::WHITE),
                )
                .fill(self.accent().fill);
                if ui.add_enabled(ready, accept).clicked() {
                    done = Some(true);
                }
            });
        });
        if read {
            self.read_dye(&mut import);
        }
        match done {
            Some(true) => {
                let design = self
                    .doc
                    .as_ref()
                    .map(|d| d.path.to_string_lossy().into_owned());
                let parameters = Self::dye_parameters(&import).map(|mut p| {
                    p["accept_licence"] = json!(true);
                    if let Some(design) = &design {
                        p["append_to"] = json!(design);
                    }
                    p
                });
                match parameters {
                    Ok(p) => {
                        if self.quick("import-fluorophore", p).is_some() {
                            let id = import.id.trim().to_owned();
                            self.notice = Some((false, format!("Dye `{id}` imported")));
                            self.apply(vec![json!({
                                "op": "set", "table": "fluorophore", "id": id,
                                "key": "concentrations",
                                "value": [{ "sample": import.sample, "layer": import.layer, "micromolar": 1.0 }],
                            })]);
                        }
                    }
                    Err(why) => {
                        import.error = Some(why);
                        self.dye_import = Some(import);
                    }
                }
            }
            Some(false) => {}
            None if response.should_close() => {}
            None => self.dye_import = Some(import),
        }
    }

    /// The licence notice of a material file being imported, to accept or cancel.
    fn licence_dialog(&mut self, ctx: &egui::Context) {
        let Some((path, name, preview)) = self.licence.clone() else {
            return;
        };
        let response = egui::Modal::new(egui::Id::unique("licence")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.label(
                RichText::new(format!("Import material {name}"))
                    .strong()
                    .size(14.0),
            );
            for (title, key) in [("Notice", "notice"), ("References", "references")] {
                if let Some(text) = preview[key].as_str().filter(|t| !t.is_empty()) {
                    ui.label(RichText::new(title).color(DARK.text_dim));
                    ui.label(text);
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    return Some(false);
                }
                let accept =
                    egui::Button::new(RichText::new("Accept and import").color(Color32::WHITE))
                        .fill(self.accent().fill);
                if ui.add(accept).clicked() {
                    return Some(true);
                }
                None
            })
            .inner
        });
        match response.inner {
            Some(true) => {
                self.licence = None;
                let parameters = json!({
                    "path": path.to_string_lossy(), "name": name, "accept_licence": true,
                });
                if self.quick("import-material", parameters).is_some() {
                    self.notice = Some((false, format!("Material imported: {name}")));
                }
            }
            Some(false) => self.licence = None,
            None if response.should_close() => self.licence = None,
            None => {}
        }
    }

    /// New's chooser: a planar layout, or a table layout on a breadboard of a pitch.
    fn new_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut pitch) = self.new_dialog else {
            return;
        };
        let mut open = true;
        let mut chosen: Option<Option<f64>> = None;
        egui::Window::new("New layout")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if ui
                    .button("Planar")
                    .on_hover_text("Items placed along a folded optical axis")
                    .clicked()
                {
                    chosen = Some(None);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button("Table")
                        .on_hover_text("Items placed on the holes of a breadboard, at a height")
                        .clicked()
                    {
                        chosen = Some(Some(pitch));
                    }
                    ui.label(RichText::new("pitch").color(DARK.text_dim));
                    ui.add(
                        egui::DragValue::new(&mut pitch)
                            .range(1.0..=200.0)
                            .speed(0.1)
                            .suffix(" mm"),
                    );
                    if ui
                        .small_button("25 mm")
                        .on_hover_text("Metric breadboard")
                        .clicked()
                    {
                        pitch = 25.0;
                    }
                    if ui
                        .small_button("1 in")
                        .on_hover_text("Imperial breadboard, 25.4 mm")
                        .clicked()
                    {
                        pitch = 25.4;
                    }
                });
            });
        self.new_dialog = open.then_some(pitch);
        if let Some(table) = chosen {
            self.new_dialog = None;
            self.new_layout(table);
        }
    }

    /// Ends the Move tool, dropping what is pending (written already when applied).
    fn end_move(&mut self) {
        self.move_on = false;
        self.move_tool.drag = None;
        self.move_tool.pending.clear();
    }

    /// The open design's folder, where the file dialogs start.
    fn folder(&self) -> Option<PathBuf> {
        self.doc
            .as_ref()
            .and_then(|d| d.path.parent().map(PathBuf::from))
            .filter(|f| !f.as_os_str().is_empty())
    }

    /// Starts a new layout: planar, or a table with this pitch (mm), saved where asked.
    fn new_layout(&mut self, table: Option<f64>) {
        // Where: asked, starting next to the open design; the dialog has asked already
        // whether to replace a file that is there.
        let folder = self.folder();
        let Some(mut path) = (self.chooser)(Choice::Save {
            folder,
            name: "layout.optobench".into(),
        }) else {
            return;
        };
        if path.extension().is_none_or(|e| e != "optobench") {
            path.as_mut_os_string().push(".optobench");
        }
        if path.is_file() && std::fs::remove_file(&path).is_err() {
            self.notice = Some((
                true,
                format!("New: {} could not be replaced", path.display()),
            ));
            return;
        }
        let result = optobench_commands::Registry::standard().run(
            "edit",
            &json!({
                "path": path.to_string_lossy(),
                "create": match table {
                    Some(pitch) => json!({ "layout": "table", "pitch": pitch }),
                    None => json!({ "layout": "planar" }),
                },
            }),
        );
        match result {
            Ok(_) => {
                self.open(path);
                self.workspace = 1;
            }
            Err(e) => {
                if let Some(doc) = &mut self.doc {
                    doc.messages.push(crate::document::Message {
                        error: true,
                        text: format!("New: {}", e.message),
                    });
                }
            }
        }
    }

    /// Whether a control can run now, or why not.
    fn available(&self, control: Control) -> Result<(), String> {
        let layout = || -> Result<(), String> {
            match self.design().and_then(|d| d["layout"].as_str()) {
                Some(_) => Ok(()),
                None => Err("for layouts (planar or table)".into()),
            }
        };
        match control {
            Control::Action(Action::Open | Action::New) => Ok(()),
            Control::Action(Action::Undo) => match &self.doc {
                Some(doc) if !doc.undo.is_empty() => Ok(()),
                Some(_) => Err("nothing to undo".into()),
                None => Err("open a design first".into()),
            },
            Control::Action(Action::Apply) => match &self.doc {
                Some(doc) if doc.optimised.is_some() => Ok(()),
                _ => Err("optimise first".into()),
            },
            Control::Action(Action::Remove) => self
                .removal()
                .map(|_| ())
                .ok_or_else(|| "select an item of the design".into()),
            Control::Action(Action::Add(category)) => layout().and_then(|()| {
                let layout = self.design().and_then(|d| d["layout"].as_str());
                let kind = self.last_type(category);
                if kind.fits(layout.unwrap_or("")) {
                    Ok(())
                } else {
                    Err(format!("{}: for table layouts", kind.name()))
                }
            }),
            Control::Action(Action::ApplyLive) => match (&self.live, &self.doc) {
                (None, _) => {
                    Err("turn Live on first: it writes into the design open in SolidCraft".into())
                }
                (Some(_), Some(doc)) if doc.optimised.is_some() => Ok(()),
                _ => Err("optimise first".into()),
            },
            Control::Action(Action::Live) => match self.design() {
                Some(d) if d["kind"] == "sidecar" => Ok(()),
                Some(_) => Err("the live link traces a CAD design: open its sidecar".into()),
                None => Err("open a sidecar first".into()),
            },
            Control::Action(Action::TagLens) => self.tagging(false).map(|_| ()),
            Control::Action(Action::TagMirror) => self.tagging(true).map(|_| ()),
            Control::Action(_) => self
                .doc
                .as_ref()
                .map(|_| ())
                .ok_or_else(|| "open a design first".into()),
            Control::Command(id) => {
                let doc = self.doc.as_ref().ok_or("open a design first")?;
                if doc.running.iter().any(|c| c == id) {
                    return Err("running".into());
                }
                doc.parameters(id).map(|_| ())
            }
        }
    }

    fn label(control: Control) -> String {
        match control {
            Control::Action(a) => a.label().to_owned(),
            Control::Command(id) => optobench_commands::Registry::standard()
                .get(id)
                .map_or(id.to_owned(), |c| c.label.to_owned()),
        }
    }

    /// The icon id of a control: the command's from the registry, or the action's.
    fn icon(control: Control) -> String {
        match control {
            Control::Action(a) => a.icon().to_owned(),
            Control::Command(id) => optobench_commands::Registry::standard()
                .get(id)
                .map_or(id.to_owned(), |c| c.icon.to_owned()),
        }
    }

    fn summary(control: Control) -> String {
        match control {
            Control::Action(a) => a.summary().to_owned(),
            Control::Command(id) => optobench_commands::Registry::standard()
                .get(id)
                .map_or(String::new(), |c| c.summary.to_owned()),
        }
    }

    // ----- The frame -----

    fn app_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            mark(ui, 14.0, self.accent().fill);
            ui.label(RichText::new("optobench").strong().size(14.0));
            ui.separator();
            if self.doc.is_none() {
                let keys = ui.ctx().format_shortcut(&OPEN);
                ui.label(
                    RichText::new(format!(
                        "Open a design ({keys}), or drop a .optobench file on the window"
                    ))
                    .color(DARK.text_dim),
                );
            }
            let data = egui::TextEdit::singleline(&mut self.data_directory)
                .hint_text("data directory (default: the platform's)")
                .desired_width(220.0);
            let response = ui.add(data).on_hover_text(
                "Where imported materials, parts and curves are. Enter reloads the design.",
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.activate(Control::Action(Action::Reload));
            }
            if ui
                .small_button("…")
                .on_hover_text("Choose the data directory")
                .clicked()
            {
                let folder = Some(PathBuf::from(self.data_directory.trim()))
                    .filter(|f| !f.as_os_str().is_empty());
                if let Some(chosen) = (self.chooser)(Choice::Folder { folder }) {
                    self.data_directory = chosen.to_string_lossy().into_owned();
                    self.activate(Control::Action(Action::Reload));
                }
            }
            if let Some(doc) = &self.doc {
                ui.separator();
                Frame::new()
                    .fill(DARK.panel)
                    .corner_radius(CornerRadius::same(DARK.radius_md))
                    .inner_margin(Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(doc.name()).strong())
                            .on_hover_text(doc.path.to_string_lossy());
                    });
                if !doc.running.is_empty() {
                    ui.spinner();
                    ui.label(RichText::new(doc.running.join(", ")).color(DARK.text_dim));
                }
            }
            ui.with_layout(EguiLayout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).color(DARK.text_dim),
                );
            });
        });
    }

    fn workspace_tile(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(104.0, 78.0), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Workspace"));
        let fill = if response.hovered() {
            accent.soft.gamma_multiply(1.3)
        } else {
            accent.soft
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(DARK.radius_lg), fill);
        ui.painter().line_segment(
            [
                rect.left_top() + Vec2::new(10.0, 1.0),
                rect.right_top() + Vec2::new(-10.0, 1.0),
            ],
            Stroke::new(3.0, accent.fill),
        );
        // The workspace's emblem.
        crate::icons::draw(
            ui.painter(),
            egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 15.0), Vec2::splat(30.0)),
            &format!("workspace-{}", WORKSPACES[self.workspace].id),
            true,
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 10.0),
            egui::Align2::CENTER_CENTER,
            WORKSPACES[self.workspace].name,
            egui::FontId::proportional(14.0),
            DARK.text,
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 26.0),
            egui::Align2::CENTER_CENTER,
            "Workspace",
            egui::FontId::proportional(10.5),
            DARK.text_dim,
        );
        chevron(
            ui.painter(),
            rect.center() + Vec2::new(30.0, 26.0),
            DARK.text_dim,
        );
        egui::Popup::menu(&response).show(|ui| {
            for (i, w) in WORKSPACES.iter().enumerate() {
                let text = RichText::new(w.name).color(if i == self.workspace {
                    w.accent.ink
                } else {
                    DARK.text
                });
                if ui.selectable_label(i == self.workspace, text).clicked() {
                    self.workspace = i;
                    self.tab = 0;
                    ui.close();
                }
            }
        });
    }

    /// A ribbon button: an icon tile (the command's initial until the icon set lands)
    /// over its label.
    fn ribbon_button(&mut self, ui: &mut egui::Ui, item: Item) {
        let available = self.available(item.control);
        // As wide as the label needs, at least 64 points.
        let label = Self::label(item.control);
        let width = ui
            .painter()
            .layout_no_wrap(label.clone(), egui::FontId::proportional(11.0), DARK.text)
            .size()
            .x;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new((width + 12.0).max(64.0), 58.0), Sense::click());
        let enabled = available.is_ok();
        if response.hovered() && enabled {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(DARK.radius_md), DARK.hover);
        }
        let ink = if enabled {
            DARK.text
        } else {
            DARK.text_dim.gamma_multiply(0.6)
        };
        let icon = Vec2::new(26.0, 26.0);
        let icon_rect =
            egui::Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 18.0), icon);
        let active = match item.control {
            Control::Action(Action::Rays) => self.show_rays,
            Control::Action(Action::Colours) => self.view.by_wavelength,
            Control::Action(Action::Live) => self.live.is_some(),
            _ => false,
        };
        if active {
            ui.painter().rect_filled(
                icon_rect.expand(3.0),
                CornerRadius::same(DARK.radius_sm),
                self.accent().soft,
            );
        }
        // A category shows the type it adds.
        let icon = match item.control {
            Control::Action(Action::Add(category)) => self
                .last_types
                .get(&category)
                .map_or(category.icon(), |t| t.icon())
                .to_owned(),
            other => Self::icon(other),
        };
        crate::icons::draw(ui.painter(), icon_rect, &icon, enabled);
        ui.painter().text(
            rect.center_bottom() - Vec2::new(0.0, 9.0),
            egui::Align2::CENTER_CENTER,
            &label,
            egui::FontId::proportional(11.0),
            ink,
        );
        // Named for screen readers (and the interface tests).
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.clone()));
        let summary = match item.control {
            Control::Action(Action::Add(category)) => {
                let kind = self.last_type(category);
                format!(
                    "{}: {}. The arrow has the other types",
                    kind.name(),
                    kind.help()
                )
            }
            other => Self::summary(other),
        };
        let response = match &available {
            Ok(()) => response.on_hover_text(summary),
            Err(why) => response.on_hover_text(format!("{summary}: {why}")),
        };
        if response.clicked() && enabled {
            self.activate(item.control);
        }
        if let Control::Action(Action::Add(category)) = item.control {
            self.type_arrow(ui, rect, category);
        }
    }

    /// The arrow at a category button's corner, and the menu of its types.
    fn type_arrow(&mut self, ui: &mut egui::Ui, button: egui::Rect, category: Category) {
        let Some(design) = self.design().filter(|d| d["layout"].is_string()).cloned() else {
            return;
        };
        let rect = egui::Rect::from_min_max(
            egui::pos2(button.right() - 18.0, button.top()),
            egui::pos2(button.right(), button.top() + 36.0),
        );
        let response = ui.interact(
            rect,
            ui.scope_id().with(("types", category.name())),
            Sense::click(),
        );
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(DARK.radius_sm), DARK.hover);
        }
        chevron(ui.painter(), rect.center(), DARK.text);
        let name = format!("{} types", category.name());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
        let mut chosen = None;
        egui::Popup::menu(&response).show(|ui| {
            chosen = type_menu(ui, category, &design);
        });
        if let Some(kind) = chosen {
            self.begin_adding(kind);
        }
    }

    fn section(&mut self, ui: &mut egui::Ui, section: &Section) {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                for item in section.items.iter().filter(|i| i.promoted) {
                    self.ribbon_button(ui, *item);
                }
            });
            ui.menu_button(
                RichText::new(section.name).size(10.5).color(DARK.text_dim),
                |ui| {
                    for item in section.items {
                        let enabled = self.available(item.control).is_ok();
                        if ui
                            .add_enabled(enabled, egui::Button::new(Self::label(item.control)))
                            .clicked()
                        {
                            self.activate(item.control);
                            ui.close();
                        }
                    }
                },
            );
        });
        ui.separator();
    }

    fn ribbon(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            ui.add_space(6.0);
            self.workspace_tile(ui);
            ui.add_space(6.0);
            let accent = self.accent();
            match WORKSPACES[self.workspace].layout {
                Layout::Ribbon(tabs) => {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            for (i, tab) in tabs.iter().enumerate() {
                                let on = i == self.tab;
                                let text = RichText::new(tab.name).color(if on {
                                    accent.ink
                                } else {
                                    DARK.text
                                });
                                let button = egui::Button::new(text).fill(if on {
                                    accent.soft
                                } else {
                                    Color32::TRANSPARENT
                                });
                                if ui.add(button).clicked() {
                                    self.tab = i;
                                }
                            }
                        });
                        let tab = tabs[self.tab.min(tabs.len() - 1)];
                        ui.horizontal(|ui| {
                            for section in tab.sections {
                                self.section(ui, section);
                            }
                        });
                    });
                }
                Layout::Stages {
                    stages,
                    primary,
                    tools,
                } => {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            for (i, stage) in stages.iter().enumerate() {
                                if i > 0 {
                                    ui.label(RichText::new("—").color(DARK.text_dim));
                                }
                                self.stage_chip(ui, i, stage, accent);
                            }
                            ui.with_layout(EguiLayout::right_to_left(Align::Center), |ui| {
                                ui.add_space(8.0);
                                let enabled = self.available(primary).is_ok();
                                let button = egui::Button::new(
                                    RichText::new(Self::label(primary))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(accent.fill)
                                .min_size(Vec2::new(96.0, 28.0));
                                if ui.add_enabled(enabled, button).clicked() {
                                    self.activate(primary);
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            for item in tools {
                                self.ribbon_button(ui, *item);
                            }
                        });
                    });
                }
            }
        });
    }

    fn stage_chip(&mut self, ui: &mut egui::Ui, i: usize, stage: &Stage, accent: Accent) {
        let on = i == self.stage;
        let text = RichText::new(format!("{}  {}", i + 1, stage.name)).color(if on {
            accent.ink
        } else {
            DARK.text
        });
        let button = egui::Button::new(text)
            .fill(if on {
                accent.soft
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(14));
        if ui.add(button).clicked() {
            self.stage = i;
        }
    }

    fn browser(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Browser").strong().size(14.0));
            if let Some(scene) = self.doc.as_ref().and_then(|d| d.scene.as_ref()) {
                ui.with_layout(EguiLayout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} items", scene.items.len())).color(DARK.text_dim),
                    );
                });
            }
        });
        ui.separator();
        let Some(scene) = self.doc.as_ref().and_then(|d| d.scene.clone()) else {
            ui.label(RichText::new("No design open").color(DARK.text_dim));
            return;
        };
        if self.hidden.len() != scene.items.len() {
            self.hidden = vec![false; scene.items.len()];
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui, app: &mut Self, index: usize, label: String| {
                    ui.horizontal(|ui| {
                        let mut visible = !app.hidden[index];
                        if ui
                            .checkbox(&mut visible, "")
                            .on_hover_text("Show or hide")
                            .changed()
                        {
                            app.hidden[index] = !visible;
                        }
                        let on = app.selected == Some(index);
                        let colour = viewport::role_colour(&scene.items[index].role);
                        swatch(ui, colour);
                        if ui.selectable_label(on, label).clicked() {
                            app.selected = if on { None } else { Some(index) };
                            app.focus = None;
                        }
                    });
                };
                if crate::board::Board::of(&scene.design, &scene).is_some() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_board, "")
                            .on_hover_text("Show or hide the breadboard");
                        swatch(ui, Color32::from_rgb(56, 61, 71));
                        let key = ("table".to_owned(), "board".to_owned());
                        let on = self.focus.as_ref() == Some(&key);
                        if ui.selectable_label(on, "Breadboard").clicked() {
                            self.focus = (!on).then_some(key);
                            self.selected = None;
                        }
                    });
                }
                let groups = editors::groups_of(&scene.design);
                if !groups.is_empty() {
                    egui::CollapsingHeader::new(format!("Groups ({})", groups.len()))
                        .default_open(true)
                        .show(ui, |ui| {
                            for g in &groups {
                                let members: Vec<String> =
                                    ["element", "source", "detector", "proxy"]
                                        .iter()
                                        .filter_map(|t| scene.design[*t].as_array())
                                        .flatten()
                                        .filter(|e| e["group"] == g.as_str())
                                        .filter_map(|e| e["id"].as_str().map(str::to_owned))
                                        .collect();
                                // Its CAD parts too (a sidecar's `occurrences`, M18).
                                let parts: Vec<String> = scene.design["group"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter(|x| x["id"] == g.as_str())
                                    .flat_map(|x| x["occurrences"].as_array().cloned().unwrap_or_default())
                                    .filter_map(|o| o.as_str().map(str::to_owned))
                                    .collect();
                                let label = format!(
                                    "{g}  ·  {}",
                                    members.iter().chain(&parts).cloned().collect::<Vec<_>>().join(", ")
                                );
                                let key = ("group".to_owned(), g.clone());
                                let on = self.focus.as_ref() == Some(&key);
                                if ui
                                    .selectable_label(on, label)
                                    .on_hover_text(
                                        "Its Properties (its degrees of freedom); its first item selected, so Move moves the whole group",
                                    )
                                    .clicked()
                                {
                                    let focus = Some(key);
                                    if let Some(first) = members.first() {
                                        match scene.items.iter().position(|i| &i.id == first) {
                                            Some(i) => self.selected = Some(i),
                                            None => self.selected = None,
                                        }
                                    }
                                    self.focus = focus;
                                }
                            }
                        });
                }
                // Every source of the design, those turned off too (M22b): an eye that shows
                // or hides its rays (the view only), a switch that turns it on or off (saved).
                let sources: Vec<Value> = scene.design["source"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let mut switched = Vec::new();
                egui::CollapsingHeader::new(format!("Sources ({})", sources.len()))
                    .default_open(true)
                    .show(ui, |ui| {
                        for entry in &sources {
                            let Some(id) = entry["id"].as_str() else {
                                continue;
                            };
                            let enabled = entry["enabled"].as_bool().unwrap_or(true);
                            ui.horizontal(|ui| {
                                let mut shown = !self.view.hidden_sources.contains(id);
                                if ui
                                    .checkbox(&mut shown, "")
                                    .on_hover_text("Show or hide its rays (the view only)")
                                    .changed()
                                {
                                    if shown {
                                        self.view.hidden_sources.remove(id);
                                    } else {
                                        self.view.hidden_sources.insert(id.to_owned());
                                    }
                                }
                                let colour = if entry["ray_colour"] == "wavelength" {
                                    let w = entry["wavelength_um"]
                                        .as_f64()
                                        .or_else(|| entry["spectrum"][0][0].as_f64())
                                        .unwrap_or(0.55);
                                    crate::viewport::wavelength_colour(w)
                                } else {
                                    crate::viewport::ray_colour("detected", 0)
                                };
                                swatch(ui, colour);
                                let focused = self.focus.as_ref()
                                    == Some(&("source".to_owned(), id.to_owned()));
                                let label = if enabled {
                                    RichText::new(id)
                                } else {
                                    RichText::new(format!("{id}  ·  off")).color(DARK.text_dim)
                                };
                                if ui.selectable_label(focused, label).clicked() {
                                    self.focus = (!focused).then(|| ("source".to_owned(), id.to_owned()));
                                    self.selected = None;
                                }
                                let mut on = enabled;
                                if ui
                                    .toggle_value(&mut on, if enabled { "on" } else { "off" })
                                    .on_hover_text("Turn it on or off: a source that is off is not traced (saved in the design)")
                                    .clicked()
                                {
                                    switched.push(if on {
                                        json!({ "op": "unset", "table": "source", "id": id, "key": "enabled" })
                                    } else {
                                        json!({ "op": "set", "table": "source", "id": id, "key": "enabled", "value": false })
                                    });
                                }
                            });
                        }
                    });
                if !switched.is_empty() {
                    self.apply(switched);
                }
                // The optics by the toolbar's categories (M23): a cube as one entry under
                // Filters, its optics beneath it; each subsection with a box that shows or
                // hides all of it.
                let groups = browser_optics(&scene);
                let total: usize = groups.iter().map(|g| g.1.len()).sum();
                egui::CollapsingHeader::new(format!("Optics ({total})"))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (title, entries) in groups {
                            let members: Vec<usize> =
                                entries.iter().flat_map(Listed::members).collect();
                            let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                ui.ctx(),
                                ui.make_persistent_id(("optics", title)),
                                true,
                            );
                            state
                                .show_header(ui, |ui| {
                                    visibility_box(ui, &mut self.hidden, &members, title);
                                    ui.label(format!("{title} ({})", entries.len()));
                                })
                                .body(|ui| {
                                    for entry in entries {
                                        match entry {
                                            Listed::Item(i) => {
                                                let item = &scene.items[i];
                                                row(ui, self, i, format!("{}  ·  {}", item.id, item.role));
                                            }
                                            Listed::Cube { id, optics, all } => {
                                                let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                                    ui.ctx(),
                                                    ui.make_persistent_id(("cube", &id)),
                                                    false,
                                                );
                                                state
                                                    .show_header(ui, |ui| {
                                                        visibility_box(ui, &mut self.hidden, &all, &id);
                                                        swatch(ui, viewport::role_colour("beamsplitter"));
                                                        // Selecting a cube selects one of its optics:
                                                        // Move and Properties take the whole cube.
                                                        let on = optics.contains(&self.selected.unwrap_or(usize::MAX));
                                                        if ui.selectable_label(on, format!("{id}  ·  cube")).clicked() {
                                                            self.selected = if on { None } else { optics.first().copied() };
                                                            self.focus = None;
                                                        }
                                                    })
                                                    .body(|ui| {
                                                        for i in optics {
                                                            let item = &scene.items[i];
                                                            row(ui, self, i, format!("{}  ·  {}", item.id, item.role));
                                                        }
                                                    });
                                            }
                                        }
                                    }
                                });
                        }
                    });
                // Mechanics (M23): irises and tubes, as the toolbar adds them, and a sidecar's
                // CAD bodies by occurrence.
                let proxies: Vec<(usize, String)> = scene
                    .design["proxy"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| {
                        let id = p["id"].as_str()?;
                        let i = scene.items.iter().position(|it| it.kind == "proxy" && it.id == id)?;
                        let kind = match p["kind"].as_str() {
                            Some("plate") => "iris",
                            Some(other) => other,
                            None => "proxy",
                        };
                        Some((i, format!("{id}  ·  {kind}")))
                    })
                    .collect();
                let occurrences = scene.occurrences();
                egui::CollapsingHeader::new(format!(
                    "Mechanics ({})",
                    proxies.len() + occurrences.len()
                ))
                .default_open(true)
                .show(ui, |ui| {
                    for (i, label) in proxies {
                        row(ui, self, i, label);
                    }
                    for (name, members) in occurrences {
                        egui::CollapsingHeader::new(name)
                            .id_salt(members[0])
                            .show(ui, |ui| {
                                for i in members {
                                    row(
                                        ui,
                                        self,
                                        i,
                                        scene.items[i]
                                            .id
                                            .rsplit('/')
                                            .next()
                                            .unwrap_or("")
                                            .to_owned(),
                                    );
                                }
                            });
                    }
                });
                let detectors: Vec<usize> = (0..scene.items.len())
                    .filter(|&i| scene.items[i].role == "detector")
                    .collect();
                egui::CollapsingHeader::new(format!("Detectors ({})", detectors.len()))
                    .default_open(true)
                    .show(ui, |ui| {
                        for i in detectors {
                            row(ui, self, i, scene.items[i].id.clone());
                        }
                    });
                // Light paths, actuators and dyes (M21g, M22c): chosen here, edited in
                // Properties; dyes are added from a sample's Properties.
                let actuator_curves: Vec<String> = self
                    .imported_curves
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|c| c["kind"] == "actuator")
                    .filter_map(|c| c["name"].as_str().map(str::to_owned))
                    .collect();
                let mut added = Vec::new();
                for (table, title) in [
                    ("light_path", "Light paths"),
                    ("actuator", "Actuators"),
                    ("fluorophore", "Dyes"),
                ] {
                    let entries: Vec<Value> =
                        scene.design[table].as_array().cloned().unwrap_or_default();
                    let taken = |id: &str| entries.iter().any(|e| e["id"] == id);
                    egui::CollapsingHeader::new(format!("{title} ({})", entries.len()))
                        .id_salt(table)
                        .default_open(true)
                        .show(ui, |ui| {
                            for e in &entries {
                                let Some(id) = e["id"].as_str() else { continue };
                                let key = (table.to_owned(), id.to_owned());
                                let on = self.focus.as_ref() == Some(&key);
                                let label = match table {
                                    "light_path" => format!(
                                        "{id}  ·  {}",
                                        e["purpose"].as_str().unwrap_or("?")
                                    ),
                                    "fluorophore" if e["gaussian"].is_object() => {
                                        format!("{id}  ·  test dye")
                                    }
                                    _ => id.to_owned(),
                                };
                                if ui.selectable_label(on, label).clicked() {
                                    self.focus = (!on).then_some(key);
                                    self.selected = None;
                                }
                            }
                            let fresh = |stem: &str| {
                                (1..)
                                    .map(|k| format!("{stem}{k}"))
                                    .find(|id| !taken(id))
                                    .unwrap_or_default()
                            };
                            match table {
                                "light_path" => {
                                    let first = scene.design["source"][0]["id"].as_str();
                                    match first {
                                        Some(source) => {
                                            for purpose in ["image", "stimulate"] {
                                                if ui
                                                    .small_button(format!("Add a light path to {purpose}"))
                                                    .on_hover_text("Sources on together and what for (separation); choose its sources in Properties")
                                                    .clicked()
                                                {
                                                    let id = fresh(purpose);
                                                    added.push((
                                                        json!({ "op": "add", "table": "light_path", "entry": [
                                                            ["id", id], ["sources", [source]], ["purpose", purpose],
                                                        ] }),
                                                        (table.to_owned(), id),
                                                    ));
                                                }
                                            }
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new("Add a source first")
                                                    .color(DARK.text_dim),
                                            );
                                        }
                                    }
                                }
                                "actuator" => {
                                    if actuator_curves.is_empty() {
                                        ui.label(
                                            RichText::new("Import an action spectrum first: drop a curve table on the window, kind actuator")
                                                .color(DARK.text_dim)
                                                .size(11.0),
                                        );
                                    }
                                    for name in &actuator_curves {
                                        if ui
                                            .small_button(format!("Add {name}"))
                                            .on_hover_text("What stimulating light acts on, by its imported action spectrum")
                                            .clicked()
                                        {
                                            let id: String = name
                                                .chars()
                                                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                                                .collect();
                                            let id = if taken(&id) { fresh(&id) } else { id };
                                            added.push((
                                                json!({ "op": "add", "table": "actuator", "entry": [
                                                    ["id", id], ["curve", name],
                                                ] }),
                                                (table.to_owned(), id),
                                            ));
                                        }
                                    }
                                }
                                _ => {
                                    ui.label(
                                        RichText::new("Add dyes in a sample's Properties")
                                            .color(DARK.text_dim)
                                            .size(11.0),
                                    );
                                }
                            }
                        });
                }
                for (op, focus) in added {
                    self.apply(vec![op]);
                    self.focus = Some(focus);
                    self.selected = None;
                }
                // What the optimiser aligns for: always listed, terms added here.
                let merit = scene.design["merit"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                // Detectors no direct light reaches, and why: their terms cannot be measured.
                let no_direct: Vec<(String, String)> = self
                    .doc
                    .as_ref()
                    .and_then(|d| d.trace.as_ref())
                    .and_then(|t| t.report["detectors"].as_array().cloned())
                    .into_iter()
                    .flatten()
                    .filter_map(|d| {
                        Some((
                            d["id"].as_str()?.to_owned(),
                            d["no_direct_light"].as_str()?.to_owned(),
                        ))
                    })
                    .collect();
                let first_detector = editors::first_detector(&scene.design);
                let backscatter =
                    editors::backscatter_term(&scene.design, self.selected_detector().as_deref());
                egui::CollapsingHeader::new(format!("Merit ({})", merit.len()))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (i, term) in merit.iter().enumerate() {
                            let key = ("merit".to_owned(), i.to_string());
                            let on = self.focus.as_ref() == Some(&key);
                            let target = match &term["target"] {
                                Value::Null => String::new(),
                                t => format!(" → {t}"),
                            };
                            let label = if term["kind"] == "backfill" {
                                format!(
                                    "backfill · {}{}, target {} %",
                                    term["objective"].as_str().unwrap_or("?"),
                                    term["source"]
                                        .as_str()
                                        .map(|s| format!(" ({s})"))
                                        .unwrap_or_default(),
                                    term["target"].as_f64().unwrap_or(100.0)
                                )
                            } else if term["kind"] == "irradiance" {
                                format!(
                                    "irradiance · {} at {} mm",
                                    term["sample"].as_str().unwrap_or("?"),
                                    term["depth_mm"].as_f64().unwrap_or(0.0)
                                )
                            } else {
                                format!(
                                    "{} · {}{target}{}",
                                    term["kind"].as_str().unwrap_or("?"),
                                    term["detector"].as_str().unwrap_or(""),
                                    term["emission"]
                                        .as_str()
                                        .map(|d| format!(" · dye {d}"))
                                        .unwrap_or_default()
                                )
                            };
                            let why = no_direct
                                .iter()
                                .find(|(d, _)| term["detector"].as_str() == Some(d.as_str()))
                                // On a dye's light it is measured on that, not the direct light.
                                .filter(|_| editors::on_detector_light(term) && term["emission"].is_null())
                                .map(|(_, why)| why);
                            let label = match why {
                                Some(_) => RichText::new(format!("! {label}")).color(DARK.error),
                                None => RichText::new(label),
                            };
                            let row = ui.selectable_label(on, label);
                            let row = match why {
                                Some(why) => row.on_hover_text(format!("Cannot be measured: {why}")),
                                None => row,
                            };
                            if row.clicked() {
                                self.focus = (!on).then_some(key);
                                self.selected = None;
                            }
                        }
                        ui.menu_button("Add a term", |ui| {
                            if let Some(ops) = &backscatter {
                                if ui
                                    .button("backscatter")
                                    .on_hover_text("as little light as possible coming back (%): on the selected detector (a returning one in the beam: what comes back over what goes through; a screen behind a part: its share of the launched power), else on a returning detector, added at the laser when there is none")
                                    .clicked()
                                {
                                    self.apply(ops.clone());
                                    self.focus = Some(("merit".into(), merit.len().to_string()));
                                    self.selected = None;
                                    ui.close();
                                }
                            }
                            let Some(detector) = &first_detector else {
                                ui.label(
                                    RichText::new("Add a detector first: terms are measured on one")
                                        .color(DARK.text_dim),
                                );
                                return;
                            };
                            for (kind, help) in [
                                ("centring", "the beam on the detector's centre (mm)"),
                                ("pointing", "the beam along the detector's axis (mrad)"),
                                ("collimation", "the beam collimated: no spread of directions (mrad)"),
                                ("diameter", "the beam this wide (mm; target 5 to start)"),
                                ("focus", "the smallest spot (mm)"),
                                ("power", "as much light as possible arriving"),
                                ("signal", "as much fluorescence counted as possible (photons/s; the design's dyes)"),
                                ("irradiance", "the light as concentrated as possible where it enters the first sample (its RMS radius there)"),
                                ("backfill", "the first objective's back aperture filled: the beam's diameter there over 2 f NA, 100 % (of the first source whose light reaches it, in the last trace)"),
                                ("headroom", "adjusters near the middle of their ranges (small weight)"),
                            ] {
                                if ui.button(kind).on_hover_text(help).clicked() {
                                    let mut entry = vec![json!(["kind", kind])];
                                    if kind == "backfill" {
                                        let objective = scene.design["element"]
                                            .as_array()
                                            .into_iter()
                                            .flatten()
                                            .find(|e| e["kind"] == "objective")
                                            .and_then(|e| e["id"].as_str());
                                        let Some(objective) = objective else {
                                            self.notice = Some((true, "backfill is measured at an objective: add one first".into()));
                                            ui.close();
                                            continue;
                                        };
                                        entry.push(json!(["objective", objective]));
                                        let source = self
                                            .doc
                                            .as_ref()
                                            .and_then(|d| d.trace.as_ref())
                                            .and_then(|t| t.report["backfill"].as_array().cloned())
                                            .into_iter()
                                            .flatten()
                                            .find(|b| b["objective"] == objective)
                                            .and_then(|b| b["source"].as_str().map(str::to_owned));
                                        if let Some(source) = source {
                                            entry.push(json!(["source", source]));
                                        }
                                        entry.push(json!(["target", 100.0]));
                                    } else if kind == "irradiance" {
                                        let sample = scene.design["element"]
                                            .as_array()
                                            .into_iter()
                                            .flatten()
                                            .find(|e| e["kind"] == "sample")
                                            .and_then(|e| e["id"].as_str());
                                        let Some(sample) = sample else {
                                            self.notice = Some((true, "irradiance is measured in a sample: add one first".into()));
                                            ui.close();
                                            continue;
                                        };
                                        entry.push(json!(["sample", sample]));
                                        entry.push(json!(["depth_mm", 0.0]));
                                    } else if kind != "headroom" {
                                        entry.push(json!(["detector", detector]));
                                    }
                                    if kind == "diameter" {
                                        entry.push(json!(["target", 5.0]));
                                    }
                                    self.apply(vec![json!({
                                        "op": "add", "table": "merit", "entry": entry,
                                    })]);
                                    self.focus = Some(("merit".into(), merit.len().to_string()));
                                    self.selected = None;
                                    ui.close();
                                }
                            }
                        });
                        // To focus and to align apart (M24).
                        if !scene.dofs.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Optimise moves").color(DARK.text_dim));
                                for (only, name, help) in [
                                    ("all", "all", "every free degree of freedom"),
                                    ("focus", "focus only", "only slides along an item's own axis, and correction collars; the rest held"),
                                    ("alignment", "alignment only", "only slides across an item's axis, tilts and openings; the focus held"),
                                ] {
                                    if let Some(doc) = &mut self.doc {
                                        let on = doc.optimise_only == only;
                                        if ui.selectable_label(on, name).on_hover_text(help).clicked() {
                                            doc.optimise_only = only;
                                        }
                                    }
                                }
                            });
                        }
                        if !merit.is_empty() && scene.dofs.is_empty() {
                            ui.label(
                                RichText::new("Optimise needs degrees of freedom: add a slide or tilt to an item")
                                    .color(DARK.text_dim)
                                    .size(11.0),
                            );
                        }
                    });
                if !scene.dofs.is_empty() {
                    egui::CollapsingHeader::new(format!(
                        "Degrees of freedom ({})",
                        scene.dofs.len()
                    ))
                    .show(ui, |ui| {
                        for d in &scene.dofs {
                            ui.label(format!(
                                "{}  {:.4} {}",
                                d["name"].as_str().unwrap_or("?"),
                                d["value"].as_f64().unwrap_or(0.0),
                                d["unit"].as_str().unwrap_or("")
                            ));
                        }
                    });
                }
            });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        // The drafts belong to the scene they were typed against.
        if let Some(doc) = &self.doc {
            if doc.scene_version != self.drafts_version {
                self.drafts.clear();
                self.drafts_version = doc.scene_version;
                self.library_mounts = None;
            }
        }
        if self.library_mounts.is_none() {
            let mut parameters = json!({});
            if let (Some(p), Some(d)) = (
                parameters.as_object_mut(),
                self.data_parameter().as_object(),
            ) {
                p.extend(d.clone());
            }
            let parts = optobench_commands::Registry::standard()
                .run("parts", &parameters)
                .ok()
                .and_then(|v| v["parts"].as_array().cloned())
                .unwrap_or_default();
            self.library_mounts =
                Some(parts.into_iter().filter(|p| p["type"] == "mount").collect());
            self.imported_curves = Some(
                optobench_commands::Registry::standard()
                    .run("curves", &parameters)
                    .ok()
                    .and_then(|v| v["curves"].as_array().cloned())
                    .unwrap_or_default(),
            );
        }
        let mut operations = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if let Layout::Stages { stages, .. } = WORKSPACES[self.workspace].layout {
                    let stage = self.stage.min(stages.len() - 1);
                    ui.label(RichText::new(stages[stage].name).strong().size(14.0));
                    ui.label(RichText::new(stages[stage].help).color(DARK.text_dim));
                    ui.separator();
                    self.ready_card(ui);
                    ui.separator();
                    operations = self.stage_editor(ui, stage);
                } else {
                    operations = self.selection_editor(ui);
                }
            });
        self.apply(operations);
    }

    /// Entries of one table, each in a collapsing section with its editor.
    fn table_editor(&mut self, ui: &mut egui::Ui, table: &str, title: &str) -> Vec<Value> {
        let Some(design) = self.design().cloned() else {
            return Vec::new();
        };
        let scene = self.doc.as_ref().and_then(|d| d.scene.clone());
        let library = self.library_mounts.clone().unwrap_or_default();
        let context = match &scene {
            Some(scene) => editors::Context::of(&design).with_places(scene),
            None => editors::Context::of(&design),
        }
        .with_mounts(&design, &library)
        .with_curves(self.imported_curves.as_deref().unwrap_or_default());
        let context = match &self.doc {
            Some(doc) => context.with_clearances(doc),
            None => context,
        };
        let mut operations = Vec::new();
        let list = design[table].as_array().cloned().unwrap_or_default();
        ui.label(RichText::new(format!("{title} ({})", list.len())).strong());
        for (i, entry) in list.iter().enumerate() {
            let name = entry["id"].as_str().map_or_else(
                || {
                    format!(
                        "{} {}",
                        entry["kind"].as_str().unwrap_or("term"),
                        entry["detector"].as_str().unwrap_or("")
                    )
                },
                str::to_owned,
            );
            egui::CollapsingHeader::new(name)
                .id_salt(format!("{table}-{i}"))
                .show(ui, |ui| {
                    let origin = scene
                        .as_ref()
                        .zip(entry["id"].as_str())
                        .and_then(|(scene, id)| origin_of(scene, id));
                    let lens = scene
                        .as_ref()
                        .zip(entry["id"].as_str())
                        .and_then(|(s, id)| {
                            s.items
                                .iter()
                                .find(|i| i.id == id)
                                .and_then(|i| i.lens.clone())
                        });
                    let objective = scene
                        .as_ref()
                        .zip(entry["id"].as_str())
                        .and_then(|(s, id)| {
                            s.items
                                .iter()
                                .find(|i| i.id == id)
                                .and_then(|i| i.objective.clone())
                        });
                    operations.extend(editors::entry(
                        ui,
                        &mut self.drafts,
                        table,
                        entry,
                        i,
                        &context,
                        origin,
                        lens.as_ref(),
                        objective.as_ref(),
                    ));
                });
        }
        operations
    }

    /// The Simulate workspace's editor for a stage.
    fn stage_editor(&mut self, ui: &mut egui::Ui, stage: usize) -> Vec<Value> {
        let Some(design) = self.design().cloned() else {
            return Vec::new();
        };
        let layout = design["layout"].is_string();
        let mut operations = Vec::new();
        let mut begin = None;
        let mut add = |ui: &mut egui::Ui, categories: &[Category]| {
            if !layout {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                for category in categories {
                    ui.menu_button(format!("Add {}", category.name().to_lowercase()), |ui| {
                        begin = begin.or(type_menu(ui, *category, &design));
                    });
                }
            });
        };
        match stage {
            0 => {
                add(ui, &[Category::Source]);
                let more = self.table_editor(ui, "source", "Sources");
                operations.extend(more);
            }
            1 => {
                add(
                    ui,
                    &[
                        Category::Lens,
                        Category::Filters,
                        Category::Mirror,
                        Category::Microscopy,
                        Category::Mechanics,
                    ],
                );
                if !layout {
                    ui.label(
                        RichText::new("Tag CAD bodies as lenses or mirrors in the CAD workspace")
                            .color(DARK.text_dim),
                    );
                }
                let more = self.table_editor(ui, "element", "Optics");
                operations.extend(more);
            }
            2 => {
                add(ui, &[Category::Detector]);
                let more = self.table_editor(ui, "detector", "Detectors");
                operations.extend(more);
                ui.separator();
                let first = editors::first_detector(&design);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Add merit").color(DARK.text_dim));
                    let chosen = self.selected_detector();
                    if let Some(ops) = editors::backscatter_term(&design, chosen.as_deref()) {
                        if ui.small_button("backscatter").clicked() {
                            operations.extend(ops);
                        }
                    }
                    for kind in [
                        "focus",
                        "centring",
                        "pointing",
                        "collimation",
                        "diameter",
                        "power",
                    ] {
                        if let Some(detector) = &first {
                            if ui.small_button(kind).clicked() {
                                // A diameter needs its target: 5 mm to start, set in its
                                // editor.
                                let mut entry =
                                    vec![json!(["kind", kind]), json!(["detector", detector])];
                                if kind == "diameter" {
                                    entry.push(json!(["target", 5.0]));
                                }
                                operations.push(json!({
                                    "op": "add", "table": "merit", "entry": entry,
                                }));
                            }
                        }
                    }
                });
                let more = self.table_editor(ui, "merit", "Merit");
                operations.extend(more);
            }
            _ => {
                ui.label(RichText::new("Runs").strong());
                self.runs_table(ui, 12);
            }
        }
        if let Some(kind) = begin {
            self.begin_adding(kind);
        }
        operations
    }

    /// The editor of what is selected in the view or the browser.
    fn selection_editor(&mut self, ui: &mut egui::Ui) -> Vec<Value> {
        ui.label(RichText::new("Properties").strong().size(14.0));
        ui.separator();
        let Some(doc) = &self.doc else {
            return Vec::new();
        };
        let Some(scene) = &doc.scene else {
            return Vec::new();
        };
        let design = scene.design.clone();
        let context = editors::Context::of(&design)
            .with_places(scene)
            .with_mounts(&design, self.library_mounts.as_deref().unwrap_or_default())
            .with_curves(self.imported_curves.as_deref().unwrap_or_default())
            .with_clearances(doc);
        if self.focus.as_ref().is_some_and(|(t, _)| t == "table") {
            if let Some(board) = crate::board::Board::of(&design, scene) {
                return editors::board(ui, &mut self.drafts, &board);
            }
        }
        // A source or merit term chosen in the browser.
        if let Some((table, key)) = self.focus.clone() {
            let found = if table == "merit" {
                key.parse::<usize>()
                    .ok()
                    .and_then(|i| Some((design["merit"].get(i)?.clone(), i)))
            } else {
                design[&table].as_array().and_then(|l| {
                    l.iter()
                        .enumerate()
                        .find(|(_, e)| e["id"] == key.as_str())
                        .map(|(i, e)| (e.clone(), i))
                })
            };
            if let Some((entry, i)) = found {
                ui.label(RichText::new(format!("{table} {key}")).color(DARK.text_dim));
                let origin = origin_of(scene, &key);
                return editors::entry(
                    ui,
                    &mut self.drafts,
                    &table,
                    &entry,
                    i,
                    &context,
                    origin,
                    None,
                    None,
                );
            }
        }
        let Some(item) = self.selected.and_then(|i| scene.items.get(i)).cloned() else {
            ui.label(
                RichText::new("Select an item in the view or the browser").color(DARK.text_dim),
            );
            return Vec::new();
        };
        let mut operations = Vec::new();
        match entry_of(&design, &item.id) {
            Some((table, entry, i)) => {
                ui.label(RichText::new(format!("{table} · {}", item.role)).color(DARK.text_dim));
                operations = editors::entry(
                    ui,
                    &mut self.drafts,
                    &table,
                    &entry,
                    i,
                    &context,
                    item.origin,
                    item.lens.as_ref(),
                    item.objective.as_ref(),
                );
            }
            None => {
                egui::Grid::new("properties")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for (k, v) in [
                            ("Id", item.id.clone()),
                            ("Kind", item.kind.clone()),
                            ("Role", item.role.clone()),
                            (
                                "Occurrence",
                                item.occurrence.clone().unwrap_or_else(|| "—".into()),
                            ),
                        ] {
                            ui.label(RichText::new(k).color(DARK.text_dim));
                            ui.label(v);
                            ui.end_row();
                        }
                    });
                if context.sidecar && item.role == "absorber" {
                    ui.label(
                        RichText::new(
                            "Tag Lens makes this body a lens; for Tag Mirror, click its reflecting face first",
                        )
                        .color(DARK.text_dim),
                    );
                    // A mount moving with its lens (M19): the part in the lens's group.
                    if let Some(occurrence) = item.occurrence.clone() {
                        let now = editors::group_of_part(&design, &occurrence);
                        let element_of = |g: &str| {
                            design["element"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .find(|e| e["group"] == g)
                                .and_then(|e| e["id"].as_str())
                                .map(str::to_owned)
                        };
                        let shown = now
                            .as_deref()
                            .and_then(element_of)
                            .unwrap_or_else(|| "none".into());
                        let elements: Vec<String> = design["element"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|e| e["id"].as_str().map(str::to_owned))
                            .collect();
                        let mut chosen: Option<Option<String>> = None;
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("moves with").color(DARK.text_dim))
                                .on_hover_text(format!(
                                    "The CAD part `{occurrence}` moves with an element: in its group, it follows the group's degrees of freedom (a lens's mount sliding along the rods with it)"
                                ));
                            egui::ComboBox::from_id_salt("moves-with")
                                .selected_text(&shown)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(shown == "none", "none").clicked() {
                                        chosen = Some(None);
                                    }
                                    for e in &elements {
                                        if ui.selectable_label(&shown == e, e).clicked() {
                                            chosen = Some(Some(e.clone()));
                                        }
                                    }
                                });
                        });
                        if let Some(choice) = chosen {
                            if choice.as_deref() != Some(shown.as_str()) {
                                operations.extend(editors::move_with(
                                    &design,
                                    &occurrence,
                                    choice.as_deref(),
                                ));
                            }
                        }
                        if let Some(g) = &now {
                            ui.label(
                                RichText::new(format!(
                                    "In the group `{g}`: give the group a slide to move them together"
                                ))
                                .color(DARK.text_dim)
                                .size(11.0),
                            );
                        }
                    }
                }
            }
        }
        if item.role == "detector" {
            if let Some(d) = self.doc.as_ref().and_then(|doc| {
                doc.trace.as_ref()?.report["detectors"]
                    .as_array()?
                    .iter()
                    .find(|d| d["id"] == item.id.as_str())
                    .cloned()
            }) {
                ui.separator();
                ui.label(RichText::new("Last trace").strong());
                detector_grid(ui, &d);
            }
        }
        operations
    }

    /// The last runs, newest first: what changed, detected power, and per detector the
    /// centroid, RMS radius and spread.
    fn runs_table(&self, ui: &mut egui::Ui, rows: usize) {
        let Some(doc) = &self.doc else { return };
        if doc.runs.is_empty() {
            ui.label(RichText::new("Trace to start comparing runs").color(DARK.text_dim));
            return;
        }
        egui::Grid::new("runs")
            .num_columns(6)
            .spacing([10.0, 2.0])
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "#",
                    "after",
                    "detected",
                    "centroid (mm)",
                    "rms (mm)",
                    "spread (mrad)",
                ] {
                    ui.label(RichText::new(h).color(DARK.text_dim).size(11.0));
                }
                ui.end_row();
                for run in doc.runs.iter().rev().take(rows) {
                    ui.label(run.number.to_string());
                    ui.label(&run.after);
                    ui.label(format!("{:.2} %", 100.0 * run.detected));
                    match run.detectors.first() {
                        Some((_, c, rms, spread)) => {
                            ui.label(format!("{:.4}, {:.4}", c[0], c[1]));
                            ui.label(format!("{rms:.5}"));
                            ui.label(format!("{spread:.4}"));
                        }
                        None => {
                            ui.label("—");
                            ui.label("—");
                            ui.label("—");
                        }
                    }
                    ui.end_row();
                }
            });
    }

    /// The Ready-to-trace card of the Simulate workspace.
    fn ready_card(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("READY TO TRACE")
                .size(10.5)
                .color(DARK.text_dim),
        );
        let Some(doc) = &self.doc else {
            ui.label("Open a design first");
            return;
        };
        let mut notes: Vec<(bool, String)> = Vec::new();
        match &doc.scene {
            None => notes.push((false, "the scene is still being read".into())),
            Some(scene) => {
                notes.push((
                    !scene.sources.is_empty(),
                    format!("{} source(s)", scene.sources.len()),
                ));
                let detectors = scene.items.iter().filter(|i| i.role == "detector").count();
                notes.push((detectors > 0, format!("{detectors} detector(s)")));
                let optics = scene
                    .items
                    .iter()
                    .filter(|i| {
                        matches!(
                            i.role.as_str(),
                            "lens" | "mirror" | "filter" | "beamsplitter" | "objective" | "sample"
                        )
                    })
                    .count();
                notes.push((true, format!("{optics} optical item(s)")));
            }
        }
        let errors = doc.messages.iter().filter(|m| m.error).count();
        if errors > 0 {
            notes.push((false, format!("{errors} error message(s) below")));
        }
        for (ok, text) in notes {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                let colour = if ok {
                    Color32::from_rgb(127, 209, 174)
                } else {
                    DARK.warning
                };
                ui.painter().circle_filled(r.center(), 4.0, colour);
                ui.label(RichText::new(text).color(if ok { DARK.text } else { DARK.warning }));
            });
        }
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        if let Some((error, text)) = &self.notice {
            ui.label(RichText::new(text).color(if *error { DARK.error } else { DARK.text }));
        }
        if self.doc.is_none() {
            ui.label(RichText::new("Results appear here after a trace").color(DARK.text_dim));
            return;
        }
        // The strip scrolls when its columns do not fit, so it never grows past the size
        // it was given and the view above keeps its room.
        let view = ui.available_size();
        egui::ScrollArea::both()
            .id_salt("results")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    self.graphs_panel(ui, view);
                    ui.separator();
                    self.result_columns(ui);
                });
            });
    }

    /// The graphs: one shown at a time, a switcher between those open, a mark on graphs
    /// drawn before the design last changed, Redraw and Close.
    /// `view` is the visible size of the strip, since the scroll area around it has none.
    fn graphs_panel(&mut self, ui: &mut egui::Ui, view: Vec2) {
        let App {
            doc, graph_cursor, ..
        } = self;
        let Some(doc) = doc else { return };
        let mut hovered = None;
        let mut redraw: Option<String> = None;
        let mut close = None;
        // Half the strip for a graph; little until one is open.
        let width = if doc.graphs.is_empty() {
            240.0
        } else {
            (view.x * 0.45).max(380.0)
        };
        let top = ui.cursor().top();
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Graphs").strong());
                if doc.graphs.is_empty() {
                    return;
                }
                let shown = doc.shown_graph.min(doc.graphs.len() - 1);
                egui::ComboBox::new("open graphs", "")
                    .selected_text(doc.graphs[shown].graph.title.clone())
                    .show_ui(ui, |ui| {
                        for i in 0..doc.graphs.len() {
                            let title = doc.graphs[i].graph.title.clone();
                            let stale = doc.out_of_date(&doc.graphs[i]);
                            let label = if stale {
                                format!("{title} · out of date")
                            } else {
                                title
                            };
                            ui.selectable_value(&mut doc.shown_graph, i, label);
                        }
                    });
                let graph = &doc.graphs[shown];
                if doc.out_of_date(graph) {
                    // The reload icon with a warning dot: drawn before the last change.
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    crate::icons::draw(ui.painter(), rect, "reload", true);
                    ui.painter()
                        .circle_filled(rect.right_top() + Vec2::new(-2.0, 2.0), 3.0, DARK.warning);
                    response.on_hover_text("Out of date: the design changed after this graph was drawn");
                }
                if ui
                    .small_button("Redraw")
                    .on_hover_text("Draw this graph again from the design as it is now")
                    .clicked()
                {
                    redraw = Some(graph.kind.clone());
                }
                if ui.small_button("×").on_hover_text("Close this graph").clicked() {
                    close = Some(shown);
                }
            });
            if doc.graphs.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("Graph draws the graphs you choose; scroll to zoom, drag to pan, double-click to fit")
                            .color(DARK.text_dim),
                    )
                    .wrap(),
                );
                return;
            }
            let shown = doc.shown_graph.min(doc.graphs.len() - 1);
            let height = (view.y - (ui.cursor().top() - top)).max(150.0);
            let open = &mut doc.graphs[shown];
            if let Some(c) = crate::graphs::show(
                ui,
                &open.graph,
                &mut open.view,
                *graph_cursor,
                Vec2::new(width, height),
            ) {
                hovered = Some(c);
            }
        });
        *graph_cursor = hovered;
        if let Some(kind) = redraw {
            doc.draw_graphs(&[kind]);
        }
        if let Some(i) = close {
            doc.graphs.remove(i);
            doc.shown_graph = doc.shown_graph.min(doc.graphs.len().saturating_sub(1));
        }
    }

    /// The Graph button's chooser: tick the graphs to draw, all at once.
    fn graph_dialog(&mut self, ctx: &egui::Context) {
        if !self.graph_dialog {
            return;
        }
        let mut open = true;
        let mut draw = false;
        egui::Window::new("Graphs to draw")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                for (id, name) in crate::graphs::KINDS {
                    let mut on = self.graph_choice.contains(id);
                    if ui.checkbox(&mut on, *name).changed() {
                        if on {
                            self.graph_choice.push(id);
                        } else {
                            self.graph_choice.retain(|k| k != id);
                        }
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let some = !self.graph_choice.is_empty();
                    if ui.add_enabled(some, egui::Button::new("Draw")).clicked() {
                        draw = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.graph_dialog = false;
                    }
                });
            });
        if draw {
            // In the list's order, so the first ticked is shown.
            let kinds: Vec<String> = crate::graphs::KINDS
                .iter()
                .filter(|(id, _)| self.graph_choice.contains(id))
                .map(|(id, _)| (*id).to_owned())
                .collect();
            if let Some(doc) = &mut self.doc {
                doc.draw_graphs(&kinds);
            }
            self.graph_dialog = false;
        }
        if !open {
            self.graph_dialog = false;
        }
    }

    /// Messages, the power ledger, detectors, runs and the last command's output.
    fn result_columns(&mut self, ui: &mut egui::Ui) {
        let Some(doc) = &self.doc else { return };
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                ui.label(RichText::new("Messages").strong());
                for m in doc.messages.iter().rev().take(6) {
                    ui.label(RichText::new(&m.text).color(if m.error {
                        DARK.error
                    } else {
                        DARK.text
                    }));
                }
            });
            ui.separator();
            if let Some(trace) = &doc.trace {
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.label(RichText::new("Power ledger (W)").strong());
                    egui::Grid::new("ledger").num_columns(2).show(ui, |ui| {
                        if let Some(ledger) = trace.report["ledger"].as_object() {
                            for (k, v) in ledger {
                                ui.label(
                                    RichText::new(k.trim_end_matches("_w")).color(DARK.text_dim),
                                );
                                ui.label(format!("{:.4e}", v.as_f64().unwrap_or(0.0)));
                                ui.end_row();
                            }
                        }
                    });
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_max_width(300.0);
                    ui.label(RichText::new("Detectors").strong());
                    for d in trace.report["detectors"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                    {
                        ui.label(
                            RichText::new(d["id"].as_str().unwrap_or("?")).color(DARK.text_dim),
                        );
                        detector_grid(ui, &d);
                    }
                    // How each source fills each objective's back aperture (M24).
                    if let Some(list) = trace.report["backfill"].as_array() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Backfill").strong()).on_hover_text(
                            "The beam's diameter in the objective's pupil plane (2√2 × its RMS radius: an even disc's edge, a Gaussian's 1/e²) over the back aperture, 2 f NA. 100 % fills it; above, light is lost outside it",
                        );
                        for b in list {
                            let fill = b["fill_percent"].as_f64().unwrap_or(0.0);
                            let state = if fill > 105.0 {
                                "overfilled"
                            } else if fill < 95.0 {
                                "underfilled"
                            } else {
                                "filled"
                            };
                            ui.label(format!(
                                "{} · {}  {:.0} % {state}",
                                b["objective"].as_str().unwrap_or("?"),
                                b["source"].as_str().unwrap_or("all"),
                                fill
                            ))
                            .on_hover_text(format!(
                                "beam Ø {:.2} mm, back aperture Ø {:.2} mm; {:.0} % of its power inside; centre {:.2} mm off the axis",
                                b["beam_diameter_mm"].as_f64().unwrap_or(0.0),
                                b["back_aperture_mm"].as_f64().unwrap_or(0.0),
                                100.0 * b["inside_share"].as_f64().unwrap_or(0.0),
                                b["offset_mm"].as_f64().unwrap_or(0.0)
                            ));
                        }
                    }
                    let irises = &trace.report["alignment_irises"];
                    if let Some(list) = irises["irises"].as_array() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Alignment irises").strong())
                            .on_hover_text("Where to put irises on the bench to align this run; not part of the design");
                        for (k, i) in list.iter().enumerate() {
                            let hole = &i["hole"];
                            ui.label(format!(
                                "I{}  hole ({}, {}) · {} mm high{}",
                                k + 1,
                                hole[0],
                                hole[1],
                                i["height"].as_f64().unwrap_or(0.0),
                                if i["on_grid"] == true { "" } else { " · off the grid" }
                            ));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(irises["advice"].as_str().unwrap_or(""))
                                    .color(DARK.text_dim)
                                    .size(11.0),
                            )
                            .wrap(),
                        );
                    }
                });
            }
            if !doc.runs.is_empty() {
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(RichText::new("Runs").strong());
                    egui::ScrollArea::vertical()
                        .id_salt("runs")
                        .max_height(140.0)
                        .show(ui, |ui| self.runs_table(ui, 20));
                });
            }
            if let Some((command, value)) = &doc.output {
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Output of {command}")).strong());
                    egui::ScrollArea::both()
                        .id_salt("output")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            if !crate::reports::show(ui, command, value) {
                                ui.label(
                                    RichText::new(
                                        serde_json::to_string_pretty(value).unwrap_or_default(),
                                    )
                                    .monospace()
                                    .size(10.5),
                                );
                            }
                        });
                });
            }
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm else { return };
        let target = self.doc.as_ref().map(|d| d.name()).unwrap_or_default();
        let response = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.label(
                RichText::new(Self::label(Control::Command(id)))
                    .strong()
                    .size(14.0),
            );
            ui.label(format!(
                "{}. It writes files next to {target}.",
                Self::summary(Control::Command(id))
            ));
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    return Some(false);
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Continue").color(Color32::WHITE))
                            .fill(self.accent().fill),
                    )
                    .clicked()
                {
                    return Some(true);
                }
                None
            })
            .inner
        });
        match response.inner {
            Some(true) => {
                self.confirm = None;
                self.run(id);
            }
            Some(false) => self.confirm = None,
            None if response.should_close() => self.confirm = None,
            None => {}
        }
    }
}

fn detector_grid(ui: &mut egui::Ui, d: &Value) {
    egui::Grid::new(format!("detector-{}", d["id"]))
        .num_columns(2)
        .show(ui, |ui| {
            let n = |k: &str| d[k].as_f64().unwrap_or(f64::NAN);
            let pair = |k: &str| {
                let a = &d[k];
                format!(
                    "{:.4}, {:.4}",
                    a[0].as_f64().unwrap_or(f64::NAN),
                    a[1].as_f64().unwrap_or(f64::NAN)
                )
            };
            if let Some(why) = d["no_direct_light"].as_str() {
                ui.label(RichText::new("power").color(DARK.text_dim));
                ui.label(format!("{:.4e} W", n("power_w")));
                ui.end_row();
                ui.label(RichText::new("direct").color(DARK.text_dim));
                ui.label(RichText::new("none").color(DARK.error))
                    .on_hover_text(format!("{why}\n\nSo focus, centring, pointing, collimation and diameter cannot be measured here."));
                ui.end_row();
            } else {
                for (k, v) in [
                    ("power", format!("{:.4e} W", n("power_w"))),
                    ("direct", format!("{:.4e} W", n("direct_power_w"))),
                    ("centroid", format!("{} mm", pair("direct_centroid_mm"))),
                    ("rms radius", format!("{:.5} mm", n("direct_rms_radius_mm"))),
                    (
                        "pointing",
                        format!("{} mrad", pair("direct_mean_slope_mrad")),
                    ),
                    ("spread", format!("{:.4} mrad", n("direct_rms_slope_mrad"))),
                ] {
                    ui.label(RichText::new(k).color(DARK.text_dim));
                    ui.label(v);
                    ui.end_row();
                }
            }
            // A returning detector: what comes back over what goes through; above 100 %
            // more comes back than goes through.
            if d["returning"] == true {
                let percent = d["backscatter_percent"].as_f64();
                ui.label(RichText::new("backscatter").color(DARK.text_dim))
                    .on_hover_text("The light coming back across it (weighted as a mode of its size takes it in) over the light going through it");
                match percent {
                    Some(p) => ui.label(
                        RichText::new(format!("{p:.4} %"))
                            .color(if p > 100.0 { DARK.error } else { DARK.text }),
                    ),
                    None => ui.label(RichText::new("no light goes through").color(DARK.error)),
                };
                ui.end_row();
            }
        });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(doc) = &mut self.doc {
            doc.poll();
        }
        self.poll_live();
        // A design dropped on the window opens.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        for path in dropped {
            self.dropped(path);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&OPEN)) {
            self.activate(Control::Action(Action::Open));
        }

        egui::Panel::top("app_bar")
            .exact_size(36.0)
            .frame(Frame::new().fill(DARK.app_bar))
            .show(ui, |ui| self.app_bar(ui));
        egui::Panel::top("ribbon")
            .exact_size(122.0)
            .frame(
                Frame::new()
                    .fill(DARK.panel)
                    .inner_margin(Margin::symmetric(4, 6)),
            )
            .show(ui, |ui| self.ribbon(ui));
        egui::Panel::bottom("results")
            .resizable(true)
            .default_size(240.0)
            .frame(Frame::new().fill(DARK.panel).inner_margin(Margin::same(8)))
            .show(ui, |ui| self.results(ui));
        egui::Panel::left("browser")
            .resizable(true)
            .default_size(270.0)
            .frame(Frame::new().fill(DARK.panel).inner_margin(Margin::same(8)))
            .show(ui, |ui| self.browser(ui));
        egui::Panel::right("properties")
            .resizable(true)
            .default_size(280.0)
            .frame(Frame::new().fill(DARK.panel).inner_margin(Margin::same(8)))
            .show(ui, |ui| self.properties(ui));
        let accent = self.accent();
        // The icon review sheet (OPTOBENCH_UI_ICON_SHEET): every icon at 64, 32, 24 and 16.
        if std::env::var_os("OPTOBENCH_UI_ICON_SHEET").is_some() {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::Grid::new("icon-sheet")
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        for (k, id) in crate::icons::ALL.iter().enumerate() {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    for size in [64.0, 32.0, 24.0, 16.0] {
                                        let (rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(size), Sense::hover());
                                        crate::icons::draw(ui.painter(), rect, id, true);
                                    }
                                });
                                ui.label(RichText::new(*id).size(10.0).color(DARK.text_dim));
                            });
                            if k % 5 == 4 {
                                ui.end_row();
                            }
                        }
                    });
            });
            self.screenshot(&ctx);
            return;
        }
        let requests = egui::CentralPanel::no_frame()
            .show(ui, |ui| {
                // Fit once the scene has arrived, with the view's own aspect.
                if self.fit_pending {
                    let scene = self.doc.as_ref().and_then(|d| d.scene.as_ref());
                    let board = scene
                        .and_then(|s| crate::board::Board::of(&s.design, s))
                        .filter(|_| self.show_board);
                    let bounds = match board {
                        Some(board) => Some(board.around(scene.and_then(|s| s.bounds))),
                        None => scene.and_then(|s| s.bounds),
                    };
                    if let Some((low, high)) = bounds {
                        let size = ui.available_size();
                        self.camera
                            .fit(low, high, (size.x / size.y.max(1.0)) as f64);
                        self.fit_pending = false;
                    }
                }
                self.view.board = self
                    .doc
                    .as_ref()
                    .and_then(|d| d.scene.as_ref())
                    .and_then(|s| crate::board::Board::of(&s.design, s));
                self.view.show_board = self.show_board;
                self.view.placing = self.placing.clone().and_then(|piece| {
                    let design = self.design()?;
                    Some(viewport::Placing {
                        what: piece.what,
                        height: editors::new_height(design),
                        pitch: design["table"]["pitch"].as_f64()?,
                    })
                });
                self.view.moving = self.move_on.then(|| {
                    let mut tool = self.move_tool.clone();
                    let scene = self.doc.as_ref().and_then(|d| d.scene.as_ref());
                    tool.pitch = scene.and_then(|s| s.design["table"]["pitch"].as_f64());
                    let moving = scene.and_then(|s| movable(s, self.selected, self.focus.as_ref()));
                    tool.target = moving.as_ref().map(|m| (m.anchor, m.outline.clone()));
                    // The posts that follow the move: every member's.
                    tool.items = moving.as_ref().map_or_else(Vec::new, |m| m.items.clone());
                    tool.sources = moving.as_ref().map_or_else(Vec::new, |m| m.sources.clone());
                    tool.posts = moving
                        .as_ref()
                        .map_or_else(Vec::new, |m| m.members.iter().map(|x| x.3).collect());
                    tool.label = moving.as_ref().and_then(|m| {
                        m.group
                            .as_ref()
                            .map(|g| format!("group {g}: {} items", m.members.len()))
                    });
                    if tool.target.is_none() {
                        tool.pending.clear();
                    }
                    tool
                });
                viewport::show(
                    ui,
                    &mut self.camera,
                    &mut self.view,
                    self.doc.as_ref(),
                    self.selected,
                    &self.hidden,
                    self.show_rays,
                    accent,
                )
            })
            .inner;
        // The Move tool's steps and drag live on in the app.
        if let Some(tool) = self.view.moving.take() {
            self.move_tool = tool;
        }
        for request in requests {
            match request {
                Request::Select(index) => {
                    // While moving, a click beside the handles keeps what is selected, and
                    // nothing else is selected while a move is pending.
                    let pending = self.move_on && !self.move_tool.pending.is_empty();
                    if !(self.move_on && index.is_none()) && !pending {
                        self.selected = index;
                        self.focus = None;
                    }
                }
                Request::Fit => self.fit_pending = true,
                Request::MoveApply(steps) => {
                    let operations = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.scene.as_ref())
                        .and_then(|s| {
                            let pitch = s.design["table"]["pitch"].as_f64()?;
                            let m = movable(s, self.selected, self.focus.as_ref())?;
                            Some(editors::moved_group(&m.members, pitch, m.anchor, &steps))
                        })
                        .unwrap_or_default();
                    self.apply(operations);
                    self.end_move();
                }
                Request::MoveCancel => self.end_move(),
                Request::Mirror(axis) => {
                    let operations = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.scene.as_ref())
                        .and_then(|s| {
                            let pitch = s.design["table"]["pitch"].as_f64()?;
                            let m = movable(s, self.selected, self.focus.as_ref())?;
                            Some(editors::mirrored_group(&m.members, pitch, m.anchor, axis))
                        })
                        .unwrap_or_default();
                    self.apply(operations);
                }
                Request::Place(hole) => {
                    if let Some(piece) = self.placing.take() {
                        if let Some(op) = self
                            .design()
                            .and_then(|d| crate::add::operation(d, &piece, hole))
                        {
                            self.apply(vec![op]);
                        }
                    }
                }
                Request::PlaceCancel => self.placing = None,
            }
        }
        self.confirm_dialog(&ctx);
        self.licence_dialog(&ctx);
        self.dye_dialog(&ctx);
        self.graph_dialog(&ctx);
        self.new_dialog(&ctx);
        self.add_form(&ctx);
        self.combinations_form(&ctx);
        self.confirm_write_window(&ctx);
        self.lens_import_dialog(&ctx);
        self.screenshot(&ctx);
    }
}

impl App {
    /// Takes the screenshot asked for in the environment, once the design is ready.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        if shot.done.load(std::sync::atomic::Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let Some(doc) = &mut self.doc else { return };
        if doc.scene.is_none() || !doc.running.is_empty() {
            ctx.request_repaint();
            return;
        }
        if shot.trace && !shot.traced {
            shot.traced = true;
            let ctx2 = ctx.clone();
            doc.run("trace", json!({}), move || ctx2.request_repaint());
            return;
        }
        // One graph at a time, so they arrive in order.
        if !shot.graphs.is_empty() {
            let of = shot.graphs.remove(0);
            let ctx2 = ctx.clone();
            doc.run("graph", json!({ "of": of }), move || ctx2.request_repaint());
            return;
        }
        if let Some(id) = shot.select.take() {
            self.selected = doc
                .scene
                .as_ref()
                .and_then(|s| s.items.iter().position(|i| i.id == id));
        }
        if !shot.viewed {
            shot.viewed = true;
            let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
            match env("OPTOBENCH_UI_VIEW").as_deref() {
                Some("top") => self.camera.top(),
                Some("front") => self.camera.front(),
                Some("right") => self.camera.right(),
                Some("iso") => self.camera.isometric(),
                _ => {}
            }
            self.camera.perspective = env("OPTOBENCH_UI_PERSPECTIVE").is_some();
            // The selected item's box, else the scene's.
            let scene = doc.scene.as_ref();
            let item_box = self
                .selected
                .and_then(|i| scene?.items.get(i)?.mesh.as_ref())
                .map(|m| (m.bounds.0.map(f64::from), m.bounds.1.map(f64::from)));
            if let Some((low, high)) = item_box.or(scene.and_then(|s| s.bounds)) {
                let centre = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
                if let Some(zoom) = env("OPTOBENCH_UI_ZOOM").and_then(|z| z.parse::<f64>().ok()) {
                    let size = (0..3).map(|k| high[k] - low[k]).fold(0.0, f64::max);
                    self.camera.target = centre;
                    self.camera.height = (size * zoom).max(1e-3);
                }
                if let Some(axis) = env("OPTOBENCH_UI_SECTION").and_then(|a| match a.as_str() {
                    "x" => Some(0),
                    "y" => Some(1),
                    "z" => Some(2),
                    _ => None,
                }) {
                    self.view.section = Some((axis, centre[axis]));
                }
            }
        }
        shot.frames += 1;
        ctx.request_repaint();
        if shot.frames == 10 && !shot.requested {
            shot.requested = true;
            let (path, done, ctx2) = (shot.path.clone(), shot.done.clone(), ctx.clone());
            ctx.request_screenshot(move |image| {
                if let Err(e) = crate::screenshot::write_bmp(&image, &path) {
                    eprintln!("{}: {e}", path.display());
                }
                done.store(true, std::sync::atomic::Ordering::SeqCst);
                ctx2.request_repaint();
            });
        }
    }
}

/// optobench's mark in the title bar: a lens outline with the axis through it.
fn mark(ui: &mut egui::Ui, size: f32, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size + 4.0), Sense::hover());
    let c = rect.center();
    ui.painter()
        .circle_stroke(c, size * 0.42, Stroke::new(1.8, colour));
    ui.painter().line_segment(
        [
            c - Vec2::new(size * 0.6, 0.0),
            c + Vec2::new(size * 0.6, 0.0),
        ],
        Stroke::new(1.8, colour),
    );
}

/// A small colour square, for an item's role in the browser.
fn swatch(ui: &mut egui::Ui, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter()
        .rect_filled(rect.shrink(1.0), CornerRadius::same(2), colour);
}

/// A downward chevron, after a label that opens a menu.
fn chevron(painter: &egui::Painter, at: egui::Pos2, colour: Color32) {
    let stroke = Stroke::new(1.2, colour);
    painter.line_segment(
        [at + Vec2::new(-3.0, -1.5), at + Vec2::new(0.0, 1.5)],
        stroke,
    );
    painter.line_segment(
        [at + Vec2::new(0.0, 1.5), at + Vec2::new(3.0, -1.5)],
        stroke,
    );
}

/// The M8 exit test (docs/milestones/M8-interface.md): the window driven through its own
/// buttons and fields, as a person would, with `egui_kittest` (no screen, no GPU).
#[cfg(test)]
mod exit {
    use std::path::{Path, PathBuf};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::{Value, json};

    use super::App;

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("optobench-exit-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn window(path: Option<PathBuf>, data: &Path) -> Harness<'static, App> {
        let data = data.to_path_buf();
        Harness::builder()
            .with_size(egui::Vec2::new(1440.0, 900.0))
            .build_eframe(move |cc| App::new(path, Some(data), None, cc.egui_ctx.clone()))
    }

    /// A file dialog that always answers `path`.
    fn answer(path: &Path) -> super::Chooser {
        let path = path.to_path_buf();
        Box::new(move |_| Some(path.clone()))
    }

    /// Runs frames until the background commands are done.
    fn settle(h: &mut Harness<'static, App>) {
        let busy = |h: &Harness<'static, App>| {
            h.state()
                .doc
                .as_ref()
                .is_some_and(|d| !d.running.is_empty())
        };
        for _ in 0..6000 {
            h.step();
            if !busy(h) {
                h.step();
                h.step();
                if !busy(h) {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!(
            "still running: {:?}",
            h.state().doc.as_ref().map(|d| &d.running)
        );
    }

    /// Clicks the first widget with this label and waits for what it started.
    fn click(h: &mut Harness<'static, App>, label: &str) {
        h.step();
        h.query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("no `{label}` on the screen"))
            .click();
        h.step();
        h.step();
        settle(h);
    }

    /// As [`click`], for a widget that may lie below what a panel shows: scrolled into view
    /// first.
    fn reach_and_click(h: &mut Harness<'static, App>, label: &str) {
        h.step();
        h.query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("no `{label}` on the screen"))
            .scroll_to_me();
        for _ in 0..4 {
            h.step();
        }
        click(h, label);
    }

    fn errors(h: &Harness<'static, App>) -> Vec<String> {
        h.state()
            .doc
            .as_ref()
            .map(|d| {
                d.messages
                    .iter()
                    .filter(|m| m.error)
                    .map(|m| m.text.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn trace(path: &Path, data: &Path) -> Value {
        optobench_commands::Registry::standard()
            .run(
                "trace",
                &json!({ "path": path.to_string_lossy(), "data_directory": data.to_string_lossy() }),
            )
            .expect("traces")
    }

    #[test]
    fn open_and_new_ask_where_in_a_file_dialog() {
        // Open (the button, and ⌘O / Ctrl+O) opens what the dialog chose; a cancelled
        // dialog changes nothing; New saves where the dialog says, adding `.optobench` to
        // a name without it, and replaces a file there (the dialog asked already).
        let dir = scratch("dialogs");
        let first = dir.join("first");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = Box::new(|_| None);
        click(&mut h, "New");
        click(&mut h, "Planar");
        assert!(h.state().doc.is_none());
        h.state_mut().chooser = answer(&first);
        click(&mut h, "New");
        click(&mut h, "Planar");
        let made = dir.join("first.optobench");
        assert!(made.is_file(), "New added the extension");
        assert_eq!(
            h.state().doc.as_ref().map(|d| d.path.clone()),
            Some(made.clone())
        );
        let second = dir.join("second.optobench");
        std::fs::write(&second, "old").expect("written");
        h.state_mut().chooser = answer(&second);
        click(&mut h, "New");
        click(&mut h, "Planar");
        let text = std::fs::read_to_string(&second).expect("read");
        assert!(text.contains("layout = \"planar\""), "replaced: {text}");
        // Open, by the button and by the shortcut.
        h.state_mut().chooser = answer(&made);
        click(&mut h, "Open");
        assert_eq!(
            h.state().doc.as_ref().map(|d| d.path.clone()),
            Some(made.clone())
        );
        h.state_mut().chooser = answer(&second);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
        h.step();
        assert_eq!(h.state().doc.as_ref().map(|d| d.path.clone()), Some(second));
        h.state_mut().chooser = Box::new(|_| None);
        click(&mut h, "Open");
        assert!(h.state().doc.is_some(), "a cancelled Open keeps the design");
    }

    #[test]
    fn new_starts_a_table_layout_on_a_breadboard() {
        let dir = scratch("new-table");
        let path = dir.join("bench.optobench");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "1 in");
        click(&mut h, "Table");
        let text = std::fs::read_to_string(&path).expect("New made the file");
        assert!(
            text.contains("layout = \"table\"") && text.contains("pitch = 25.4"),
            "{text}"
        );
        // Source waits for a hole; Enter puts it where Add always did (hole (0, 0)).
        click(&mut h, "Source");
        click(&mut h, "Place");
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("hole = [0, 0]"), "{text}");
        // Mirror: a click on the board over hole (3, 2) puts it there.
        click(&mut h, "Mirror");
        let at = {
            let app = h.state();
            let rect = app.view.rect.expect("drawn");
            let (x, y) = app.camera.to_screen(
                [3.0 * 25.4, 2.0 * 25.4, 0.0],
                (rect.center().x as f64, rect.center().y as f64),
                rect.height() as f64,
            );
            egui::pos2(x as f32, y as f32)
        };
        h.event(egui::Event::PointerMoved(at));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("hole = [3, 2]"), "{text}");
        assert!(h.state().placing.is_none());
        // A lens's STEP file dropped on the window becomes a library lens (the golden
        // plano-convex lens), placed from Lens's chooser.
        let step = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/optobench-io/tests/step/lens.step");
        h.state_mut().dropped(step);
        h.step();
        {
            let import = h.state_mut().lens_import.as_mut().expect("the dialog");
            assert_eq!(import.found["radii_mm"], json!([30.0, "inf"]));
            import.vendor = "Example".into();
            import.part = "PC-30".into();
            import.glasses = vec!["1.5".into()];
        }
        click(&mut h, "Import");
        assert!(h.state().lens_import.is_none(), "{:?}", h.state().notice);
        click(&mut h, "Lens types");
        click(&mut h, "Lens from the library");
        click(&mut h, "example/PC-30");
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("library = \"example/PC-30\""), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // Escape places nothing. (The button adds the type last used: from the library.)
        click(&mut h, "Lens");
        click(&mut h, "example/PC-30");
        h.key_press(egui::Key::Escape);
        h.step();
        settle(&mut h);
        assert_eq!(std::fs::read_to_string(&path).expect("read"), text);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // The board is listed, and its Properties give the pitch.
        click(&mut h, "Breadboard");
        assert!(
            h.query_by_label("Keep this size").is_some(),
            "the board's Properties"
        );
    }

    #[test]
    fn an_objective_by_magnification_is_kept_in_the_library_and_placed_again() {
        // A 25×/1.10 water objective as its maker gives it (Nikon CFI75 Apo LWD 25XC W: tube
        // lens 200 mm, working distance 2.043, parfocal distance 75; the user's corpus):
        // f = 200 / 25 = 8 mm, and the back aperture 2 f NA = 17.6 mm.
        let dir = scratch("objective-library");
        let path = dir.join("bench.optobench");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "1 in");
        click(&mut h, "Table");
        click(&mut h, "Microscopy types");
        click(&mut h, "Ideal objective");
        {
            let answers = &mut h.state_mut().add_form.as_mut().expect("the form").answers;
            for (key, value) in [
                ("magnification", "25"),
                ("na", "1.1"),
                ("working_distance", "2.043"),
                ("immersion", "water"),
                ("parfocal_distance", "75"),
                ("store", "yes"),
            ] {
                answers.insert(key.into(), value.into());
            }
        }
        click(&mut h, "Place");
        assert_eq!(
            h.state().notice,
            Some((false, "Kept in your library as own/25x-1.10-water".into()))
        );
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        for line in [
            "magnification = 25",
            "na = 1.1",
            "tube_lens = 200",
            "parfocal_distance = 75",
            "immersion = \"water\"",
        ] {
            assert!(text.contains(line), "{line}: {text}");
        }
        assert!(!text.contains("focal_length"), "{text}");
        assert!(
            dir.join("optobench/library/parts/own/25x-1.10-water.toml")
                .is_file()
        );
        // Placed again from the library, listed with its values.
        click(&mut h, "Microscopy types");
        click(&mut h, "Objective from the library");
        assert!(
            h.query_by_label("25× / 1.10 water · f 8.00 mm · back aperture Ø17.6 mm")
                .is_some(),
            "listed with its values"
        );
        click(&mut h, "own/25x-1.10-water");
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("library = \"own/25x-1.10-water\""), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // Both give the editor the same focal length, back aperture and pupil.
        let scene = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.clone())
            .expect("the scene");
        let objectives: Vec<&Value> = scene
            .items
            .iter()
            .filter_map(|i| i.objective.as_ref())
            .collect();
        assert_eq!(objectives.len(), 2);
        for o in objectives {
            assert_eq!(o["focal_length_mm"], json!(8.0));
            assert!((o["back_aperture_mm"].as_f64().expect("aperture") - 17.6).abs() < 1e-12);
            assert!((o["pupil_distance_mm"].as_f64().expect("pupil") - 72.957).abs() < 1e-12);
        }
        // Parfocal shorter than the working distance is named and places nothing.
        click(&mut h, "Microscopy types");
        click(&mut h, "Ideal objective");
        h.state_mut()
            .add_form
            .as_mut()
            .expect("the form")
            .answers
            .insert("working_distance".into(), "50".into());
        click(&mut h, "Place");
        assert!(
            h.query_by_label("Parfocal distance must be longer than the working distance")
                .is_some(),
            "named"
        );
    }

    #[test]
    fn each_source_is_shown_hidden_turned_off_and_coloured_on_its_own() {
        // Two beams: `blue` (0.45 µm) on the axis and `red` (0.65 µm) beside it.
        let dir = scratch("sources");
        let path = dir.join("two.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
             [[source]]\nid = \"blue\"\nkind = \"collimated\"\nwavelength_um = 0.45\npower_w = 1.0\n\
             diameter = 1.0\nrings = 2\nat = 0\n\n\
             [[source]]\nid = \"red\"\nkind = \"collimated\"\nwavelength_um = 0.65\npower_w = 1.0\n\
             diameter = 1.0\nrings = 2\nat = 0\noffset = [0, 3]\n\n\
             [[detector]]\nid = \"screen\"\nat = 50\nsize = [20, 20]\npixels = [8, 8]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Trace");
        let sources = |h: &Harness<'static, App>| -> std::collections::BTreeSet<String> {
            h.state()
                .doc
                .as_ref()
                .and_then(|d| d.trace.as_ref())
                .map(|t| t.rays.iter().map(|r| r.source.clone()).collect())
                .unwrap_or_default()
        };
        assert_eq!(
            sources(&h),
            ["blue", "red"].map(str::to_owned).into_iter().collect()
        );
        // The eye hides a source's rays in the view only.
        h.state_mut().view.hidden_sources.insert("red".into());
        h.step();
        assert!(
            !std::fs::read_to_string(&path)
                .expect("read")
                .contains("enabled")
        );
        // The switch turns it off in the design: it is no longer traced, and said so.
        let switches: Vec<_> = h.query_all_by_label("on").collect();
        assert_eq!(switches.len(), 2, "one switch per source");
        switches[1].click();
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("enabled = false"), "{text}");
        click(&mut h, "Trace");
        assert_eq!(
            sources(&h),
            ["blue"].map(str::to_owned).into_iter().collect()
        );
        assert!(
            h.state().doc.as_ref().is_some_and(|d| d
                .messages
                .iter()
                .any(|m| m.text.contains("source `red` is turned off"))),
            "said"
        );
        assert!(h.query_by_label("red  ·  off").is_some(), "listed as off");
        // And on again.
        click(&mut h, "off");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(!text.contains("enabled"), "{text}");
        // A source's rays coloured by its wavelength, in its Properties.
        click(&mut h, "blue");
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| c.value().is_some_and(|v| v.contains("how they ended")))
            .expect("the colour's list")
            .click();
        h.step();
        h.step();
        // The list's entry, drawn last ("wavelength" is a label in the light's row too).
        h.query_all_by_label("wavelength")
            .last()
            .expect("the entry")
            .click();
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("ray_colour = \"wavelength\""), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_sample_gets_its_dyes_and_the_design_its_light_paths_merits_and_response_in_the_window() {
        // A lamp up through an objective of NA 0.8 into 20 µm of sample; a camera below.
        let dir = scratch("dyes");
        let path = dir.join("scope.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
             [[source]]\nid = \"lamp\"\nkind = \"collimated\"\nwavelength_um = 0.47\npower_w = 0.001\ndiameter = 0.1\nhole = [4, 0]\nheight = 100.0\naxis = [0, 0, 1]\n\
             [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
             [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\nlayers = [ { thickness = 0.02, material = 1.33 } ]\n\
             [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [24, 24]\npixels = [16, 16]\n",
        )
        .expect("written");
        let written = || std::fs::read_to_string(&path).expect("read");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        // A test dye, from the sample's Properties.
        h.state_mut().focus = Some(("element".into(), "SA".into()));
        h.step();
        reach_and_click(&mut h, "Add a test dye");
        reach_and_click(&mut h, "Add the test dye");
        let text = written();
        assert!(
            text.contains("gaussian = { emission_nm = [515, 40], excitation_nm = [488, 30] }"),
            "{text}"
        );
        assert!(
            text.contains("concentrations = [{ layer = 1, micromolar = 1, sample = \"SA\" }]"),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        assert!(
            h.query_by_label("test (test dye)").is_some(),
            "listed in the sample"
        );
        assert!(
            h.query_by_label("test  ·  test dye").is_some(),
            "listed among the dyes"
        );
        // A dye from a table of spectra, with its quantum yield, after its terms.
        let table = dir.join("red.csv");
        std::fs::write(
            &table,
            "wavelength,red ex,red em\n540,0.2,0\n560,1,0.1\n580,0.3,0.8\n600,0,1\n640,0,0.2\n",
        )
        .expect("written");
        h.state_mut().chooser = answer(&table);
        reach_and_click(&mut h, "Import a dye…");
        {
            let import = h.state_mut().dye_import.as_mut().expect("the dialog");
            assert_eq!(import.id, "red");
            import.quantum_yield = "0.6".into();
        }
        click(&mut h, "Read");
        assert!(
            h.state()
                .dye_import
                .as_ref()
                .is_some_and(|d| d.preview.is_some()),
            "{:?}",
            h.state().dye_import.as_ref().and_then(|d| d.error.clone())
        );
        click(&mut h, "Accept the terms and import");
        settle(&mut h);
        let text = written();
        assert!(text.contains("id = \"red\""), "{text}");
        assert_eq!(text.matches("sample = \"SA\"").count(), 2, "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // A light path to image with the lamp.
        click(&mut h, "Add a light path to image");
        let text = written();
        assert!(
            text.contains("[[light_path]]") && text.contains("id = \"image1\""),
            "{text}"
        );
        assert!(text.contains("sources = [\"lamp\"]"), "{text}");
        // Merit terms: the signal on the camera, the irradiance in the sample.
        for kind in ["signal", "irradiance"] {
            // The list grows: the menu's button may be below what the browser shows.
            reach_and_click(&mut h, "Add a term");
            click(&mut h, kind);
        }
        let text = written();
        assert!(
            text.contains("kind = \"signal\"") && text.contains("detector = \"cam\""),
            "{text}"
        );
        assert!(
            text.contains("kind = \"irradiance\"") && text.contains("sample = \"SA\""),
            "{text}"
        );
        assert!(h.query_by_label("irradiance · SA at 0 mm").is_some());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // The response to wavelength, among the graphs.
        if let Some(doc) = h.state_mut().doc.as_mut() {
            doc.draw_graphs(&["response".to_owned()]);
        }
        settle(&mut h);
        let drawn = h
            .state()
            .doc
            .as_ref()
            .map(|d| {
                d.graphs
                    .iter()
                    .map(|g| g.graph.title.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        assert!(
            drawn.iter().any(|t| t == "Response to wavelength on `cam`"),
            "{drawn:?} {:?}",
            errors(&h)
        );
    }

    #[test]
    fn the_browser_lists_the_optics_by_the_toolbars_categories() {
        // One item of each optical category, a cube, an iris; no mirror.
        let dir = scratch("browser-categories");
        let path = dir.join("bench.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.47\npower_w = 0.001\ndiameter = 1.0\nrings = 2\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             [[element]]\nid = \"L1\"\nkind = \"ideal_lens\"\nfocal_length = 50.0\ndiameter = 25.4\nhole = [1, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             [[element]]\nid = \"F1\"\nkind = \"filter\"\ncoating = { pass_um = [[0.45, 0.49]] }\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             [[cube]]\nid = \"C\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\n\
             exciter = { coating = { pass_um = [[0.45, 0.49]] } }\nbeamsplitter = { coating = { pass_um = [[0.5, \"inf\"]] } }\nemitter = { coating = { pass_um = [[0.51, 0.6]] } }\n\
             [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nlayers = [ { thickness = 0.1, material = 1.33 } ]\n\
             [[proxy]]\nid = \"I1\"\nkind = \"plate\"\nhole = [3, 0]\nheight = 75.0\naxis = [1, 0, 0]\nhole_diameter = 10.0\nsize = 30.0\n\
             [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [20, 20]\npixels = [8, 8]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        // Each category, the empty one too; the cube as one entry; the iris under Mechanics.
        for label in [
            "Optics (4)",
            "Lenses (1)",
            "Filters (2)",
            "Mirrors (0)",
            "Microscopy (1)",
            "L1  ·  lens",
            "F1  ·  filter",
            "C  ·  cube",
            "SA  ·  sample",
            "Mechanics (1)",
            "I1  ·  iris",
            "Detectors (1)",
        ] {
            assert!(h.query_by_label(label).is_some(), "no `{label}`");
        }
        // The cube's optics are beneath it, closed at first.
        assert!(h.query_by_label("C_exciter  ·  filter").is_none());
        let items = |h: &Harness<'static, App>| -> Vec<(String, bool)> {
            let app = h.state();
            let scene = app
                .doc
                .as_ref()
                .and_then(|d| d.scene.as_ref())
                .expect("scene");
            scene
                .items
                .iter()
                .zip(&app.hidden)
                .map(|(i, hidden)| (i.id.clone(), *hidden))
                .collect()
        };
        let hidden = |h: &Harness<'static, App>, id: &str| {
            items(h).iter().find(|(i, _)| i == id).expect("an item").1
        };
        // The Filters box hides the filter and the whole cube, nothing else.
        click(&mut h, "Show or hide Filters");
        for (id, is_hidden) in items(&h) {
            let filter = id == "F1" || id.starts_with("C_");
            assert_eq!(is_hidden, filter, "{id}");
        }
        // And shows them all again, whatever each was set to: one item hidden first.
        click(&mut h, "Show or hide Lenses");
        assert!(hidden(&h, "L1"));
        h.state_mut().hidden.iter_mut().for_each(|x| *x = false);
        let f1 = items(&h).iter().position(|(i, _)| i == "F1").expect("F1");
        h.state_mut().hidden[f1] = true;
        h.step();
        click(&mut h, "Show or hide Filters");
        assert!(
            items(&h).iter().all(|(_, hidden)| !hidden),
            "{:?}",
            items(&h)
        );
        // A cube's own box toggles the cube alone (its optics and housing).
        click(&mut h, "Show or hide C");
        assert!(hidden(&h, "C_exciter") && hidden(&h, "C_emitter") && !hidden(&h, "F1"));
        // Selecting the cube selects it as a whole: its entry in Properties.
        click(&mut h, "C  ·  cube");
        let selected = h.state().selected.expect("selected");
        let id = items(&h)[selected].0.clone();
        assert!(id.starts_with("C_"), "{id}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn light_paths_spectra_and_cubes_in_the_window() {
        // A cube with ideal filters sends a flat-spectrum lamp up to a sample with a dye; a
        // camera below. The window chooses the lamp's spectrum, runs the reports, draws the
        // design's spectra and turns the cube by its handles.
        let dir = scratch("light-paths");
        let spectrum = dir.join("lamp.csv");
        std::fs::write(&spectrum, "Wavelength (nm),Power\n450,1\n500,1\n").expect("written");
        optobench_commands::Registry::standard()
            .run(
                "import-curve",
                &json!({ "path": spectrum.to_string_lossy(), "name": "lamp", "source": "made up",
                         "kind": "source", "data_directory": dir.to_string_lossy() }),
            )
            .expect("imported");
        let path = dir.join("bench.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.47\npower_w = 0.001\ndiameter = 1.0\nrings = 2\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             [[cube]]\nid = \"C\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\n\
             exciter = { coating = { pass_um = [[0.45, 0.49]] } }\nbeamsplitter = { coating = { pass_um = [[0.5, \"inf\"]] } }\nemitter = { coating = { pass_um = [[0.51, 0.6]] } }\n\
             [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nlayers = [ { thickness = 0.1, material = 1.33 } ]\n\
             [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [20, 20]\npixels = [8, 8]\n\
             [[light_path]]\nid = \"imaging\"\nsources = [\"S1\"]\npurpose = \"image\"\n\
             [[fluorophore]]\nid = \"dye\"\nsource = \"made up\"\nquantum_yield = 0.5\none_photon_cross_section_cm2 = [[0.44, 1e-16], [0.5, 1e-16]]\nemission = [[0.51, 1.0], [0.55, 1.0]]\nconcentrations = [ { sample = \"SA\", layer = 1, micromolar = 1.0 } ]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        let written = || std::fs::read_to_string(&path).expect("read");
        // The source's light: the imported spectrum, from its Properties.
        h.state_mut().focus = Some(("source".into(), "S1".into()));
        h.step();
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| c.value().is_some_and(|v| v.contains("one wavelength")))
            .expect("the light's list")
            .click();
        h.step();
        h.step();
        click(&mut h, "lamp");
        assert!(
            written().contains("spectrum_table = { curve = \"lamp\" }"),
            "{}",
            written()
        );
        assert!(!written().contains("wavelength_um"), "{}", written());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // Separation, as a table.
        click(&mut h, "Separation");
        let output = h.state().doc.as_ref().and_then(|d| d.output.clone());
        let (command, value) = output.expect("an output");
        assert_eq!(command, "separation");
        assert!(value["paths"][0]["fluorophores"][0]["excitations_per_s"].as_f64() > Some(0.0));
        assert!(
            h.query_by_label("imaging (image)").is_some(),
            "drawn as a table"
        );
        // The design's spectra as a graph.
        h.state_mut()
            .doc
            .as_mut()
            .expect("a design")
            .draw_graphs(&["spectra".to_owned()]);
        settle(&mut h);
        let titles: Vec<String> = h
            .state()
            .doc
            .as_ref()
            .map(|d| d.graphs.iter().map(|g| g.graph.title.clone()).collect())
            .unwrap_or_default();
        assert!(
            titles.contains(&"Spectra of the design".to_owned()),
            "{titles:?}"
        );
        // The cube turned by its handles: a quarter turn about Z, its ports with it.
        let scene = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.clone())
            .expect("a scene");
        let exciter = scene.items.iter().position(|i| i.id == "C_exciter");
        let moving = super::movable(&scene, exciter, None).expect("a cube moves");
        assert_eq!(moving.group.as_deref(), Some("C"));
        assert_eq!(moving.anchor, [100.0, 0.0, 75.0]);
        assert_eq!(moving.items.len(), 3);
        let steps = [(crate::moving::Handle::Turn(2), 90.0)];
        let ops = crate::editors::moved_group(&moving.members, 25.0, moving.anchor, &steps);
        h.state_mut().apply(ops);
        settle(&mut h);
        assert!(
            written().contains("excitation_port = [0, -1, 0]"),
            "{}",
            written()
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    /// M24, asked for by the user with a microscope of their own: the dye's light drawn
    /// with the light that excites it, the objective's backfill shown, and Optimise
    /// focusing alone.
    #[test]
    fn a_microscopes_emission_backfill_and_focus_alone_in_the_window() {
        let dir = scratch("m24");
        let path = dir.join("microscope.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
             [[source]]\nid = \"fibre\"\nkind = \"isotropic\"\nwavelength_um = 0.488\npower_w = 0.001\nhalf_angle_deg = 5.0\nrings = 8\n\
             hole = [4, 0]\nheight = 100.0\naxis = [0, 0, 1]\n\
             dof = [{ name = \"back\", kind = \"slide\", axis = [0, 0, 1], frame = \"local\", range = [-60.0, 20.0] },\
                    { name = \"across\", kind = \"slide\", axis = [1, 0, 0], frame = \"local\", range = [-2.0, 2.0] }]\n\
             [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\n\
             focal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
             [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\n\
             layers = [ { thickness = 0.02, material = 1.33 } ]\n\
             [[fluorophore]]\nid = \"dye\"\ngaussian = { emission_nm = [568, 40], excitation_nm = [490, 30] }\n\
             quantum_yield = 0.5\nextinction_coefficient = 50000\nconcentrations = [{ sample = \"SA\", layer = 1, micromolar = 1 }]\n\
             [[merit]]\nkind = \"backfill\"\nobjective = \"OBJ\"\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        h.state_mut().run("trace");
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // The fibre's light and the dye's, which is drawn by its own wavelength.
        let rays = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.trace.as_ref())
            .map(|t| t.rays.clone())
            .expect("traced");
        let emitted = rays.iter().filter(|r| r.emission == "dye").count();
        assert!(
            emitted > 0 && emitted < rays.len(),
            "{emitted} of {}",
            rays.len()
        );
        assert!(rays.iter().all(|r| r.source == "fibre"));
        // The backfill: 5° from 50 mm behind the pupil, about 8.7 mm of 14.4.
        h.step();
        assert!(
            h.query_by_label_contains("OBJ · fibre  6").is_some()
                && h.query_by_label_contains("% underfilled").is_some(),
            "the backfill, about 60 %, is not shown"
        );
        // Optimise focuses alone: the source moved back along its axis, not across.
        reach_and_click(&mut h, "focus only");
        assert_eq!(
            h.state().doc.as_ref().map(|d| d.optimise_only),
            Some("focus")
        );
        h.state_mut().run("optimize");
        settle(&mut h);
        let said = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| {
                d.messages
                    .iter()
                    .rev()
                    .find(|m| m.text.starts_with("Optimised"))
                    .cloned()
            })
            .expect("optimised");
        assert!(
            said.text.starts_with("Optimised (focus only):"),
            "{}",
            said.text
        );
        let (_, o) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        let moved: Vec<&str> = o["dofs"]
            .as_array()
            .expect("dofs")
            .iter()
            .filter_map(|d| d["name"].as_str())
            .collect();
        assert_eq!(moved, ["back"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Focus on a dye's light, chosen in a term's Properties: the camera goes to the dye's
    /// image. By paraxial optics: an ideal objective (f 9 mm) with its focus in the dye
    /// layer sends its light out collimated; an ideal lens of f 50 mm 50 mm below brings
    /// it to z = 50, 10 mm along the camera's slide from where it stands at z = 60.
    #[test]
    fn a_focus_term_on_a_dyes_light_chosen_in_the_window() {
        let dir = scratch("dye-light");
        let path = dir.join("upside-down.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
             [[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.488\npower_w = 0.001\n\
             diameter = 0.5\nrings = 4\nhole = [4, 0]\nheight = 250.0\naxis = [0, 0, -1]\n\
             [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\n\
             focal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
             [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\n\
             layers = [ { thickness = 0.02, material = 1.33 } ]\n\
             [[element]]\nid = \"TL\"\nkind = \"ideal_lens\"\nfocal_length = 50.0\ndiameter = 40.0\nhole = [4, 0]\nheight = 100.0\naxis = [0, 0, -1]\n\
             [[detector]]\nid = \"camera\"\nsize = [20, 20]\npixels = [8, 8]\nhole = [4, 0]\nheight = 60.0\naxis = [0, 0, -1]\n\
             dof = [{ name = \"camera_along\", kind = \"slide\", axis = [0, 0, 1], frame = \"local\", range = [-20.0, 20.0] }]\n\
             [[fluorophore]]\nid = \"dye\"\ngaussian = { emission_nm = [568, 40], excitation_nm = [490, 30] }\n\
             quantum_yield = 0.5\nextinction_coefficient = 50000\nconcentrations = [{ sample = \"SA\", layer = 1, micromolar = 1 }]\n\
             [[merit]]\nkind = \"focus\"\ndetector = \"camera\"\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        h.state_mut().run("trace");
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // The term, then its light: the dye's.
        reach_and_click(&mut h, "focus · camera");
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| {
                c.value()
                    .is_some_and(|v| v.contains("the sources' direct light"))
            })
            .expect("the term's light")
            .click();
        h.step();
        h.step();
        click(&mut h, "dye dye's light");
        let design = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .map(|s| s.design.clone())
            .expect("a design");
        assert_eq!(design["merit"][0]["emission"], "dye", "{}", design["merit"]);
        h.step();
        assert!(
            h.query_by_label_contains("focus · camera · dye dye")
                .is_some()
        );
        h.state_mut().run("optimize");
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let (_, o) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        let along = o["dofs"]
            .as_array()
            .expect("dofs")
            .iter()
            .find(|d| d["name"] == "camera_along")
            .cloned()
            .expect("the camera's slide");
        let suggested = along["suggested"].as_f64().expect("a value");
        assert!((suggested - 10.0).abs() < 1e-3, "{along}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_m22_exit_objectives_sources_and_the_signal_in_the_window() {
        // M22's exit check, in the window alone. A 25×/1.10 water objective as its maker's
        // drawing gives it (Nikon CFI75 Apo LWD 25XC W, the user's corpus: tube lens 200,
        // working distance 2.043, parfocal 75) is added by magnification and NA, kept in the
        // library and placed again from it: f = 200 / 25 = 8 mm, the back aperture
        // 2 f NA = 17.6 mm, the pupil 75 − 2.043 = 72.957 mm from the front. A lamp into a
        // cube sends light up through it; a second lamp is turned off, the first hidden. A
        // made-up test dye in the sample; its light goes down through the cube to a camera.
        // The reference values are the made-up curves folded by hand.
        let dir = scratch("m22-exit");
        let path = dir.join("bench.optobench");
        let import = |name: &str, kind: &str, column: &str, rows: &str| {
            let file = dir.join(format!("{name}.csv"));
            std::fs::write(&file, format!("Wavelength (nm),{column}\n{rows}")).expect("written");
            optobench_commands::Registry::standard()
                .run(
                    "import-curve",
                    &json!({ "path": file.to_string_lossy(), "name": name, "source": "made up",
                             "kind": kind, "data_directory": dir.to_string_lossy() }),
                )
                .expect("imported");
        };
        let t = "Transmission (0 to 1)";
        import(
            "ex1",
            "filter",
            t,
            "380,1e-6\n454,1e-6\n455,0.9\n485,0.9\n486,1e-6\n700,1e-6\n",
        );
        import(
            "bs1",
            "filter",
            t,
            "380,0.05\n495,0.05\n505,0.95\n700,0.95\n",
        );
        import(
            "em1",
            "filter",
            t,
            "380,1e-6\n515,1e-6\n516,0.8\n562,0.8\n563,1e-6\n700,1e-6\n",
        );
        import("img", "source", "Power", "459,0\n460,1\n480,1\n481,0\n");
        // A camera whose efficiency rises linearly: 0.4 + 0.001 (λ − 380 nm).
        import("qe", "detector", "Value", "380,0.4\n700,0.72\n");

        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "Table");
        let written = || std::fs::read_to_string(&path).expect("written");
        let place = |h: &mut Harness<'static, App>| {
            h.key_press(egui::Key::Enter);
            h.step();
            settle(h);
        };
        click(&mut h, "Source types");
        click(&mut h, "Collimated beam");
        click(&mut h, "Place");
        place(&mut h);
        click(&mut h, "Source");
        click(&mut h, "Place");
        place(&mut h);
        click(&mut h, "Filters types");
        click(&mut h, "Filter cube");
        click(&mut h, "Place");
        place(&mut h);
        // The objective by magnification and NA, kept in the library ...
        click(&mut h, "Microscopy types");
        click(&mut h, "Ideal objective");
        for (key, value) in [
            ("magnification", "25"),
            ("na", "1.1"),
            ("working_distance", "2.043"),
            ("immersion", "water"),
            ("parfocal_distance", "75"),
            ("store", "yes"),
        ] {
            h.state_mut()
                .add_form
                .as_mut()
                .expect("the form")
                .answers
                .insert(key.into(), value.into());
        }
        click(&mut h, "Place");
        place(&mut h);
        assert!(
            dir.join("optobench/library/parts/own/25x-1.10-water.toml")
                .is_file(),
            "kept in the library"
        );
        // ... and placed again from it; the first one taken out, as its Remove does.
        click(&mut h, "Microscopy types");
        click(&mut h, "Objective from the library");
        click(&mut h, "own/25x-1.10-water");
        place(&mut h);
        h.state_mut().apply(vec![
            json!({ "op": "remove", "table": "element", "id": "OBJ1" }),
        ]);
        settle(&mut h);
        click(&mut h, "Microscopy types");
        click(&mut h, "Sample");
        place(&mut h);
        click(&mut h, "Detector types");
        click(&mut h, "Camera");
        click(&mut h, "qe");
        place(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        assert!(
            written().contains("library = \"own/25x-1.10-water\""),
            "{}",
            written()
        );
        assert!(!written().contains("id = \"OBJ1\""), "{}", written());

        // Places, light and curves, as Properties change them. The design focus is at
        // 200 + 72.957 + 2.043 = 275; the sample, of constant index 1.33 for now, starts
        // 1 µm before it, so the response's point (1 µm in) is there.
        let set = |table: &str, id: &str, key: &str, value: Value| json!({ "op": "set", "table": table, "id": id, "key": key, "value": value });
        let mut ops = vec![
            set("source", "S1", "spectrum_table", json!({ "curve": "img" })),
            json!({ "op": "unset", "table": "source", "id": "S1", "key": "wavelength_um" }),
            set("source", "S1", "power_w", json!(0.001)),
            set("source", "S1", "diameter", json!(2.0)),
            set("source", "S1", "hole", json!([0, 0])),
            set("source", "S1", "height", json!(75.0)),
            set("source", "S1", "axis", json!([1, 0, 0])),
            set("source", "S2", "hole", json!([16, 0])),
            set("source", "S2", "height", json!(130.0)),
            set("source", "S2", "axis", json!([-1, 0, 0])),
            set("cube", "C1", "hole", json!([8, 0])),
            set("cube", "C1", "height", json!(75.0)),
            set("cube", "C1", "excitation_port", json!([-1, 0, 0])),
            set("cube", "C1", "exciter", json!({ "curve": "ex1" })),
            set("cube", "C1", "beamsplitter", json!({ "curve": "bs1" })),
            set("cube", "C1", "emitter", json!({ "curve": "em1" })),
        ];
        for (table, id, height, axis) in [
            ("element", "OBJ2", 200.0, [0, 0, 1]),
            ("element", "SA1", 274.999, [0, 0, 1]),
            ("detector", "D1", 25.0, [0, 0, -1]),
        ] {
            ops.extend([
                set(table, id, "hole", json!([8, 0])),
                set(table, id, "height", json!(height)),
                set(table, id, "axis", json!(axis)),
            ]);
        }
        ops.extend([
            set("element", "SA1", "above", json!(1.33)),
            set("element", "SA1", "below", json!(1.33)),
            set("element", "SA1", "layers", json!([{ "thickness": 0.02, "material": 1.33 }])),
            set(
                "element",
                "SA1",
                "dof",
                json!([{ "name": "SA1_z", "kind": "slide", "axis": [0, 0, 1], "range": [-0.5, 0.5] }]),
            ),
            set("detector", "D1", "size", json!([30, 30])),
        ]);
        h.state_mut().apply(ops);
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));

        // The objective from the library: its values, and its barrel with the back aperture
        // as a ring of 8.8 mm in the pupil plane.
        let scene = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.clone())
            .expect("scene");
        let objective = scene.items.iter().find(|i| i.id == "OBJ2").expect("OBJ2");
        let values = objective.objective.as_ref().expect("its values");
        assert_eq!(values["focal_length_mm"], json!(8.0));
        assert!((values["back_aperture_mm"].as_f64().expect("aperture") - 17.6).abs() < 1e-12);
        assert!((values["pupil_distance_mm"].as_f64().expect("pupil") - 72.957).abs() < 1e-12);
        let (origin, axis) = (
            objective.origin.expect("origin"),
            objective.axis.expect("axis"),
        );
        let ring = objective.lines.iter().any(|line| {
            line.len() > 10
                && line.iter().all(|p| {
                    let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
                    let along = d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2];
                    let across = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - along * along).sqrt();
                    along.abs() < 1e-6 && (across - 8.8).abs() < 1e-4
                })
        });
        assert!(ring, "the back aperture is drawn");

        // Two sources: S1 hidden (the view only), S2 turned off (saved).
        h.state_mut().view.hidden_sources.insert("S1".into());
        let switches: Vec<_> = h.query_all_by_label("on").collect();
        assert_eq!(switches.len(), 2);
        switches[1].click();
        h.step();
        settle(&mut h);
        assert!(written().contains("enabled = false"), "{}", written());
        click(&mut h, "Trace");
        let traced: std::collections::BTreeSet<String> = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.trace.as_ref())
            .map(|t| t.rays.iter().map(|r| r.source.clone()).collect())
            .unwrap_or_default();
        assert_eq!(
            traced,
            ["S1".to_owned()].into_iter().collect(),
            "S1 traced, S2 not"
        );
        assert!(
            h.state().view.hidden_sources.contains("S1"),
            "S1 hidden in the view"
        );
        assert!(h.query_by_label("S2  ·  off").is_some());
        assert!(
            h.state().doc.as_ref().is_some_and(|d| d
                .messages
                .iter()
                .any(|m| m.text.contains("source `S2` is turned off"))),
            "said"
        );

        // A made-up test dye, from the sample's Properties.
        h.state_mut().focus = Some(("element".into(), "SA1".into()));
        h.step();
        reach_and_click(&mut h, "Add a test dye");
        reach_and_click(&mut h, "Add the test dye");
        assert!(written().contains("gaussian = "), "{}", written());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));

        // Its response on the camera, against the curves folded by hand: the cone of NA 1.10
        // in index 1.33, through bs1 and em1 (flat between their edges) and counted by the
        // camera's linear efficiency; between edges the interpolation is exact.
        if let Some(doc) = h.state_mut().doc.as_mut() {
            doc.draw_graphs(&["response".to_owned()]);
        }
        settle(&mut h);
        let graph = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| {
                d.graphs
                    .iter()
                    .find(|g| g.kind == "response")
                    .map(|g| g.graph.clone())
            })
            .expect("the response");
        let optobench_analysis::graph::Plot::Series(series) = &graph.plot else {
            panic!("series");
        };
        let counted = series
            .iter()
            .find(|s| s.label == "counted")
            .expect("counted");
        let sine = 1.1f64 / 1.33;
        let cone = (1.0 - (1.0 - sine * sine).sqrt()) / 2.0;
        let mut checked = 0;
        for &(x, percent) in &counted.points {
            let nm = x * 1e6;
            let qe = 0.4 + 0.001 * (nm - 380.0);
            let expected = if (516.0..=562.0).contains(&nm) {
                cone * 0.95 * 0.8 * qe
            } else if (400.0..=494.0).contains(&nm) {
                cone * 0.05 * 1e-6 * qe
            } else {
                continue;
            };
            let share = percent / 100.0;
            assert!(
                (share / expected - 1.0).abs() < 1e-9,
                "{nm} nm: {share} against {expected}"
            );
            checked += 1;
        }
        assert!(checked > 100, "{checked} nodes");

        // A signal merit is the fluorescence the camera counts.
        reach_and_click(&mut h, "Add a term");
        click(&mut h, "signal");
        h.state_mut().run("fluorescence");
        settle(&mut h);
        let (command, f) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "fluorescence");
        let signal = f["detectors"][0]["fluorophores"][0]["signal_per_s"]
            .as_f64()
            .expect("a signal");
        assert!(signal > 0.0);
        h.state_mut().run("optimize");
        settle(&mut h);
        let (command, o) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "optimize", "{:?}", errors(&h));
        let start = o["merit"][0]["start_value"].as_f64().expect("its value");
        assert!(
            (start / signal - 1.0).abs() < 1e-12,
            "{start} against {signal}"
        );

        // Irradiance brings the sample to the design focus. The sample in water now, as the
        // objective is designed for; the plane 0.05 mm into it is at the focus (275) with
        // the first face at 274.95; it starts 0.1 mm too far.
        h.state_mut().apply(vec![
            json!({ "op": "remove", "table": "merit", "index": 0 }),
            set("element", "SA1", "above", json!("water")),
            set("element", "SA1", "below", json!("water")),
            set(
                "element",
                "SA1",
                "layers",
                json!([{ "thickness": 0.2, "material": "water" }]),
            ),
            set("element", "SA1", "height", json!(275.05)),
        ]);
        settle(&mut h);
        reach_and_click(&mut h, "Add a term");
        click(&mut h, "irradiance");
        h.state_mut().apply(vec![
            json!({ "op": "set", "table": "merit", "index": 0, "key": "depth_mm", "value": 0.05 }),
        ]);
        settle(&mut h);
        assert!(written().contains("depth_mm = 0.05"), "{}", written());
        h.state_mut().run("optimize");
        settle(&mut h);
        let (command, o) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "optimize", "{:?}", errors(&h));
        let moved = o["dofs"][0]["suggested"].as_f64().expect("a move");
        assert!((moved - (-0.1)).abs() < 1e-3, "moved by {moved}: {o}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn the_m21_exit_layout_is_built_in_the_window_and_folds_as_by_hand() {
        // M21's exit check. Two cubes on one axis: C1 sends an imaging lamp (flat 460–480
        // nm) up and passes the dyes' light down to a camera; C2 above it sends a
        // stimulation lamp (flat 430–450 nm) up and lets the rest through. An ideal objective
        // of NA 0.8 into index 1.33, 20 µm of sample with two dyes and a diffuse reflectance
        // of 0.02, an opsin, and a passive detector before the sample. Made-up curves, flat
        // wherever light falls and with every edge on a whole nm, so the trapezium rule over
        // the nodes (docs/milestones/M21, The method, item 2) is the integral; the reference
        // values are the products of the curves folded here by hand. A Lambertian surface
        // sends (NA / n)² of its light into a cone of NA under index n; a point (1 − cos θ) / 2.
        const HC: f64 = 6.626_070_15e-34 * 299_792_458.0;
        let dir = scratch("m21-exit");
        let path = dir.join("bench.optobench");
        let import = |name: &str, kind: &str, column: &str, rows: &str| {
            let file = dir.join(format!("{name}.csv"));
            std::fs::write(&file, format!("Wavelength (nm),{column}\n{rows}")).expect("written");
            optobench_commands::Registry::standard()
                .run(
                    "import-curve",
                    &json!({ "path": file.to_string_lossy(), "name": name, "source": "made up",
                             "kind": kind, "data_directory": dir.to_string_lossy() }),
                )
                .expect("imported");
        };
        let t = "Transmission (0 to 1)";
        import(
            "ex1",
            "filter",
            t,
            "380,1e-6\n454,1e-6\n455,0.9\n485,0.9\n486,1e-6\n700,1e-6\n",
        );
        import(
            "bs1",
            "filter",
            t,
            "380,0.05\n495,0.05\n505,0.95\n700,0.95\n",
        );
        import(
            "em1",
            "filter",
            t,
            "380,1e-7\n400,1e-6\n515,1e-6\n516,0.8\n562,0.8\n563,1e-6\n700,1e-6\n",
        );
        import(
            "ex2",
            "filter",
            t,
            "380,1e-6\n424,1e-6\n425,0.7\n455,0.7\n456,1e-6\n700,1e-6\n",
        );
        import("bs2", "filter", t, "380,0.1\n453,0.1\n458,0.95\n700,0.95\n");
        import("img", "source", "Power", "459,0\n460,1\n480,1\n481,0\n");
        import("stm", "source", "Power", "429,0\n430,1\n450,1\n451,0\n");
        import("qe", "detector", "Value", "380,0.6\n700,0.6\n");
        import("opsin", "actuator", "Value", "420,0.5\n455,0.9375\n");

        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "Table");
        let written = || std::fs::read_to_string(&path).expect("written");
        let place = |h: &mut Harness<'static, App>| {
            h.key_press(egui::Key::Enter);
            h.step();
            settle(h);
        };
        // Everything from the Add controls.
        click(&mut h, "Source types");
        click(&mut h, "Collimated beam");
        click(&mut h, "Place");
        place(&mut h);
        click(&mut h, "Source");
        click(&mut h, "Place");
        place(&mut h);
        for _ in 0..2 {
            click(&mut h, "Filters types");
            click(&mut h, "Filter cube");
            click(&mut h, "Place");
            place(&mut h);
        }
        click(&mut h, "Microscopy types");
        click(&mut h, "Ideal objective");
        // As the check was made (0.18.0): f = 180 / 20 = 9 mm, the pupil 47 − 2 = 45 mm
        // from the front.
        for (key, value) in [("tube_lens", "180"), ("parfocal_distance", "47")] {
            h.state_mut()
                .add_form
                .as_mut()
                .expect("the form")
                .answers
                .insert(key.into(), value.into());
        }
        click(&mut h, "Place");
        place(&mut h);
        click(&mut h, "Microscopy types");
        click(&mut h, "Sample");
        place(&mut h);
        click(&mut h, "Detector types");
        click(&mut h, "Camera");
        click(&mut h, "qe");
        place(&mut h);
        click(&mut h, "Detector types");
        click(&mut h, "Passive detector");
        place(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        for id in ["S1", "S2", "C1", "C2", "OBJ1", "SA1", "D1", "D2"] {
            assert!(
                written().contains(&format!("id = \"{id}\"")),
                "{id} in\n{}",
                written()
            );
        }
        // Their places, light, curves and layers, as their Properties change them.
        let set = |table: &str, id: &str, key: &str, value: Value| json!({ "op": "set", "table": table, "id": id, "key": key, "value": value });
        let unset = |table: &str, id: &str, key: &str| json!({ "op": "unset", "table": table, "id": id, "key": key });
        let mut ops = Vec::new();
        for (id, curve, power, hole, height, axis) in [
            ("S1", "img", 0.001, [0, 0], 75.0, [1, 0, 0]),
            ("S2", "stm", 0.002, [16, 0], 130.0, [-1, 0, 0]),
        ] {
            ops.extend([
                set("source", id, "spectrum_table", json!({ "curve": curve })),
                unset("source", id, "wavelength_um"),
                set("source", id, "power_w", json!(power)),
                set("source", id, "diameter", json!(2.0)),
                set("source", id, "hole", json!(hole)),
                set("source", id, "height", json!(height)),
                set("source", id, "axis", json!(axis)),
            ]);
        }
        for (id, height, port, optics) in [
            (
                "C1",
                75.0,
                [-1, 0, 0],
                [Some("ex1"), Some("bs1"), Some("em1")],
            ),
            ("C2", 130.0, [1, 0, 0], [Some("ex2"), Some("bs2"), None]),
        ] {
            ops.extend([
                set("cube", id, "hole", json!([8, 0])),
                set("cube", id, "height", json!(height)),
                set("cube", id, "excitation_port", json!(port)),
            ]);
            for (optic, curve) in ["exciter", "beamsplitter", "emitter"]
                .into_iter()
                .zip(optics)
            {
                ops.push(match curve {
                    Some(curve) => set("cube", id, optic, json!({ "curve": curve })),
                    None => unset("cube", id, optic),
                });
            }
        }
        for (table, id, height, axis) in [
            ("element", "OBJ1", 200.0, [0, 0, 1]),
            ("element", "SA1", 247.0, [0, 0, 1]),
            ("detector", "D1", 25.0, [0, 0, -1]),
            ("detector", "D2", 246.5, [0, 0, 1]),
        ] {
            ops.extend([
                set(table, id, "hole", json!([8, 0])),
                set(table, id, "height", json!(height)),
                set(table, id, "axis", json!(axis)),
            ]);
        }
        ops.extend([
            set("element", "OBJ1", "immersion", json!(1.33)),
            set("element", "OBJ1", "diameter", json!(30.0)),
            set("element", "SA1", "above", json!(1.33)),
            set("element", "SA1", "below", json!(1.33)),
            set(
                "element",
                "SA1",
                "layers",
                json!([{ "thickness": 0.02, "material": 1.33 }]),
            ),
            set(
                "element",
                "SA1",
                "diffuse_reflectance",
                json!({ "value": 0.02, "layer": 1, "source": "made up" }),
            ),
            set("detector", "D1", "size", json!([24, 24])),
        ]);
        h.state_mut().apply(ops);
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // No control of the window adds dyes from tables, actuators or light paths yet:
        // added by the edits its editors send.
        let add =
            |table: &str, entry: Value| json!({ "op": "add", "table": table, "entry": entry });
        let dye = |id: &str, yield_: f64, cross: Value, emission: Value, micromolar: f64| {
            add(
                "fluorophore",
                json!({ "id": id, "source": "made up", "quantum_yield": yield_,
                        "one_photon_cross_section_cm2": cross, "emission": emission,
                        "concentrations": [{ "sample": "SA1", "layer": 1, "micromolar": micromolar }] }),
            )
        };
        h.state_mut().apply(vec![
            dye(
                "green",
                0.5,
                json!([[0.42, 2e-16], [0.50, 2e-16]]),
                json!([[0.519, 0.0], [0.52, 1.0], [0.56, 1.0], [0.561, 0.0]]),
                10.0,
            ),
            dye(
                "red",
                0.4,
                json!([[0.42, 0.5e-16], [0.50, 1.5e-16]]),
                json!([[0.539, 0.0], [0.54, 1.0], [0.56, 1.0], [0.562, 0.0], [0.568, 0.0],
                       [0.57, 1.0], [0.60, 1.0], [0.601, 0.0]]),
                30.0,
            ),
            add("actuator", json!({ "id": "opsin", "curve": "opsin" })),
            add(
                "light_path",
                json!({ "id": "imaging", "sources": ["S1"], "purpose": "image", "detectors": ["D1"] }),
            ),
            add(
                "light_path",
                json!({ "id": "stimulation", "sources": ["S2"], "purpose": "stimulate" }),
            ),
        ]);
        settle(&mut h);
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        assert!(written().contains("[[light_path]]"), "{}", written());

        // By hand. The light at the sample: each lamp through its exciter, reflected by its
        // beamsplitter (R = 1 − T), the imaging light also through C2's; flat with ramps of
        // 1 nm, so its photons are those of its middle wavelength.
        let at_sample = [1e-3 * 0.9 * 0.95 * 0.95, 2e-3 * 0.7 * 0.9];
        let middle = [470.0, 440.0];
        let photons = |k: usize| at_sample[k] * middle[k] * 1e-9 / HC;
        // Back from the sample into the objective, up through C2 (0.95 and 0.1), C1 (0.05)
        // and the emitter's blocking (1e-6), counted at QE 0.6.
        let lambertian = (0.8f64 / 1.33).powi(2);
        let leak = |k: usize| photons(k) * 0.02 * lambertian * [0.95, 0.1][k] * 0.05 * 1e-6 * 0.6;
        // The dyes' photons (relative per nm, linear between points) down through C2 and C1
        // (0.95 each) and the emitter: green wholly in its 0.8; red 21.5 of 53 in it and 31.5
        // at 1e-6.
        let share = [
            0.95 * 0.95 * 0.8,
            0.95 * 0.95 * (21.5 * 0.8 + 31.5e-6) / 53.0,
        ];
        let quantum_yield = [0.5, 0.4];
        let sine = 0.8f64 / 1.33;
        let cone = (1.0 - (1.0 - sine * sine).sqrt()) / 2.0;
        // The red dye's excitations over the green's: σ C over the lamp's photons, node by
        // node (1 nm), the ramps' ends at 0.
        let lamp = |k: usize, w: f64| {
            let low = [460.0, 430.0][k];
            if w < low - 1.0 || w > low + 21.0 {
                0.0
            } else {
                (w - low + 1.0).min(1.0).min(low + 21.0 - w)
            }
        };
        let ratio = |k: usize| {
            let (mut green, mut red) = (0.0, 0.0);
            for n in 400..=500 {
                let w = f64::from(n);
                green += lamp(k, w) * w * 2e-16 * 10.0;
                red += lamp(k, w) * w * (0.5e-16 + 1e-16 * (w - 420.0) / 80.0) * 30.0;
            }
            red / green
        };
        let near = |v: &Value, expected: f64, relative: f64| {
            let v = v.as_f64().unwrap_or_else(|| panic!("a number, not {v}"));
            assert!(
                (v - expected).abs() <= relative * expected.abs().max(1e-300),
                "{v} instead of {expected}"
            );
        };

        // Separation, from the window's button: per light path.
        click(&mut h, "Separation");
        let (command, r) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "separation");
        for (k, p) in r["paths"].as_array().expect("paths").iter().enumerate() {
            assert_eq!(p["id"], ["imaging", "stimulation"][k]);
            let here = &p["received"][0];
            near(&here["power_w"], at_sample[k], 1e-9);
            near(&here["mean_wavelength_nm"], middle[k], 1e-9);
            near(&here["photons_per_s"], photons(k), 1e-9);
            // The opsin takes the action's mean over the stimulation; the imaging light lies
            // beyond its table.
            let u = &p["actuators"][0];
            if k == 1 {
                near(&u["share"], 0.75, 1e-9);
                near(&u["power_w"], 0.75 * at_sample[1], 1e-9);
            } else {
                assert_eq!(u["power_w"].as_f64(), Some(0.0));
                near(&u["share_outside"], 1.0, 1e-12);
            }
            near(&p["leak"][0]["per_s"], leak(k), 1e-9);
            let dyes = &p["fluorophores"];
            let excited = |d: usize| dyes[d]["excitations_per_s"].as_f64().expect("a number");
            // The stimulation is reflected only and its geometry is the same at every
            // wavelength; the imaging light crosses C2's plate at 45°, which shifts it by an
            // amount that depends on the glass's index, so each band lands a little differently.
            near(&json!(excited(1) / excited(0)), ratio(k), [1e-7, 1e-12][k]);
            for d in 0..2 {
                near(
                    &dyes[d]["detectors"][0]["per_s"],
                    excited(d) * quantum_yield[d] * cone * share[d] * 0.6,
                    1e-9,
                );
            }
        }

        // Fluorescence (Trace's menu): both lamps on, each dye's signal on the camera, the
        // shares through the filters and the leak.
        h.state_mut().run("fluorescence");
        settle(&mut h);
        let (command, f) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "fluorescence");
        for e in f["fluorescence"].as_array().expect("a list") {
            let d = usize::from(e["fluorophore"] == "red");
            near(&e["collected_share"], cone, 1e-9);
            near(&e["detectors"][0]["share_of_collected"], share[d], 1e-9);
            near(&e["detectors"][0]["counted_share"], 0.6, 1e-9);
        }
        let on = &f["detectors"][0];
        near(&on["leak_per_s"], leak(0) + leak(1), 1e-9);
        for (d, dye) in on["fluorophores"]
            .as_array()
            .expect("a list")
            .iter()
            .enumerate()
        {
            let both: f64 = r["paths"]
                .as_array()
                .expect("paths")
                .iter()
                .map(|p| {
                    p["fluorophores"][d]["detectors"][0]["per_s"]
                        .as_f64()
                        .unwrap_or(0.0)
                })
                .sum();
            near(&dye["signal_per_s"], both, 1e-9);
        }

        // Leak (Trace's menu): what each lamp sends onto the camera, and which filter held
        // it back by how much.
        h.state_mut().run("leak");
        settle(&mut h);
        let (command, l) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "leak");
        let blocking: [[f64; 5]; 2] = [
            [0.9, 0.95, 0.95 * 0.95, 0.05, 1e-6],
            [0.7, 0.9, 0.1, 0.05, 1e-6],
        ];
        for (k, s) in l["sources"].as_array().expect("sources").iter().enumerate() {
            let d = &s["detectors"][0];
            let power = at_sample[k] * 0.02 * lambertian * [0.95, 0.1][k] * 0.05 * 1e-6;
            near(&d["leak_w"], power, 1e-9);
            near(&d["scattered"]["counted"]["photons_per_s"], leak(k), 1e-9);
            assert_eq!(d["scattered"]["od_is_lower_bound"], false);
            let held = d["scattered"]["blocking"].as_array().expect("a list");
            assert_eq!(held.len(), 5);
            for (b, t) in held.iter().zip(blocking[k]) {
                near(&b["od"], -t.log10(), 1e-9);
            }
        }

        // Illumination (Trace's menu): the spectrum on the passive detector before the
        // sample, from each lamp.
        h.state_mut().run("illumination");
        settle(&mut h);
        let (command, i) = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.output.clone())
            .expect("an output");
        assert_eq!(command, "illumination");
        assert_eq!(i["detector"], "D2");
        for (k, s) in i["sources"].as_array().expect("sources").iter().enumerate() {
            near(&s["power_w"], at_sample[k], 1e-9);
            near(&s["mean_wavelength_nm"], middle[k], 1e-9);
            near(&s["photons_per_s"], photons(k), 1e-9);
        }
        let spectrum = optobench_commands::Registry::standard()
            .run(
                "graph",
                &json!({ "path": path.to_string_lossy(), "data_directory": dir.to_string_lossy(),
                         "of": "detector-spectrum", "detector": "D2" }),
            )
            .expect("drawn");
        for (k, series) in spectrum["graph"]["series"]
            .as_array()
            .expect("series")
            .iter()
            .enumerate()
        {
            // W/nm: the power over the 21 nm the flat top and its ramps make.
            for point in series["points"].as_array().expect("points") {
                let w = point[0].as_f64().expect("a wavelength") * 1e6;
                near(&point[1], at_sample[k] / 21.0 * lamp(k, w.round()), 1e-9);
            }
        }
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_cameras_response_and_a_sources_spectrum_are_imported_where_they_are_chosen() {
        // Nothing is imported beforehand: the camera's dialog, a screen's Properties and a
        // source's Properties each import their own curve from a file.
        let dir = scratch("import-where-chosen");
        let path = dir.join("bench.optobench");
        let table = |name: &str, header: &str, rows: &str| {
            let file = dir.join(format!("{name}.csv"));
            std::fs::write(&file, format!("Wavelength (nm),{header}\n{rows}")).expect("written");
            file
        };
        let sensor = table("sensor", "QE (%)", "400,40\n500,70\n600,75\n700,60\n");
        let other = table("other", "QE (%)", "400,50\n700,50\n");
        let lamp = table("lamp", "Power", "450,1\n500,1\n");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "Table");
        let written = || std::fs::read_to_string(&path).expect("written");
        let place = |h: &mut Harness<'static, App>| {
            h.key_press(egui::Key::Enter);
            h.step();
            settle(h);
        };
        click(&mut h, "Source types");
        click(&mut h, "Gaussian beam");
        click(&mut h, "Place");
        place(&mut h);
        // A camera: no response yet, so it is imported from the dialog, as a detector's.
        click(&mut h, "Detector types");
        click(&mut h, "Camera");
        assert!(h.query_by_label("sensor").is_none());
        h.state_mut().chooser = answer(&sensor);
        click(&mut h, "Import a response…");
        let curves = optobench_commands::Registry::standard()
            .run(
                "curves",
                &json!({ "data_directory": dir.to_string_lossy() }),
            )
            .expect("curves");
        assert_eq!(curves["curves"][0]["name"], "sensor");
        assert_eq!(curves["curves"][0]["kind"], "detector");
        click(&mut h, "sensor");
        place(&mut h);
        assert!(
            written().contains("quantum_efficiency = { curve = \"sensor\" }"),
            "{}",
            written()
        );
        // A screen, given a response afterwards from its Properties.
        click(&mut h, "Detector types");
        click(&mut h, "Screen");
        place(&mut h);
        assert_eq!(written().matches("quantum_efficiency").count(), 1);
        h.state_mut().focus = Some(("detector".into(), "D2".into()));
        h.step();
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| {
                c.value()
                    .is_some_and(|v| v.contains("none: the light arriving"))
            })
            .expect("the response's list")
            .click();
        h.step();
        h.step();
        h.state_mut().chooser = answer(&other);
        click(&mut h, "Import a response…");
        settle(&mut h);
        assert!(
            written().contains("quantum_efficiency = { curve = \"other\" }"),
            "{}",
            written()
        );
        // A source's spectrum the same way.
        h.state_mut().focus = Some(("source".into(), "S1".into()));
        h.step();
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| c.value().is_some_and(|v| v.contains("one wavelength")))
            .expect("the light's list")
            .click();
        h.step();
        h.step();
        h.state_mut().chooser = answer(&lamp);
        click(&mut h, "Import a spectrum…");
        settle(&mut h);
        assert!(
            written().contains("spectrum_table = { curve = \"lamp\" }"),
            "{}",
            written()
        );
        assert!(!written().contains("wavelength_um"), "{}", written());
        let errors = errors(&h);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_category_holds_its_types_and_remembers_the_last() {
        let dir = scratch("categories");
        let path = dir.join("bench.optobench");
        // Two made-up filters in the library: a bandpass (0°) and a longpass.
        let import = |name: &str, rows: &str| {
            let file = dir.join(format!("{name}.csv"));
            std::fs::write(
                &file,
                format!("Wavelength (nm),Transmission (0 to 1)\n{rows}"),
            )
            .expect("written");
            optobench_commands::Registry::standard()
                .run(
                    "import-curve",
                    &json!({ "path": file.to_string_lossy(), "name": name, "source": "made up",
                             "angle_of_incidence_deg": 0, "data_directory": dir.to_string_lossy() }),
                )
                .expect("imported");
        };
        import(
            "band",
            "340,1e-5\n499,1e-5\n500,0.9\n540,0.9\n541,1e-5\n910,1e-5\n",
        );
        import("long", "340,1e-5\n599,1e-5\n600,0.9\n910,0.9\n");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "Table");
        let written = || std::fs::read_to_string(&path).expect("written");
        let place = |h: &mut Harness<'static, App>| {
            h.key_press(egui::Key::Enter);
            h.step();
            settle(h);
        };
        // A Gaussian source from the arrow's menu; then the button adds that type.
        click(&mut h, "Source types");
        click(&mut h, "Gaussian beam");
        click(&mut h, "Place");
        place(&mut h);
        assert!(written().contains("kind = \"gaussian\""), "{}", written());
        click(&mut h, "Source");
        click(&mut h, "Place");
        place(&mut h);
        assert_eq!(written().matches("kind = \"gaussian\"").count(), 2);
        // A bandpass: the list has the bandpass and not the longpass.
        click(&mut h, "Filters types");
        click(&mut h, "Bandpass");
        assert!(h.query_by_label("long").is_none());
        click(&mut h, "band");
        place(&mut h);
        assert!(written().contains("curve = \"band\""), "{}", written());
        // No notch is imported: said, with the import, and an ideal one instead.
        click(&mut h, "Filters types");
        click(&mut h, "Notch");
        assert!(
            h.query_by_label("No imported filter is a notch yet")
                .is_some()
        );
        assert!(h.query_by_label("Import a curve…").is_some());
        assert!(h.query_by_label("Place").is_none());
        click(&mut h, "An ideal filter instead");
        click(&mut h, "Place");
        place(&mut h);
        assert!(written().contains("pass_um"), "{}", written());
        // What is worked out from it says that it is ideal.
        click(&mut h, "Trace");
        let said = h.state().doc.as_ref().is_some_and(|d| {
            d.messages
                .iter()
                .any(|m| m.text == "with ideal filters, not real parts: F2")
        });
        assert!(said, "named");
        // A wrong answer is named and places nothing.
        let before = written();
        click(&mut h, "Lens types");
        click(&mut h, "Plano-convex");
        h.state_mut()
            .add_form
            .as_mut()
            .expect("the form")
            .answers
            .insert("focal_length".into(), "long".into());
        click(&mut h, "Place");
        assert!(
            h.query_by_label("Focal length: a number is needed")
                .is_some(),
            "named"
        );
        assert_eq!(written(), before);
        // A camera by an imported response, and a passive detector.
        h.state_mut().add_form = None;
        let file = dir.join("cam.csv");
        std::fs::write(&file, "Wavelength (nm),Value\n400,0.2\n700,0.8\n").expect("written");
        optobench_commands::Registry::standard()
            .run(
                "import-curve",
                &json!({ "path": file.to_string_lossy(), "name": "cam", "source": "made up",
                         "kind": "detector", "data_directory": dir.to_string_lossy() }),
            )
            .expect("imported");
        click(&mut h, "Detector types");
        click(&mut h, "Camera");
        click(&mut h, "cam");
        place(&mut h);
        click(&mut h, "Detector types");
        click(&mut h, "Passive detector");
        place(&mut h);
        let before = written();
        assert!(
            before.contains("quantum_efficiency = { curve = \"cam\" }")
                && before.contains("passive = true"),
            "{before}"
        );
        let drawn = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .is_some_and(|s| s.items.iter().any(|i| i.id == "D2"));
        assert!(drawn, "a passive detector is drawn");
        // A filter cube, ideal; one Undo takes it all out again; Remove takes it out from
        // any of its parts.
        h.state_mut().add_form = None;
        click(&mut h, "Filters types");
        click(&mut h, "Filter cube");
        click(&mut h, "Place");
        place(&mut h);
        assert!(written().contains("[[cube]]"), "{}", written());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        click(&mut h, "Undo");
        assert_eq!(written(), before);
        click(&mut h, "Filters");
        click(&mut h, "Place");
        place(&mut h);
        let emitter = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .and_then(|s| s.items.iter().position(|i| i.id == "C1_emitter"));
        assert!(emitter.is_some(), "drawn");
        h.state_mut().selected = emitter;
        h.state_mut().focus = None;
        click(&mut h, "ADD");
        click(&mut h, "Remove");
        assert!(
            !written().contains("[[cube]]"),
            "{:?} {:?} {}",
            errors(&h),
            h.state().notice,
            written()
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn merit_and_lens_types_are_set_in_the_layout_workspace() {
        // A table layout: a source, a singlet, a detector. A collimation term added from
        // the browser; the singlet (biconvex, n 1.5, f 50 mm) made plano-concave keeps |f|
        // and becomes R −25 then flat; Flip puts the flat first.
        let dir = scratch("merit-lens");
        let path = dir.join("bench.optobench");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path);
        click(&mut h, "New");
        click(&mut h, "Table");
        for add in ["Source", "Lens", "Detector"] {
            click(&mut h, add);
            if add != "Detector" {
                click(&mut h, "Place");
            }
            h.key_press(egui::Key::Enter);
            h.step();
            settle(&mut h);
        }
        reach_and_click(&mut h, "Add a term");
        click(&mut h, "collimation");
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("kind = \"collimation\"\ndetector = \"D1\""),
            "{text}"
        );
        click(&mut h, "L1  ·  lens");
        // The lens's type: the first list in its Properties.
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .next()
            .expect("the type list")
            .click();
        h.step();
        h.step();
        click(&mut h, "plano-concave");
        let text = std::fs::read_to_string(&path).expect("written");
        // R = (n − 1) f for a plano lens: f 50 mm, as asked when it was placed.
        let r = "-25";
        assert!(
            text.contains(&format!(
                "surfaces = [{{ radius = {r} }}, {{ radius = \"inf\" }}]"
            )),
            "{r}: {text}"
        );
        click(&mut h, "Flip");
        let text = std::fs::read_to_string(&path).expect("written");
        let flipped = "25";
        assert!(
            text.contains(&format!(
                "surfaces = [{{ radius = \"inf\" }}, {{ radius = {flipped} }}]"
            )),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn an_item_and_a_group_are_mirrored_in_the_axis_chosen() {
        // A fold mirror alone, mirrored in Y: it stays on its hole, its axis' y reversed. A
        // pair of lenses in a group, mirrored in X from L1: L2 goes to the other side of L1,
        // both turned round.
        let dir = scratch("mirror");
        let path = dir.join("mirrored.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 1.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"L1\"\nkind = \"ideal_lens\"\nfocal_length = 50\ndiameter = 10\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\ngroup = \"pair\"\n\n\
             [[element]]\nid = \"L2\"\nkind = \"ideal_lens\"\nfocal_length = 50\ndiameter = 10\nhole = [4, 1]\nheight = 80.0\naxis = [1, 0, 0]\ngroup = \"pair\"\n\n\
             [[element]]\nid = \"FM\"\nkind = \"mirror\"\ndiameter = 25.4\nclear_aperture = 22.9\nhole = [6, 0]\nheight = 75.0\naxis = [-1, 1, 0]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        let written = || std::fs::read_to_string(&path).expect("read");
        // The axis in the Move panel, at the view's top left (Properties has X, Y, Z too).
        let axis = |h: &mut Harness<'static, App>, name: &str| {
            let view = h.state().view.rect.expect("drawn");
            let panel = egui::Rect::from_min_size(view.min, egui::vec2(300.0, 200.0));
            h.query_all_by_label(name)
                .find(|n| panel.contains(n.rect().center()))
                .expect("the panel's axis")
                .click();
            h.step();
            h.step();
        };
        click(&mut h, "Move");
        click(&mut h, "FM  ·  mirror");
        h.step();
        axis(&mut h, "Y");
        click(&mut h, "Mirror in Y");
        settle(&mut h);
        let text = written();
        assert!(
            text.contains("hole = [6, 0]\nheight = 75.0\naxis = [-1, -1, 0]"),
            "{text}"
        );
        click(&mut h, "pair  ·  L1, L2");
        h.step();
        axis(&mut h, "X");
        click(&mut h, "Mirror in X");
        settle(&mut h);
        let text = written();
        assert!(
            text.contains("hole = [2, 0]\nheight = 75.0\naxis = [-1, 0, 0]"),
            "{text}"
        );
        assert!(
            text.contains("hole = [0, 1]\nheight = 80.0\naxis = [-1, 0, 0]"),
            "{text}"
        );
        // The source was not in it.
        assert!(
            text.contains("hole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]"),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_group_moves_as_one() {
        // Two lenses in the group `expander`, a detector outside it: Move on L1, its x
        // arrow dragged two holes, Enter: both lenses move two holes, the detector not.
        let dir = scratch("group");
        let path = dir.join("expander.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 1.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"L1\"\nkind = \"ideal_lens\"\nfocal_length = -12\ndiameter = 10\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\ngroup = \"expander\"\n\n\
             [[element]]\nid = \"L2\"\nkind = \"ideal_lens\"\nfocal_length = 60\ndiameter = 25\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\ngroup = \"expander\"\n\n\
             [[detector]]\nid = \"out\"\nhole = [10, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [20, 20]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        assert!(
            h.query_by_label("expander  ·  L1, L2").is_some(),
            "the browser lists it"
        );
        click(&mut h, "Move");
        click(&mut h, "expander  ·  L1, L2");
        h.state_mut().camera.top();
        h.step();
        h.step();
        let (centre, pitch) = {
            let app = h.state();
            let rect = app.view.rect.expect("drawn");
            let scene = app
                .doc
                .as_ref()
                .and_then(|d| d.scene.as_ref())
                .expect("a scene");
            let i = app.selected.expect("L1 selected");
            assert_eq!(scene.items[i].id, "L1");
            let origin = scene.items[i].origin.expect("placed");
            let (x, y) = app.camera.to_screen(
                origin,
                (rect.center().x as f64, rect.center().y as f64),
                rect.height() as f64,
            );
            (
                egui::pos2(x as f32, y as f32),
                25.0 * rect.height() / app.camera.height as f32,
            )
        };
        let from = centre + egui::vec2(40.0, 0.0);
        let to = from + egui::vec2(2.1 * pitch, 0.0);
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        for k in 1..=10 {
            h.event(egui::Event::PointerMoved(
                from + (to - from) * (k as f32 / 10.0),
            ));
            h.step();
        }
        h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        assert_eq!(
            h.state().move_tool.label.as_deref(),
            Some("group expander: 2 items")
        );
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("hole = [4, 0]") && text.contains("hole = [6, 0]"),
            "{text}"
        );
        assert!(
            text.contains("hole = [10, 0]"),
            "the detector stays: {text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn an_item_is_moved_and_turned_by_dragging_its_handles() {
        // The table periscope's screen at hole (8, 0): Move on, its x arrow dragged
        // about two pitches to the right (seen from above) puts it at hole (10, 0); its
        // ring about z dragged a quarter turn turns its axis from +x to +y.
        let dir = scratch("move");
        let path = dir.join("periscope.optobench");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/table-periscope.optobench"),
            &path,
        )
        .expect("copied");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Move");
        let index = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .and_then(|s| s.items.iter().position(|i| i.id == "screen"))
            .expect("the screen");
        h.state_mut().selected = Some(index);
        h.state_mut().camera.top();
        h.step();
        h.step();
        let drag = |h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2| {
            h.event(egui::Event::PointerMoved(from));
            h.step();
            h.event(egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
            for k in 1..=10 {
                h.event(egui::Event::PointerMoved(
                    from + (to - from) * (k as f32 / 10.0),
                ));
                h.step();
            }
            h.event(egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
            settle(h);
        };
        let at = |h: &Harness<'static, App>| {
            let app = h.state();
            let rect = app.view.rect.expect("drawn");
            let scene = app
                .doc
                .as_ref()
                .and_then(|d| d.scene.as_ref())
                .expect("a scene");
            let origin = scene.items[index].origin.expect("placed");
            let (x, y) = app.camera.to_screen(
                origin,
                (rect.center().x as f64, rect.center().y as f64),
                rect.height() as f64,
            );
            (
                egui::pos2(x as f32, y as f32),
                25.0 * rect.height() / app.camera.height as f32,
            )
        };
        let (centre, pitch) = at(&h);
        let before = std::fs::read_to_string(&path).expect("read");
        let start = centre + egui::vec2(40.0, 0.0);
        drag(&mut h, start, start + egui::vec2(2.1 * pitch, 0.0));
        // The drag is pending: the handles moved with it, the file did not.
        assert_eq!(std::fs::read_to_string(&path).expect("read"), before);
        assert_eq!(h.state().move_tool.pending.len(), 1);
        // On the ring at 45° about where the screen now is, clear of the arrows, a quarter
        // turn counter-clockwise.
        let moved = centre + egui::vec2(2.0 * pitch, 0.0);
        let r = 56.0 * std::f32::consts::FRAC_1_SQRT_2;
        drag(
            &mut h,
            moved + egui::vec2(r, -r),
            moved + egui::vec2(-r, -r),
        );
        assert_eq!(std::fs::read_to_string(&path).expect("read"), before);
        // Enter writes both and ends Move.
        h.key_press(egui::Key::Enter);
        h.step();
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("hole = [10, 0]"), "{text}");
        assert!(text.contains("axis = [0, 1, 0]"), "{text}");
        assert!(!h.state().move_on, "Enter ends Move");
        // Escape drops a move: the file stays as it was, and Move ends.
        click(&mut h, "Move");
        let (centre, pitch) = at(&h);
        let start = centre + egui::vec2(40.0, 0.0);
        drag(&mut h, start, start + egui::vec2(3.1 * pitch, 0.0));
        h.key_press(egui::Key::Escape);
        h.step();
        settle(&mut h);
        assert_eq!(std::fs::read_to_string(&path).expect("read"), text);
        assert!(!h.state().move_on && h.state().move_tool.pending.is_empty());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn graphs_are_drawn_in_the_window_and_read_out_under_the_pointer() {
        // A dry NA 0.1 objective focusing onto a screen: the Graph button draws the
        // chosen graph in the results strip, newest first; the pointer on a graph sets
        // the cursor other graphs with the same x quantity show.
        let dir = scratch("graphs");
        let path = dir.join("focus.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
             [[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\ndiameter = 2.4\nrings = 6\nat = 0\n\n\
             [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nat = 50\nfocal_length = 10.0\nna = 0.1\npupil_distance = 30.0\nworking_distance = 5.0\n\n\
             [[detector]]\nid = \"focus\"\nat = 85.0\nsize = [0.05, 0.05]\npixels = [40, 40]\n",
        )
        .expect("written");
        let mut h = window(Some(path), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Simulate");
        // Graph asks what to draw: Spot is ticked to start with.
        click(&mut h, "Graph");
        click(&mut h, "Draw");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let titles = |h: &Harness<'static, App>| -> Vec<String> {
            h.state()
                .doc
                .as_ref()
                .map(|d| d.graphs.iter().map(|g| g.graph.title.clone()).collect())
                .unwrap_or_default()
        };
        assert_eq!(titles(&h), ["Spot diagram on `focus`"]);
        // The PSF ticked and the spot unticked: the PSF is added and shown, the spot
        // stays open to switch back to.
        click(&mut h, "Graph");
        click(&mut h, "PSF across the peak");
        click(&mut h, "Spot diagram");
        click(&mut h, "Draw");
        assert_eq!(
            titles(&h),
            ["Spot diagram on `focus`", "PSF across the peak"]
        );
        let shown = |h: &Harness<'static, App>| h.state().doc.as_ref().map_or(9, |d| d.shown_graph);
        assert_eq!(shown(&h), 1, "only the PSF was left ticked");
        // An edit leaves the open graphs out of date until redrawn.
        let doc = h.state().doc.as_ref().expect("open");
        assert!(!doc.out_of_date(&doc.graphs[1]));
        if let Some(doc) = h.state_mut().doc.as_mut() {
            doc.edit(
                vec![serde_json::json!({ "op": "set", "table": "detector", "id": "focus", "key": "at", "value": 85.01 })],
                "detector",
            );
        }
        settle(&mut h);
        let doc = h.state().doc.as_ref().expect("open");
        assert!(doc.out_of_date(&doc.graphs[1]) && doc.out_of_date(&doc.graphs[0]));
        click(&mut h, "Redraw");
        let doc = h.state().doc.as_ref().expect("open");
        assert!(
            !doc.out_of_date(&doc.graphs[1]),
            "the shown graph is redrawn"
        );
        assert!(doc.out_of_date(&doc.graphs[0]), "the other one is not");
        // The pointer on the shown graph's plot reads a length along x.
        let strip = h
            .query_all_by_label("Graphs")
            .next()
            .expect("the Graphs heading")
            .rect();
        h.hover_at(egui::pos2(strip.left() + 200.0, strip.bottom() + 80.0));
        h.step();
        h.step();
        let cursor = h.state().graph_cursor;
        assert!(
            matches!(cursor, Some((optobench_analysis::graph::Unit::Length, _))),
            "{cursor:?}"
        );
    }

    #[test]
    fn many_detectors_scroll_in_the_results_strip_and_leave_the_view_its_room() {
        // Eight detectors behind a singlet, traced: their read-outs are taller than the
        // results strip, which scrolls instead of growing over the view.
        let dir = scratch("many-detectors");
        let path = dir.join("bench.optobench");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path); // chosen in the save dialog
        click(&mut h, "New");
        click(&mut h, "Planar");
        click(&mut h, "Source");
        click(&mut h, "Lens");
        click(&mut h, "Place");
        for _ in 0..8 {
            click(&mut h, "Detector");
        }
        click(&mut h, "Workspace");
        click(&mut h, "Simulate");
        click(&mut h, "Trace");
        let detectors = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.trace.as_ref())
            .map_or(0, |t| t.report["detectors"].as_array().map_or(0, Vec::len));
        assert_eq!(detectors, 8, "{:?}", errors(&h));
        h.step();
        let strip = h
            .query_all_by_label("Graphs")
            .next()
            .expect("the Graphs heading")
            .rect();
        // The window is 900 high and the strip starts at 240 (plus its margins).
        assert!(
            strip.top() > 900.0 - 300.0,
            "the strip grew to {}",
            strip.top()
        );
    }

    #[test]
    fn a_layout_is_built_traced_optimised_and_saved_in_the_window() {
        // A collimated beam, a biconvex singlet (R ±50 mm, 4 mm, n = 1.5: f ≈ 50.7 mm)
        // and a screen 50 mm behind it, about 1 mm short of the focus; the optimiser
        // slides the screen onto the focus.
        let dir = scratch("layout");
        let path = dir.join("bench.optobench");
        let mut h = window(None, &dir);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        h.state_mut().chooser = answer(&path); // chosen in the save dialog
        click(&mut h, "New");
        click(&mut h, "Planar");
        assert!(path.is_file(), "New made the file");
        for add in ["Source", "Lens", "Detector"] {
            click(&mut h, add);
            if add != "Detector" {
                click(&mut h, "Place");
            }
        }
        click(&mut h, "D1");
        click(&mut h, "along its axis");
        click(&mut h, "Workspace");
        click(&mut h, "Simulate");
        click(&mut h, "3  Detectors & merit");
        click(&mut h, "focus");
        click(&mut h, "Trace");
        click(&mut h, "Optimise");
        assert!(
            h.state()
                .doc
                .as_ref()
                .is_some_and(|d| d.optimised.is_some()),
            "{:?}",
            errors(&h)
        );
        click(&mut h, "Apply");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));

        let text = std::fs::read_to_string(&path).expect("saved");
        for expected in [
            "[[source]]",
            "[[element]]",
            "[[detector]]",
            "kind = \"focus\"",
            "name = \"D1_along\"",
            "value = ",
        ] {
            assert!(text.contains(expected), "`{expected}` in\n{text}");
        }
        // The runs strip: before and after the optimised values.
        let doc = h.state().doc.as_ref().expect("open");
        assert!(doc.runs.len() >= 2, "{} runs", doc.runs.len());
        let first = doc.runs[0].detectors[0].2;
        let last = doc.runs[doc.runs.len() - 1].detectors[0].2;
        assert!(last < 0.5 * first, "rms radius {first} → {last}");
        // What the window saved traces the same on its own.
        let again = trace(&path, &dir);
        let rms = again["detectors"][0]["direct_rms_radius_mm"]
            .as_f64()
            .expect("rms");
        assert!((rms - last).abs() < 1e-9 * (1.0 + rms), "{rms} vs {last}");
        // The uncoated singlet reflects about 4 % at each face (Fresnel); the window's
        // last run and the saved file agree on what arrives.
        let saved = again["ledger"]["detected_w"].as_f64().expect("detected")
            / again["ledger"]["launched_w"].as_f64().expect("launched");
        assert!((doc.runs[doc.runs.len() - 1].detected - saved).abs() < 1e-12);
        assert!(saved > 0.9 && saved < 0.95, "{saved}");
    }

    #[test]
    fn the_golden_periscopes_cad_workflow_runs_in_the_window() {
        // The misaligned golden periscope with M2 not yet tagged: tag its body as a
        // mirror by clicking its reflecting face, give it two tilts, optimise, write the
        // move report and apply the values.
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/optobench-io/tests/step");
        let dir = scratch("cad");
        for name in [
            "periscope-misaligned.optobench",
            "periscope-misaligned.step",
        ] {
            std::fs::copy(fixtures.join(name), dir.join(name)).expect("copied");
        }
        let path = dir.join("periscope-misaligned.optobench");
        optobench_commands::Registry::standard()
            .run(
                "edit",
                &json!({ "path": path.to_string_lossy(), "data_directory": dir.to_string_lossy(),
                         "operations": [{ "op": "remove", "table": "element", "id": "M2" }] }),
            )
            .expect("M2 untagged");
        let before = trace(&path, &dir);
        assert!(
            before["ledger"]["detected_w"].as_f64().unwrap_or(1.0)
                < 0.5 * before["ledger"]["launched_w"].as_f64().unwrap_or(0.0),
            "without M2 the light misses the screen"
        );

        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        // Turn the view to face M2's reflecting face (its own +z), as by orbiting, and
        // click its middle.
        let (centre, normal) = {
            let scene = h
                .state()
                .doc
                .as_ref()
                .and_then(|d| d.scene.as_ref())
                .expect("scene");
            let body = scene
                .items
                .iter()
                .find(|i| i.occurrence.as_deref() == Some("mirror:2"))
                .expect("M2's body");
            let axes = body.body_axes.expect("its frame");
            let (lo, hi) = body.mesh.as_ref().expect("triangles").bounds;
            let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]) as f64);
            let n = axes[2];
            ([0, 1, 2].map(|k| middle[k] + 3.0 * n[k]), n)
        };
        {
            let app = h.state_mut();
            app.camera.target = centre;
            app.camera.height = 120.0;
            app.camera.pitch = normal[2].asin();
            app.camera.yaw = normal[1].atan2(normal[0]);
        }
        h.step();
        let rect = h.state().view.rect.expect("drawn");
        let at = rect.center();
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(&mut h);
        assert!(
            h.state().view.picked_normal.is_some(),
            "the face was clicked"
        );
        click(&mut h, "Tag Mirror");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("reflect = [0.0, 0.0, 1.0]"), "{text}");

        // Select the new mirror (click it again) and give it two tilts.
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(&mut h);
        click(&mut h, "tilt about X");
        click(&mut h, "tilt about Y");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        click(&mut h, "Align");
        click(&mut h, "Optimise");
        let optimised = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.optimised.clone())
            .expect("optimised");
        let names: Vec<&str> = optimised["dofs"]
            .as_array()
            .expect("dofs")
            .iter()
            .filter_map(|d| d["name"].as_str())
            .collect();
        assert!(
            names.contains(&"M2_tilt_X") && names.contains(&"M2_tilt_Y"),
            "{names:?}"
        );
        assert!(
            dir.join("periscope-misaligned.moves.md").is_file(),
            "the move report"
        );
        let (start, end) = (
            optimised["cost"]["start"].as_f64().expect("cost"),
            optimised["cost"]["end"].as_f64().expect("cost"),
        );
        assert!(end < 1e-3 * start, "merit {start} → {end}");
        click(&mut h, "Apply");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let after = trace(&path, &dir);
        let detected = after["ledger"]["detected_w"].as_f64().expect("detected")
            / after["ledger"]["launched_w"].as_f64().expect("launched");
        assert!((detected - 1.0).abs() < 1e-6, "{detected}");
    }

    #[test]
    fn a_mirror_is_aimed_from_its_properties() {
        // A source along +x, a mirror two holes on facing back along x (wrong), a screen
        // two holes up in y: the light from S1 to D1 turns from +x to +y, so Aim writes
        // the axis (−1, 1, 0), and the beam reaches the screen.
        let dir = scratch("aim");
        let path = dir.join("fold.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"M1\"\nkind = \"mirror\"\nhole = [2, 0]\nheight = 75.0\naxis = [-1, 0, 0]\ndiameter = 25.4\nclear_aperture = 22.9\n\n\
             [[detector]]\nid = \"D1\"\nhole = [2, 2]\nheight = 75.0\naxis = [0, 1, 0]\nsize = [20, 20]\npixels = [20, 20]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        click(&mut h, "M1  ·  mirror");
        assert!(h.query_by_label("Aim").is_some(), "Aim in its Properties");
        h.state_mut().drafts.set_text("element/M1/aim/from", "S1");
        h.state_mut().drafts.set_text("element/M1/aim/to", "D1");
        click(&mut h, "Aim");
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("axis = [-1, 1, 0]"), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let traced = trace(&path, &dir);
        let detected = traced["ledger"]["detected_w"].as_f64().expect("detected");
        assert!(detected > 0.9e-3, "{traced}");
    }

    #[test]
    fn an_iris_is_placed_on_a_hole_and_clips_the_beam() {
        // An 8 mm beam along x to a screen six holes on; Iris clicked on hole (3, 0): a
        // plate with a 5 mm hole, facing along x, passes about (5/8)² of the power. Made
        // a tube in Properties, its keys follow and the file still reads.
        let dir = scratch("iris");
        let path = dir.join("iris.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 8.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[detector]]\nid = \"D1\"\nhole = [6, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [20, 20]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        click(&mut h, "Mechanics");
        h.state_mut().camera.top();
        h.step();
        let at = {
            let app = h.state();
            let rect = app.view.rect.expect("drawn");
            let (x, y) = app.camera.to_screen(
                [75.0, 0.0, 0.0],
                (rect.center().x as f64, rect.center().y as f64),
                rect.height() as f64,
            );
            egui::pos2(x as f32, y as f32)
        };
        h.event(egui::Event::PointerMoved(at));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(&mut h);
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("[[proxy]]\nid = \"I1\"\nkind = \"plate\"")
                && text.contains("hole = [3, 0]"),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let traced = trace(&path, &dir);
        let passed = traced["ledger"]["detected_w"].as_f64().expect("detected") / 1e-3;
        let expected = (5.0_f64 / 8.0).powi(2);
        assert!(
            (passed - expected).abs() < 0.1,
            "{passed} against {expected}"
        );
        // Properties: the iris made a tube.
        click(&mut h, "I1  ·  iris");
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| c.value().as_deref() == Some("plate"))
            .expect("its kind")
            .click();
        h.step();
        h.step();
        click(&mut h, "tube");
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("kind = \"tube\"")
                && text.contains("length = 50")
                && !text.contains("hole_diameter"),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_mount_is_chosen_from_the_parts_library() {
        // A kinematic mount (±4° tip and tilt) in the library; M1's Properties list it,
        // and choosing it writes its key: the scene's M1 gets M1_tip and M1_tilt.
        let dir = scratch("mount");
        let part = dir.join("km1.toml");
        std::fs::write(
            &part,
            "format = \"optobench/1\"\nkind = \"part\"\nvendor = \"Example\"\ntype = \"mount\"\npart = \"KM1\"\n\
             source = \"kinematic mirror mount: ±4° tip and tilt\"\n\
             adjusters = [ { name = \"tip\", kind = \"tilt\", axis = \"x\", range = [-4, 4] },\n\
                           { name = \"tilt\", kind = \"tilt\", axis = \"y\", range = [-4, 4] } ]\n",
        )
        .expect("written");
        optobench_commands::Registry::standard()
            .run(
                "import-part",
                &json!({ "path": part.to_string_lossy(), "data_directory": dir.to_string_lossy() }),
            )
            .expect("imported");
        let path = dir.join("mirror.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"M1\"\nkind = \"mirror\"\nhole = [2, 0]\nheight = 75.0\naxis = [-1, 1, 0]\ndiameter = 25.4\nclear_aperture = 22.9\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        click(&mut h, "M1  ·  mirror");
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .filter(|c| c.value().as_deref() == Some("none"))
            .nth(1)
            .expect("the mount list, after the group's")
            .click();
        h.step();
        h.step();
        click(&mut h, "example/KM1");
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(text.contains("mount = \"example/KM1\""), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let names: Vec<String> = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .expect("a scene")
            .dofs
            .iter()
            .filter_map(|d| d["name"].as_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["M1_tip", "M1_tilt"]);
        assert!(
            h.query_by_label("    M1_tip: tilt about x, -4 to 4°")
                .is_some(),
            "what it gives"
        );
    }

    #[test]
    fn a_singlet_becomes_an_achromat_of_the_same_focal_length() {
        // A biconvex singlet (R ±50, n 1.5, 4 mm: f 50.67 mm at any wavelength) made an
        // achromat from the type list: a crown and a flint by nd and Vd, f 50.67 mm at the
        // d line; the engine's own paraxial trace (`view`) finds that f at d and one f at
        // the F and C lines.
        let dir = scratch("achromat");
        let path = dir.join("achromat.optobench");
        let file = |wavelength: f64| {
            format!(
                "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
                 [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = {wavelength}\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
                 [[element]]\nid = \"L1\"\nkind = \"lens\"\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
                 surfaces = [{{ radius = 50.0 }}, {{ radius = -50.0 }}]\nthickness = [4.0]\nmaterial = [1.5]\ndiameter = 25.4\nclear_aperture = 22.9\n"
            )
        };
        std::fs::write(&path, file(optobench_materials::LINE_D)).expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        click(&mut h, "L1  ·  lens");
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .next()
            .expect("the type list")
            .click();
        h.step();
        h.step();
        click(&mut h, "achromat (cemented doublet)");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("material = [{ nd = 1.5168, vd = 64.17 }, { nd = 1.6727, vd = 32.25 }]")
                && text.contains("thickness = [6, 2.5]"),
            "{text}"
        );
        assert!(h.query_by_label("Achromat").is_some(), "its own editor");
        let f_at = |wavelength: f64| {
            let changed = text.replace(
                &format!("wavelength_um = {}", optobench_materials::LINE_D),
                &format!("wavelength_um = {wavelength}"),
            );
            std::fs::write(&path, changed).expect("written");
            let view = optobench_commands::Registry::standard()
                .run("view", &json!({ "path": path.to_string_lossy(), "data_directory": dir.to_string_lossy() }))
                .expect("viewed");
            view["items"]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["id"] == "L1"))
                .and_then(|i| i["lens"]["focal_length_mm"].as_f64())
                .expect("its focal length")
        };
        let singlet = 1.0 / (0.5 * (2.0 / 50.0 - 0.5 * 4.0 / (1.5 * 2500.0)));
        let d = f_at(optobench_materials::LINE_D);
        assert!((d - singlet).abs() < 1e-4, "{d} against {singlet}");
        let (blue, red) = (
            f_at(optobench_materials::LINE_F),
            f_at(optobench_materials::LINE_C),
        );
        assert!((blue - red).abs() < 1e-4, "F {blue}, C {red}");
    }

    #[test]
    fn backscatter_is_added_with_a_detector_at_the_laser() {
        // A 2 mm beam through an uncoated window square to it: Add a term, backscatter,
        // puts a returning detector R1 at the laser, 2 mm wide, and the term on it; the
        // trace then weighs the reflections coming back (a few per cent of the beam).
        let dir = scratch("backscatter");
        let path = dir.join("window.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"W1\"\nkind = \"lens\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             surfaces = [{ radius = \"inf\" }, { radius = \"inf\" }]\nthickness = [5.0]\nmaterial = [1.5]\ndiameter = 25.4\nclear_aperture = 22.9\n\n\
             [[detector]]\nid = \"D1\"\nhole = [10, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [20, 20]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        reach_and_click(&mut h, "Add a term");
        click(&mut h, "backscatter");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("id = \"R1\"\nhole = [0, 0]") && text.contains("returning = true"),
            "{text}"
        );
        assert!(
            text.contains("kind = \"backscatter\"\ndetector = \"R1\""),
            "{text}"
        );
        let traced = trace(&path, &dir);
        let back = traced["detectors"]
            .as_array()
            .and_then(|l| l.iter().find(|d| d["id"] == "R1"))
            .expect("R1");
        let percent = back["returned_percent"].as_f64().expect("%");
        assert!(percent > 2.0 && percent < 7.7, "{percent} %");
        // R1 stops nothing: the screen gets the beam through both faces.
        let screen = traced["detectors"][0]["direct_power_w"]
            .as_f64()
            .expect("direct");
        assert!((screen / 1e-3 - 0.9216).abs() < 1e-6, "{screen}");
    }

    #[test]
    fn backscatter_goes_on_the_detector_chosen_and_an_iris_opens() {
        // The window of the test above, with a detector `back` placed in the beam two
        // holes from the laser and an iris I1 at hole 1. Selected, ticked returning and
        // given backscatter, `back` takes the term (no detector added): it weighs the
        // window's reflections over the beam going through, R + T²R/(1 − R²) = 7.69 %
        // times the mean exp(−2r²/w²) over the 2 mm beam with w = 10 mm, about 0.99
        // (Fresnel, Hecht §4.6). The iris's opening button gives it a soft rim and the DOF.
        let dir = scratch("backscatter-chosen");
        let path = dir.join("window.optobench");
        std::fs::write(
            &path,
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.633\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"W1\"\nkind = \"lens\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
             surfaces = [{ radius = \"inf\" }, { radius = \"inf\" }]\nthickness = [5.0]\nmaterial = [1.5]\ndiameter = 25.4\nclear_aperture = 22.9\n\n\
             [[proxy]]\nid = \"I1\"\nkind = \"plate\"\nhole = [1, 0]\nheight = 75.0\naxis = [1, 0, 0]\nhole_diameter = 10.0\nsize = 30.0\n\n\
             [[detector]]\nid = \"D1\"\nhole = [10, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [20, 20]\n\n\
             [[detector]]\nid = \"back\"\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [20, 20]\n",
        )
        .expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "Layout");
        click(&mut h, "back");
        click(&mut h, "returning");
        reach_and_click(&mut h, "Add a term");
        click(&mut h, "backscatter");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(!text.contains("id = \"R1\""), "no detector added:\n{text}");
        assert!(
            text.contains("id = \"back\"") && text.contains("returning = true"),
            "{text}"
        );
        assert!(
            text.contains("kind = \"backscatter\"\ndetector = \"back\""),
            "{text}"
        );
        let traced = trace(&path, &dir);
        let back = traced["detectors"]
            .as_array()
            .and_then(|l| l.iter().find(|d| d["id"] == "back"))
            .expect("back");
        let percent = back["backscatter_percent"].as_f64().expect("%");
        assert!(percent > 7.5 && percent < 7.7, "{percent} %");
        // The iris: opening adds the DOF and a 0.5 mm rim.
        click(&mut h, "I1  ·  iris");
        click(&mut h, "opening");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        let text = std::fs::read_to_string(&path).expect("written");
        assert!(
            text.contains("edge = 0.5")
                && text.contains("name = \"I1_opening\", kind = \"opening\""),
            "{text}"
        );
    }

    #[test]
    fn live_traces_the_design_open_in_solidcraft() {
        // Against a stand-in for SolidCraft: Live on the golden cage relay's sidecar traces
        // the design as it is; a lens moved there is traced again and the scene read from
        // the new export; Live off reads the sidecar's own STEP file again.
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/optobench-io/tests/step");
        let app = optobench_bridge::fake::FakeApp::start(&fixtures.join("cage-relay.step"));
        let dir = scratch("live");
        app.write_control_folder(&dir.join("control"));
        let mut h = window(Some(fixtures.join("cage-relay.optobench")), &dir);
        h.state_mut().control_directory = Some(dir.join("control"));
        settle(&mut h);
        let wait = |h: &mut Harness<'static, App>, until: &dyn Fn(&App) -> bool| {
            for _ in 0..500 {
                h.step();
                settle(h);
                if until(h.state()) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("waited in vain: {:?}", h.state().notice);
        };
        let image = |app: &App| -> Option<Value> {
            app.doc.as_ref()?.trace.as_ref()?.report["detectors"]
                .as_array()?
                .iter()
                .find(|d| d["id"] == "image")
                .map(|d| d["direct_centroid_mm"].clone())
        };
        click(&mut h, "Live");
        wait(&mut h, &|a| {
            a.live.as_ref().is_some_and(|l| l.revision == Some(1)) && image(a).is_some()
        });
        let first = image(h.state()).expect("traced");
        assert!(h.state().doc.as_ref().expect("open").live_step.is_some());
        app.change(&fixtures.join("cage-relay-moved.step"));
        wait(&mut h, &|a| {
            a.live.as_ref().is_some_and(|l| l.revision == Some(2))
        });
        settle(&mut h);
        let moved = image(h.state()).expect("traced again");
        assert_ne!(moved, first, "the move shows");
        // Moved back in SolidCraft: no export, the parts placed by moves, as at first.
        app.move_occurrence(
            "pc-lens:2",
            [0.0, 0.0, -1.0],
            &fixtures.join("cage-relay.step"),
        );
        app.move_occurrence(
            "cage-plate:2",
            [0.0, 0.0, -1.0],
            &fixtures.join("cage-relay.step"),
        );
        wait(&mut h, &|a| {
            a.live.as_ref().is_some_and(|l| l.revision == Some(4))
        });
        settle(&mut h);
        let doc = h.state().doc.as_ref().expect("open");
        assert_eq!(
            doc.live_moves.as_array().map(Vec::len),
            Some(2),
            "{}",
            doc.live_moves
        );
        assert!(
            h.state()
                .notice
                .as_ref()
                .is_some_and(|(e, t)| !e && t.contains("revision 4")),
            "{:?}",
            h.state().notice
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        // Live off: the sidecar's own STEP file, traced as before.
        click(&mut h, "Live");
        settle(&mut h);
        assert!(h.state().live.is_none());
        assert!(h.state().doc.as_ref().expect("open").live_step.is_none());
        assert_eq!(image(h.state()).expect("traced"), first);
    }

    #[test]
    fn optimised_values_are_written_into_solidcraft() {
        // Against a stand-in for SolidCraft: the golden relay with L2 on a slide, Live on,
        // an optimisation that asks L2_z = 1 mm; Apply in SolidCraft asks first, then
        // moves L2 1 mm there and the design is traced again.
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/optobench-io/tests/step");
        let app = optobench_bridge::fake::FakeApp::start(&fixtures.join("cage-relay.step"));
        let dir = scratch("write-live");
        app.write_control_folder(&dir.join("control"));
        let text = std::fs::read_to_string(fixtures.join("cage-relay.optobench"))
            .expect("read")
            .replace(
                "kind = \"sidecar\"\n",
                &format!("kind = \"sidecar\"\nstep = '{}'\n", fixtures.join("cage-relay.step").to_string_lossy()),
            )
            .replace(
                "body = { product = \"pc-lens\", occurrence = \"pc-lens:2\" }",
                "body = { product = \"pc-lens\", occurrence = \"pc-lens:2\" }\ndof = [ { name = \"L2_z\", kind = \"slide\", axis = [0, 0, 1], range = [-5, 5] } ]",
            );
        let sidecar = dir.join("relay.optobench");
        std::fs::write(&sidecar, text).expect("written");
        let mut h = window(Some(sidecar.clone()), &dir);
        h.state_mut().control_directory = Some(dir.join("control"));
        settle(&mut h);
        let wait = |h: &mut Harness<'static, App>, until: &dyn Fn(&App) -> bool| {
            for _ in 0..500 {
                h.step();
                settle(h);
                if until(h.state()) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("waited in vain: {:?}", h.state().notice);
        };
        click(&mut h, "Live");
        wait(&mut h, &|a| {
            a.live.as_ref().is_some_and(|l| l.revision == Some(1))
        });
        h.state_mut().doc.as_mut().expect("open").optimised =
            Some(json!({ "dofs": [{ "name": "L2_z", "suggested": 1.0 }] }));
        click(&mut h, "Align");
        click(&mut h, "Apply in SolidCraft");
        assert!(
            h.query_by_label("Write into SolidCraft").is_some(),
            "asked first"
        );
        click(&mut h, "Write");
        wait(&mut h, &|a| {
            a.doc.as_ref().is_some_and(|d| {
                d.messages
                    .iter()
                    .any(|m| m.text.starts_with("Written into SolidCraft"))
            })
        });
        assert!((app.world("pc-lens:2")[2][3] - 1.0).abs() < 1e-12);
        wait(&mut h, &|a| {
            a.live
                .as_ref()
                .is_some_and(|l| l.revision.is_some_and(|r| r > 1))
        });
        assert!(h.state().doc.as_ref().expect("open").optimised.is_none());
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_rough_placement_is_optimised_first() {
        // M18 in the window: the golden relay with L2 and its cage plate in a group on a
        // free slide (20 mm out) and L2's adjuster off-centre; Optimise says it went in two
        // stages, and the free range is ticked off and on in Properties.
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/optobench-io/tests/step");
        let dir = scratch("stages");
        let text = std::fs::read_to_string(fixtures.join("cage-relay.optobench"))
            .expect("read")
            .replace(
                "kind = \"sidecar\"\n",
                &format!("kind = \"sidecar\"\nstep = '{}'\n", fixtures.join("cage-relay.step").to_string_lossy()),
            )
            .replace(
                "body = { product = \"pc-lens\", occurrence = \"pc-lens:2\" }",
                "body = { product = \"pc-lens\", occurrence = \"pc-lens:2\" }\ngroup = \"L2 assembly\"\ndof = [ { name = \"L2_x\", kind = \"slide\", axis = [1, 0, 0], frame = \"scene\", range = [-1, 1], value = 0.3 } ]",
            )
            + "\n[[group]]\nid = \"L2 assembly\"\noccurrences = [\"cage-plate:2\"]\ndof = [ { name = \"L2_rail\", kind = \"slide\", axis = [0, 0, 1], range = \"free\", value = 20 } ]\n\n[[merit]]\nkind = \"focus\"\ndetector = \"image\"\n";
        let path = dir.join("relay.optobench");
        std::fs::write(&path, text).expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "CAD");
        click(&mut h, "Align");
        click(&mut h, "Optimise");
        let said = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| {
                d.messages
                    .iter()
                    .rev()
                    .find(|m| m.text.starts_with("Optimised"))
                    .cloned()
            })
            .unwrap_or_else(|| {
                panic!(
                    "no message: {:?} {:?}",
                    h.state().doc.as_ref().map(|d| d.messages.clone()),
                    h.state().notice
                )
            });
        assert!(
            said.text.starts_with("Optimised in two stages: rough (1)")
                && said.text.contains("then fine (1)"),
            "{}",
            said.text
        );
        // L2's adjuster made free in Properties, then given its range back.
        click(&mut h, "Scene");
        click(&mut h, "L2  ·  lens");
        click(&mut h, "free");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains("name = \"L2_x\"") && text.contains("range = \"free\", value = 0.3"),
            "{text}"
        );
        click(&mut h, "free");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("range = [-10, 10], value = 0.3"), "{text}");
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }

    #[test]
    fn a_mount_moves_with_its_lens_and_the_space_is_found() {
        // M19 in the window, on the golden relay: cage plate 2 (an untagged CAD part) made
        // to move with L2, the group given a free slide along Z, and its space found: down
        // to the other plate (117.5 mm, plus the 0.05 mm they may sink in).
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/optobench-io/tests/step");
        let dir = scratch("move-with");
        let text = std::fs::read_to_string(fixtures.join("cage-relay.optobench"))
            .expect("read")
            .replace(
                "kind = \"sidecar\"\n",
                &format!(
                    "kind = \"sidecar\"\nstep = '{}'\n",
                    fixtures.join("cage-relay.step").to_string_lossy()
                ),
            );
        let path = dir.join("relay.optobench");
        std::fs::write(&path, text).expect("written");
        let mut h = window(Some(path.clone()), &dir);
        settle(&mut h);
        click(&mut h, "Workspace");
        click(&mut h, "CAD");
        let plate = h
            .state()
            .doc
            .as_ref()
            .and_then(|d| d.scene.as_ref())
            .and_then(|s| s.items.iter().position(|i| i.id == "cage-plate:2/Plate"))
            .expect("the plate");
        h.state_mut().selected = Some(plate);
        h.step();
        h.step();
        h.query_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|c| c.value().as_deref() == Some("none"))
            .expect("moves with")
            .click();
        h.step();
        h.step();
        click(&mut h, "L2");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains("group = \"L2 assembly\"")
                && text
                    .contains("[[group]]\nid = \"L2 assembly\"\noccurrences = [\"cage-plate:2\"]"),
            "{text}"
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
        click(&mut h, "L2 assembly  ·  L2, cage-plate:2");
        click(&mut h, "slide Z");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains("name = \"L2_assembly_slide_Z\"") && text.contains("range = \"free\""),
            "{text}"
        );
        click(&mut h, "Find the space");
        for _ in 0..600 {
            h.step();
            settle(&mut h);
            if h.state()
                .doc
                .as_ref()
                .is_some_and(|d| !d.clearances.is_empty())
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.step();
        h.step();
        // Up, the plate stops flush with the rods' ends (M20).
        let shown = "space: -117.55 mm (stopped by cage-plate:1/Plate) to +56.50 mm (at the end of rod:1/Rod)";
        assert!(
            h.query_by_label(shown).is_some(),
            "{:?}",
            h.state().doc.as_ref().map(|d| d.clearances.clone())
        );
        assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    }
}

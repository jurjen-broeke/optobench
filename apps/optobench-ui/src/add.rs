//! What a layout can have added (M21i): categories with their types, what each type asks
//! for before it is placed, and the entry it becomes in the file.
//!
//! A type's answers are text, as typed; [`piece`] reads them, so a wrong one is named and
//! nothing is placed.

use serde_json::{Value, json};

use crate::lens::{Achromat, Shape, Singlet};

/// A category: one button of the ribbon, its types in its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// Lenses.
    Lens,
    /// Filters, beamsplitters and filter cubes.
    Filters,
    /// Light sources.
    Source,
    /// Mirrors.
    Mirror,
    /// Detectors.
    Detector,
    /// Objectives and samples.
    Microscopy,
    /// Irises and tubes.
    Mechanics,
}

impl Category {
    /// Its name on the button.
    pub fn name(self) -> &'static str {
        match self {
            Category::Lens => "Lens",
            Category::Filters => "Filters",
            Category::Source => "Source",
            Category::Mirror => "Mirror",
            Category::Detector => "Detector",
            Category::Microscopy => "Microscopy",
            Category::Mechanics => "Mechanics",
        }
    }

    /// Its icon (`icons`).
    pub fn icon(self) -> &'static str {
        match self {
            Category::Lens => "add-lens",
            Category::Filters => "add-filter",
            Category::Source => "add-source",
            Category::Mirror => "add-mirror",
            Category::Detector => "add-detector",
            Category::Microscopy => "add-objective",
            Category::Mechanics => "add-iris",
        }
    }

    /// Its types, in the menu's order; the first is what the button adds at first.
    pub fn types(self) -> Vec<Type> {
        Type::ALL
            .into_iter()
            .filter(|t| t.category() == self)
            .collect()
    }
}

/// A type of item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    /// A singlet of a shape.
    Singlet(Shape),
    /// A cemented achromatic doublet.
    Doublet,
    /// A perfect thin lens.
    IdealLens,
    /// A lens of the parts library.
    LibraryLens,
    /// A filter passing one band.
    Bandpass,
    /// A filter passing several bands.
    Multiband,
    /// A filter passing longer wavelengths.
    Longpass,
    /// A filter passing shorter wavelengths.
    Shortpass,
    /// A filter stopping a band.
    Notch,
    /// A filter passing every wavelength alike.
    Neutral,
    /// A beamsplitter that divides by wavelength.
    Dichroic,
    /// A beamsplitter that divides every wavelength alike.
    NeutralBeamsplitter,
    /// A filter cube.
    Cube,
    /// A collimated beam.
    Collimated,
    /// A Gaussian beam.
    Gaussian,
    /// A point source.
    Point,
    /// A fibre's end.
    Fiber,
    /// An LED.
    Led,
    /// A point emitting in every direction.
    Isotropic,
    /// A flat mirror.
    FlatMirror,
    /// A mirror that gathers light.
    ConcaveMirror,
    /// A mirror that spreads light.
    ConvexMirror,
    /// A mirror of the parts library.
    LibraryMirror,
    /// A screen.
    Screen,
    /// A detector that counts by an imported response.
    Camera,
    /// A detector that stops nothing.
    Passive,
    /// A detector of returning light.
    Returning,
    /// An ideal objective.
    Objective,
    /// An objective of the parts library.
    LibraryObjective,
    /// A sample.
    Sample,
    /// An iris.
    Iris,
    /// A tube.
    Tube,
}

impl Type {
    /// Every type, by category.
    pub const ALL: [Type; 36] = [
        Type::Singlet(Shape::Biconvex),
        Type::Singlet(Shape::PlanoConvex),
        Type::Singlet(Shape::PlanoConcave),
        Type::Singlet(Shape::Biconcave),
        Type::Singlet(Shape::Meniscus),
        Type::Doublet,
        Type::IdealLens,
        Type::LibraryLens,
        Type::Bandpass,
        Type::Multiband,
        Type::Longpass,
        Type::Shortpass,
        Type::Notch,
        Type::Neutral,
        Type::Dichroic,
        Type::NeutralBeamsplitter,
        Type::Cube,
        Type::Collimated,
        Type::Gaussian,
        Type::Point,
        Type::Fiber,
        Type::Led,
        Type::Isotropic,
        Type::FlatMirror,
        Type::ConcaveMirror,
        Type::ConvexMirror,
        Type::LibraryMirror,
        Type::Screen,
        Type::Camera,
        Type::Passive,
        Type::Returning,
        Type::Objective,
        Type::LibraryObjective,
        Type::Sample,
        Type::Iris,
        Type::Tube,
    ];

    /// The category it is in.
    pub fn category(self) -> Category {
        match self {
            Type::Singlet(_) | Type::Doublet | Type::IdealLens | Type::LibraryLens => {
                Category::Lens
            }
            Type::Bandpass
            | Type::Multiband
            | Type::Longpass
            | Type::Shortpass
            | Type::Notch
            | Type::Neutral
            | Type::Dichroic
            | Type::NeutralBeamsplitter
            | Type::Cube => Category::Filters,
            Type::Collimated
            | Type::Gaussian
            | Type::Point
            | Type::Fiber
            | Type::Led
            | Type::Isotropic => Category::Source,
            Type::FlatMirror | Type::ConcaveMirror | Type::ConvexMirror | Type::LibraryMirror => {
                Category::Mirror
            }
            Type::Screen | Type::Camera | Type::Passive | Type::Returning => Category::Detector,
            Type::Objective | Type::LibraryObjective | Type::Sample => Category::Microscopy,
            Type::Iris | Type::Tube => Category::Mechanics,
        }
    }

    /// Its name in the menu.
    pub fn name(self) -> &'static str {
        match self {
            Type::Singlet(shape) => match shape {
                Shape::Biconvex => "Biconvex",
                Shape::PlanoConvex => "Plano-convex",
                Shape::PlanoConcave => "Plano-concave",
                Shape::Biconcave => "Biconcave",
                Shape::Meniscus => "Meniscus",
            },
            Type::Doublet => "Cemented doublet",
            Type::IdealLens => "Ideal lens",
            Type::LibraryLens => "Lens from the library",
            Type::Bandpass => "Bandpass",
            Type::Multiband => "Multiband",
            Type::Longpass => "Longpass",
            Type::Shortpass => "Shortpass",
            Type::Notch => "Notch",
            Type::Neutral => "Neutral density",
            Type::Dichroic => "Dichroic beamsplitter",
            Type::NeutralBeamsplitter => "Neutral beamsplitter",
            Type::Cube => "Filter cube",
            Type::Collimated => "Collimated beam",
            Type::Gaussian => "Gaussian beam",
            Type::Point => "Point source",
            Type::Fiber => "Fibre",
            Type::Led => "LED",
            Type::Isotropic => "Isotropic emitter",
            Type::FlatMirror => "Flat mirror",
            Type::ConcaveMirror => "Concave mirror",
            Type::ConvexMirror => "Convex mirror",
            Type::LibraryMirror => "Mirror from the library",
            Type::Screen => "Screen",
            Type::Camera => "Camera",
            Type::Passive => "Passive detector",
            Type::Returning => "Returning detector",
            Type::Objective => "Ideal objective",
            Type::LibraryObjective => "Objective from the library",
            Type::Sample => "Sample",
            Type::Iris => "Iris",
            Type::Tube => "Tube",
        }
    }

    /// One line of help.
    pub fn help(self) -> &'static str {
        match self {
            Type::Singlet(Shape::Biconvex) => "both sides convex, equal radii: gathers light",
            Type::Singlet(Shape::PlanoConvex) => "one side convex, the other flat: gathers light",
            Type::Singlet(Shape::PlanoConcave) => "one side concave, the other flat: spreads light",
            Type::Singlet(Shape::Biconcave) => "both sides concave, equal radii: spreads light",
            Type::Singlet(Shape::Meniscus) => "one side convex, the other concave",
            Type::Doublet => "a crown and a flint glass: one focal length for red and blue",
            Type::IdealLens => "a perfect thin lens, without aberrations or thickness",
            Type::LibraryLens => "a lens of your parts library",
            Type::Bandpass => "passes one band of wavelengths",
            Type::Multiband => "passes several bands of wavelengths",
            Type::Longpass => "passes wavelengths longer than its edge",
            Type::Shortpass => "passes wavelengths shorter than its edge",
            Type::Notch => "stops a band and passes the rest",
            Type::Neutral => "passes every wavelength alike",
            Type::Dichroic => "reflects some wavelengths and passes others, at 45°",
            Type::NeutralBeamsplitter => "divides every wavelength alike, at 45°",
            Type::Cube => "an exciter, a beamsplitter and an emitter as one (table layouts)",
            Type::Collimated => "a parallel beam, evenly filled",
            Type::Gaussian => "a laser beam with its waist at the source",
            Type::Point => "a point lighting a cone",
            Type::Fiber => "a fibre's end: its core, within its numerical aperture",
            Type::Led => "a square that emits over the half-sphere (Lambertian)",
            Type::Isotropic => "a point emitting equally in every direction (a fluorophore)",
            Type::FlatMirror => "turns the beam",
            Type::ConcaveMirror => "gathers light: focal length half its radius",
            Type::ConvexMirror => "spreads light: focal length half its radius",
            Type::LibraryMirror => "a mirror of your parts library",
            Type::Screen => "stops the light and measures it",
            Type::Camera => "stops the light and counts it by an imported response",
            Type::Passive => "stops nothing and reads what goes through, each way apart",
            Type::Returning => "stops nothing and weighs the light coming back",
            Type::Objective => {
                "a perfect objective, from its magnification and NA; it can be kept in your library"
            }
            Type::LibraryObjective => "an objective of your parts library",
            Type::Sample => "flat layers, such as water under a cover glass",
            Type::Iris => "a plate with a round hole that clips the beam",
            Type::Tube => "its inner wall clips the beam",
        }
    }

    /// Its icon (`icons`).
    pub fn icon(self) -> &'static str {
        match self {
            Type::Singlet(shape) => match shape {
                Shape::Biconvex => "lens-biconvex",
                Shape::PlanoConvex => "lens-plano-convex",
                Shape::PlanoConcave => "lens-plano-concave",
                Shape::Biconcave => "lens-biconcave",
                Shape::Meniscus => "lens-meniscus",
            },
            Type::Doublet => "lens-doublet",
            Type::IdealLens => "lens",
            Type::LibraryLens | Type::LibraryMirror => "part",
            Type::Bandpass => "filter-bandpass",
            Type::Multiband => "filter-multiband",
            Type::Longpass => "filter-longpass",
            Type::Shortpass => "filter-shortpass",
            Type::Notch => "filter-notch",
            Type::Neutral => "filter-neutral",
            Type::Dichroic | Type::NeutralBeamsplitter => "beamsplitter",
            Type::Cube => "cube",
            Type::Collimated
            | Type::Gaussian
            | Type::Point
            | Type::Fiber
            | Type::Led
            | Type::Isotropic => "source",
            Type::FlatMirror | Type::ConcaveMirror | Type::ConvexMirror => "mirror",
            Type::Screen | Type::Camera | Type::Passive | Type::Returning => "detector",
            Type::Objective | Type::LibraryObjective => "objective",
            Type::Sample => "sample",
            Type::Iris => "iris",
            Type::Tube => "tube",
        }
    }

    /// Whether it exists in a layout of this kind (`planar` or `table`).
    pub fn fits(self, layout: &str) -> bool {
        self != Type::Cube || layout == "table"
    }

    /// For a filter, how its curve is classed; `None` for other types.
    pub fn class(self) -> Option<Class> {
        match self {
            Type::Bandpass => Some(Class::Bandpass),
            Type::Multiband => Some(Class::Multiband),
            Type::Longpass => Some(Class::Longpass),
            Type::Shortpass => Some(Class::Shortpass),
            Type::Notch => Some(Class::Notch),
            Type::Neutral => Some(Class::Neutral),
            Type::Dichroic => Some(Class::Dichroic),
            _ => None,
        }
    }

    /// What it asks for before it is placed; none: it is placed at once. (A filter asks
    /// for a curve instead, and for these when the user takes an ideal one.)
    pub fn questions(self) -> Vec<Question> {
        let number = |key, label, unit, start: &str, help| Question {
            key,
            label,
            unit,
            start: start.to_owned(),
            choices: &[],
            help,
        };
        let diameter = || {
            number(
                "diameter",
                "Diameter",
                "mm",
                "25.4",
                "the lens's full diameter",
            )
        };
        let light = |mut own: Vec<Question>| {
            let mut all = vec![
                number("wavelength", "Wavelength", "nm", "550", "in vacuum"),
                number("power", "Power", "mW", "1", "the whole source's"),
            ];
            all.append(&mut own);
            all
        };
        let ideal = |mut own: Vec<Question>| {
            own.push(number(
                "transmittance",
                "Passes",
                "%",
                "95",
                "inside the band",
            ));
            own.push(number("blocking", "Blocks", "OD", "6", "outside the band"));
            own
        };
        match self {
            Type::Singlet(shape) => {
                let f = if matches!(shape, Shape::PlanoConcave | Shape::Biconcave) {
                    "-50"
                } else {
                    "50"
                };
                let mut out = vec![
                    number(
                        "focal_length",
                        "Focal length",
                        "mm",
                        f,
                        "at the first source's wavelength; negative spreads light",
                    ),
                    diameter(),
                    Question {
                        key: "glass",
                        label: "Glass",
                        unit: "",
                        start: "1.5".into(),
                        choices: &[],
                        help: "an index, or a material's name (fused-silica, an imported glass)",
                    },
                ];
                if !matches!(shape, Shape::Biconvex | Shape::Biconcave) {
                    out.push(Question {
                        key: "facing",
                        label: "Faces the light",
                        unit: "",
                        start: FACING[0].into(),
                        choices: FACING,
                        help: if shape == Shape::Meniscus {
                            "the side light meets first: its convex one, or the other"
                        } else {
                            "the side light meets first: its curved one, or the flat one"
                        },
                    });
                }
                out
            }
            Type::Doublet => vec![
                number("focal_length", "Focal length", "mm", "100", "at the d line"),
                diameter(),
            ],
            Type::IdealLens => vec![
                number(
                    "focal_length",
                    "Focal length",
                    "mm",
                    "50",
                    "negative spreads light",
                ),
                diameter(),
            ],
            Type::Bandpass => ideal(vec![
                number("low", "From", "nm", "500", "the band's shorter edge"),
                number("high", "To", "nm", "540", "the band's longer edge"),
            ]),
            Type::Multiband => ideal(vec![Question {
                key: "bands",
                label: "Bands",
                unit: "nm",
                start: "430-460, 510-540, 590-630".into(),
                choices: &[],
                help: "each from-to, with commas between",
            }]),
            Type::Longpass => ideal(vec![number("edge", "Edge", "nm", "500", "passes above it")]),
            Type::Shortpass => ideal(vec![number("edge", "Edge", "nm", "650", "passes below it")]),
            Type::Notch => ideal(vec![
                number("low", "Stops from", "nm", "525", ""),
                number("high", "to", "nm", "540", ""),
            ]),
            Type::Dichroic => ideal(vec![number(
                "edge",
                "Edge",
                "nm",
                "500",
                "reflects below it, passes above it",
            )]),
            Type::Neutral => vec![number(
                "density",
                "Optical density",
                "OD",
                "1",
                "1 passes 10 %, 2 passes 1 %",
            )],
            Type::NeutralBeamsplitter => vec![number(
                "reflectance",
                "Reflects",
                "%",
                "50",
                "the rest is transmitted",
            )],
            Type::Cube => vec![Question {
                key: "set",
                label: "Filter set",
                unit: "",
                start: String::new(),
                choices: &[],
                help: "an imported set (a vendor's ZIP); without one, an ideal 470/525 nm set",
            }],
            Type::Collimated => light(vec![number("size", "Diameter", "mm", "4", "the beam's")]),
            Type::Gaussian => light(vec![number(
                "size",
                "Waist diameter",
                "mm",
                "1",
                "1/e² of the irradiance, at the source",
            )]),
            Type::Point => light(vec![number("angle", "Half angle", "°", "5", "of the cone")]),
            Type::Fiber => light(vec![
                number("size", "Core diameter", "mm", "0.05", ""),
                number("na", "Numerical aperture", "", "0.22", "below 1"),
            ]),
            Type::Led => light(vec![number("size", "Side", "mm", "1", "of the square")]),
            Type::Isotropic => light(vec![number(
                "angle",
                "Traced half angle",
                "°",
                "30",
                "rays only within it; the power is the total over every direction",
            )]),
            Type::ConcaveMirror | Type::ConvexMirror => vec![
                number("radius", "Radius", "mm", "200", "of curvature"),
                diameter(),
            ],
            Type::Objective => vec![
                number(
                    "magnification",
                    "Magnification",
                    "×",
                    "20",
                    "as written on it, for its maker's tube lens",
                ),
                number("na", "Numerical aperture", "", "0.8", "as written on it"),
                number(
                    "working_distance",
                    "Working distance",
                    "mm",
                    "2",
                    "from its front to the cover glass, or to the focus without one",
                ),
                Question {
                    key: "immersion",
                    label: "Immersion",
                    unit: "",
                    start: "air".into(),
                    choices: &["air", "water", "oil"],
                    help: "the medium at its front; oil as ISO 8036 type F",
                },
                Question {
                    key: "tube_lens",
                    label: "Tube lens",
                    unit: "mm",
                    start: "200".into(),
                    choices: &["200", "180", "165"],
                    help: "its maker's tube lens: 200 Nikon, Leica, Thorlabs; 180 Olympus (Evident); 165 Zeiss. The focal length is this over the magnification",
                },
                Question {
                    key: "parfocal_distance",
                    label: "Parfocal distance",
                    unit: "mm",
                    start: "45".into(),
                    choices: &["45", "60", "75"],
                    help: "from its shoulder to the focus: 45 Olympus, Zeiss, Leica; 60 Nikon CFI60; 75 Nikon CFI75",
                },
                Question {
                    key: "store",
                    label: "Keep in my library",
                    unit: "",
                    start: "no".into(),
                    choices: &["no", "yes"],
                    help: "also store it in your parts library, to place again from Objective from the library",
                },
                Question {
                    key: "library_name",
                    label: "Library name",
                    unit: "",
                    start: String::new(),
                    choices: &[],
                    help: "empty: from its magnification, NA and immersion, such as 25x-1.10-water",
                },
                Question {
                    key: "maker",
                    label: "Maker",
                    unit: "",
                    start: "own".into(),
                    choices: &[],
                    help: "the folder it is kept in, such as nikon",
                },
            ],
            Type::FlatMirror
            | Type::LibraryLens
            | Type::LibraryMirror
            | Type::Screen
            | Type::Camera
            | Type::Passive
            | Type::Returning
            | Type::LibraryObjective
            | Type::Sample
            | Type::Iris
            | Type::Tube => Vec::new(),
        }
    }
}

const FACING: &[&str] = &["curved side", "other side"];

/// How a filter's curve is classed, for a type's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// One band.
    Bandpass,
    /// Several bands.
    Multiband,
    /// Longpass.
    Longpass,
    /// Shortpass.
    Shortpass,
    /// Notch.
    Notch,
    /// Neutral.
    Neutral,
    /// For 30° or more, whatever its bands.
    Dichroic,
    /// Not one of these over the range it was measured.
    Unclear,
}

impl Class {
    /// From `curve-properties`' class, its number of bands and the angle the curve is for.
    pub fn of(class: &str, bands: usize, angle: Option<f64>) -> Class {
        if angle.is_some_and(|a| a >= 30.0) {
            return Class::Dichroic;
        }
        match class {
            "bandpass" if bands > 1 => Class::Multiband,
            "bandpass" => Class::Bandpass,
            "longpass" => Class::Longpass,
            "shortpass" => Class::Shortpass,
            "notch" => Class::Notch,
            "neutral" => Class::Neutral,
            _ => Class::Unclear,
        }
    }
}

/// Something asked for before an item is placed.
#[derive(Debug, Clone)]
pub struct Question {
    /// Its key among the answers.
    pub key: &'static str,
    /// Its label.
    pub label: &'static str,
    /// The unit shown after it.
    pub unit: &'static str,
    /// What it starts as.
    pub start: String,
    /// The answers to choose from; none: typed.
    pub choices: &'static [&'static str],
    /// Help.
    pub help: &'static str,
}

/// The answers, by question key.
pub type Answers = std::collections::BTreeMap<String, String>;

/// A type's answers as they start.
pub fn starting(kind: Type) -> Answers {
    kind.questions()
        .into_iter()
        .map(|q| (q.key.to_owned(), q.start))
        .collect()
}

/// What fills an item besides its answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Filling {
    /// Nothing: the answers are all.
    Answers,
    /// A library part, by key.
    Part(String),
    /// An imported curve, by name.
    Curve(String),
    /// A cube's keys (`cube-set`'s `cube`).
    Cube(Value),
}

/// Keys of an entry, in order.
type Keys = Vec<(&'static str, Value)>;

/// An item ready to be placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// What it is, for the marker in the view.
    pub what: String,
    /// The table it goes in.
    pub table: &'static str,
    /// What its id starts with.
    pub prefix: &'static str,
    /// Its axis on a table (a mirror's normal).
    pub axis: [i64; 3],
    /// Its keys besides its id and place, for a planar layout and for a table.
    pub planar: Keys,
    /// As `planar`, for a table layout.
    pub bench: Keys,
    /// Whether it takes its place as a tube does (`from`, `to`).
    pub run: bool,
}

/// Where a lens's glass index comes from: a material's name to its index at the first
/// source's wavelength.
pub type Index<'a> = dyn Fn(&str) -> Option<f64> + 'a;

/// Immersion oil as a model glass: ISO 8036 type F gives ne = 1.518 and νe = 41; nd is
/// taken 0.003 below ne (M22a).
pub const OIL: (f64, f64) = (1.515, 41.0);

/// An immersion as a design writes it: none for air, `water` by name, oil as a model glass.
pub fn immersion_value(immersion: &str) -> Option<Value> {
    match immersion {
        "water" => Some(json!("water")),
        "oil" => Some(json!({ "nd": OIL.0, "vd": OIL.1 })),
        _ => None,
    }
}

/// A number without a trailing `.0`.
fn tidy_number(x: f64) -> String {
    let text = format!("{x}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}

fn round(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}

/// Twelve digits, without the noise a change of unit adds.
fn digits(x: f64) -> f64 {
    format!("{x:.11e}").parse().unwrap_or(x)
}

fn radius(r: f64) -> Value {
    if r.is_finite() {
        json!(round(r))
    } else {
        json!("inf")
    }
}

/// The singlet of a shape with focal length `f`, thick enough for `diameter`: 4 mm in the
/// middle, more where the edge of a convex one, or less of a hollow of a concave one, asks.
fn singlet(shape: Shape, f: f64, diameter: f64, n: f64, turned: bool) -> Result<Singlet, String> {
    let mut thickness = 4.0;
    for _ in 0..200 {
        // A gathering meniscus starts gently bent (its convex side three quarters of the way
        // to a plano-convex lens's), so that it is as wide as it can be.
        let (r1, r2) = if shape == Shape::Meniscus && f > 0.0 {
            let r = 0.75 * (n - 1.0) * f;
            (r, 2.0 * r)
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        let start = Singlet {
            r1,
            r2,
            t: thickness,
            n,
        };
        if let Some(lens) = start.design(shape, f, turned) {
            if lens.max_diameter() >= diameter && lens.edge(diameter).is_some_and(|e| e >= 1.0) {
                return Ok(lens);
            }
        }
        thickness += 0.5;
        if thickness > diameter {
            break;
        }
    }
    Err(format!(
        "no {} of focal length {f} mm is {diameter} mm wide in a glass of index {n}: make it longer or smaller",
        shape.name()
    ))
}

/// The piece a type and its answers make, or what is wrong with them.
pub fn piece(
    kind: Type,
    answers: &Answers,
    filling: &Filling,
    index: &Index,
) -> Result<Piece, String> {
    let questions = kind.questions();
    let label = |key: &str| {
        questions
            .iter()
            .find(|q| q.key == key)
            .map_or(key.to_owned(), |q| q.label.to_owned())
    };
    let text = |key: &str| answers.get(key).map_or("", |t| t.trim());
    let number = |key: &str| -> Result<f64, String> {
        text(key)
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{}: a number is needed", label(key)))
    };
    let positive = |key: &str| -> Result<f64, String> {
        number(key).and_then(|x| {
            if x > 0.0 {
                Ok(x)
            } else {
                Err(format!("{} must be above 0", label(key)))
            }
        })
    };
    let within = |key: &str, low: f64, high: f64| -> Result<f64, String> {
        number(key).and_then(|x| {
            if (low..=high).contains(&x) {
                Ok(x)
            } else {
                Err(format!("{}: from {low} to {high}", label(key)))
            }
        })
    };
    let like = |what: String, table, prefix, axis, keys: Keys| Piece {
        what,
        table,
        prefix,
        axis,
        planar: keys.clone(),
        bench: keys,
        run: false,
    };
    let along = [1, 0, 0];
    let name = kind.name().to_owned();

    // A filter or dichroic's response: the curve or part chosen, else the ideal one typed.
    let response = |splits: bool| -> Result<(String, Keys), String> {
        let kind_key = (
            "kind",
            json!(if splits { "beamsplitter" } else { "filter" }),
        );
        Ok(match filling {
            Filling::Curve(curve) => (curve.clone(), vec![kind_key, ("curve", json!(curve))]),
            Filling::Part(part) => (part.clone(), vec![kind_key, ("library", json!(part))]),
            Filling::Answers | Filling::Cube(_) => {
                let um = |nm: f64| round(nm / 1e3);
                let band = || -> Result<(f64, f64), String> {
                    let (low, high) = (positive("low")?, positive("high")?);
                    if high > low {
                        Ok((low, high))
                    } else {
                        Err("the band's first edge must be the shorter one".into())
                    }
                };
                let pass = match kind {
                    Type::Bandpass => {
                        let (low, high) = band()?;
                        json!([[um(low), um(high)]])
                    }
                    Type::Notch => {
                        let (low, high) = band()?;
                        json!([[0.0, um(low)], [um(high), "inf"]])
                    }
                    Type::Longpass | Type::Dichroic => json!([[um(positive("edge")?), "inf"]]),
                    Type::Shortpass => json!([[0.0, um(positive("edge")?)]]),
                    _ => {
                        let mut bands: Vec<(f64, f64)> = Vec::new();
                        for part in text("bands").split(',') {
                            let pair = part
                                .split_once('-')
                                .and_then(|(a, b)| {
                                    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
                                })
                                .filter(|(a, b): &(f64, f64)| *a > 0.0 && b > a && b.is_finite())
                                .ok_or_else(|| {
                                    format!("Bands: `{}` is not from-to in nm", part.trim())
                                })?;
                            if bands.last().is_some_and(|last| last.1 >= pair.0) {
                                return Err("Bands: in order and apart".into());
                            }
                            bands.push(pair);
                        }
                        json!(
                            bands
                                .iter()
                                .map(|(a, b)| json!([um(*a), um(*b)]))
                                .collect::<Vec<_>>()
                        )
                    }
                };
                let passes = within("transmittance", 0.01, 100.0)?;
                let blocks = within("blocking", 0.0, 20.0)?;
                (
                    format!("ideal {}", kind.name().to_lowercase()),
                    vec![
                        kind_key,
                        (
                            "coating",
                            json!({
                                "pass_um": pass,
                                "transmittance": round(passes / 100.0),
                                "blocking_od": blocks,
                            }),
                        ),
                    ],
                )
            }
        })
    };
    // At 45°: on a table its normal between the two ways, in a planar layout the axis goes
    // on straight and the reflected light leaves to the left.
    let splitter = |what: String, keys: Keys| {
        let mut piece = like(what, "element", "BS", [1, -1, 0], keys);
        piece.planar.push(("reflects", json!(90.0)));
        piece
    };
    let source = |keys: Keys| -> Result<Piece, String> {
        let mut all = vec![
            ("wavelength_um", json!(round(positive("wavelength")? / 1e3))),
            ("power_w", json!(digits(positive("power")? / 1e3))),
        ];
        all.splice(0..0, keys.first().cloned());
        all.extend(keys.into_iter().skip(1));
        Ok(like(name.clone(), "source", "S", along, all))
    };
    let mirror = |keys: Keys, curved: bool| {
        // A curved one sends the light back, a flat one to the left.
        let axis = if curved { [-1, 0, 0] } else { [-1, 1, 0] };
        let mut piece = like(name.clone(), "element", "M", axis, keys);
        piece
            .planar
            .push(("fold", json!(if curved { 180.0 } else { 90.0 })));
        piece
    };

    match kind {
        Type::Singlet(shape) => {
            let f = number("focal_length")?;
            if f == 0.0 {
                return Err("Focal length must not be 0".into());
            }
            let f = match shape {
                Shape::Biconvex | Shape::PlanoConvex if f < 0.0 => {
                    return Err(format!(
                        "a {} gathers light: its focal length is positive",
                        shape.name()
                    ));
                }
                Shape::Biconcave | Shape::PlanoConcave if f > 0.0 => {
                    return Err(format!(
                        "a {} spreads light: its focal length is negative",
                        shape.name()
                    ));
                }
                _ => f,
            };
            let diameter = positive("diameter")?;
            let glass = text("glass");
            let (material, n) = match glass.replace(',', ".").parse::<f64>() {
                Ok(n) => (json!(n), n),
                Err(_) => (
                    json!(glass),
                    index(glass).ok_or_else(|| {
                        format!("Glass: no material `{glass}` at the source's wavelength")
                    })?,
                ),
            };
            if !(n > 1.0 && n < 5.0) {
                return Err("Glass: its index must be above 1".into());
            }
            let turned = text("facing") == FACING[1];
            let lens = singlet(shape, f, diameter, n, turned)?;
            Ok(like(
                name.clone(),
                "element",
                "L",
                along,
                vec![
                    ("kind", json!("lens")),
                    (
                        "surfaces",
                        json!([{ "radius": radius(lens.r1) }, { "radius": radius(lens.r2) }]),
                    ),
                    ("thickness", json!([lens.t])),
                    ("material", json!([material])),
                    ("diameter", json!(diameter)),
                    ("clear_aperture", json!(round(0.9 * diameter))),
                ],
            ))
        }
        Type::Doublet => {
            let f = positive("focal_length")?;
            let diameter = positive("diameter")?;
            let [crown, flint] = [crate::editors::DEFAULT_CROWN, crate::editors::DEFAULT_FLINT];
            let half = diameter / 2.0;
            // Thick enough for its rim: the crown's two sags and 1 mm, the flint's hollow.
            let mut thickness = [6.0, 2.5];
            let mut found = None;
            for _ in 0..100 {
                let Some(d) = Achromat::design(f, crown, flint, thickness) else {
                    break;
                };
                let sag = |r: f64| {
                    if r.is_finite() {
                        let inside = r * r - half * half;
                        (inside > 0.0).then(|| r - r.signum() * inside.sqrt())
                    } else {
                        Some(0.0)
                    }
                };
                let Some((s1, s2, s3)) = sag(d.radii[0])
                    .zip(sag(d.radii[1]))
                    .zip(sag(d.radii[2]))
                    .map(|((a, b), c)| (a, b, c))
                else {
                    break;
                };
                let edges = [thickness[0] + s2 - s1, thickness[1] + s3 - s2];
                if edges.iter().all(|e| *e >= 1.0) {
                    found = Some(d);
                    break;
                }
                for k in 0..2 {
                    if edges[k] < 1.0 {
                        thickness[k] += 0.5;
                    }
                }
            }
            let d = found.ok_or_else(|| {
                format!("no doublet of focal length {f} mm is {diameter} mm wide: make it longer or smaller")
            })?;
            Ok(like(
                name.clone(),
                "element",
                "L",
                along,
                vec![
                    ("kind", json!("lens")),
                    (
                        "surfaces",
                        json!(d.radii.map(|r| json!({ "radius": radius(r) }))),
                    ),
                    ("thickness", json!(d.thickness)),
                    (
                        "material",
                        json!([crown, flint].map(|g| json!({ "nd": g.0, "vd": g.1 }))),
                    ),
                    ("diameter", json!(diameter)),
                    ("clear_aperture", json!(round(0.9 * diameter))),
                ],
            ))
        }
        Type::IdealLens => {
            let f = number("focal_length")?;
            if f == 0.0 {
                return Err("Focal length must not be 0".into());
            }
            Ok(like(
                name.clone(),
                "element",
                "L",
                along,
                vec![
                    ("kind", json!("ideal_lens")),
                    ("focal_length", json!(f)),
                    ("diameter", json!(positive("diameter")?)),
                ],
            ))
        }
        Type::LibraryLens | Type::LibraryMirror => {
            let Filling::Part(part) = filling else {
                return Err("choose a part".into());
            };
            let keys = vec![("library", json!(part))];
            let mut made = if kind == Type::LibraryLens {
                like(part.clone(), "element", "L", along, keys)
            } else {
                mirror(keys, false)
            };
            made.what = part.clone();
            Ok(made)
        }
        Type::Bandpass | Type::Multiband | Type::Longpass | Type::Shortpass | Type::Notch => {
            let (what, keys) = response(false)?;
            Ok(like(what, "element", "F", along, keys))
        }
        Type::Dichroic => {
            let (what, keys) = response(true)?;
            Ok(splitter(what, keys))
        }
        Type::Neutral => {
            let (what, keys) = match filling {
                Filling::Answers | Filling::Cube(_) => {
                    let density = within("density", 0.0, 20.0)?;
                    // A filter of a constant density absorbs what it does not pass.
                    (
                        format!("OD {density}"),
                        vec![
                            ("kind", json!("filter")),
                            (
                                "coating",
                                json!({ "reflectance": 0.0, "transmittance": 10f64.powf(-density) }),
                            ),
                        ],
                    )
                }
                _ => response(false)?,
            };
            Ok(like(what, "element", "F", along, keys))
        }
        Type::NeutralBeamsplitter => {
            let r = within("reflectance", 0.0, 100.0)?;
            Ok(splitter(
                format!("{r} % beamsplitter"),
                vec![
                    ("kind", json!("beamsplitter")),
                    ("reflectance", json!(round(r / 100.0))),
                ],
            ))
        }
        Type::Cube => {
            let optics = match filling {
                Filling::Cube(value) => value.clone(),
                // An ideal set: 450–490 nm in, 500 nm the edge, 510–540 nm out.
                _ => json!({
                    "exciter": { "coating": { "pass_um": [[0.45, 0.49]], "transmittance": 0.95 } },
                    "beamsplitter": { "coating": { "pass_um": [[0.5, "inf"]], "transmittance": 0.95 } },
                    "emitter": { "coating": { "pass_um": [[0.51, 0.54]], "transmittance": 0.95 } },
                }),
            };
            let mut keys = vec![("excitation_port", json!([-1, 0, 0]))];
            for key in ["exciter", "beamsplitter", "emitter"] {
                if !optics[key].is_null() {
                    keys.push((key, optics[key].clone()));
                }
            }
            Ok(like(name.clone(), "cube", "C", [0, 0, 1], keys))
        }
        Type::Collimated => source(vec![
            ("kind", json!("collimated")),
            ("diameter", json!(positive("size")?)),
        ]),
        Type::Gaussian => source(vec![
            ("kind", json!("gaussian")),
            ("waist_diameter", json!(positive("size")?)),
        ]),
        Type::Point => source(vec![
            ("kind", json!("point")),
            ("half_angle_deg", json!(within("angle", 0.001, 89.0)?)),
        ]),
        Type::Fiber => source(vec![
            ("kind", json!("fiber")),
            ("core_diameter", json!(positive("size")?)),
            ("na", json!(within("na", 0.001, 0.999)?)),
        ]),
        Type::Led => source(vec![
            ("kind", json!("led")),
            ("size", json!(positive("size")?)),
        ]),
        Type::Isotropic => source(vec![
            ("kind", json!("isotropic")),
            ("half_angle_deg", json!(within("angle", 0.001, 180.0)?)),
        ]),
        Type::FlatMirror => Ok(mirror(
            vec![
                ("kind", json!("mirror")),
                ("diameter", json!(25.4)),
                ("clear_aperture", json!(22.9)),
            ],
            false,
        )),
        Type::ConcaveMirror | Type::ConvexMirror => {
            let r = positive("radius")?;
            let diameter = positive("diameter")?;
            if diameter > 1.9 * r {
                return Err(format!(
                    "a mirror of radius {r} mm is not {diameter} mm wide"
                ));
            }
            // Its normal faces the light; the centre of a concave one lies along it.
            let signed = if kind == Type::ConcaveMirror { r } else { -r };
            Ok(mirror(
                vec![
                    ("kind", json!("mirror")),
                    ("radius", json!(signed)),
                    ("diameter", json!(diameter)),
                    ("clear_aperture", json!(round(0.9 * diameter))),
                ],
                true,
            ))
        }
        Type::Screen | Type::Camera | Type::Passive | Type::Returning => {
            let mut keys = vec![("size", json!([20, 20])), ("pixels", json!([64, 64]))];
            if kind == Type::Camera {
                let Filling::Curve(response) = filling else {
                    return Err("choose a response".into());
                };
                keys.push(("quantum_efficiency", json!({ "curve": response })));
            }
            if kind == Type::Passive {
                keys.push(("passive", json!(true)));
            }
            if kind == Type::Returning {
                keys.push(("returning", json!(true)));
            }
            Ok(like(name.clone(), "detector", "D", along, keys))
        }
        Type::Objective => {
            let magnification = positive("magnification")?;
            let immersion = text("immersion");
            let limit = match immersion {
                "water" => 1.33,
                "oil" => 1.49,
                _ => 0.99,
            };
            let na = within("na", 0.01, limit)?;
            let working_distance = positive("working_distance")?;
            let parfocal = positive("parfocal_distance")?;
            if parfocal <= working_distance {
                return Err(format!(
                    "{} must be longer than the working distance",
                    label("parfocal_distance")
                ));
            }
            let mut keys = vec![
                ("kind", json!("objective")),
                ("magnification", json!(magnification)),
                ("na", json!(na)),
                ("tube_lens", json!(positive("tube_lens")?)),
                ("working_distance", json!(working_distance)),
                ("parfocal_distance", json!(parfocal)),
            ];
            if let Some(medium) = immersion_value(immersion) {
                keys.push(("immersion", medium));
            }
            let what = format!("{}× {na} {immersion} objective", tidy_number(magnification));
            Ok(like(what, "element", "OBJ", along, keys))
        }
        Type::LibraryObjective => {
            let Filling::Part(part) = filling else {
                return Err("choose an objective".into());
            };
            let keys = vec![("kind", json!("objective")), ("library", json!(part))];
            Ok(like(part.clone(), "element", "OBJ", along, keys))
        }
        Type::Sample => Ok(like(
            name.clone(),
            "element",
            "SA",
            along,
            vec![
                ("kind", json!("sample")),
                (
                    "layers",
                    json!([
                        { "thickness": 0.17, "material": 1.5255 },
                        { "thickness": 1.0, "material": "water" },
                    ]),
                ),
            ],
        )),
        Type::Iris => Ok(like(
            name.clone(),
            "proxy",
            "I",
            along,
            vec![
                ("kind", json!("plate")),
                ("hole_diameter", json!(5.0)),
                ("size", json!(30.0)),
            ],
        )),
        Type::Tube => {
            let mut piece = like(
                name.clone(),
                "proxy",
                "T",
                along,
                vec![("kind", json!("tube")), ("inner_diameter", json!(25.4))],
            );
            piece.bench.push(("length", json!(50.0)));
            piece.run = true;
            Ok(piece)
        }
    }
}

/// The `add` operation for a piece: on a planar layout 50 mm after the last item, on a
/// table on `hole` (column, row), or two holes after the last item along x, at the first
/// source's height. `None` where the design is no layout.
pub fn operation(design: &Value, piece: &Piece, hole: Option<(i64, i64)>) -> Option<Value> {
    let planar = match design["layout"].as_str()? {
        "planar" => true,
        "table" => false,
        _ => return None,
    };
    let all = || {
        ["element", "source", "detector", "cube"]
            .iter()
            .filter_map(|t| design[*t].as_array())
            .flatten()
    };
    let mut entry = vec![json!(["id", crate::editors::next_id(design, piece.prefix)])];
    let mut push = |key: &str, value: Value| entry.push(json!([key, value]));
    if planar {
        if piece.table == "cube" {
            return None;
        }
        let furthest = all()
            .filter_map(|e| e["at"].as_f64())
            .fold(f64::NEG_INFINITY, f64::max);
        let at = if furthest.is_finite() {
            furthest + 50.0
        } else {
            0.0
        };
        for (key, value) in &piece.planar {
            push(key, value.clone());
        }
        if piece.run {
            push("from", json!(at));
            push("to", json!(at + 50.0));
        } else {
            push("at", json!(at));
        }
    } else {
        let furthest = all()
            .filter_map(|e| e["hole"][0].as_f64())
            .fold(None, |m, x| Some(m.map_or(x, |m: f64| m.max(x))));
        let hole = hole.unwrap_or((furthest.map_or(0, |x| x.floor() as i64 + 2), 0));
        for (key, value) in &piece.bench {
            push(key, value.clone());
        }
        push("hole", json!([hole.0, hole.1]));
        push("height", json!(crate::editors::new_height(design)));
        push("axis", json!(piece.axis));
    }
    Some(json!({ "op": "add", "table": piece.table, "entry": entry }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<f64> {
        None
    }

    /// A layout with a source, and everything after it.
    fn start(layout: &str) -> (String, Value) {
        let (head, place, at) = if layout == "table" {
            (
                "[table]\npitch = 25.0\n",
                "hole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n",
                json!({ "id": "S1", "hole": [0, 0], "height": 75.0, "wavelength_um": 0.55 }),
            )
        } else {
            (
                "",
                "at = 0.0\n",
                json!({ "id": "S1", "at": 0.0, "wavelength_um": 0.55 }),
            )
        };
        (
            format!(
                "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"{layout}\"\n{head}[[source]]\nid = \"S1\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\ndiameter = 2.0\n{place}"
            ),
            json!({ "layout": layout, "source": [at] }),
        )
    }

    fn scene(text: &str) -> optobench_scene::Scene {
        optobench_io::scene_file::parse(text, &|name| optobench_io::store::material(None, name))
            .unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    #[test]
    fn every_type_adds_an_item_that_reads_and_traces() {
        let mut tried = 0;
        for layout in ["planar", "table"] {
            let (text, design) = start(layout);
            for kind in Type::ALL {
                if matches!(
                    kind,
                    Type::LibraryLens | Type::LibraryMirror | Type::LibraryObjective | Type::Camera
                ) {
                    // A part or response must be chosen; placed as any other then.
                    assert!(piece(kind, &starting(kind), &Filling::Answers, &none).is_err());
                    continue;
                }
                let made = piece(kind, &starting(kind), &Filling::Answers, &none)
                    .unwrap_or_else(|e| panic!("{}: {e}", kind.name()));
                let Some(op) = operation(&design, &made, None) else {
                    assert!(kind == Type::Cube && layout == "planar");
                    assert!(!kind.fits(layout));
                    continue;
                };
                assert!(kind.fits(layout));
                let edited = optobench_io::edit::edit(&text, &[op]).expect("edited");
                let scene = scene(&edited);
                let traced = scene
                    .trace()
                    .unwrap_or_else(|e| panic!("{}: {e}", kind.name()));
                let ledger = traced.ledger;
                assert!(
                    ledger.imbalance().abs() <= 1e-9 * ledger.launched,
                    "{}: {ledger:?}",
                    kind.name()
                );
                tried += 1;
            }
        }
        // Every type but the four that need a choice, and a cube in a planar layout.
        assert_eq!(tried, 2 * (Type::ALL.len() - 4) - 1);
    }

    #[test]
    fn every_type_is_in_one_menu_with_a_drawn_icon() {
        let mut seen = 0;
        for kind in Type::ALL {
            assert!(kind.category().types().contains(&kind));
            assert!(crate::icons::ALL.contains(&kind.icon()), "{}", kind.icon());
            assert!(!kind.help().is_empty() && !kind.name().is_empty());
            assert_eq!(
                Type::ALL.iter().filter(|k| k.name() == kind.name()).count(),
                1
            );
            seen += 1;
        }
        assert_eq!(seen, Type::ALL.len());
    }

    #[test]
    fn lenses_have_the_focal_length_asked_for() {
        // The paraxial trace of what is written, at the wavelength its glass is known at.
        let focal = |kind: Type, change: &[(&str, &str)]| -> (f64, optobench_scene::ElementKind) {
            let mut answers = starting(kind);
            for (key, value) in change {
                answers.insert((*key).into(), (*value).into());
            }
            let silica = optobench_io::store::material(None, "fused-silica").expect("bundled");
            let index = |name: &str| {
                (name == "fused-silica")
                    .then(|| silica.material().refractive_index(0.55).ok())
                    .flatten()
            };
            let made = piece(kind, &answers, &Filling::Answers, &index)
                .unwrap_or_else(|e| panic!("{}: {e}", kind.name()));
            let (text, design) = start("table");
            let op = operation(&design, &made, None).expect("placed");
            let scene = scene(&optobench_io::edit::edit(&text, &[op]).expect("edited"));
            let lens = scene.elements[0].kind.clone();
            let wavelength = if kind == Type::Doublet {
                optobench_materials::LINE_D
            } else {
                0.55
            };
            let f = optobench_scene::lens_cardinal_points(&lens, &1.0.into(), wavelength)
                .expect("a lens")
                .effective_focal_length;
            (f, lens)
        };
        for shape in Shape::ALL {
            let sign = if matches!(shape, Shape::PlanoConcave | Shape::Biconcave) {
                -1.0
            } else {
                1.0
            };
            for f in [30.0, 75.0, 400.0] {
                for glass in ["1.7", "fused-silica"] {
                    for facing in FACING {
                        let asked = sign * f;
                        let (found, _) = focal(
                            Type::Singlet(shape),
                            &[
                                ("focal_length", &asked.to_string()),
                                ("diameter", "12.7"),
                                ("glass", glass),
                                ("facing", facing),
                            ],
                        );
                        assert!(
                            (found - asked).abs() <= 1e-6 * f,
                            "{} {asked} {glass} {facing}: {found}",
                            shape.name()
                        );
                    }
                }
            }
        }
        for f in [60.0, 100.0, 300.0] {
            let (found, _) = focal(Type::Doublet, &[("focal_length", &f.to_string())]);
            assert!((found - f).abs() <= 1e-6 * f, "doublet {f}: {found}");
        }
        // The side that faces the light is the one asked for.
        let first = |facing: &str| {
            let (_, lens) = focal(Type::Singlet(Shape::PlanoConvex), &[("facing", facing)]);
            let optobench_scene::ElementKind::Lens { surfaces, .. } = lens else {
                panic!("a lens");
            };
            surfaces[0].radius
        };
        assert!(first(FACING[0]).is_finite() && first(FACING[1]).is_infinite());
    }

    #[test]
    fn a_curved_mirror_gathers_or_spreads() {
        // On a table it sends the light straight back; a concave one of radius R gathers it
        // R/2 away (E. Hecht, Optics, ch. 5), so a detector R/4 back sees half the beam's
        // width, a convex one's one and a half times.
        for (kind, width) in [(Type::ConcaveMirror, 0.5), (Type::ConvexMirror, 1.5)] {
            let made = piece(kind, &starting(kind), &Filling::Answers, &none).expect("made");
            let (text, design) = start("table");
            let op = operation(&design, &made, Some((10, 0))).expect("placed");
            let text = optobench_io::edit::edit(&text, &[op]).expect("edited")
                + "\n[[detector]]\nid = \"D\"\nhole = [8, 0]\nheight = 75.0\naxis = [-1, 0, 0]\nsize = [10, 10]\npixels = [4, 4]\nreturning = true\n";
            // The returning detector counts what crosses it against its axis.
            let text = text.replace("axis = [-1, 0, 0]\nsize", "axis = [1, 0, 0]\nsize");
            let traced = scene(&text).trace().expect("traced");
            // A filled disc of diameter d has an RMS radius d / √8 (the 6 rings' to 1 %).
            let expected = width * 2.0 / 8f64.sqrt();
            let rms = traced.detectors[0].rms_radius;
            assert!(
                (rms - expected).abs() < 0.02 * expected,
                "{}: {rms}",
                kind.name()
            );
        }
    }

    #[test]
    fn wrong_answers_are_named() {
        let with = |kind: Type, key: &str, value: &str| {
            let mut answers = starting(kind);
            answers.insert(key.into(), value.into());
            piece(kind, &answers, &Filling::Answers, &none).expect_err("refused")
        };
        for (kind, key, value, why) in [
            (
                Type::Singlet(Shape::Biconvex),
                "focal_length",
                "x",
                "Focal length",
            ),
            (
                Type::Singlet(Shape::Biconvex),
                "focal_length",
                "-50",
                "positive",
            ),
            (
                Type::Singlet(Shape::Biconcave),
                "focal_length",
                "50",
                "negative",
            ),
            (Type::Singlet(Shape::Biconvex), "focal_length", "5", "wide"),
            (
                Type::Singlet(Shape::Biconvex),
                "glass",
                "no-such-glass",
                "no-such-glass",
            ),
            (Type::Singlet(Shape::Biconvex), "glass", "0.9", "index"),
            (Type::Doublet, "focal_length", "8", "wide"),
            (Type::Bandpass, "high", "400", "shorter"),
            (Type::Multiband, "bands", "430-460, 450-500", "apart"),
            (Type::Multiband, "bands", "430", "from-to"),
            (Type::Longpass, "transmittance", "120", "Passes"),
            (Type::NeutralBeamsplitter, "reflectance", "120", "Reflects"),
            (Type::Collimated, "power", "0", "Power"),
            (Type::Fiber, "na", "1.2", "Numerical aperture"),
        ] {
            let said = with(kind, key, value);
            assert!(said.contains(why), "{}: {said}", kind.name());
        }
        // A comma is a decimal point too.
        let mut answers = starting(Type::IdealLens);
        answers.insert("focal_length".into(), "12,5".into());
        let made = piece(Type::IdealLens, &answers, &Filling::Answers, &none).expect("made");
        assert!(made.bench.contains(&("focal_length", json!(12.5))));
    }

    #[test]
    fn sources_turned_into_another_kind_still_trace() {
        let target = json!({ "table": "source", "id": "S1" });
        let kinds: Vec<Type> = Category::Source.types();
        for from in &kinds {
            let made = piece(*from, &starting(*from), &Filling::Answers, &none).expect("made");
            let mut entry = json!({ "id": "S1" });
            for (key, value) in &made.bench {
                entry[*key] = value.clone();
            }
            let empty = "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n";
            let op = operation(&json!({ "layout": "table" }), &made, None).expect("placed");
            let text = optobench_io::edit::edit(empty, &[op]).expect("edited");
            for to in &kinds {
                let other = piece(*to, &starting(*to), &Filling::Answers, &none).expect("made");
                let kind = other.bench[0].1.as_str().expect("a kind").to_owned();
                let ops = crate::editors::source_kind(&target, &entry, &kind);
                let edited = optobench_io::edit::edit(&text, &ops).expect("edited");
                assert!(scene(&edited).trace().is_ok(), "{} to {kind}", from.name());
            }
        }
    }
}

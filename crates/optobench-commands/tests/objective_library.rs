//! M22a: objectives by magnification and NA, their barrel drawn, and kept in the parts
//! library. Reference values by hand: f = tube lens / magnification, the back aperture
//! 2 f · NA, the pupil at the shoulder at parfocal − working distance − cover glass, and
//! the barrel's sizes by the rules in `optobench_scene::barrel`. The maker's drawing of a
//! 25×/1.10 W objective (Nikon CFI75 Apo LWD, the user's corpus, 2026-12-03) gives the
//! numbers used: tube lens 200 mm, working distance 2.043 mm, parfocal distance 75 mm.

use std::path::{Path, PathBuf};

use optobench_commands::Registry;
use serde_json::{Value, json};

/// A scratch directory, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-objective-library-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(command: &str, parameters: Value) -> Result<Value, String> {
    Registry::standard()
        .run(command, &parameters)
        .map_err(|e| e.message)
}

/// A planar layout: a collimated beam filling half the pupil of an objective at 50 (its
/// keys `objective`), into water under a screen 0.05 mm past where the focus should be.
fn layout(scratch: &Scratch, name: &str, objective: &str, screen: f64) -> PathBuf {
    let path = scratch.0.join(format!("{name}.optobench"));
    let text = format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
         [[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\n\
         diameter = 8.8\nrings = 8\nat = 0\n\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nat = 50\n{objective}\n\n\
         [[element]]\nid = \"S\"\nkind = \"sample\"\nat = {front}\nabove = \"water\"\n\
         layers = [ {{ thickness = 5.0, material = \"water\" }} ]\n\n\
         [[detector]]\nid = \"screen\"\nat = {screen}\nsize = [5, 5]\npixels = [16, 16]\n",
        front = 50.0 + 72.957,
    );
    std::fs::write(&path, text).expect("written");
    path
}

fn with_data(scratch: &Scratch, mut parameters: Value) -> Value {
    parameters["data_directory"] = json!(scratch.path());
    parameters
}

fn focus(scratch: &Scratch, path: &Path) -> Value {
    run(
        "focus",
        with_data(scratch, json!({ "path": path.to_string_lossy() })),
    )
    .expect("focus")
}

const TYPED: &str = "focal_length = 8.0\nna = 1.1\npupil_distance = 72.957\nworking_distance = 2.043\nimmersion = \"water\"";
const BY_MAGNIFICATION: &str = "magnification = 25\nna = 1.1\nworking_distance = 2.043\nimmersion = \"water\"\nparfocal_distance = 75";

#[test]
fn magnification_and_tube_lens_give_the_focal_length_and_the_pupil_sits_at_the_shoulder() {
    let scratch = Scratch::new("magnification");
    // 200 / 25 = 8 mm; the pupil at the shoulder, 75 − 2.043 = 72.957 mm from the front.
    let screen = 50.0 + 72.957 + 2.043 + 0.05;
    let typed = layout(&scratch, "typed", TYPED, screen);
    let given = layout(&scratch, "given", BY_MAGNIFICATION, screen);
    assert_eq!(focus(&scratch, &typed), focus(&scratch, &given));
    let explicit = layout(
        &scratch,
        "explicit",
        &format!("{BY_MAGNIFICATION}\ntube_lens = 200"),
        screen,
    );
    assert_eq!(focus(&scratch, &typed), focus(&scratch, &explicit));

    // What was assumed is listed: the tube lens and the pupil, and the parfocal distance
    // where the design gives none (45 mm: the pupil 42.957 mm from the front).
    let traced = run(
        "trace",
        with_data(&scratch, json!({ "path": given.to_string_lossy() })),
    )
    .expect("trace");
    let assumed = &traced["assumed"][0];
    assert_eq!(assumed["id"], "OBJ");
    assert_eq!(
        assumed["values"],
        json!([
            "tube lens 200 mm (Nikon, Leica, Thorlabs)",
            "pupil at the shoulder: pupil distance 72.957 mm"
        ])
    );
    let short = layout(
        &scratch,
        "short",
        "magnification = 25\nna = 1.1\nworking_distance = 2.043\nimmersion = \"water\"\ntube_lens = 200",
        screen,
    );
    let traced = run(
        "trace",
        with_data(&scratch, json!({ "path": short.to_string_lossy() })),
    )
    .expect("trace");
    assert_eq!(
        traced["assumed"][0]["values"],
        json!([
            "parfocal distance 45 mm",
            "pupil at the shoulder: pupil distance 42.957 mm"
        ])
    );
    // The typed objective assumes nothing.
    let traced = run(
        "trace",
        with_data(&scratch, json!({ "path": typed.to_string_lossy() })),
    )
    .expect("trace");
    assert!(
        traced
            .get("assumed")
            .is_none_or(|a| a.as_array().is_some_and(|a| a.is_empty()))
    );

    // The view gives the editor f, the back aperture 2 f NA = 17.6 mm, and the pupil.
    let view = run(
        "view",
        with_data(&scratch, json!({ "path": given.to_string_lossy() })),
    )
    .expect("view");
    let item = view["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["id"] == "OBJ")
        .expect("the objective");
    assert_eq!(item["objective"]["focal_length_mm"], json!(8.0));
    assert!(
        (item["objective"]["back_aperture_mm"]
            .as_f64()
            .expect("aperture")
            - 17.6)
            .abs()
            < 1e-12
    );
    assert!(
        (item["objective"]["pupil_distance_mm"]
            .as_f64()
            .expect("pupil")
            - 72.957)
            .abs()
            < 1e-12
    );

    // Wrong combinations are named.
    for (keys, said) in [
        (
            format!("{TYPED}\nmagnification = 25"),
            "give `focal_length` or `magnification`, not both",
        ),
        (
            "na = 1.1\nworking_distance = 2\npupil_distance = 40".to_owned(),
            "give `magnification`",
        ),
        (
            format!("{TYPED}\ntube_lens = 200"),
            "`tube_lens` goes with `magnification`",
        ),
        (
            "magnification = 25\nna = 1.1\nworking_distance = 2.043\nparfocal_distance = 2"
                .to_owned(),
            "the parfocal distance (shoulder to focus) must exceed",
        ),
    ] {
        let wrong = layout(&scratch, "wrong", &keys, screen);
        let e = run(
            "trace",
            with_data(&scratch, json!({ "path": wrong.to_string_lossy() })),
        )
        .expect_err("refused");
        assert!(e.contains(said), "{e}");
    }
}

#[test]
fn an_objective_is_drawn_as_a_barrel_narrowing_to_its_front_with_its_back_aperture() {
    let scratch = Scratch::new("barrel");
    let path = layout(
        &scratch,
        "barrel",
        &format!("{BY_MAGNIFICATION}\ndiameter = 38"),
        50.0 + 75.1,
    );
    let view = run(
        "view",
        with_data(
            &scratch,
            json!({ "path": path.to_string_lossy(), "mesh": true }),
        ),
    )
    .expect("view");
    let item = view["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["id"] == "OBJ")
        .expect("the objective");
    // In the layout's frame the axis is +x from the pupil plane at 50; the barrel runs from
    // the thread's top (5 mm above the shoulder) to the front at 50 + 72.957.
    let positions: Vec<[f64; 3]> = item["mesh"]["positions"]
        .as_array()
        .expect("positions")
        .chunks(3)
        .map(|p| [0, 1, 2].map(|k| p[k].as_f64().expect("number")))
        .collect();
    let along = |p: &[f64; 3]| p[0];
    let across = |p: &[f64; 3]| p[1].hypot(p[2]);
    let low = positions.iter().map(along).fold(f64::INFINITY, f64::min);
    let high = positions
        .iter()
        .map(along)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((low - 45.0).abs() < 1e-3, "{low}");
    assert!((high - (50.0 + 72.957)).abs() < 1e-3, "{high}");
    let widest = positions.iter().map(across).fold(0.0, f64::max);
    assert!((widest - 19.0).abs() < 1e-3, "{widest}");
    // At the front it is the nose's: 2.2 × the front lens (2 · 2.043 · tan θ, n sin θ =
    // 1.1 in water of the bundled table, about 1.333): about Ø 13.2.
    let front = positions
        .iter()
        .filter(|p| (along(p) - high).abs() < 1e-6)
        .map(across)
        .fold(0.0, f64::max);
    assert!((front - 6.6).abs() < 0.1, "{front}");
    // The back aperture is a circle of 8.8 mm in the pupil plane (x = 50).
    let ring = item["lines"].as_array().expect("lines").iter().any(|line| {
        let points = line.as_array().expect("line");
        points.len() > 10
            && points.iter().all(|p| {
                let p = [0, 1, 2].map(|k| p[k].as_f64().expect("number"));
                (p[0] - 50.0).abs() < 1e-6 && (across(&p) - 8.8).abs() < 1e-4
            })
    });
    assert!(ring, "the back aperture is drawn");
}

#[test]
fn an_objective_kept_in_the_library_traces_as_the_one_typed_in() {
    let scratch = Scratch::new("library");
    let made = run(
        "part-from-objective",
        with_data(
            &scratch,
            json!({
                "magnification": 25,
                "na": 1.1,
                "tube_lens": 200,
                "working_distance": 2.043,
                "immersion": "water",
                "parfocal_distance": 75,
                "source": "the maker's drawing of the CFI75 Apo LWD 25XC W",
                "import": true,
            }),
        ),
    )
    .expect("made");
    assert_eq!(made["key"], "own/25x-1.10-water");
    assert_eq!(made["stored"], true);
    assert_eq!(made["focal_length_mm"], json!(8.0));
    // Listed with its values.
    let parts = run("parts", with_data(&scratch, json!({}))).expect("parts");
    let part = &parts["parts"][0];
    assert_eq!(part["type"], "objective");
    assert_eq!(part["magnification"], json!(25.0));
    assert_eq!(part["immersion"], "water");
    assert_eq!(part["tube_lens_mm"], json!(200.0));

    let screen = 50.0 + 72.957 + 2.043 + 0.05;
    let typed = layout(&scratch, "typed", TYPED, screen);
    let library = layout(
        &scratch,
        "library",
        "library = \"own/25x-1.10-water\"",
        screen,
    );
    assert_eq!(focus(&scratch, &typed), focus(&scratch, &library));
    // A library objective takes its placement, DOFs and dispersion only.
    let wrong = layout(
        &scratch,
        "wrong",
        "library = \"own/25x-1.10-water\"\nna = 0.5",
        screen,
    );
    let e = run(
        "trace",
        with_data(&scratch, json!({ "path": wrong.to_string_lossy() })),
    )
    .expect_err("refused");
    assert!(e.contains("unknown key `na`"), "{e}");
    // Not a lens.
    let lens = scratch.0.join("lens.optobench");
    std::fs::write(
        &lens,
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
         [[element]]\nid = \"L\"\nat = 10\nlibrary = \"own/25x-1.10-water\"\n",
    )
    .expect("written");
    let e = run(
        "trace",
        with_data(&scratch, json!({ "path": lens.to_string_lossy() })),
    )
    .expect_err("refused");
    assert!(
        e.contains("is an objective; give it with `kind = \"objective\"`"),
        "{e}"
    );

    // Oil, as a model glass, keeps its values and its name says so; a second one of the
    // same name is refused unless replaced.
    let oil = json!({
        "magnification": 60,
        "na": 1.4,
        "tube_lens": 180,
        "working_distance": 0.13,
        "immersion": { "nd": 1.515, "vd": 41 },
        "cover_glass": { "thickness": 0.17, "material": 1.5255 },
        "source": "made-up",
        "import": true,
    });
    let made = run("part-from-objective", with_data(&scratch, oil.clone())).expect("oil");
    assert_eq!(made["key"], "own/60x-1.40-oil");
    assert!((made["focal_length_mm"].as_f64().expect("f") - 3.0).abs() < 1e-12);
    assert!(
        made["part_file"]
            .as_str()
            .expect("text")
            .contains("immersion = { nd = 1.515, vd = 41")
    );
    // The same values again are harmless; other values under the name need `replace`.
    assert!(run("part-from-objective", with_data(&scratch, oil.clone())).is_ok());
    let mut other = oil;
    other["working_distance"] = json!(0.15);
    assert!(run("part-from-objective", with_data(&scratch, other.clone())).is_err());
    let mut replace = other;
    replace["replace"] = json!(true);
    assert!(run("part-from-objective", with_data(&scratch, replace)).is_ok());
    // A part file needs its tube lens.
    let e = run(
        "part-from-objective",
        with_data(
            &scratch,
            json!({ "magnification": 10, "na": 0.3, "working_distance": 10, "source": "s" }),
        ),
    )
    .expect_err("refused");
    assert!(e.contains("tube_lens"), "{e}");
}

//! M22b: sources turned off and each ray's source. A source turned off is left out when the
//! design is read, so the design traces exactly as one without it; each ray, split-off
//! ones included, names the source that launched it.

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

/// A scratch directory, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-sources-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("written");
        path.to_string_lossy().into_owned()
    }

    fn run(&self, command: &str, mut parameters: Value) -> Result<Value, String> {
        parameters["data_directory"] = json!(self.0.to_string_lossy());
        Registry::standard()
            .run(command, &parameters)
            .map_err(|e| e.message)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two beams through an uncoated window (its faces reflect, so rays split) onto a screen:
/// `blue` on the axis at 0.45 µm, `red` 3 mm off it at 0.65 µm; `red_keys` added to the red
/// one, and `rest` after.
fn design(red: bool, red_keys: &str, rest: &str) -> String {
    let red = if red {
        format!(
            "[[source]]\nid = \"red\"\nkind = \"collimated\"\nwavelength_um = 0.65\npower_w = 2.0\n\
             diameter = 1.0\nrings = 2\nat = 0\noffset = [0, 3]\n{red_keys}\n\n"
        )
    } else {
        String::new()
    };
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
         [[source]]\nid = \"blue\"\nkind = \"collimated\"\nwavelength_um = 0.45\npower_w = 1.0\n\
         diameter = 1.0\nrings = 2\nat = 0\n\n{red}\
         [[element]]\nid = \"W\"\nkind = \"lens\"\nat = 20\nsurfaces = [{{ radius = \"inf\" }}, {{ radius = \"inf\" }}]\n\
         thickness = [3]\nmaterial = [1.5]\ndiameter = 25\nclear_aperture = 24\n\n\
         [[detector]]\nid = \"screen\"\nat = 50\nsize = [20, 20]\npixels = [8, 8]\n\n{rest}"
    )
}

#[test]
fn a_source_turned_off_traces_as_the_design_without_it() {
    let scratch = Scratch::new("off");
    let off = scratch.write("off.optobench", &design(true, "enabled = false", ""));
    let without = scratch.write("without.optobench", &design(false, "", ""));
    let trace = |path: &str| {
        scratch
            .run("trace", json!({ "path": path }))
            .expect("trace")
    };
    let (a, b) = (trace(&off), trace(&without));
    assert_eq!(a["ledger"], b["ledger"]);
    assert_eq!(a["detectors"], b["detectors"]);
    assert_eq!(a["off"], json!(["red"]));
    assert!(b.get("off").is_none());
    assert_eq!(a["warnings"][0], "source `red` is turned off: not traced");
    // Asked for by name, it is said to be off.
    let e = scratch
        .run("leak", json!({ "path": off, "source": "red" }))
        .expect_err("off");
    assert!(e.contains("source `red` is turned off"), "{e}");
    // `enabled` is true or false; `ray_colour` "end" or "wavelength".
    let wrong = scratch.write("wrong.optobench", &design(true, "enabled = 0", ""));
    let e = scratch
        .run("trace", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(e.contains("`enabled` is true or false"), "{e}");
    let wrong = scratch.write("wrong.optobench", &design(true, "ray_colour = \"red\"", ""));
    let e = scratch
        .run("trace", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(e.contains("`ray_colour` is"), "{e}");
    let fine = scratch.write(
        "fine.optobench",
        &design(true, "enabled = true\nray_colour = \"wavelength\"", ""),
    );
    let traced = scratch
        .run("trace", json!({ "path": fine }))
        .expect("trace");
    let launched = traced["ledger"]["launched_w"].as_f64().expect("launched");
    assert!((launched - 3.0).abs() < 1e-12, "{launched}");
}

#[test]
fn each_ray_names_its_source_split_off_rays_too() {
    let scratch = Scratch::new("rays");
    let path = scratch.write("both.optobench", &design(true, "", ""));
    let traced = scratch
        .run("trace", json!({ "path": path, "ray_paths": 10_000 }))
        .expect("trace");
    let rays = traced["ray_paths"].as_array().expect("rays");
    let mut children = 0;
    for ray in rays {
        let wavelength = ray["wavelength_um"].as_f64().expect("wavelength");
        let expected = if wavelength < 0.5 { "blue" } else { "red" };
        assert_eq!(ray["source"], expected, "{ray}");
        if ray["generation"].as_u64().expect("generation") > 0 {
            children += 1;
        }
    }
    assert!(children > 0, "the window's faces split rays");
    for id in ["blue", "red"] {
        assert!(rays.iter().any(|r| r["source"] == id), "{id}");
    }
}

#[test]
fn a_light_path_whose_sources_are_all_off_is_left_out_and_said() {
    let scratch = Scratch::new("paths");
    let paths = "[[light_path]]\nid = \"one\"\nsources = [\"blue\"]\npurpose = \"stimulate\"\n\n\
                 [[light_path]]\nid = \"two\"\nsources = [\"red\", \"blue\"]\npurpose = \"stimulate\"\n\n\
                 [[light_path]]\nid = \"three\"\nsources = [\"red\"]\npurpose = \"stimulate\"\n";
    let path = scratch.write("paths.optobench", &design(true, "enabled = false", paths));
    let result = scratch
        .run("separation", json!({ "path": path }))
        .expect("separation");
    let ids: Vec<&str> = result["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .map(|p| p["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, ["one", "two"]);
    assert_eq!(
        result["warnings"],
        json!([
            "source `red` is turned off: not traced",
            "light path `three` is left out: its sources are all turned off"
        ])
    );
    // Path `two` keeps its blue light alone: the same as path `one`.
    assert_eq!(
        result["paths"][0]["received"],
        result["paths"][1]["received"]
    );
    // A source of no name is still refused.
    let wrong = scratch.write(
        "wrong.optobench",
        &design(
            true,
            "",
            "[[light_path]]\nid = \"x\"\nsources = [\"green\"]\npurpose = \"stimulate\"\n",
        ),
    );
    let e = scratch
        .run("separation", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(e.contains("no source `green`"), "{e}");
}

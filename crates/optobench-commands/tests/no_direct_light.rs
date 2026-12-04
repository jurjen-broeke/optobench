//! Why no direct light reaches a detector, said where its terms cannot be measured.
//!
//! Reference by geometry: a beam along +x meets a mirror at 45° on hole [4, 0] and is
//! folded to +y, so a detector straight ahead on hole [8, 0] gets none of it, and all its
//! direct light leaves the scene after the mirror. Without partly reflecting faces nothing
//! is split off, so the direct light's ends hold every watt the mirror does not absorb
//! (power conservation, `docs/design.md`, Tests and validation).

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-no-direct-light-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn run(&self, command: &str, text: &str) -> Result<Value, String> {
        let path = self.0.join("design.optobench");
        std::fs::write(&path, text).expect("written");
        let parameters = json!({
            "path": path.to_string_lossy(),
            "data_directory": self.0.to_string_lossy(),
        });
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

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("a number, not {v}"))
}

/// A beam along +x, a mirror on hole [4, 0] when `mirror`, and a detector on hole [8, 0]
/// facing it, with a focus term on the detector.
fn design(mirror: bool) -> String {
    let mirror = if mirror {
        "[[element]]\nid = \"M\"\nkind = \"mirror\"\ndiameter = 25.0\nclear_aperture = 23.0\nhole = [4, 0]\nheight = 50.0\naxis = [-1, 1, 0]\n"
    } else {
        ""
    };
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
         [[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 0.001\n\
         diameter = 2.0\nrings = 4\nhole = [0, 0]\nheight = 50.0\naxis = [1, 0, 0]\n\
         {mirror}\
         [[detector]]\nid = \"D\"\nsize = [10, 10]\npixels = [8, 8]\nhole = [8, 0]\nheight = 50.0\naxis = [-1, 0, 0]\n\
         dof = [{{ name = \"D_along\", kind = \"slide\", axis = [0, 0, 1], frame = \"local\", range = [-10.0, 10.0] }}]\n\
         [[merit]]\nkind = \"focus\"\ndetector = \"D\"\n"
    )
}

#[test]
fn a_detector_the_direct_light_misses_says_where_it_goes() {
    let scratch = Scratch::new("trace");
    let traced = scratch.run("trace", &design(true)).expect("traced");
    let detector = &traced["detectors"][0];
    assert_eq!(number(&detector["direct_power_w"]), 0.0);
    let why = detector["no_direct_light"].as_str().expect("a reason");
    assert!(
        why.contains("no direct light reaches detector `D`"),
        "{why}"
    );
    assert!(why.contains("leaves the scene after `M`"), "{why}");
    assert!(!why.contains("dye"), "no dyes, no advice about them: {why}");

    // The direct light's ends: all of it leaves after the mirror, and with nothing split
    // off they hold the launched power less what is absorbed.
    let ends = traced["direct_ends"].as_array().expect("ends");
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert_eq!(ends[0]["source"], "laser");
    assert_eq!(ends[0]["end"], "escaped");
    assert_eq!(ends[0]["item"], "M");
    let ledger = &traced["ledger"];
    let held = number(&ledger["launched_w"]) - number(&ledger["absorbed_w"]);
    assert!(
        (number(&ends[0]["power_w"]) - held).abs() < 1e-12,
        "{ends:?} {ledger}"
    );
    assert!((number(&ends[0]["share"]) - held / number(&ledger["launched_w"])).abs() < 1e-12);
}

#[test]
fn a_detector_the_direct_light_reaches_gives_no_reason() {
    let scratch = Scratch::new("reached");
    let traced = scratch.run("trace", &design(false)).expect("traced");
    let detector = &traced["detectors"][0];
    assert!(number(&detector["direct_power_w"]) > 0.0);
    assert!(detector.get("no_direct_light").is_none(), "{detector}");
    // Every detector gets direct light: no account of where it ends.
    assert!(traced.get("direct_ends").is_none(), "{traced}");
}

#[test]
fn optimise_says_why_a_term_cannot_be_measured() {
    let scratch = Scratch::new("optimize");
    let error = scratch
        .run("optimize", &design(true))
        .expect_err("nothing to focus");
    assert!(
        error.contains("a `focus` term cannot be measured: no direct light reaches detector `D`"),
        "{error}"
    );
    assert!(error.contains("leaves the scene after `M`"), "{error}");
}

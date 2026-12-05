//! Terms on a detector measured on a dye's light (`emission`), asked for by the user so a
//! microscope's camera can be focused on its fluorescence.
//!
//! Reference by paraxial optics: an ideal objective of f 9 mm, its design focus at the
//! middle of a 20 µm dye layer, sends the dye's light from there out of its pupil
//! collimated; an ideal thin lens of f 50 mm 50 mm below the pupil brings it to a point
//! 50 mm below the lens, z = 50. The laser lights the sample from above, so its own direct
//! light also reaches the camera, through the objective's back focus: the lens images
//! that 41 mm above it (1/41 + 1/x = 1/50) to about 228 mm below it, a different place.

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-dye-light-terms-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn run(&self, command: &str, text: &str, more: Value) -> Result<Value, String> {
        let path = self.0.join("design.optobench");
        std::fs::write(&path, text).expect("written");
        let mut parameters = json!({
            "path": path.to_string_lossy(),
            "data_directory": self.0.to_string_lossy(),
        });
        for (k, v) in more.as_object().into_iter().flatten() {
            parameters[k] = v.clone();
        }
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

/// The microscope upside down: the laser above the sample, the objective below it looking
/// up, the lens and the camera below that, the camera 10 mm above the lens's focus on a
/// slide along its axis (down). `term` is the merit term's keys after `kind`.
fn design(term: &str) -> String {
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
         [[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.488\npower_w = 0.001\n\
         diameter = 0.5\nrings = 4\nhole = [4, 0]\nheight = 250.0\naxis = [0, 0, -1]\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\n\
         focal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\n\
         layers = [ {{ thickness = 0.02, material = 1.33 }} ]\n\
         [[element]]\nid = \"TL\"\nkind = \"ideal_lens\"\nfocal_length = 50.0\ndiameter = 40.0\nhole = [4, 0]\nheight = 100.0\naxis = [0, 0, -1]\n\
         [[detector]]\nid = \"camera\"\nsize = [20, 20]\npixels = [8, 8]\nhole = [4, 0]\nheight = 60.0\naxis = [0, 0, -1]\n\
         dof = [{{ name = \"camera_along\", kind = \"slide\", axis = [0, 0, 1], frame = \"local\", range = [-20.0, 20.0] }}]\n\
         [[fluorophore]]\nid = \"dye\"\ngaussian = {{ emission_nm = [568, 40], excitation_nm = [490, 30] }}\n\
         quantum_yield = 0.5\nextinction_coefficient = 50000\nconcentrations = [{{ sample = \"SA\", layer = 1, micromolar = 1 }}]\n\
         [[merit]]\nkind = \"focus\"\ndetector = \"camera\"\n{term}\n"
    )
}

#[test]
fn focus_on_a_dyes_light_brings_the_camera_to_its_image() {
    let scratch = Scratch::new("focus");
    let result = scratch
        .run(
            "optimize",
            &design("emission = \"dye\"\nsource = \"laser\""),
            json!({ "only": "focus" }),
        )
        .expect("optimised");
    let term = &result["merit"][0];
    assert_eq!(term["emission"], "dye", "{term}");
    assert_eq!(term["source"], "laser", "{term}");
    // The camera's slide from 60 down to the image at z = 50: 10 mm along its axis.
    let along = result["dofs"]
        .as_array()
        .expect("dofs")
        .iter()
        .find(|d| d["name"] == "camera_along")
        .expect("the camera's slide");
    assert!((number(&along["suggested"]) - 10.0).abs() < 1e-3, "{along}");
    // A point imaged by ideal optics: the spot shrinks to (nearly) nothing.
    assert!(number(&term["start"][0]) > 0.1, "{term}");
    assert!(number(&term["end"][0]) < 1e-4, "{term}");
}

#[test]
fn focus_on_the_direct_light_goes_elsewhere() {
    // The same term on the laser's direct light: its image lies far beyond the slide's
    // 20 mm, so the camera does not stop at the dye's image.
    let scratch = Scratch::new("direct");
    let result = scratch
        .run("optimize", &design(""), json!({ "only": "focus" }))
        .expect("optimised");
    let along = result["dofs"]
        .as_array()
        .expect("dofs")
        .iter()
        .find(|d| d["name"] == "camera_along")
        .expect("the camera's slide");
    assert!((number(&along["suggested"]) - 10.0).abs() > 1.0, "{along}");
    assert!(result["merit"][0].get("emission").is_none());
}

#[test]
fn a_dye_nothing_excites_or_that_is_not_there_is_said() {
    let scratch = Scratch::new("errors");
    for (term, message) in [
        ("emission = \"other\"", "no fluorophore `other`"),
        ("emission = \"dye\"\nsource = \"lamp\"", "no source `lamp`"),
        (
            "source = \"laser\"",
            "`source` says which source excites the dye of `emission`",
        ),
    ] {
        let error = scratch
            .run("optimize", &design(term), json!({}))
            .expect_err("refused");
        assert!(error.contains(message), "{term}: {error}");
    }
    // Only terms on a detector take a dye's light.
    let text = design("").replace(
        "[[merit]]\nkind = \"focus\"\ndetector = \"camera\"\n",
        "[[merit]]\nkind = \"power\"\ndetector = \"camera\"\nemission = \"dye\"\n",
    );
    let error = scratch
        .run("optimize", &text, json!({}))
        .expect_err("refused");
    assert!(error.contains("unknown key `emission`"), "{error}");
}

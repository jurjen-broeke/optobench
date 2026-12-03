//! M22c: the `signal` and `irradiance` merit terms, maximised by Optimise. Reference values:
//! the `fluorescence` command's own signal at the same placement (the term must be that
//! number), the irradiance P / (π ⟨r²⟩) from the launched rays' own positions for a
//! collimated beam into an index-matched sample, and the design focus of an ideal objective
//! (front plane + working distance) for the optimum.

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-merit-signal-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn run(&self, command: &str, mut parameters: Value) -> Result<Value, String> {
        parameters["data_directory"] = json!(self.0.to_string_lossy());
        Registry::standard()
            .run(command, &parameters)
            .map_err(|e| e.message)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("written");
        path.to_string_lossy().into_owned()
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

/// A beam of `diameter` along +x into a dry objective (f 8 mm, NA 0.25, pupil at 20, front
/// at 50, working distance 5: the design focus at 55) and an air sample whose first face is
/// at `sample_at`, free to slide along the axis; a screen behind.
fn bench(diameter: f64, sample_at: f64, merit: &str) -> String {
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\n\
         [[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.5\npower_w = 0.01\n\
         diameter = {diameter}\nrings = 8\nat = 0\n\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nat = 20\nfocal_length = 8.0\nna = 0.25\n\
         pupil_distance = 30.0\nworking_distance = 5.0\n\n\
         [[element]]\nid = \"S\"\nkind = \"sample\"\nat = {sample_at}\n\
         layers = [ {{ thickness = 1.0, material = 1.0 }} ]\n\
         dof = [ {{ name = \"S_z\", kind = \"slide\", axis = [0, 0, 1], range = [-0.5, 0.5] }} ]\n\n\
         [[detector]]\nid = \"screen\"\nat = 80\nsize = [20, 20]\npixels = [8, 8]\n\n{merit}"
    )
}

#[test]
fn irradiance_is_the_power_over_pi_times_the_mean_square_radius() {
    // Without the objective the beam stays collimated: at any depth its rays sit where they
    // were launched, so ⟨r²⟩ is the launched rays' power-weighted mean r², here by hand.
    let scratch = Scratch::new("closed");
    let text = bench(
        3.0,
        54.8,
        "[[merit]]\nkind = \"irradiance\"\nsample = \"S\"\ndepth_mm = 0.2\n",
    )
    .replace(
        "[[element]]\nid = \"OBJ\"\nkind = \"objective\"\nat = 20\nfocal_length = 8.0\nna = 0.25\n\
         pupil_distance = 30.0\nworking_distance = 5.0\n\n",
        "",
    );
    assert!(!text.contains("OBJ"), "the objective taken out");
    let path = scratch.write("closed.optobench", &text);
    let traced = scratch
        .run("trace", json!({ "path": path, "ray_paths": 10_000 }))
        .expect("trace");
    let (mut power, mut moment) = (0.0, 0.0);
    for ray in traced["ray_paths"].as_array().expect("rays") {
        if ray["generation"] != 0 {
            continue;
        }
        let start = &ray["points"][0];
        let (y, z) = (number(&start[1]), number(&start[2]));
        let p = number(&ray["power_w"]);
        power += p;
        moment += p * (y * y + z * z);
    }
    let expected = power / (std::f64::consts::PI * moment / power);
    let result = scratch
        .run("optimize", json!({ "path": path, "max_iterations": 1 }))
        .expect("optimize");
    let term = &result["merit"][0];
    assert_eq!(term["kind"], "irradiance");
    assert_eq!(term["value_unit"], "W/mm²");
    let start = number(&term["start_value"]);
    // The ray paths' points are rounded to 1e-4 mm.
    assert!(
        (start / expected - 1.0).abs() < 1e-4,
        "{start} against {expected}"
    );
    // Nothing focuses: the term stays at 1 wherever the sample goes.
    assert!((number(&term["start"][0]) - 1.0).abs() < 1e-12);
}

#[test]
fn optimise_brings_a_sample_to_the_design_focus_by_irradiance() {
    // The plane 0.2 mm into an air sample is at the design focus (55) when the sample's
    // first face is at 54.8; it starts 0.12 mm too far.
    let scratch = Scratch::new("focus");
    let path = scratch.write(
        "focus.optobench",
        &bench(
            4.0,
            54.92,
            "[[merit]]\nkind = \"irradiance\"\nsample = \"S\"\ndepth_mm = 0.2\n",
        ),
    );
    let result = scratch
        .run("optimize", json!({ "path": path }))
        .expect("optimize");
    let moved = number(&result["dofs"][0]["suggested"]);
    assert!((moved - (-0.12)).abs() < 1e-3, "moved by {moved}");
    let term = &result["merit"][0];
    assert!(number(&term["end_value"]) > 100.0 * number(&term["start_value"]));
    assert!(number(&term["end"][0]) < 0.1, "{term}");
}

/// The microscope of `tests/paths.rs`, with the sample free to slide: a thin lamp of 1 mW
/// into a cube of R 0.6 and T 0.3, an objective of NA 0.8 into index 1.33, 20 µm of sample
/// with a dye, and a camera.
fn microscope(merit: &str) -> String {
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
         [[source]]\nid = \"lamp\"\nkind = \"collimated\"\nwavelength_um = 0.47\npower_w = 0.001\ndiameter = 0.1\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[cube]]\nid = \"C\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\nbeamsplitter = {{ reflectance = 0.6, transmittance = 0.3 }}\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\nlayers = [ {{ thickness = 0.02, material = 1.33 }} ]\n\
         dof = [ {{ name = \"SA_z\", kind = \"slide\", axis = [0, 0, 1], range = [-0.1, 0.1] }} ]\n\
         [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [24, 24]\npixels = [16, 16]\nquantum_efficiency = {{ value = 0.7, source = \"made up\" }}\n\
         [[fluorophore]]\nid = \"green\"\nsource = \"made up\"\nquantum_yield = 0.5\none_photon_cross_section_cm2 = [[0.44, 2e-16], [0.52, 2e-16]]\nemission = [[0.50, 1.0], [0.54, 1.0]]\nconcentrations = [ {{ sample = \"SA\", layer = 1, micromolar = 10.0 }} ]\n\
         {merit}"
    )
}

#[test]
fn the_signal_term_is_the_fluorescence_the_camera_counts() {
    let scratch = Scratch::new("signal");
    let path = scratch.write(
        "signal.optobench",
        &microscope("[[merit]]\nkind = \"signal\"\ndetector = \"cam\"\nfluorophore = \"green\"\n"),
    );
    let fluorescence = scratch
        .run("fluorescence", json!({ "path": path }))
        .expect("fluorescence");
    let signal = number(&fluorescence["detectors"][0]["fluorophores"][0]["signal_per_s"]);
    let result = scratch
        .run("optimize", json!({ "path": path, "max_iterations": 1 }))
        .expect("optimize");
    let term = &result["merit"][0];
    assert_eq!(term["kind"], "signal");
    assert_eq!(term["value_unit"], "photons/s");
    let start = number(&term["start_value"]);
    assert!(
        (start / signal - 1.0).abs() < 1e-12,
        "{start} against {signal}"
    );
    assert!((number(&term["start"][0]) - 1.0).abs() < 1e-12);
    // Every dye, by default, is the same here: there is one.
    let every = scratch.write(
        "every.optobench",
        &microscope("[[merit]]\nkind = \"signal\"\ndetector = \"cam\"\n"),
    );
    let result = scratch
        .run("optimize", json!({ "path": every, "max_iterations": 1 }))
        .expect("optimize");
    assert!((number(&result["merit"][0]["start_value"]) / signal - 1.0).abs() < 1e-12);
    // A dye that is not there, a sample that is not there.
    let wrong = scratch.write(
        "wrong.optobench",
        &microscope("[[merit]]\nkind = \"signal\"\ndetector = \"cam\"\nfluorophore = \"red\"\n"),
    );
    let e = scratch
        .run("optimize", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(e.contains("no fluorophore `red`"), "{e}");
    let wrong = scratch.write(
        "wrong.optobench",
        &microscope("[[merit]]\nkind = \"irradiance\"\nsample = \"X\"\n"),
    );
    let e = scratch
        .run("optimize", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(e.contains("no sample `X`"), "{e}");
}

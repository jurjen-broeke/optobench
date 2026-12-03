//! M22c: a detector's response to wavelength, and a made-up test dye. Reference values by
//! hand: without filters the share counted is the cone the objective takes in,
//! (1 − cos θ) / 2 with n sin θ = NA; an ideal bandpass keeps it in its band and stops it
//! outside; a constant quantum efficiency scales it; a Gaussian emission of FWHM f keeps
//! erf(a / (σ √2)) of its photons within ±a of its peak (σ = f / (2 √(2 ln 2))).

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-response-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn graph(&self, text: &str, more: Value) -> Result<Value, String> {
        let path = self.0.join("design.optobench");
        std::fs::write(&path, text).expect("written");
        let mut parameters = json!({
            "path": path.to_string_lossy(),
            "of": "response",
            "data_directory": self.0.to_string_lossy(),
        });
        for (k, v) in more.as_object().into_iter().flatten() {
            parameters[k] = v.clone();
        }
        Registry::standard()
            .run("graph", &parameters)
            .map(|r| r["graph"].clone())
            .map_err(|e| e.message)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An objective of NA 0.8 into index 1.33 looking up at 20 µm of sample, and a camera below
/// it with `camera` keys; `between` goes between them; `rest` after.
fn microscope(between: &str, camera: &str, rest: &str) -> String {
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\nlayers = [ {{ thickness = 0.02, material = 1.33 }} ]\n\
         {between}\n\
         [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [24, 24]\npixels = [16, 16]\n{camera}\n{rest}"
    )
}

/// The series of a graph by label: (wavelength µm, %).
fn series(graph: &Value, label: &str) -> Vec<(f64, f64)> {
    graph["series"]
        .as_array()
        .expect("series")
        .iter()
        .find(|s| s["label"] == label)
        .unwrap_or_else(|| panic!("no series `{label}` in {graph}"))["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|p| (p[0].as_f64().expect("x"), p[1].as_f64().expect("y")))
        .collect()
}

fn cone() -> f64 {
    let sine: f64 = 0.8 / 1.33;
    (1.0 - (1.0 - sine * sine).sqrt()) / 2.0
}

#[test]
fn without_filters_the_response_is_the_cone_the_objective_takes_in() {
    let scratch = Scratch::new("cone");
    let graph = scratch
        .graph(&microscope("", "", ""), json!({ "range_nm": [400, 700] }))
        .expect("graph");
    let points = series(&graph, "arriving");
    assert!(points.len() > 100, "{} nodes", points.len());
    assert!(
        (points[0].0 - 0.4e-3).abs() < 1e-15
            && (points.last().expect("last").0 - 0.7e-3).abs() < 1e-15
    );
    for (w, percent) in &points {
        assert!(
            (percent / 100.0 - cone()).abs() < 1e-9,
            "{w}: {percent} % against {}",
            100.0 * cone()
        );
    }
    // A camera of constant quantum efficiency 0.7 counts 0.7 of it.
    let graph = scratch
        .graph(
            &microscope(
                "",
                "quantum_efficiency = { value = 0.7, source = \"made up\" }",
                "",
            ),
            json!({ "range_nm": [400, 700] }),
        )
        .expect("graph");
    for (_, percent) in series(&graph, "counted") {
        assert!((percent / 100.0 - 0.7 * cone()).abs() < 1e-9);
    }
}

#[test]
fn a_sample_placed_face_down_sends_its_light_to_the_objective_below_it() {
    // The same 20 µm of index 1.33, turned over: its axis away from the objective and its
    // first face on the far side. The emission is collected towards the objective all the
    // same, so the response is the cone again (it was zero: launched away from it).
    let scratch = Scratch::new("face-down");
    let text = microscope("", "", "").replace(
        "height = 196.99\naxis = [0, 0, 1]",
        "height = 197.01\naxis = [0, 0, -1]",
    );
    assert!(text.contains("axis = [0, 0, -1]\nabove"), "turned over");
    let graph = scratch
        .graph(&text, json!({ "range_nm": [400, 700] }))
        .expect("graph");
    for (w, percent) in series(&graph, "arriving") {
        assert!(
            (percent / 100.0 - cone()).abs() < 1e-9,
            "{w}: {percent} % against {}",
            100.0 * cone()
        );
    }
}

#[test]
fn a_bandpass_keeps_its_band_and_a_gaussian_dye_shows_its_share() {
    let scratch = Scratch::new("band");
    // An ideal bandpass from 500 to 550 nm (T 1, OD 12 outside), across the beam.
    let filter = "[[element]]\nid = \"F\"\nkind = \"filter\"\nhole = [4, 0]\nheight = 50.0\naxis = [0, 0, 1]\n\
                  coating = { pass_um = [[0.5, 0.55]], transmittance = 1.0, blocking_od = 12 }\n";
    // A test dye peaking at 525 nm, FWHM 20 nm.
    let dye = "[[fluorophore]]\nid = \"test\"\ngaussian = { excitation_nm = [488, 30], emission_nm = [525, 20] }\n\
               quantum_yield = 0.8\nextinction_coefficient = 50000\n\
               concentrations = [ { sample = \"SA\", layer = 1, micromolar = 1.0 } ]\n";
    let graph = scratch
        .graph(
            &microscope(filter, "", dye),
            json!({ "range_nm": [450, 600] }),
        )
        .expect("graph");
    let points = series(&graph, "arriving");
    for (w, percent) in &points {
        let share = percent / 100.0;
        if *w > 0.501e-3 && *w < 0.549e-3 {
            assert!((share - cone()).abs() < 1e-9, "{w}: {share}");
        } else if *w < 0.499e-3 || *w > 0.551e-3 {
            assert!(share <= 1.01e-12 * cone(), "{w}: {share}");
        }
    }
    // The dye keeps erf(25 / (σ √2)) of its photons, σ = 20 / (2 √(2 ln 2)); the
    // trapezium over 1 nm nodes and the filter's edges between nodes cost about 1e-3.
    let sigma = 20.0 / (2.0 * (2.0 * std::f64::consts::LN_2).sqrt());
    let kept = erf(25.0 / (sigma * std::f64::consts::SQRT_2));
    let note = graph["notes"]
        .as_array()
        .expect("notes")
        .iter()
        .filter_map(Value::as_str)
        .find(|n| n.starts_with("`test`"))
        .expect("the dye's share")
        .to_owned();
    let said: f64 = note
        .trim_start_matches("`test`: ")
        .split(' ')
        .next()
        .and_then(|x| x.parse().ok())
        .expect("a number");
    assert!(
        (said / 100.0 / (kept * cone()) - 1.0).abs() < 2e-3,
        "{note}: against {}",
        100.0 * kept * cone()
    );
    // Its emission is drawn for comparison, peaking where the response does.
    let emission = series(&graph, "test emission (relative)");
    let top = emission.iter().map(|p| p.1).fold(0.0, f64::max);
    assert!((top / 100.0 - cone()).abs() < 1e-9);
    // Wrong places are named.
    let e = scratch
        .graph(&microscope("", "", ""), json!({ "sample": "X" }))
        .expect_err("refused");
    assert!(e.contains("no sample `X`"), "{e}");
    let e = scratch
        .graph(&microscope("", "", ""), json!({ "layer": 3 }))
        .expect_err("refused");
    assert!(e.contains("has 1 layers, not a layer 3"), "{e}");
}

#[test]
fn a_gaussian_test_dye_is_its_closed_form_and_marked_made_up() {
    // Half the peak at half the FWHM either side; 1 nm steps out to 3 FWHM.
    let rows = optobench_io::scene_file::gaussian_rows(525.0, 20.0);
    assert_eq!(rows.len(), 121);
    let at = |nm: f64| {
        rows.iter()
            .find(|r| (r.0 - nm * 1e-3).abs() < 1e-12)
            .expect("a row")
            .1
    };
    assert!((at(525.0) - 1.0).abs() < 1e-15);
    assert!((at(515.0) - 0.5).abs() < 1e-15 && (at(535.0) - 0.5).abs() < 1e-15);
    let x: f64 = 7.0 / 20.0;
    assert!((at(532.0) - (-4.0 * std::f64::consts::LN_2 * x * x).exp()).abs() < 1e-15);
    // Given with its own tables it is refused; without a source it says it is made up.
    let scratch = Scratch::new("dye");
    let both = microscope(
        "",
        "",
        "[[fluorophore]]\nid = \"test\"\ngaussian = { excitation_nm = [488, 30], emission_nm = [525, 20] }\n\
         emission = [[0.5, 1.0], [0.6, 1.0]]\nquantum_yield = 0.8\nextinction_coefficient = 50000\n",
    );
    let e = scratch.graph(&both, json!({})).expect_err("refused");
    assert!(e.contains("`gaussian` makes `emission`"), "{e}");
}

/// The error function, by Abramowitz and Stegun 7.1.26 (|error| below 1.5e-7).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let y = 1.0
        - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t
            + 0.254_829_592)
            * t
            * (-x * x).exp();
    if x >= 0.0 { y } else { -y }
}

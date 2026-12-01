//! M21a: filters' curves measured (`curve-properties`), drawn (`graph` of `curve`), moved
//! with the angle of incidence and kept by `embed`.
//!
//! The curves are made up; reference values are worked out by hand from them (T between
//! points is linear in optical density) or from the formulas named. The corpus test
//! (local only, skipped when absent) reads the user's filter files; its numbers are our
//! own calculation's, kept as regressions, not reference values.

use std::path::{Path, PathBuf};

use optobench_commands::Registry;
use serde_json::{Value, json};

/// A scratch data directory, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-curves-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    fn run(&self, command: &str, mut parameters: Value) -> Result<Value, String> {
        parameters["data_directory"] = json!(self.path());
        Registry::standard()
            .run(command, &parameters)
            .map_err(|e| e.message)
    }

    /// Imports a made-up table (nm, T) as `name`, with further import parameters.
    fn import(&self, name: &str, rows: &str, mut extra: Value) -> Value {
        let file = self.0.join(format!("{name}.csv"));
        std::fs::write(
            &file,
            format!("Wavelength (nm),Transmission (0 to 1)\n{rows}"),
        )
        .expect("written");
        extra["path"] = json!(file.to_string_lossy());
        extra["name"] = json!(name);
        extra["source"] = json!("made-up test table");
        self.run("import-curve", extra).expect("imported")["curve"].clone()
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

fn close(v: &Value, expected: f64, by: f64) {
    assert!(
        (number(v) - expected).abs() <= by,
        "{v} instead of {expected}"
    );
}

/// OD 6 outside 500 to 540 nm, T 1 inside, edges of 12 nm (½ OD each nm).
const BAND: &str = "300,1e-6\n480,1e-6\n488,1e-6\n500,1\n540,1\n552,1e-6\n1000,1e-6\n";

#[test]
fn a_bandpass_is_measured() {
    let data = Scratch::new("band");
    let record = data.import("band", BAND, json!({ "angle_of_incidence_deg": 0 }));
    close(&record["floor"], 1e-6, 1e-18);
    let p = data
        .run(
            "curve-properties",
            json!({ "name": "band", "blocking_nm": [[600, 800], [500, 600]],
                    "reflectance_nm": [400, 480], "wavelengths_nm": [520, 546, 700] }),
        )
        .expect("measured");
    assert_eq!(p["class"], "bandpass");
    assert_eq!(p["range_nm"], json!([350.0, 900.0]));
    assert_eq!(p["reflectance_from"], "1 - transmittance");
    let half = 2.0 * 2f64.log10();
    let band = &p["bands"][0];
    close(&band["low"]["wavelength_nm"], 500.0 - half, 1e-5);
    close(&band["high"]["wavelength_nm"], 540.0 + half, 1e-5);
    close(&band["centre_nm"], 520.0, 1e-5);
    close(
        &band["low"]["width_10_90_nm"],
        2.0 * (1.0 + 0.9f64.log10()),
        1e-5,
    );
    // Blocking: at the floor everywhere a bound, else not.
    close(&p["blocking"][0]["least_density"], 6.0, 1e-9);
    assert_eq!(p["blocking"][0]["least_is_lower_bound"], true);
    close(&p["blocking"][0]["floor_share"], 1.0, 1e-12);
    close(&p["blocking"][1]["least_density"], 0.0, 1e-12);
    assert_eq!(p["blocking"][1]["least_is_lower_bound"], false);
    close(&p["reflectance"][0]["mean"], 1.0 - 1e-6, 1e-12);
    // 546 nm is 6 nm down the edge: OD 3; only the average is known, so a polarised beam
    // gets between nothing and twice the T, and at T 1 exactly 1.
    let rows = &p["wavelengths"];
    close(&rows[1]["density"], 3.0, 1e-9);
    close(&rows[1]["polarized_transmittance"][1], 2e-3, 1e-12);
    close(&rows[1]["polarized_reflectance"][0], 1.0 - 2e-3, 1e-12);
    assert_eq!(rows[0]["polarized_transmittance"], json!([1.0, 1.0]));
    assert_eq!(rows[2]["density_is_lower_bound"], true);
    // A range outside the curve, an unknown curve and a missing name are refused.
    for bad in [
        json!({ "name": "band", "range_nm": [1100, 1200] }),
        json!({ "name": "none" }),
        json!({}),
        json!({ "name": "band", "angle_deg": 10 }),
    ] {
        assert!(data.run("curve-properties", bad).is_err());
    }
}

#[test]
fn a_curve_with_an_effective_index_moves_and_is_embedded() {
    let data = Scratch::new("angle");
    data.import(
        "band",
        BAND,
        json!({ "angle_of_incidence_deg": 0, "effective_index": 1.8,
                "effective_index_source": "made up", "redistribute": true }),
    );
    let at = |angle: f64| {
        data.run(
            "curve-properties",
            json!({ "name": "band", "angle_deg": angle }),
        )
        .expect("measured")["bands"][0]["centre_nm"]
            .clone()
    };
    // λ(θ) = λ(0) √(1 − sin²θ / n²); the whole band moves, so its centre does.
    for angle in [0.0, 10.0, 20.0] {
        let sin = f64::to_radians(angle).sin();
        close(&at(angle), 520.0 * (1.0 - (sin / 1.8).powi(2)).sqrt(), 1e-5);
    }
    // In a trace: a window tilted by 20° with the curve on its first face. At 552 nm the
    // curve reads the band's far side of its edge at 0° (OD 6); tilted it reads 0.552 µm
    // moved back to 562.1 nm, still OD 6; at 538 nm T 1 at 0° becomes 547.9 nm's OD 3.94.
    let path = data.0.join("tilted.optobench");
    let design = |axis: &str| {
        format!(
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\n[table]\npitch = 25.0\n\n\
             [[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.538\npower_w = 1.0\n\
             diameter = 2.0\nhole = [0, 0]\nheight = 50\naxis = [1, 0, 0]\n\n\
             [[element]]\nid = \"F\"\nkind = \"lens\"\nhole = [2, 0]\nheight = 50\naxis = {axis}\n\
             surfaces = [ {{ radius = \"inf\" }}, {{ radius = \"inf\" }} ]\nthickness = [2.0]\nmaterial = [1.0]\n\
             diameter = 25\nclear_aperture = 22\ncoatings = [ {{ curve = \"band\" }}, \"ideal\" ]\n\n\
             [[detector]]\nid = \"screen\"\nhole = [6, 0]\nheight = 50\naxis = [1, 0, 0]\nsize = [10, 10]\npixels = [4, 4]\n"
        )
    };
    let power = |axis: &str| {
        std::fs::write(&path, design(axis)).expect("written");
        let trace = data
            .run("trace", json!({ "path": path.to_string_lossy() }))
            .expect("traced");
        assert!(number(&trace["ledger"]["imbalance_w"]).abs() < 1e-12);
        number(&trace["detectors"][0]["direct_power_w"])
    };
    assert!((power("[1, 0, 0]") - 1.0).abs() < 1e-12);
    let (sin, cos) = 20f64.to_radians().sin_cos();
    let tilted = power(&format!("[{cos}, {sin}, 0]"));
    let read = 538.0 / (1.0 - (sin / 1.8).powi(2)).sqrt();
    let expected = 10f64.powf(-(read - 540.0) / 2.0);
    assert!(
        (tilted / expected - 1.0).abs() < 1e-9,
        "{tilted} vs {expected}"
    );
    // Embedded, it traces the same without the library.
    data.run("embed", json!({ "path": path.to_string_lossy() }))
        .expect("embedded");
    let empty = Scratch::new("angle-empty");
    let trace = empty
        .run("trace", json!({ "path": path.to_string_lossy() }))
        .expect("traced without the library");
    assert!((number(&trace["detectors"][0]["direct_power_w"]) / tilted - 1.0).abs() < 1e-12);
}

#[test]
fn a_pair_of_s_and_p_curves_is_measured_by_its_average() {
    let data = Scratch::new("pair");
    let aoi = json!({ "angle_of_incidence_deg": 45, "polarization": "s" });
    data.import("ds", "400,0.01\n500,0.01\n501,0.9\n800,0.9\n", aoi);
    let aoi = json!({ "angle_of_incidence_deg": 45, "polarization": "p" });
    data.import("dp", "400,0.03\n490,0.03\n491,0.98\n800,0.98\n", aoi);
    let p = data
        .run(
            "curve-properties",
            json!({ "s": "ds", "p": "dp", "wavelengths_nm": [450, 700] }),
        )
        .expect("measured");
    assert_eq!(p["class"], "longpass");
    close(&p["wavelengths"][0]["transmittance"], 0.02, 1e-12);
    close(&p["wavelengths"][1]["transmittance"], 0.94, 1e-12);
    close(&p["wavelengths"][0]["p"]["reflectance"], 0.97, 1e-12);
    assert!(p["wavelengths"][0]["polarized_transmittance"].is_null());
    // The other way round, or one alone, is refused.
    for bad in [json!({ "s": "dp", "p": "ds" }), json!({ "s": "ds" })] {
        assert!(data.run("curve-properties", bad).is_err());
    }
}

#[test]
fn curves_are_drawn_together() {
    let data = Scratch::new("graph");
    data.import("band", BAND, json!({}));
    data.import("long", "300,1e-5\n600,1e-5\n601,0.9\n1000,0.9\n", json!({}));
    let g = data
        .run(
            "graph",
            json!({ "of": "curve", "curves": ["band", "long"], "quantity": "density",
                    "range_nm": [400, 700] }),
        )
        .expect("drawn");
    let series = g["graph"]["plot"]["series"]
        .as_array()
        .or_else(|| g["graph"]["series"].as_array())
        .unwrap_or_else(|| panic!("series in {}", g["graph"]))
        .clone();
    assert_eq!(series.len(), 2);
    let notes = g["graph"]["notes"].to_string();
    assert!(
        notes.contains("band: at its floor the OD is at least 6.00"),
        "{notes}"
    );
    assert!(
        data.run("graph", json!({ "of": "curve", "curves": [] }))
            .is_err()
    );
    // A detector's response is not a filter's curve.
    data.import(
        "camera",
        "400,0.5\n700,0.8\n",
        json!({ "kind": "detector" }),
    );
    for (command, parameters) in [
        ("curve-properties", json!({ "name": "camera" })),
        ("graph", json!({ "of": "curve", "curves": ["camera"] })),
    ] {
        let refused = data.run(command, parameters).expect_err("refused");
        assert!(refused.contains("detector"), "{refused}");
    }
}

#[test]
fn corpus_filters_are_read_and_measured() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/filters");
    let needed = [
        "GFP-B-Basic.zip",
        "Cy5-B-Basic.zip",
        "DA_FI_TR_Cy5-A.zip",
        "DA_FI_TR_Cy5-4X4M-C.zip",
        "BLP01-664R.txt",
        "SP01-633RU.txt",
        "Di01-R405_488_532_635.txt",
    ];
    if needed.iter().any(|f| !folder.join(f).is_file()) {
        eprintln!("corpus absent: skipped");
        return;
    }
    let data = Scratch::new("corpus");
    for file in needed {
        data.run(
            "import-curve",
            json!({ "path": folder.join(file).to_string_lossy(), "source": "local corpus" }),
        )
        .expect("imported");
    }
    let list = data.run("curves", json!({})).expect("listed");
    let records = list["curves"].as_array().expect("list");
    assert_eq!(records.len(), 20);
    for r in records {
        assert_eq!(r["kind"], "filter");
        assert_eq!(r["design"], true, "{}", r["name"]);
        assert_eq!(r["polarization"], "average");
        close(&r["floor"], 1e-7, 1e-15);
        assert_eq!(r["cone_half_angle_deg"], 0.0);
        assert_eq!(r["warnings"], json!([]));
    }
    let shared = records
        .iter()
        .find(|r| r["name"] == "ff410_504_582_669-di01")
        .expect("the quad dichroic");
    assert_eq!(
        shared["sets"],
        json!(["da_fi_tr_cy5-4x4m-c", "da_fi_tr_cy5-a"])
    );
    let measured = |name: &str, range: [f64; 2]| {
        data.run(
            "curve-properties",
            json!({ "name": name, "range_nm": range }),
        )
        .expect("measured")
    };
    // (name, range, class, bands)
    for (name, range, class, bands) in [
        ("ffb01-461_41", [350.0, 900.0], "bandpass", 1),
        ("ff498-di01", [350.0, 900.0], "longpass", 1),
        ("blp01-664r", [350.0, 900.0], "longpass", 1),
        ("sp01-633ru", [350.0, 750.0], "shortpass", 1),
        ("sp01-633ru", [350.0, 900.0], "ambiguous", 0),
        ("ff01-387_485_559_649", [350.0, 900.0], "bandpass", 4),
        ("ff01-440_521_607_700", [350.0, 900.0], "bandpass", 4),
        ("ff410_504_582_669-di01", [350.0, 900.0], "bandpass", 4),
        ("di01-r405_488_532_635", [350.0, 900.0], "bandpass", 4),
    ] {
        let p = measured(name, range);
        assert_eq!(p["class"], class, "{name} {range:?}");
        if bands > 0 {
            assert_eq!(p["bands"].as_array().map(Vec::len), Some(bands), "{name}");
        }
    }
    let gfp = measured("ffb01-461_41", [350.0, 900.0]);
    close(&gfp["bands"][0]["low"]["wavelength_nm"], 437.5, 0.06);
    close(&gfp["bands"][0]["high"]["wavelength_nm"], 483.8, 0.06);
    let long = measured("blp01-664r", [350.0, 900.0]);
    close(&long["bands"][0]["low"]["wavelength_nm"], 677.9, 0.06);
    // The camera, imported as what it is.
    let camera = folder.join("Camera Digital CMOS (Hamamatsu Orca-Flash4.0 V3).txt");
    if camera.is_file() {
        let bring = |kind: &str| {
            data.run(
                "import-curve",
                json!({ "path": camera.to_string_lossy(), "name": format!("camera-{kind}"),
                        "kind": kind, "source": "local corpus" }),
            )
            .expect("imported")["curve"]
                .clone()
        };
        assert_eq!(bring("detector")["rows"], 69);
        assert_eq!(
            bring("filter")["warnings"].as_array().map(Vec::len),
            Some(1)
        );
    }
}

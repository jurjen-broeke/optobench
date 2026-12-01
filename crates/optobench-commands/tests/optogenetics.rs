//! M21's first reference case on the user's own files (local only; skipped when they are
//! absent): a triple-band cube images a blue protein and jRGECO1a, and a second cube above it
//! brings the light that stimulates ChR2. The numbers are the calculation's own, kept as
//! regressions, not references; what the files do not hold (geometry, concentrations,
//! extinction coefficients) is made up, so only ratios within a dye are looked at.

use std::path::{Path, PathBuf};

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn run(&self, command: &str, mut parameters: Value) -> Value {
        parameters["data_directory"] = json!(self.0.to_string_lossy());
        Registry::standard()
            .run(command, &parameters)
            .unwrap_or_else(|e| panic!("{command}: {}", e.message))
    }

    fn import(&self, file: &Path, more: Value) -> Value {
        let mut p = more;
        p["path"] = json!(file.to_string_lossy());
        p["source"] = json!("the user's corpus");
        self.run("import-curve", p)
    }

    fn dye(&self, file: &Path, id: &str, more: Value) -> String {
        let mut p = more;
        p["spectra"] = json!(file.to_string_lossy());
        p["id"] = json!(id);
        p["source"] = json!("the user's corpus; the numbers are made up");
        p["quantum_yield"] = json!(0.5);
        p["extinction_coefficient"] = json!(50_000);
        let r = self.run("import-fluorophore", p);
        r["entry"].as_str().expect("an entry").replace(
            "concentrations = [ ]",
            "concentrations = [ { sample = \"SA\", layer = 1, micromolar = 1.0 } ]",
        )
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

#[test]
fn the_stimulation_beamsplitter_reflects_one_band_only() {
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/optogenetics");
    let set = corpus.join("imaging_path/DA_FI_TR-3X-A.zip");
    let jrgeco = corpus.join("fluorophores/fpbase_spectra_jRGECO1a.csv");
    if !(set.is_file() && jrgeco.is_file()) {
        return;
    }
    let data = Scratch(
        std::env::temp_dir().join(format!("optobench-optogenetics-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&data.0);
    std::fs::create_dir_all(&data.0).expect("scratch");
    // Everything reads: the set, the filter, the light engines, the camera and the action.
    data.import(&set, json!({}));
    let sorted = data.run("cube-set", json!({ "set": "DA_FI_TR-3X-A" }));
    assert_eq!(sorted["choose"], json!(["exciter"]));
    assert_eq!(sorted["exciters"].as_array().map(Vec::len), Some(3));
    data.import(
        &corpus.join("optogenetics_path/FF01-475_28.txt"),
        json!({ "name": "narrow" }),
    );
    let led = |name: &str, file: &str| {
        let r = data.import(
            &corpus.join(file),
            json!({ "name": name, "kind": "source" }),
        );
        assert_eq!(r["curve"]["warnings"], json!([]), "{name}");
    };
    led(
        "a",
        "imaging_path/Channel A (405nm) LED (CoolLED pE-4000).txt",
    );
    led(
        "c",
        "imaging_path/Channel C (580nm) LED (CoolLED pE-4000).txt",
    );
    led("cyan", "optogenetics_path/Lumencor_SPECTRA_X_III_Cyan.txt");
    data.import(
        &corpus.join("imaging_path/Camera sCMOS (Photometrics Prime 95B).txt"),
        json!({ "name": "camera", "kind": "detector" }),
    );
    data.import(
        &corpus.join("fluorophores/fpbase_spectra_ChR2.csv"),
        json!({ "name": "action", "kind": "actuator" }),
    );
    let dye = data.dye(
        &jrgeco,
        "jRGECO1a",
        json!({ "name": "jRGECO1a (calcium saturated)" }),
    );

    let cube = |id: &str, height: f64, optics: &str| {
        format!(
            "[[cube]]\nid = \"{id}\"\nhole = [4, 0]\nheight = {height}\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\n{optics}\nhousing = {{ side = 50, height = 50, axis_height = 25, port_diameter = 23, exciter_seat = 16, emitter_seat = 17 }}\n"
        )
    };
    let lamp = |id: &str, curve: &str, height: f64| {
        format!(
            "[[source]]\nid = \"{id}\"\nkind = \"collimated\"\nspectrum_table = {{ curve = \"{curve}\" }}\npower_w = 0.001\ndiameter = 4.0\nrings = 1\nhole = [0, 0]\nheight = {height}\naxis = [1, 0, 0]\n"
        )
    };
    let design = |upper: &str| {
        String::from(
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n",
        ) + &lamp("image", "c", 75.0)
            + &lamp("cyan", "cyan", 130.0)
            + &cube(
                "IM",
                75.0,
                "exciter = { curve = \"ff01-556_20\" }\nbeamsplitter = { curve = \"ff403_497_574-di01\" }\nemitter = { curve = \"ff01-433_517_613\" }",
            )
            + &cube(
                "ST",
                130.0,
                &format!("exciter = {{ curve = \"narrow\" }}\nbeamsplitter = {upper}"),
            )
            + "[[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 180.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = \"water\"\ndiameter = 30.0\n\
               [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 226.99\naxis = [0, 0, 1]\nabove = \"water\"\nbelow = \"water\"\nlayers = [ { thickness = 0.02, material = \"water\" } ]\n\
               [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [24, 24]\npixels = [16, 16]\nquantum_efficiency = { curve = \"camera\" }\n\
               [[light_path]]\nid = \"imaging\"\nsources = [\"image\"]\npurpose = \"image\"\n\
               [[light_path]]\nid = \"stimulation\"\nsources = [\"cyan\"]\npurpose = \"stimulate\"\n\
               [[actuator]]\nid = \"ChR2\"\ncurve = \"action\"\n"
            + &dye
    };
    let paths = |upper: &str| {
        let path = data.0.join("design.optobench");
        std::fs::write(&path, design(upper)).expect("written");
        let r = data.run(
            "separation",
            json!({ "path": path.to_string_lossy(), "depths_mm": [0.0],
                    "slices": 2, "cells": 2, "rings": 2, "cutoff": 1e-9 }),
        );
        let signal = |k: usize| number(&r["paths"][k]["fluorophores"][0]["detectors"][0]["per_s"]);
        let light = |k: usize| number(&r["paths"][k]["received"][0]["power_w"]);
        let share = |k: usize| number(&r["paths"][k]["actuators"][0]["share"]);
        (signal(0), signal(1), light(1), share(0), share(1))
    };
    // A beamsplitter that reflects 458 to 494 nm: the red imaging light and jRGECO1a's
    // emission pass it, and more than half of the cyan light reaches the sample.
    let notch = paths(
        "{ coating = { pass_um = [[0, 0.458], [0.494, \"inf\"]], transmittance = 0.95, blocking_od = 2 } }",
    );
    assert!((0.50e-3..0.60e-3).contains(&notch.2), "{}", notch.2);
    // ChR2 takes up nearly all of the stimulation light and little of the imaging light.
    assert!(notch.4 > 0.95 && notch.3 < 0.04, "{} {}", notch.4, notch.3);
    // The stimulation light makes jRGECO1a itself glow, by about 0.3 of the imaging light's
    // signal per launched mW.
    let glow = notch.1 / notch.0;
    assert!((0.25..0.35).contains(&glow), "{glow}");
    // A second triple-band beamsplitter passes the cyan light but takes the imaging light.
    let twice = paths("{ curve = \"ff403_497_574-di01\" }");
    assert!(twice.0 < 0.05 * notch.0, "{} {}", twice.0, notch.0);
}

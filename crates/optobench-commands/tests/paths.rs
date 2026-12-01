//! M21f and M21g: fluorescence on the detectors, independent light paths and combinations of
//! filters.
//!
//! Made-up dyes, curves and spectra; reference values worked out by hand: excitation
//! σ₁ C ∫ P ds / (h ν), a point's light in a cone (1 − cos θ) / 2, Beer–Lambert, shot noise
//! S / √(S + B).

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

const HC: f64 = 6.626_070_15e-34 * 299_792_458.0;
const AVOGADRO: f64 = 6.022_140_76e23;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-paths-{label}-{}", std::process::id()));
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

    fn on(&self, command: &str, text: &str, mut more: Value) -> Value {
        more["path"] = json!(self.write("design.optobench", text));
        self.run(command, more)
            .unwrap_or_else(|e| panic!("{command}: {e}\n{text}"))
    }

    fn refused(&self, command: &str, text: &str, mut more: Value) -> String {
        more["path"] = json!(self.write("design.optobench", text));
        self.run(command, more).expect_err("refused")
    }

    fn import(&self, name: &str, rows: &[(f64, f64)], kind: &str) {
        let body: String = rows.iter().map(|(w, v)| format!("{w},{v}\n")).collect();
        let column = if kind == "filter" {
            "Transmission (0 to 1)"
        } else {
            "Value"
        };
        let file = self.write(
            &format!("{name}.csv"),
            &format!("Wavelength (nm),{column}\n{body}"),
        );
        self.run(
            "import-curve",
            json!({ "path": file, "name": name, "source": "made up", "kind": kind }),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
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

fn near(v: &Value, expected: f64, relative: f64) {
    let v = number(v);
    assert!(
        (v - expected).abs() <= relative * expected.abs().max(1e-300),
        "{v} instead of {expected}"
    );
}

const HEAD: &str =
    "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n";

/// A thin lamp of 1 mW along +x into a cube of R 0.6 and T 0.3 with this emitter, an
/// objective of NA 0.8 into index 1.33, 20 µm of sample about its focus, and a camera.
fn microscope(light: &str, emitter: &str, sample: &str, camera: &str) -> String {
    format!(
        "{HEAD}[[source]]\nid = \"lamp\"\nkind = \"collimated\"\n{light}\npower_w = 0.001\ndiameter = 0.1\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[cube]]\nid = \"C\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\nbeamsplitter = {{ reflectance = 0.6, transmittance = 0.3 }}\n{emitter}\n\
         [[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\nlayers = [ {{ thickness = 0.02, material = 1.33 }} ]\n{sample}\n\
         [[detector]]\nid = \"cam\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [24, 24]\npixels = [16, 16]\n{camera}\n"
    )
}

/// A dye of constant cross-section 2e-16 cm² from 440 to 520 nm, quantum yield 0.5.
fn dye(id: &str, emission: &str, micromolar: f64) -> String {
    format!(
        "[[fluorophore]]\nid = \"{id}\"\nsource = \"made up\"\nquantum_yield = 0.5\none_photon_cross_section_cm2 = [[0.44, 2e-16], [0.52, 2e-16]]\nemission = {emission}\nconcentrations = [ {{ sample = \"SA\", layer = 1, micromolar = {micromolar} }} ]\n"
    )
}

/// The excitations per second of such a dye in 20 µm, of 0.6 mW at a wavelength (µm).
fn excitations(wavelength: f64, micromolar: f64) -> f64 {
    let molecules = micromolar * 1e-6 * AVOGADRO * 1e-6; // per mm³
    2e-14 * molecules * 0.6e-3 * 0.02 / (HC / (wavelength * 1e-6))
}

#[test]
fn a_dye_is_excited_collected_filtered_and_counted_as_by_hand() {
    let data = Scratch::new("dye");
    let camera = "quantum_efficiency = { value = 0.7, source = \"made up\" }";
    let emitter = "emitter = { coating = { pass_um = [[0.52, \"inf\"]], transmittance = 0.9, blocking_od = 6 } }";
    // Flat in photons over 500 to 540 nm: half of them pass.
    let text = microscope("wavelength_um = 0.47", emitter, "", camera)
        + &dye("green", "[[0.50, 1.0], [0.54, 1.0]]", 10.0);
    let r = data.on("fluorescence", &text, json!({}));
    let f = &r["fluorescence"][0];
    let excited = excitations(0.47, 10.0);
    near(&f["excitations_per_s"], excited, 1e-4);
    near(&f["emitted"]["photons_per_s"], 0.5 * excited, 1e-4);
    // The cone of NA 0.8 in index 1.33.
    let sine: f64 = 0.8 / 1.33;
    let cone = (1.0 - (1.0 - sine * sine).sqrt()) / 2.0;
    near(&f["collected_share"], cone, 1e-9);
    let d = &f["detectors"][0];
    near(&d["share_of_collected"], 0.3 * 0.5 * (0.9 + 1e-6), 1e-4);
    near(&d["counted_share"], 0.7, 1e-9);
    let signal = 0.5 * excited * cone * 0.3 * 0.45 * 0.7;
    let on = &r["detectors"][0];
    near(&on["fluorophores"][0]["signal_per_s"], signal, 3e-4);
    // Twice the dye, twice the light; a bleached path of a layer without it, none.
    let twice = data.on(
        "fluorescence",
        &text.replace("micromolar = 10", "micromolar = 20"),
        json!({}),
    );
    near(
        &twice["detectors"][0]["fluorophores"][0]["signal_per_s"],
        2.0 * number(&on["fluorophores"][0]["signal_per_s"]),
        1e-9,
    );
    // Shot noise alone, against the dark counts and what is reported to leak.
    let r = data.on(
        "fluorescence",
        &text,
        json!({ "dark_per_s": 1e5, "exposure_s": 0.01 }),
    );
    let on = &r["detectors"][0];
    let (s, leak) = (
        number(&on["fluorophores"][0]["signal_per_s"]),
        number(&on["leak_per_s"]),
    );
    near(
        &on["fluorophores"][0]["background_per_s"],
        leak + 1e5,
        1e-12,
    );
    near(
        &on["fluorophores"][0]["signal_to_noise"],
        s * 0.01 / ((s + leak + 1e5) * 0.01).sqrt(),
        1e-12,
    );
}

#[test]
fn a_spectrum_excites_by_its_photons_and_where_the_rays_are_does_not_matter() {
    let data = Scratch::new("spectrum");
    // Flat power over 450 to 490 nm: the mean wavelength's photons.
    let flat = "spectrum_table = { points = [[0.45, 1.0], [0.49, 1.0]], source = \"made up\" }";
    let text = |light: &str| {
        microscope(light, "", "", "") + &dye("green", "[[0.50, 1.0], [0.54, 1.0]]", 10.0)
    };
    let r = data.on("fluorescence", &text(flat), json!({}));
    near(
        &r["fluorescence"][0]["excitations_per_s"],
        excitations(0.47, 10.0),
        1e-4,
    );
    // Half of it beyond the cross-section's table: told, not counted.
    let beyond = flat.replace("0.45", "0.50").replace("0.49", "0.54");
    let r = data.on("fluorescence", &text(&beyond), json!({}));
    near(
        &r["fluorescence"][0]["excitations_per_s"],
        0.5 * excitations(0.51, 10.0),
        2e-3,
    );
    assert!(
        r["warnings"][0]
            .as_str()
            .is_some_and(|w| w.contains("50.0 %")),
        "{}",
        r["warnings"]
    );
    // However finely it is placed, the excitations are the same, and the light on the
    // camera too, the focus being small.
    let one = data.on(
        "fluorescence",
        &text(flat),
        json!({ "slices": 1, "cells": 1, "rings": 8 }),
    );
    let many = data.on(
        "fluorescence",
        &text(flat),
        json!({ "slices": 20, "cells": 9, "rings": 8 }),
    );
    for key in ["excitations_per_s", "collected_share"] {
        near(
            &one["fluorescence"][0][key],
            number(&many["fluorescence"][0][key]),
            1e-9,
        );
    }
    near(
        &one["detectors"][0]["fluorophores"][0]["signal_per_s"],
        number(&many["detectors"][0]["fluorophores"][0]["signal_per_s"]),
        1e-6,
    );
}

#[test]
fn an_absorbing_layer_is_excited_by_what_is_left_of_the_light() {
    let data = Scratch::new("absorbing");
    // µa = 30 /mm over 0.02 mm: ∫ e^(−µ s) ds = (1 − e^(−0.6)) / 30.
    let text = microscope("wavelength_um = 0.47", "", "", "").replace(
        "material = 1.33 } ]",
        "material = 1.33, absorption = 30.0, source = \"made up\" } ]",
    ) + &dye("green", "[[0.50, 1.0], [0.54, 1.0]]", 10.0);
    let r = data.on("fluorescence", &text, json!({}));
    let expected = excitations(0.47, 10.0) * (1.0 - (-0.6f64).exp()) / 30.0 / 0.02;
    near(&r["fluorescence"][0]["excitations_per_s"], expected, 1e-4);
    // A detector standing at the focus is passed by the light.
    let focus = "[[detector]]\nid = \"focus\"\nhole = [4, 0]\nheight = 197.0\naxis = [0, 0, 1]\nsize = [1, 1]\npixels = [8, 8]\n";
    let with = data.on("fluorescence", &(text + focus), json!({}));
    assert_eq!(
        with["fluorescence"][0]["excitations_per_s"],
        r["fluorescence"][0]["excitations_per_s"]
    );
}

#[test]
fn crosstalk_is_by_the_dyes_shares_in_the_band() {
    let data = Scratch::new("crosstalk");
    let emitter = "emitter = { coating = { pass_um = [[0.50, 0.52]], blocking_od = 20 } }";
    // One dye wholly in the band; the other, three times as much, a quarter in it.
    let text = microscope("wavelength_um = 0.47", emitter, "", "")
        + &dye("a", "[[0.50, 1.0], [0.52, 1.0]]", 10.0)
        + &dye("b", "[[0.51, 1.0], [0.55, 1.0]]", 30.0);
    let r = data.on("fluorescence", &text, json!({}));
    let on = &r["detectors"][0]["fluorophores"];
    let (a, b) = (
        number(&on[0]["signal_per_s"]),
        number(&on[1]["signal_per_s"]),
    );
    near(&json!(b / a), 3.0 * 0.25, 1e-3);
    near(&on[0]["share"], a / (a + b), 1e-12);
    // Each is the other's background, with the leak.
    let leak = number(&r["detectors"][0]["leak_per_s"]);
    near(&on[0]["background_per_s"], b + leak, 1e-12);
    near(&on[1]["background_per_s"], a + leak, 1e-12);
    // No emission spectrum: named.
    let without = text.replace("emission = [[0.50, 1.0], [0.52, 1.0]]\n", "");
    assert!(
        data.refused("fluorescence", &without, json!({}))
            .contains("no emission spectrum")
    );
    assert!(
        data.refused("fluorescence", &text, json!({ "sources": ["x"] }))
            .contains("no source")
    );
}

/// Two lamps along +x, a filter and a camera, with a sample on the way.
fn straight(stimulus: &str, filter: &str) -> String {
    format!(
        "{HEAD}[[source]]\nid = \"stim\"\nkind = \"collimated\"\n{stimulus}\npower_w = 0.001\ndiameter = 4.0\nrings = 20\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[source]]\nid = \"probe\"\nkind = \"collimated\"\nwavelength_um = 0.56\npower_w = 0.001\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\nlayers = [ {{ thickness = 2.0, material = 1.0, absorption = 0.5, source = \"made up\" }} ]\n\
         [[element]]\nid = \"F\"\nkind = \"filter\"\n{filter}\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[detector]]\nid = \"cam\"\nhole = [6, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [24, 24]\npixels = [16, 16]\n\
         [[light_path]]\nid = \"stimulation\"\nsources = [\"stim\"]\npurpose = \"stimulate\"\n\
         [[light_path]]\nid = \"imaging\"\nsources = [\"probe\"]\npurpose = \"image\"\ndetectors = [\"cam\"]\n\
         [[actuator]]\nid = \"opsin\"\naction = [[0.45, 0.2], [0.50, 1.0]]\nsource = \"made up\"\n"
    )
}

const FLAT: &str = "spectrum_table = { points = [[0.45, 1.0], [0.50, 1.0]], source = \"made up\" }";

#[test]
fn light_in_the_sample_is_the_beams_area_and_beer_lambert() {
    let data = Scratch::new("received");
    let text = straight(
        FLAT,
        "coating = { pass_um = [[0.52, 0.60]], blocking_od = 20 }",
    );
    let r = data.on("separation", &text, json!({ "depths_mm": [0.0, 0.5, 2.0] }));
    let p = &r["paths"][0];
    assert_eq!(p["id"], "stimulation");
    for (k, depth) in [0.0, 0.5, 2.0f64].into_iter().enumerate() {
        let here = &p["received"][k];
        let power = 1e-3 * (-0.5 * depth).exp();
        near(&here["power_w"], power, 1e-9);
        near(&here["depth_mm"], depth, 1e-12);
        // An evenly filled disc 4 mm across: its power over its area, as the rays sample it.
        near(
            &here["irradiance_w_per_mm2"],
            power / (core::f64::consts::PI * 4.0),
            0.06,
        );
        assert!(here["diffraction_radius_mm"].is_null());
        near(&here["mean_wavelength_nm"], 475.0, 1e-9);
    }
    // The action rises from 0.2 to 1 over the flat spectrum: 0.6 of it.
    let u = &p["actuators"][0];
    near(&u["share"], 0.6, 1e-9);
    near(&u["power_w"], 0.6e-3, 1e-9);
    assert_eq!(number(&u["share_outside"]), 0.0);
    // The imaging light lies outside the action's table: none, and told.
    let u = &r["paths"][1]["actuators"][0];
    assert_eq!(number(&u["power_w"]), 0.0);
    near(&u["share_outside"], 1.0, 1e-12);
    // A focused beam is no smaller than light allows: the Airy radius of its own cone.
    let focused = microscope("wavelength_um = 0.47", "", "", "")
        .replace("diameter = 0.1", "diameter = 8.0")
        + "[[light_path]]\nid = \"stimulation\"\nsources = [\"lamp\"]\npurpose = \"stimulate\"\n";
    let r = data.on("separation", &focused, json!({ "depths_mm": [0.01] }));
    let here = &r["paths"][0]["received"][0];
    let airy = number(&here["diffraction_radius_mm"]);
    // The rim ray at 4 mm of f 9 mm: n sin θ = h / f (Abbe's sine condition).
    near(&json!(airy), 0.61 * 0.47e-3 / (4.0 / 9.0), 1e-6);
    assert!(number(&here["ray_radius_mm"]) < airy);
    near(
        &here["irradiance_w_per_mm2"],
        0.6e-3 * (1.0 - (-2.0f64).exp()) / (core::f64::consts::PI * airy * airy),
        1e-6,
    );
}

#[test]
fn disjoint_paths_separate_and_overlapping_ones_leak_by_their_overlap() {
    let data = Scratch::new("overlap");
    let through = (-1.0f64).exp();
    // Photons per second of the flat milliwatt between two wavelengths (nm).
    let photons =
        |low: f64, high: f64| 1e-3 / 50.0 * (high * high - low * low) / 2.0 * 1e-9 / HC * through;
    let leak = |filter: &str| {
        let r = data.on("separation", &straight(FLAT, filter), json!({}));
        number(&r["paths"][0]["leak"][0]["per_s"])
    };
    let apart = leak("coating = { pass_um = [[0.52, 0.60]], blocking_od = 20 }");
    assert!(apart < 1e-15 * photons(450.0, 500.0), "{apart}");
    let overlapping = leak("coating = { pass_um = [[0.48, 0.60]], blocking_od = 20 }");
    near(&json!(overlapping), photons(480.0, 500.0), 1e-4);
    // The imaging path's own light is its own.
    let r = data.on(
        "separation",
        &straight(
            FLAT,
            "coating = { pass_um = [[0.52, 0.60]], blocking_od = 20 }",
        ),
        json!({}),
    );
    near(
        &r["paths"][1]["leak"][0]["per_s"],
        1e-3 * 560e-9 / HC * through,
        1e-9,
    );
}

#[test]
fn stacked_filters_multiply_and_the_same_part_may_stand_twice() {
    let data = Scratch::new("stack");
    data.import("half", &[(400.0, 0.5), (700.0, 0.5)], "filter");
    let absorbing = "coating = { reflectance = 0, transmittance = 0.5 }";
    let second = "[[element]]\nid = \"G\"\nkind = \"filter\"\nFILTER\nhole = [5, 0]\nheight = 75.0\naxis = [1, 0, 0]\n";
    // The cutoff is a share of all the light, and each of the many rays carries little of it.
    let power = |text: &str| {
        let text = text.to_owned() + "[trace]\nsplit_cutoff = 1e-14\n";
        number(&data.on("trace", &text, json!({}))["detectors"][0]["power_w"])
    };
    let none = power(&straight(FLAT, "coating = \"ideal\""));
    let two = power(&(straight(FLAT, absorbing) + &second.replace("FILTER", absorbing)));
    near(&json!(two / none), 0.25, 1e-9);
    // The same reflecting curve twice: what bounces between them adds up,
    // T² / (1 − R²) (followed to the cutoff).
    let curve = "curve = \"half\"";
    let both = power(&(straight(FLAT, curve) + &second.replace("FILTER", curve)));
    near(&json!(both / none), 0.25 / 0.75, 1e-9);
}

#[test]
fn combinations_find_the_best_of_those_tried_one_by_one() {
    let data = Scratch::new("combinations");
    data.import(
        "narrow",
        &[
            (400.0, 1e-6),
            (519.9, 1e-6),
            (520.1, 0.8),
            (529.9, 0.8),
            (530.1, 1e-6),
            (700.0, 1e-6),
        ],
        "filter",
    );
    data.import(
        "wide",
        &[
            (400.0, 1e-6),
            (499.9, 1e-6),
            (500.1, 0.7),
            (540.0, 0.7),
            (700.0, 0.7),
        ],
        "filter",
    );
    data.import(
        "leaky",
        &[
            (400.0, 1e-3),
            (499.9, 1e-3),
            (500.1, 0.9),
            (540.0, 0.9),
            (700.0, 0.9),
        ],
        "filter",
    );
    data.import(
        "red",
        &[(400.0, 1e-6), (599.9, 1e-6), (600.1, 0.9), (700.0, 0.9)],
        "filter",
    );
    let names = ["narrow", "wide", "leaky", "red"];
    let text = |emitter: &str| {
        microscope(
            "wavelength_um = 0.47",
            &format!("emitter = {{ curve = \"{emitter}\" }}"),
            "diffuse_reflectance = { value = 0.1, layer = 1, source = \"made up\" }",
            "",
        ) + &dye("green", "[[0.50, 1.0], [0.54, 1.0]]", 10.0)
            + "[[light_path]]\nid = \"imaging\"\nsources = [\"lamp\"]\npurpose = \"image\"\n"
    };
    // One by one, from each design's own report.
    let mut by_hand: Vec<(String, f64, f64)> = names
        .iter()
        .map(|name| {
            let r = data.on("separation", &text(name), json!({}));
            let p = &r["paths"][0];
            (
                (*name).to_owned(),
                number(&p["fluorophores"][0]["detectors"][0]["per_s"]),
                number(&p["leak"][0]["per_s"]),
            )
        })
        .collect();
    let run = |goal: Value, limits: Value| {
        data.on(
            "combinations",
            &text("wide"),
            json!({ "slots": { "C_emitter": names }, "goal": goal, "limits": limits }),
        )
    };
    let signal =
        json!({ "of": "signal", "fluorophore": "green", "detector": "cam", "want": "most" });
    let r = run(signal.clone(), json!([]));
    by_hand.sort_by(|a, b| b.1.total_cmp(&a.1));
    assert_eq!(r["count"], 4);
    for (c, (name, s, _)) in r["combinations"]
        .as_array()
        .expect("a list")
        .iter()
        .zip(&by_hand)
    {
        assert_eq!(c["choice"]["C_emitter"], name.as_str());
        near(&c["goal"], *s, 1e-9);
        assert_eq!(c["kept"], true);
    }
    assert_eq!(by_hand[0].0, "leaky");
    // With a limit on the leak, the leaky one goes behind those that keep it.
    let most = 10.0 * by_hand.iter().find(|x| x.0 == "wide").expect("there").2;
    let r = run(
        signal,
        json!([{ "of": "leak", "detector": "cam", "most": most }]),
    );
    assert_eq!(r["combinations"][0]["choice"]["C_emitter"], "wide");
    assert_eq!(r["combinations"][3]["choice"]["C_emitter"], "leaky");
    assert_eq!(r["combinations"][3]["kept"], false);
    // The least leak, and the best signal to noise.
    let r = run(
        json!({ "of": "leak", "detector": "cam", "want": "least" }),
        json!([]),
    );
    by_hand.sort_by(|a, b| a.2.total_cmp(&b.2));
    near(&r["combinations"][0]["goal"], by_hand[0].2, 1e-9);
    let r = run(
        json!({ "of": "signal-to-noise", "fluorophore": "green", "detector": "cam", "want": "most" }),
        json!([]),
    );
    let best = by_hand
        .iter()
        .map(|(_, s, b)| s / (s + b).sqrt())
        .fold(0.0, f64::max);
    near(&r["combinations"][0]["goal"], best, 1e-9);
    // Counted before it runs; too many are refused; mistakes are named.
    let slots = json!({ "C_emitter": names, "C_beamsplitter": names });
    let counted = data.on(
        "combinations",
        &text("wide"),
        json!({ "slots": slots, "count_only": true }),
    );
    assert_eq!(counted["count"], 16);
    let goal = json!({ "of": "leak", "detector": "cam", "want": "least" });
    for (more, why) in [
        (
            json!({ "slots": slots, "goal": goal, "most": 10 }),
            "16 combinations",
        ),
        (
            json!({ "slots": { "OBJ": ["wide"] }, "goal": goal }),
            "no filter",
        ),
        (
            json!({ "slots": { "C_emitter": ["nowhere"] }, "goal": goal }),
            "nowhere",
        ),
        (
            json!({ "slots": { "C_emitter": ["wide"] }, "goal": { "of": "leak", "detector": "x", "want": "least" } }),
            "no detector",
        ),
        (
            json!({ "slots": { "C_emitter": ["wide"] }, "goal": { "of": "leak", "detector": "cam" } }),
            "want",
        ),
        (
            json!({ "slots": { "C_emitter": ["wide"] }, "goal": goal, "limits": [{ "of": "leak", "detector": "cam" }] }),
            "least",
        ),
    ] {
        let said = data.refused("combinations", &text("wide"), more);
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn light_paths_and_actuators_are_checked_and_imported() {
    let data = Scratch::new("checked");
    let good = straight(FLAT, "coating = \"ideal\"");
    for (from, to, why) in [
        ("sources = [\"stim\"]", "sources = [\"x\"]", "no source"),
        ("sources = [\"stim\"]", "sources = []", "sources"),
        ("purpose = \"stimulate\"", "purpose = \"other\"", "purpose"),
        (
            "detectors = [\"cam\"]",
            "detectors = [\"x\"]",
            "no detector",
        ),
        (
            "id = \"imaging\"",
            "id = \"stimulation\"",
            "second light path",
        ),
        ("action = [[0.45, 0.2], [0.50, 1.0]]\n", "", "action"),
    ] {
        let said = data.refused("trace", &good.replace(from, to), json!({}));
        assert!(said.contains(why), "{to}: {said}");
    }
    let none = good
        .split("[[light_path]]")
        .next()
        .expect("text")
        .to_owned();
    assert!(
        data.refused("separation", &none, json!({}))
            .contains("light_path")
    );
    // An imported action, kept by embed.
    data.import("opsin-action", &[(450.0, 0.2), (500.0, 1.0)], "actuator");
    let imported = good.replace(
        "action = [[0.45, 0.2], [0.50, 1.0]]\nsource = \"made up\"",
        "curve = \"opsin-action\"",
    );
    let path = data.write("shared.optobench", &imported);
    let r = data
        .run("separation", json!({ "path": path }))
        .expect("run");
    near(&r["paths"][0]["actuators"][0]["share"], 0.6, 1e-9);
    data.run("embed", json!({ "path": path, "include_restricted": true }))
        .expect("embedded");
    let elsewhere = Scratch::new("checked-elsewhere");
    let alone = elsewhere
        .run("separation", json!({ "path": path }))
        .expect("runs alone");
    assert_eq!(alone["paths"][0]["actuators"], r["paths"][0]["actuators"]);
}

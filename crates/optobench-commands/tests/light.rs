//! M21d and M21e: passive detectors, the light at the sample, and excitation light leaking
//! onto the detectors.
//!
//! Made-up curves and values; reference values worked out by hand, or by integrals this file
//! does itself. A Lambertian source under index n sends sin² θ = (NA / n)² of its light into a
//! cone of numerical aperture NA (∫ cos θ dΩ over the cone over that over the hemisphere).

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-light-{label}-{}", std::process::id()));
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

    fn import(&self, name: &str, rows: &[(f64, f64)], kind: &str) {
        let column = if kind == "filter" {
            "Transmission (0 to 1)"
        } else {
            "Value"
        };
        let body: String = rows.iter().map(|(w, v)| format!("{w},{v}\n")).collect();
        let file = self.write(
            &format!("{name}.csv"),
            &format!("Wavelength (nm),{column}\n{body}"),
        );
        self.run(
            "import-curve",
            json!({ "path": file, "name": name, "source": "made up", "kind": kind, "redistribute": true }),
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

const HEAD: &str = "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n[trace]\nsplit_cutoff = 1e-9\n";

/// A lamp along +x at hole (0, 0), 1 W, 2 mm across.
fn lamp(light: &str) -> String {
    format!(
        "{HEAD}[[source]]\nid = \"lamp\"\nkind = \"collimated\"\n{light}\npower_w = 1.0\ndiameter = 2.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n"
    )
}

/// A cube at hole (4, 0) that sends the lamp's light up; these optics in it.
fn cube(optics: &str) -> String {
    format!(
        "[[cube]]\nid = \"C\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\nexcitation_port = [-1, 0, 0]\n{optics}\n"
    )
}

/// An objective of NA 0.8 into water above the cube, and a sample of water from its focus.
fn microscope(more: &str) -> String {
    format!(
        "[[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\nfocal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
         [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 197.0\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\nlayers = [ {{ thickness = 5.0, material = 1.33 }} ]\n{more}\n"
    )
}

fn detector(id: &str, height: f64, axis: &str, more: &str) -> String {
    format!(
        "[[detector]]\nid = \"{id}\"\nhole = [4, 0]\nheight = {height}\naxis = {axis}\nsize = [24, 24]\npixels = [48, 48]\n{more}\n"
    )
}

const FLAT: &str = "spectrum_table = { points = [[0.45, 1.0], [0.50, 1.0]], source = \"made up\" }";
const PLAIN: &str = "beamsplitter = { reflectance = 0.6, transmittance = 0.3 }";

#[test]
fn a_passive_detector_changes_nothing_and_reads_what_goes_through() {
    let data = Scratch::new("passive");
    for light in ["wavelength_um = 0.5", FLAT] {
        let base = lamp(light)
            + &cube(PLAIN)
            + &microscope("")
            + &detector("end", 203.0, "[0, 0, 1]", "")
            + &detector("down", -25.0, "[0, 0, -1]", "");
        let without = data.on("trace", &base, json!({}));
        let watch = detector("watch", 130.0, "[0, 0, 1]", "passive = true")
            // On the sample's own face, and in the sample.
            + &detector("face", 197.0, "[0, 0, 1]", "passive = true")
            + &detector("inside", 198.0, "[0, 0, 1]", "passive = true");
        let with = data.on("trace", &(base.clone() + &watch), json!({}));
        for key in ["ledger", "rays", "clipping", "footprints", "layers"] {
            assert_eq!(with[key], without[key], "{key}");
        }
        for k in 0..2 {
            assert_eq!(with["detectors"][k], without["detectors"][k]);
        }
        for k in 2..5 {
            near(&with["detectors"][k]["power_w"], 0.6, 1e-12);
            near(&with["detectors"][k]["light"]["power_w"], 0.6, 1e-12);
            assert_eq!(
                number(&with["detectors"][k]["light"]["backward"]["power_w"]),
                0.0
            );
        }
        // Where it stands, an ordinary detector reads the same.
        let stopped = data.on(
            "trace",
            &(base + &detector("watch", 130.0, "[0, 0, 1]", "")),
            json!({}),
        );
        assert_eq!(
            stopped["detectors"][2]["power_w"],
            with["detectors"][2]["power_w"]
        );
        assert_eq!(
            stopped["detectors"][2]["centroid_mm"],
            with["detectors"][2]["centroid_mm"]
        );
    }
    // Both ways apart: a mirror sends the light back through it.
    let mirror = "[[element]]\nid = \"M\"\nkind = \"mirror\"\nhole = [4, 0]\nheight = 160.0\naxis = [0, 0, -1]\ndiameter = 25.0\nclear_aperture = 24.0\n";
    let text = lamp("wavelength_um = 0.5")
        + &cube(PLAIN)
        + mirror
        + &detector("watch", 130.0, "[0, 0, 1]", "passive = true");
    let r = data.on("trace", &text, json!({}));
    near(&r["detectors"][0]["light"]["power_w"], 0.6, 1e-12);
    near(
        &r["detectors"][0]["light"]["backward"]["power_w"],
        0.6,
        1e-12,
    );
    let both = data.write(
        "both.optobench",
        &(text.clone() + &detector("x", 120.0, "[0, 0, 1]", "passive = true\nreturning = true")),
    );
    assert!(
        data.run("trace", json!({ "path": both }))
            .is_err_and(|e| e.contains("both ways"))
    );
}

#[test]
fn light_is_summed_up_by_wavelength() {
    let data = Scratch::new("summary");
    data.import(
        "camera",
        &[(400.0, 0.2), (480.0, 0.8), (490.0, 0.8)],
        "detector",
    );
    let camera = detector(
        "cam",
        130.0,
        "[0, 0, 1]",
        "quantum_efficiency = { curve = \"camera\" }",
    );
    let r = data.on("trace", &(lamp(FLAT) + &cube(PLAIN) + &camera), json!({}));
    let light = &r["detectors"][0]["light"];
    near(&light["power_w"], 0.6, 1e-12);
    // Flat over 450 to 500 nm.
    near(&light["mean_wavelength_nm"], 475.0, 1e-9);
    // Photons: P λ̄ / (h c), λ̄ the mean for a flat spectrum.
    let hc = 6.626_070_15e-34 * 299_792_458.0;
    near(&light["photons_per_s"], 0.6 * 475e-9 / hc, 1e-9);
    // Counted: 0.2 + 0.6 (λ − 400)/80 from 450 to 480 nm, 0.8 to 490, none above.
    let q = |w: f64| {
        if w <= 480.0 {
            0.2 + 0.6 * (w - 400.0) / 80.0
        } else {
            0.8
        }
    };
    let n = 4000;
    let photons: f64 = (0..n)
        .map(|k| 450.0 + 40.0 * (f64::from(k) + 0.5) / f64::from(n))
        .map(|w| q(w) * w * 1e-9)
        .sum::<f64>()
        * 40.0
        / f64::from(n)
        * (0.6 / 50.0)
        / hc;
    near(&light["counted"]["photons_per_s"], photons, 1e-4);
    // The response ends at 490 nm: a fifth of the light lies beyond it, apart.
    near(&light["outside_response"]["w"], 0.6 * 0.2, 1e-4);
    // The graph: 0.6 W over 50 nm.
    let path = data.write("g.optobench", &(lamp(FLAT) + &cube(PLAIN) + &camera));
    let g = data
        .run("graph", json!({ "path": path, "of": "detector-spectrum" }))
        .expect("drawn");
    let said = g["graph"].to_string();
    assert!(said.contains("lamp") && said.contains("W/nm"), "{said}");
    // Embedded, the response needs no library.
    data.run("embed", json!({ "path": path }))
        .expect("embedded");
    let elsewhere = Scratch::new("summary-elsewhere");
    let alone = elsewhere
        .run("trace", json!({ "path": path }))
        .expect("traces alone");
    assert_eq!(alone["detectors"][0]["light"]["counted"], light["counted"]);
}

/// T between points in optical density, as the curves are read.
fn at(rows: &[(f64, f64)], w: f64) -> f64 {
    let k = rows.partition_point(|r| r.0 < w).clamp(1, rows.len() - 1);
    let ((w0, t0), (w1, t1)) = (rows[k - 1], rows[k]);
    t0 * (t1 / t0).powf((w - w0) / (w1 - w0))
}

#[test]
fn the_light_at_the_sample_is_the_curves_folded_by_hand() {
    let data = Scratch::new("sample");
    let ex = [
        (400.0, 1e-5),
        (450.0, 0.02),
        (460.0, 0.9),
        (480.0, 0.85),
        (490.0, 1e-4),
        (700.0, 1e-6),
    ];
    let bs = [(400.0, 0.03), (485.0, 0.05), (510.0, 0.95), (700.0, 0.93)];
    data.import("ex", &ex, "filter");
    data.import("bs", &bs, "filter");
    let led = [
        (440.0, 0.0),
        (455.0, 0.4),
        (470.0, 1.0),
        (490.0, 0.3),
        (520.0, 0.0),
    ];
    let light = "spectrum_table = { points = [[0.44, 0.0], [0.455, 0.4], [0.47, 1.0], [0.49, 0.3], [0.52, 0.0]], source = \"made up\" }";
    let dye = "[[fluorophore]]\nid = \"dye\"\nsource = \"made up\"\nquantum_yield = 0.5\nlifetime_ns = 4.0\none_photon_cross_section_cm2 = [[0.44, 1e-16], [0.48, 3e-16], [0.5, 2e-16]]\n";
    let text = lamp(light)
        + &cube("exciter = { curve = \"ex\" }\nbeamsplitter = { curve = \"bs\" }")
        + &microscope("")
        + &detector("at", 196.5, "[0, 0, 1]", "passive = true")
        + dye;
    let r = data.on("illumination", &text, json!({ "band_nm": [460, 480] }));
    assert_eq!(r["detector"], "at");
    let s = &r["sources"][0];
    // By hand, in steps of 0.005 nm.
    let source = |w: f64| {
        let k = led.partition_point(|r| r.0 < w).clamp(1, led.len() - 1);
        let ((w0, v0), (w1, v1)) = (led[k - 1], led[k]);
        v0 + (v1 - v0) * (w - w0) / (w1 - w0)
    };
    let cross = |w: f64| {
        if w < 480.0 {
            1e-16 + 2e-16 * (w - 440.0) / 40.0
        } else {
            3e-16 - 1e-16 * (w - 480.0) / 20.0
        }
    };
    let (mut total, mut arriving, mut inside, mut moment, mut rate) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let step = 0.005;
    let mut w = 440.0 + step / 2.0;
    while w < 520.0 {
        let launched = source(w);
        total += launched;
        let here = launched * at(&ex, w) * (1.0 - at(&bs, w));
        arriving += here;
        moment += here * w;
        if (460.0..=480.0).contains(&w) {
            inside += here;
        }
        // cm² to mm²; the dye's table ends at 500 nm.
        if w <= 500.0 {
            rate += here * cross(w) * 100.0 * w * 1e-9 / (6.626_070_15e-34 * 299_792_458.0);
        }
        w += step;
    }
    // Steps of at most 0.05 in ln T: an exponential is right to 0.05² / 12 = 2e-4.
    near(&s["power_w"], arriving / total, 5e-4);
    near(&s["share_of_launched"], arriving / total, 5e-4);
    near(&s["mean_wavelength_nm"], moment / arriving, 1e-5);
    near(&s["band_share"], inside / arriving, 5e-4);
    // The rate of a molecule at the greatest irradiance.
    let peak = number(&s["peak_irradiance_w_per_mm2"]);
    let expected = peak * rate / arriving;
    near(&s["excitation"][0]["peak_rate_per_s"], expected, 1e-3);
    near(&s["excitation"][0]["saturation"], expected * 4e-9, 1e-3);
    // The exciter's own band at half its greatest T, and what lies outside it.
    assert_eq!(s["exciter"]["id"], "C_exciter");
    let half =
        |a: (f64, f64), b: (f64, f64)| a.0 + (0.45f64 / a.1).ln() / (b.1 / a.1).ln() * (b.0 - a.0);
    let (low, high) = (half(ex[1], ex[2]), half(ex[3], ex[4]));
    near(&s["exciter"]["bands_nm"][0][0], low, 1e-6);
    near(&s["exciter"]["bands_nm"][0][1], high, 1e-6);
    let (mut out, mut all, mut w) = (0.0, 0.0, 440.0 + step / 2.0);
    while w < 520.0 {
        let here = source(w) * at(&ex, w) * (1.0 - at(&bs, w));
        all += here;
        if !(low..=high).contains(&w) {
            out += here;
        }
        w += step;
    }
    near(&s["exciter"]["share_outside"], out / all, 2e-2);
}

#[test]
fn two_filters_and_a_reflector_leak_as_by_hand() {
    let data = Scratch::new("leak");
    // Absorbing filters of OD 6 each, a beamsplitter of R 0.98 and T 0.02, and a window with
    // one bare face of index 1.5: R = 0.04 (Fresnel; E. Hecht, Optics, ch. 4).
    let optics = "exciter = { coating = { reflectance = 0, transmittance = 1e-6 } }\n\
        beamsplitter = { reflectance = 0.98, transmittance = 0.02 }\n\
        emitter = { coating = { reflectance = 0, transmittance = 1e-6 } }";
    let window = "[[element]]\nid = \"W\"\nkind = \"filter\"\ncoatings = [\"uncoated\", \"ideal\"]\nmaterial = 1.5\nhole = [4, 0]\nheight = 130.0\naxis = [0, 0, 1]\n";
    let text = |light: &str| {
        lamp(light) + &cube(optics) + window + &detector("cam", -25.0, "[0, 0, -1]", "")
    };
    let leak = 1e-6 * 0.98 * 0.04 * 0.02 * 1e-6;
    for light in ["wavelength_um = 0.5", FLAT] {
        let r = data.on(
            "leak",
            &text(light),
            json!({ "signal_w": 1e-15, "ratio": 100 }),
        );
        let s = &r["sources"][0];
        let d = &s["detectors"][0];
        near(&d["reflected"]["power_w"], leak, 1e-9);
        near(&d["leak_w"], leak, 1e-9);
        near(&d["leak_od"], -leak.log10(), 1e-9);
        assert_eq!(number(&d["scattered"]["power_w"]), 0.0);
        // Not a bound, and nothing was cut off on the way.
        assert_eq!(d["reflected"]["od_is_lower_bound"], false);
        assert_eq!(number(&s["below_cutoff_w"]), 0.0);
        // What held it back, in order.
        let blocking = d["reflected"]["blocking"].as_array().expect("a list");
        let said: Vec<(&str, &str)> = blocking
            .iter()
            .map(|b| {
                (
                    b["id"].as_str().unwrap_or(""),
                    b["by"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("C_exciter", "passing"),
                ("C_beamsplitter", "reflecting"),
                ("C_beamsplitter", "passing"),
                ("C_emitter", "passing"),
            ]
        );
        for (b, share) in blocking.iter().zip([1e-6, 0.98, 0.02, 1e-6f64]) {
            near(&b["od"], -share.log10(), 1e-9);
        }
        // 100 times the leak, against a signal of 1e-15 W.
        near(&d["needed_od"], (100.0 * leak / 1e-15).log10(), 1e-9);
    }
    // An ordinary cutoff would lose it.
    let r = data.on(
        "leak",
        &text("wavelength_um = 0.5"),
        json!({ "cutoff": 1e-6 }),
    );
    assert_eq!(number(&r["sources"][0]["detectors"][0]["leak_w"]), 0.0);
    assert!(number(&r["sources"][0]["below_cutoff_w"]) > 0.0);
}

#[test]
fn a_diffuse_sample_sends_a_lambertians_share_into_the_objective() {
    let data = Scratch::new("diffuse");
    let diffuse = "diffuse_reflectance = { value = 0.2, layer = 1, source = \"made up\" }";
    let text = |light: &str, diffuse: &str| {
        lamp(light)
            + &cube(PLAIN)
            + &microscope(diffuse)
            + &detector("cam", -25.0, "[0, 0, -1]", "")
    };
    let cone = (0.8f64 / 1.33).powi(2);
    for light in ["wavelength_um = 0.5", FLAT] {
        let r = data.on("leak", &text(light, diffuse), json!({}));
        let s = &r["sources"][0];
        let scattering = &s["scattering"][0];
        near(&scattering["entering_w"], 0.6, 1e-12);
        near(&scattering["back_w"], 0.6 * 0.2, 1e-12);
        near(&scattering["followed_w"], 0.6 * 0.2 * cone, 1e-12);
        let d = &s["detectors"][0];
        // All of the cone goes through the objective and 0.3 of it through the beamsplitter.
        near(&d["scattered"]["power_w"], 0.6 * 0.2 * cone * 0.3, 1e-9);
        assert_eq!(number(&d["direct"]["power_w"]), 0.0);
        // The beamsplitter's two parts are in the account.
        let blocking = &d["scattered"]["blocking"];
        near(&blocking[0]["od"], -0.6f64.log10(), 1e-9);
        near(&blocking[1]["od"], -0.3f64.log10(), 1e-9);
    }
    // Over wavelength: 0.1 at 450 to 0.3 at 480 nm, unknown beyond: of a flat spectrum 30 of
    // 50 nm scatter 0.2 on average.
    let table = "diffuse_reflectance = { value = [[0.45, 0.1], [0.48, 0.3]], layer = 1, source = \"made up\" }";
    let r = data.on("leak", &text(FLAT, table), json!({}));
    let scattering = &r["sources"][0]["scattering"][0];
    near(&scattering["back_w"], 0.6 * 0.6 * 0.2, 1e-4);
    near(&scattering["outside_w"], 0.6 * 0.4, 1e-4);
    // Without it there is nothing, and the trace itself never follows it.
    let r = data.on("leak", &text(FLAT, ""), json!({}));
    assert_eq!(r["sources"][0]["scattering"], json!([]));
    assert_eq!(
        data.on("trace", &text(FLAT, diffuse), json!({}))["ledger"],
        data.on("trace", &text(FLAT, ""), json!({}))["ledger"]
    );
    for (wrong, why) in [
        (
            "diffuse_reflectance = { value = 1.2, layer = 1, source = \"x\" }",
            "0 to 1",
        ),
        (
            "diffuse_reflectance = { value = 0.2, layer = 2, source = \"x\" }",
            "from 1 to 1",
        ),
        ("diffuse_reflectance = { value = 0.2, layer = 1 }", "source"),
    ] {
        let path = data.write("wrong.optobench", &text(FLAT, wrong));
        let said = data
            .run("leak", json!({ "path": path }))
            .expect_err("refused");
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn a_leak_that_rests_on_a_floor_is_a_bound() {
    let data = Scratch::new("floor");
    // T on a plateau of 1e-5 up to 475 nm (the floor), 0.1 above: in the emitter.
    data.import(
        "em",
        &[
            (400.0, 1e-5),
            (440.0, 1e-5),
            (474.9, 1e-5),
            (475.1, 0.1),
            (700.0, 0.1),
        ],
        "filter",
    );
    let text = |light: &str| {
        lamp(light)
            + &cube(
                "beamsplitter = { reflectance = 0.6, transmittance = 0.3 }\nemitter = { curve = \"em\" }",
            )
            + &microscope("diffuse_reflectance = { value = 0.2, layer = 1, source = \"made up\" }")
            + &detector("cam", -25.0, "[0, 0, -1]", "")
    };
    let way = |light: &str| {
        data.on("leak", &text(light), json!({}))["sources"][0]["detectors"][0]["scattered"].clone()
    };
    let bound = way("wavelength_um = 0.46");
    assert_eq!(bound["od_is_lower_bound"], true);
    near(&bound["floor_share"], 1.0, 1e-12);
    let exact = way("wavelength_um = 0.48");
    assert_eq!(exact["od_is_lower_bound"], false);
    // A flat spectrum over both: half of it at 1e-5 and half at 0.1.
    let mixed = way(FLAT);
    assert_eq!(mixed["od_is_lower_bound"], true);
    near(&mixed["floor_share"], 1e-5 / (1e-5 + 0.1), 3e-2);
    for wrong in [
        json!({ "ratio": 10 }),
        json!({ "rings": 0 }),
        json!({ "cutoff": 2 }),
        json!({ "source": "x" }),
    ] {
        let mut p = wrong;
        p["path"] = json!(data.write("design.optobench", &text(FLAT)));
        assert!(data.run("leak", p).is_err());
    }
}

#[test]
fn reflectors_facing_each_other_and_light_below_the_cutoff_are_told() {
    let data = Scratch::new("told");
    // Ideal filters reflect what they do not pass; a mirror across the cube returns it all,
    // so the light goes back and forth without end. Each ray's branches are capped, the
    // rest is booked as unfollowed, and the power still adds up.
    let ideal = "exciter = { coating = { pass_um = [[0.46, 0.48]] } }\n\
        beamsplitter = { coating = { pass_um = [[0.5, \"inf\"]] } }\n\
        emitter = { coating = { pass_um = [[0.51, 0.54]] } }";
    let mirror = "[[element]]\nid = \"M\"\nkind = \"mirror\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, -1]\ndiameter = 25.4\nclear_aperture = 22.9\n";
    let light = "spectrum_table = { points = [[0.40, 1.0], [0.60, 1.0]], source = \"made up\" }";
    let looped = lamp(light) + &cube(ideal) + mirror + &detector("cam", -25.0, "[0, 0, -1]", "");
    let r = data.on("leak", &looped, json!({}));
    let s = &r["sources"][0];
    assert!(number(&s["unfollowed_w"]) > 0.0, "{s}");
    let said = r["warnings"].as_array().expect("warnings");
    assert!(
        said.iter().any(|w| w
            .as_str()
            .is_some_and(|w| w.contains("reflectors face each other"))),
        "{said:?}"
    );
    let t = data.on(
        "trace",
        &looped.replace("split_cutoff = 1e-9", "split_cutoff = 1e-15"),
        json!({}),
    );
    let ledger = &t["ledger"];
    assert!(number(&ledger["unfollowed_w"]) > 0.0);
    assert!(number(&ledger["imbalance_w"]).abs() <= 1e-9 * number(&ledger["launched_w"]));
    assert!(
        t["warnings"].as_array().is_some_and(|w| w
            .iter()
            .any(|w| w.as_str().is_some_and(|w| w.contains("unfollowed_w")))),
        "{}",
        t["warnings"]
    );
    // A weak reflector instead: what comes back falls below the cutoff before it reaches
    // the camera, and the report says that it might have mattered.
    let weak = "[[element]]\nid = \"R\"\nkind = \"filter\"\ncoating = { reflectance = 1e-6, transmittance = 0.0 }\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, -1]\n";
    let text = lamp(light) + &cube(ideal) + weak + &detector("cam", -25.0, "[0, 0, -1]", "");
    let r = data.on("leak", &text, json!({}));
    assert!(number(&r["sources"][0]["below_cutoff_w"]) > 0.0);
    assert!(
        r["warnings"][0]
            .as_str()
            .is_some_and(|w| w.contains("lower `cutoff`")),
        "{}",
        r["warnings"]
    );
    // Followed further, the light is found and nothing is said.
    let r = data.on("leak", &text, json!({ "cutoff": 1e-30 }));
    assert!(number(&r["sources"][0]["detectors"][0]["leak_w"]) > 0.0);
    assert_eq!(r["warnings"], json!([]), "{}", r["warnings"]);
}

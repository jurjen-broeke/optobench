//! M21c: sources with a continuous spectrum or a line width, and polarised ones.
//!
//! Made-up curves and spectra. Reference values: integrals worked out by hand, or the same
//! design traced with one-wavelength sources at the grid's own wavelengths, which rests on
//! none of the code that carries a spectrum along a ray.

use std::path::PathBuf;

use optobench_commands::Registry;
use optobench_io::scene_file::{self, Lookups};
use optobench_library::Library;
use optobench_scene::Scene;
use optobench_trace::coating::{AngleShift, CoatingCurve};
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-spectra-{label}-{}", std::process::id()));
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

fn close(v: f64, expected: f64, by: f64) {
    assert!((v - expected).abs() <= by, "{v} instead of {expected}");
}

/// Made-up curves: an exciter and a dichroic with slopes, one that moves with the angle,
/// and an s and p pair.
fn curve(name: &str) -> Result<CoatingCurve, String> {
    let rows: &[(f64, f64)] = match name {
        "ex" => &[
            (0.40, 1e-5),
            (0.45, 0.02),
            (0.46, 0.9),
            (0.48, 0.85),
            (0.49, 1e-4),
            (0.70, 1e-6),
        ],
        "bs" | "moving" => &[(0.40, 0.03), (0.485, 0.05), (0.51, 0.95), (0.70, 0.93)],
        "s" => &[(0.40, 0.1), (0.70, 0.1)],
        "p" => &[(0.40, 0.7), (0.70, 0.7)],
        "half" => &[(0.40, 0.4), (0.70, 0.4)],
        _ => return Err(format!("no curve `{name}`")),
    };
    let c = CoatingCurve::new(rows.iter().map(|&(w, t)| (w, 1.0 - t, t)).collect())
        .map_err(|e| format!("{e:?}"))?;
    if name == "moving" {
        return c
            .with_angle_shift(AngleShift {
                angle: 45f64.to_radians(),
                effective_index: 1.8,
            })
            .map_err(|e| format!("{e:?}"));
    }
    Ok(c)
}

fn scene_of(text: &str) -> Result<Scene, String> {
    let library = Library::default();
    let materials = |name: &str| optobench_io::store::material(None, name);
    scene_file::parse_with(
        text,
        &Lookups {
            materials: &materials,
            curves: &curve,
            spectra: &scene_file::no_spectra,
            library: &library,
        },
    )
    .map_err(|e| e.to_string())
}

fn scene(text: &str) -> Scene {
    scene_of(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// A table layout: a source of 1 W with these keys along +x, and these items after it.
fn design(light: &str, items: &str) -> String {
    format!(
        "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n[trace]\nsplit_cutoff = 1e-12\n\
         [[source]]\nid = \"S\"\nkind = \"collimated\"\n{light}\npower_w = 1.0\ndiameter = 4.0\nrings = 2\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[detector]]\nid = \"up\"\nhole = [4, 0]\nheight = 175.0\naxis = [0, 0, 1]\nsize = [30, 30]\npixels = [8, 8]\n\
         [[detector]]\nid = \"on\"\nhole = [8, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [30, 30]\npixels = [8, 8]\n{items}"
    )
}

const LED: &str = "spectrum_table = { points = [[0.44, 0.0], [0.455, 0.4], [0.47, 1.0], [0.49, 0.3], [0.52, 0.0]], source = \"made up\" }";

/// Filters of a constant index (1.5), so every wavelength goes the same way.
fn filters(dichroic: &str) -> String {
    format!(
        "[[element]]\nid = \"E\"\nkind = \"filter\"\ncurve = \"ex\"\nmaterial = 1.5\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[element]]\nid = \"B\"\nkind = \"beamsplitter\"\ncurve = \"{dichroic}\"\nmaterial = 1.5\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n"
    )
}

fn balanced(scene: &Scene) -> optobench_scene::SceneTrace {
    let t = scene.trace().expect("traces");
    assert!(
        t.ledger.imbalance().abs() <= 1e-9 * t.ledger.launched,
        "{:?}",
        t.ledger
    );
    t
}

#[test]
fn a_carried_spectrum_is_every_wavelength_traced_alone() {
    for dichroic in ["bs", "moving"] {
        let whole = balanced(&scene(&design(LED, &filters(dichroic))));
        close(whole.ledger.launched, 1.0, 1e-12);
        let source = scene(&design(LED, "")).sources[0]
            .table
            .clone()
            .expect("a table");
        // The spectrum's own integral by its trapezoids (nm).
        let integral: f64 = source
            .points
            .windows(2)
            .map(|w| 0.5 * (w[0].1 + w[1].1) * (w[1].0 - w[0].0) * 1e3)
            .sum();
        for (index, id) in ["up", "on"].iter().enumerate() {
            let arrived = &whole.detectors[index].spectra;
            assert_eq!(arrived.len(), 1, "{id}");
            let nodes = &arrived[0].nodes;
            assert!(nodes.len() > 70);
            // They add up to what the detector got.
            let sum: f64 = nodes.iter().map(|n| n.1).sum();
            close(sum, whole.detectors[index].power, 1e-12);
            // A sample of the nodes, each traced alone.
            for (k, &(w, power, width)) in nodes.iter().enumerate() {
                assert!(k == 0 || w > nodes[k - 1].0);
                if k % 7 != 3 {
                    continue;
                }
                let alone = balanced(&scene(&design(
                    &format!("wavelength_um = {w}"),
                    &filters(dichroic),
                )));
                let expected = alone.detectors[index].power * source.at(w) * width / integral;
                assert!(
                    (power - expected).abs() <= 1e-9 * expected.max(1e-12),
                    "{dichroic} {id} at {w}: {power} instead of {expected}"
                );
            }
        }
    }
}

#[test]
fn ideal_filters_cut_a_spectrum_as_by_hand() {
    // Flat over 450 to 500 nm; a band of 460 to 480 passing 0.95, OD 4 outside.
    let flat = "spectrum_table = { points = [[0.45, 2.0], [0.50, 2.0]], source = \"made up\" }";
    let band = "[[element]]\nid = \"F\"\nkind = \"filter\"\ncoating = { pass_um = [[0.46, 0.48]], transmittance = 0.95, blocking_od = 4 }\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n";
    let t = balanced(&scene(&design(flat, band)));
    // The edges are resolved to 1e-4 nm of 50.
    close(
        t.detectors[1].power,
        (20.0 * 0.95 + 30.0 * 1e-4) / 50.0,
        5e-6,
    );
    // A triangle, 0 at 450 and 500 and 1 at 470: the part above 480 is
    // ½ · 20 · (20/30) of ½ · 50.
    let triangle =
        "spectrum_table = { points = [[0.45, 0], [0.47, 1], [0.50, 0]], source = \"made up\" }";
    let long = band.replace("[[0.46, 0.48]], transmittance = 0.95", "[[0.48, \"inf\"]]");
    let t = balanced(&scene(&design(triangle, &long)));
    let above = 0.5 * 20.0 * (20.0 / 30.0) / 25.0;
    close(t.detectors[1].power, above + (1.0 - above) * 1e-4, 1e-5);
}

#[test]
fn the_bands_chosen_do_not_matter_without_dispersion_and_little_with_it() {
    let with_step = |step: &str, items: &str| {
        let light = LED.replace("source =", &format!("step_nm = {step}, source ="));
        balanced(&scene(&design(&light, items)))
    };
    let coarse = with_step("100", &filters("bs"));
    let fine = with_step("2", &filters("bs"));
    assert!(fine.records.len() > 5 * coarse.records.len());
    for k in 0..2 {
        let (a, b) = (coarse.detectors[k].power, fine.detectors[k].power);
        // Bands' edges are nodes too, so other bands sum other points of the same curves:
        // the same to far below what the nodes resolve (2e-4 where a curve is steep).
        assert!((a - b).abs() <= 2e-6 * a, "{a} {b}");
    }
    // Through a bare window of fused silica the power follows the index. A band is traced
    // at its mean wavelength, so what is left is of second order: 2 T (dR/dn) n″ σ² / 2,
    // some 1e-5 for the whole spectrum in one band (n″ ≈ 0.4 µm⁻², σ ≈ 15 nm,
    // dR/dn = 4 (n − 1)/(n + 1)³ = 0.12), and falling with the band's width squared. The
    // differences are reported here, not references.
    let window = "[[element]]\nid = \"W\"\nkind = \"filter\"\ncoatings = [\"uncoated\", \"uncoated\"]\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n";
    let power = |step: &str| with_step(step, window).detectors[1].direct_power;
    let fine = power("1");
    let one = (power("100") - fine).abs();
    let default = (power("20") - fine).abs();
    assert!(one > 5e-6 && one < 5e-5, "{one}");
    assert!(default < one / 5.0, "{default} of {one}");
}

#[test]
fn light_partly_outside_a_curve_is_booked() {
    // Flat over 680 to 720 nm; the curves end at 700.
    let flat = "spectrum_table = { points = [[0.68, 1.0], [0.72, 1.0]], source = \"made up\" }";
    let t = balanced(&scene(&design(flat, &filters("bs"))));
    close(t.ledger.outside_curves, 0.5, 0.02);
    let u = &t.curves[0];
    assert_eq!(u.id, "E");
    let (low, high) = u.outside.expect("outside");
    assert!(low > 0.7 && low < 0.7011 && (high - 0.72).abs() < 1e-12);
    // All of it outside.
    let t = balanced(&scene(&design(
        &flat.replace("0.68", "0.75").replace("0.72", "0.78"),
        &filters("bs"),
    )));
    close(t.ledger.outside_curves, 1.0, 1e-12);
    close(t.detectors[0].power + t.detectors[1].power, 0.0, 0.0);
}

#[test]
fn a_laser_line_has_its_width() {
    let line = "wavelength_um = 0.5\nline_width_nm = 2.0";
    let longpass = |edge: f64| {
        format!(
            "[[element]]\nid = \"F\"\nkind = \"filter\"\ncoating = {{ pass_um = [[{edge}, \"inf\"]], blocking_od = 20 }}\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n"
        )
    };
    let passed = |edge: f64| balanced(&scene(&design(line, &longpass(edge)))).detectors[1].power;
    // Half above its centre; above half its FWHM ½ erfc(√ln 2) = 0.1195 (the Gaussian's
    // FWHM is 2 √(2 ln 2) σ).
    close(passed(0.5), 0.5, 2e-4);
    close(passed(0.501), 0.119_50, 2e-3);
}

#[test]
fn polarised_light_takes_its_own_curve() {
    let pair = "[[element]]\nid = \"B\"\nkind = \"beamsplitter\"\ncurve = { s = \"s\", p = \"p\" }\nmaterial = 1.5\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n";
    let single = "wavelength_um = 0.5";
    for light in [single, LED] {
        for (polarization, t) in [
            ("\npolarization = \"s\"", 0.1),
            ("\npolarization = \"p\"", 0.7),
            ("", 0.4),
        ] {
            let r = balanced(&scene(&design(&format!("{light}{polarization}"), pair)));
            close(r.detectors[1].direct_power, t, 1e-12);
            close(r.detectors[0].direct_power, 1.0 - t, 1e-12);
            assert!(r.curves[0].averaged.is_none());
        }
    }
    // Only an average: used, with what it may be.
    let average = pair.replace("{ s = \"s\", p = \"p\" }", "\"half\"");
    let r = balanced(&scene(&design(
        "wavelength_um = 0.5\npolarization = \"s\"",
        &average,
    )));
    close(r.detectors[1].direct_power, 0.4, 1e-12);
    let (w, reflected, transmitted) = r.curves[0].averaged.expect("told");
    close(w, 0.5, 0.0);
    close(reflected, 0.6, 1e-12);
    close(transmitted, 0.4, 1e-12);
    // Light without a polarisation, or square to the curve, has nothing to tell.
    let r = balanced(&scene(&design(single, &average)));
    assert!(r.curves[0].averaged.is_none());
    let square = average.replace("axis = [1, 0, -1]", "axis = [1, 0, 0]");
    let r = balanced(&scene(&design(
        "wavelength_um = 0.5\npolarization = \"s\"",
        &square,
    )));
    assert!(r.curves[0].averaged.is_none());
}

#[test]
fn spectra_are_imported_named_and_embedded() {
    let data = Scratch::new("import");
    let file = data.write(
        "led.csv",
        "Wavelength (nm),Power\n440,0\n455,0.4\n470,1\n490,0.3\n520,0\n",
    );
    data.run(
        "import-curve",
        json!({ "path": file, "name": "led-470", "source": "made up", "kind": "source", "redistribute": true }),
    )
    .expect("imported");
    let text = design("spectrum_table = { curve = \"led-470\" }", "");
    let path = data.write("design.optobench", &text);
    let r = data.run("trace", json!({ "path": path })).expect("traced");
    close(number(&r["ledger"]["detected_w"]), 1.0, 1e-12);
    data.run("embed", json!({ "path": path }))
        .expect("embedded");
    let elsewhere = Scratch::new("import-elsewhere");
    let alone = elsewhere
        .run("trace", json!({ "path": path }))
        .expect("traces alone");
    assert_eq!(alone["detectors"], r["detectors"]);
    assert_eq!(
        alone["embedded"][0],
        json!({ "kind": "spectrum", "name": "led-470", "library": "absent" })
    );
    // Several columns of values: the first is taken, and said; another by `columns`.
    let file = data.write(
        "two.csv",
        "wavelength,dye ex,dye em\n440,0.1,0.0\n450,0.2,0.5\n460,0.3,1.0\n",
    );
    let mut p = json!({ "path": file, "name": "two", "source": "made up", "kind": "source" });
    let r = data.run("import-curve", p.clone()).expect("imported");
    let said = r["curve"]["warnings"][0].as_str().expect("a warning");
    assert!(said.contains("`dye ex` was taken, not `dye em`"), "{said}");
    p["columns"] = json!(["wavelength", "skip", "transmittance"]);
    p["name"] = json!("two-em");
    let r = data.run("import-curve", p).expect("imported");
    assert_eq!(r["curve"]["warnings"], json!([]));
    // A filter's curve is no source's spectrum.
    let file = data.write(
        "f.csv",
        "Wavelength (nm),Transmission (0 to 1)\n400,0.1\n600,0.9\n",
    );
    data.run(
        "import-curve",
        json!({ "path": file, "name": "filter", "source": "made up" }),
    )
    .expect("imported");
    let wrong = data.write(
        "wrong.optobench",
        &design("spectrum_table = { curve = \"filter\" }", ""),
    );
    let said = data
        .run("trace", json!({ "path": wrong }))
        .expect_err("refused");
    assert!(said.contains("filter's"), "{said}");
    // The warning about an average is in the command's words.
    let file = data.write(
        "b.csv",
        "Wavelength (nm),Transmission (0 to 1)\n400,0.4\n600,0.4\n",
    );
    data.run(
        "import-curve",
        json!({ "path": file, "name": "half", "source": "made up", "angle_of_incidence_deg": 45 }),
    )
    .expect("imported");
    let path = data.write(
        "polarised.optobench",
        &design(
            "wavelength_um = 0.5\npolarization = \"p\"",
            "[[element]]\nid = \"B\"\nkind = \"beamsplitter\"\ncurve = \"half\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n",
        ),
    );
    let r = data.run("trace", json!({ "path": path })).expect("traced");
    let said = r["warnings"][0].as_str().expect("a warning");
    assert!(
        said.contains("R 0.6000 may be 0.2000 to 1.0000 (T 0.0000 to 0.8000)"),
        "{said}"
    );
}

#[test]
fn one_wavelength_calculations_refuse_a_spectrum() {
    let data = Scratch::new("refuse");
    let objective = "[[element]]\nid = \"O\"\nkind = \"objective\"\nhole = [6, 0]\nheight = 75.0\naxis = [1, 0, 0]\nfocal_length = 9\nna = 0.2\npupil_distance = 3\nworking_distance = 2\n";
    for light in [LED, "wavelength_um = 0.5\nline_width_nm = 1"] {
        let path = data.write("design.optobench", &design(light, objective));
        let said = data
            .run("psf", json!({ "path": path, "detector": "on" }))
            .expect_err("refused");
        assert!(said.contains("spectrum"), "{said}");
    }
    let pulsed = format!("{LED}\npulse = {{ repetition_rate_mhz = 80, width_fs = 120 }}");
    let said = scene_of(&design(&pulsed, "")).expect_err("refused");
    assert!(said.contains("one wavelength"), "{said}");
    for (light, why) in [
        (
            "wavelength_um = 0.5\nspectrum_table = { points = [[0.4, 1], [0.5, 1]], source = \"x\" }",
            "own wavelengths",
        ),
        (
            "spectrum_table = { points = [[0.4, 1]], source = \"x\" }",
            "two points",
        ),
        (
            "spectrum_table = { points = [[0.5, 1], [0.4, 1]], source = \"x\" }",
            "increasing",
        ),
        (
            "spectrum_table = { points = [[0.4, 0], [0.5, 0]], source = \"x\" }",
            "some light",
        ),
        (
            "spectrum_table = { points = [[0.4, 1], [0.5, 1]] }",
            "source",
        ),
        ("spectrum_table = { curve = \"nowhere\" }", "nowhere"),
        (
            "spectrum_table = { points = [[0.4, 1], [0.9, 1]], source = \"x\", step_nm = 0.01 }",
            "bands",
        ),
        ("line_width_nm = 1", "wavelength_um"),
        (
            "wavelength_um = 0.5\nline_width_nm = 1\nspectrum = [[0.5, 1]]",
            "one of",
        ),
        ("wavelength_um = 0.5\npolarization = \"x\"", "polarization"),
    ] {
        let said = scene_of(&design(light, "")).expect_err("refused");
        assert!(said.contains(why), "{light}: {said}");
    }
}

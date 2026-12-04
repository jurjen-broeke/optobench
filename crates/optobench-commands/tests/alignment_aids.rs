//! M24: aids to aligning a microscope, asked for by the user with a layout of their own.
//! Reference values by hand:
//!
//! - every source drawn: the rays drawn are shared out between the sources in turn;
//! - a dye's light drawn: from inside the layer it is excited in, towards the objective,
//!   within the cone it takes in, n sin θ ≤ NA;
//! - backfill: the beam's diameter in the pupil plane, 2√2 × its power-weighted RMS radius
//!   about its centroid, over the back aperture 2 f NA (a collimated beam along the axis
//!   crosses the pupil plane where it was launched, so the sums are over the launch
//!   points); an `objective`'s focal length and NA are its own keys;
//! - focus apart from alignment: a slide along an item's own axis focuses, a slide across
//!   it and a tilt align.

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-alignment-aids-{label}-{}",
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

const HEAD: &str =
    "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n";

/// An objective of f 9 mm and NA 0.8 (back aperture Ø 14.4 mm, its pupil at z = 150 on
/// hole [4, 0], x = 100) looking up at 20 µm of sample in index 1.33 at its focus.
const MICROSCOPE: &str = "[[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\n\
    focal_length = 9.0\nna = 0.8\npupil_distance = 45.0\nworking_distance = 2.0\nimmersion = 1.33\ndiameter = 30.0\n\
    [[element]]\nid = \"SA\"\nkind = \"sample\"\nhole = [4, 0]\nheight = 196.99\naxis = [0, 0, 1]\nabove = 1.33\nbelow = 1.33\n\
    layers = [ { thickness = 0.02, material = 1.33 } ]\n";

const BACK_APERTURE: f64 = 2.0 * 9.0 * 0.8;

/// A collimated beam up the objective's axis from below, Ø `diameter`, with `more` keys.
fn beam(diameter: f64, more: &str) -> String {
    format!(
        "[[source]]\nid = \"laser\"\nkind = \"collimated\"\nwavelength_um = 0.488\npower_w = 0.001\n\
         diameter = {diameter}\nrings = 12\nhole = [4, 0]\nheight = 100.0\naxis = [0, 0, 1]\n{more}\n"
    )
}

#[test]
fn every_source_is_drawn_whatever_the_first_launches() {
    // Two beams of hundreds of rays each and ten drawn: five of each, in turn. Before, the
    // first ten traced were drawn, all of the first source.
    let scratch = Scratch::new("sources");
    let traced = scratch
        .run(
            "trace",
            &format!(
                "{HEAD}[[source]]\nid = \"A\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 0.001\ndiameter = 2.0\nrings = 8\n\
                 hole = [0, 0]\nheight = 50.0\naxis = [1, 0, 0]\n\
                 [[source]]\nid = \"B\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 0.001\ndiameter = 2.0\nrings = 8\n\
                 hole = [0, 2]\nheight = 50.0\naxis = [1, 0, 0]\n"
            ),
            json!({ "ray_paths": 10 }),
        )
        .expect("traced");
    let sources: Vec<&str> = traced["ray_paths"]
        .as_array()
        .expect("paths")
        .iter()
        .map(|r| r["source"].as_str().expect("a source"))
        .collect();
    assert_eq!(sources, ["A", "B", "A", "B", "A", "B", "A", "B", "A", "B"]);
}

#[test]
fn a_dyes_light_is_drawn_from_where_it_is_excited_towards_the_objective() {
    // The beam is focused into the sample, whose dye gives off light around 568 nm. Drawn:
    // one bundle from the middle of what is excited, in the band of the emission's peak,
    // 3 rings over the cone: 1 + 6 + 12 + 18 rays.
    let scratch = Scratch::new("emission");
    let text = format!(
        "{HEAD}{}{MICROSCOPE}\
         [[fluorophore]]\nid = \"dye\"\ngaussian = {{ emission_nm = [568, 40], excitation_nm = [490, 30] }}\n\
         quantum_yield = 0.5\nextinction_coefficient = 50000\nconcentrations = [{{ sample = \"SA\", layer = 1, micromolar = 1 }}]\n",
        beam(4.0, "")
    );
    let traced = scratch
        .run("trace", &text, json!({ "ray_paths": 50 }))
        .expect("traced");
    let paths = traced["ray_paths"].as_array().expect("paths");
    let emitted: Vec<&Value> = paths.iter().filter(|r| r["emission"] == "dye").collect();
    assert_eq!(
        emitted.len(),
        37,
        "{} rays of the dye's light",
        emitted.len()
    );
    // The source's own rays are drawn as before, without `emission`.
    assert_eq!(paths.len() - emitted.len(), 50);
    let sine = 0.8 / 1.33;
    for r in emitted {
        assert_eq!(r["source"], "laser");
        // Within half a band (20 nm at most) of the peak.
        assert!((number(&r["wavelength_um"]) - 0.568).abs() <= 0.0101, "{r}");
        let points = r["points"].as_array().expect("points");
        let p: Vec<[f64; 3]> = points
            .iter()
            .map(|p| [0, 1, 2].map(|k| number(&p[k])))
            .collect();
        // From inside the layer (196.99 to 197.01, rounded to 1e-4), on the axis.
        assert!(p[0][2] >= 196.99 - 1e-4 && p[0][2] <= 197.01 + 1e-4, "{r}");
        assert!((p[0][0] - 100.0).hypot(p[0][1]) < 1e-3, "{r}");
        // Down towards the objective, within its cone in the sample.
        let d = [0, 1, 2].map(|k| p[1][k] - p[0][k]);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        assert!(d[2] < 0.0, "{r}");
        assert!(d[0].hypot(d[1]) / length <= sine + 1e-3, "{r}");
    }
}

/// The fill by hand from a collimated beam's launch points about x = 100: (fill, share
/// inside the back aperture, centroid's distance from the axis).
fn fill_by_hand(traced: &Value) -> (f64, f64, f64) {
    let mut list = Vec::new();
    for r in traced["ray_paths"].as_array().expect("paths") {
        let p = &r["points"][0];
        list.push((number(&p[0]) - 100.0, number(&p[1]), number(&r["power_w"])));
    }
    let power: f64 = list.iter().map(|c| c.2).sum();
    let cx = list.iter().map(|c| c.0 * c.2).sum::<f64>() / power;
    let cy = list.iter().map(|c| c.1 * c.2).sum::<f64>() / power;
    let r2 = list
        .iter()
        .map(|c| c.2 * ((c.0 - cx).powi(2) + (c.1 - cy).powi(2)))
        .sum::<f64>()
        / power;
    let inside = list
        .iter()
        .filter(|c| c.0.hypot(c.1) <= BACK_APERTURE / 2.0)
        .map(|c| c.2)
        .sum::<f64>()
        / power;
    (
        2.0 * 2f64.sqrt() * r2.sqrt() / BACK_APERTURE,
        inside,
        cx.hypot(cy),
    )
}

#[test]
fn backfill_is_the_beams_diameter_over_the_back_aperture() {
    let scratch = Scratch::new("backfill");
    // Ø 10 mm: underfilled, about 10 / 14.4; Ø 24 mm: overfilled, the part outside the
    // back opening stopped by the barrel's back ring just behind the pupil plane and still
    // counted where it would have crossed it; Ø 10 mm moved 1 mm across: off the axis by 1.
    for (diameter, more, offset) in [
        (10.0, "", 0.0),
        (24.0, "", 0.0),
        (
            10.0,
            "dof = [{ name = \"across\", kind = \"slide\", axis = [1, 0, 0], range = [-5.0, 5.0], value = 1.0 }]",
            1.0,
        ),
    ] {
        let traced = scratch
            .run(
                "trace",
                &format!("{HEAD}{}{MICROSCOPE}", beam(diameter, more)),
                json!({ "ray_paths": 100_000 }),
            )
            .expect("traced");
        let list = traced["backfill"].as_array().expect("a backfill");
        assert_eq!(list.len(), 1, "{list:?}");
        let b = &list[0];
        assert_eq!(b["objective"], "OBJ");
        assert_eq!(b["source"], "laser");
        assert!((number(&b["back_aperture_mm"]) - BACK_APERTURE).abs() < 1e-12);
        let (fill, inside, centre) = fill_by_hand(&traced);
        // The launch points are rounded to 1e-4 mm.
        assert!(
            (number(&b["fill_percent"]) / 100.0 - fill).abs() < 1e-5,
            "{b} against {fill} by hand"
        );
        assert!((number(&b["inside_share"]) - inside).abs() < 1e-9, "{b}");
        assert!((number(&b["offset_mm"]) - centre).abs() < 1e-4, "{b}");
        assert!((centre - offset).abs() < 1e-4, "{centre}");
        // An even disc's edge: the diameter, to the rings' sampling.
        assert!(
            (number(&b["beam_diameter_mm"]) / diameter - 1.0).abs() < 0.01,
            "{b}"
        );
        if diameter > BACK_APERTURE {
            assert!(inside < 1.0 && number(&b["fill_percent"]) > 100.0);
        } else {
            assert!((inside - 1.0).abs() < 1e-12 && number(&b["fill_percent"]) < 100.0);
        }
    }
}

#[test]
fn optimise_fills_the_back_aperture() {
    // A diverging source 50 mm behind the pupil, 5° half angle: about 8.7 mm across there.
    // Moved back along its axis until the beam fills the back aperture.
    let scratch = Scratch::new("backfill-merit");
    let text = format!(
        "{HEAD}[[source]]\nid = \"fibre\"\nkind = \"isotropic\"\nwavelength_um = 0.488\npower_w = 0.001\nhalf_angle_deg = 5.0\nrings = 8\n\
         hole = [4, 0]\nheight = 100.0\naxis = [0, 0, 1]\n\
         dof = [{{ name = \"back\", kind = \"slide\", axis = [0, 0, 1], range = [-60.0, 20.0] }}]\n\
         {MICROSCOPE}\
         [[merit]]\nkind = \"backfill\"\nobjective = \"OBJ\"\n"
    );
    let before = scratch.run("trace", &text, json!({})).expect("traced");
    let start = number(&before["backfill"][0]["fill_percent"]);
    assert!(start < 70.0, "{start}");
    let optimised = scratch
        .run("optimize", &text, json!({}))
        .expect("optimised");
    let back = number(&optimised["dofs"][0]["suggested"]);
    let after = scratch
        .run("trace", &text, json!({ "dofs": { "back": back } }))
        .expect("traced");
    let end = number(&after["backfill"][0]["fill_percent"]);
    assert!((end - 100.0).abs() < 0.1, "{end} % at {back} mm");
    assert_eq!(optimised["merit"][0]["unit"], "%");
    // A criterion is measured at a detector: backfill belongs in [[merit]].
    let refused = scratch
        .run(
            "optimize",
            &text,
            json!({ "merit": [{ "kind": "backfill", "objective": "NONE" }] }),
        )
        .expect_err("no such objective");
    assert!(refused.contains("no objective `NONE`"), "{refused}");
}

/// A collimated beam along +x through a plano-convex lens (f ≈ 50 mm) onto a detector,
/// the lens with `dofs`.
fn lens_bench(dofs: &str) -> String {
    format!(
        "{HEAD}[[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 0.001\ndiameter = 4.0\nrings = 4\n\
         hole = [0, 0]\nheight = 50.0\naxis = [1, 0, 0]\n\
         [[element]]\nid = \"L\"\nkind = \"lens\"\nsurfaces = [{{ radius = 25.0 }}, {{ radius = \"inf\" }}]\nthickness = [4.0]\nmaterial = [1.5]\ndiameter = 25.0\nclear_aperture = 22.0\n\
         hole = [2, 0]\nheight = 50.0\naxis = [1, 0, 0]\ndof = [{dofs}]\n\
         [[detector]]\nid = \"screen\"\nhole = [4, 0]\nheight = 50.0\naxis = [1, 0, 0]\nsize = [20, 20]\npixels = [8, 8]\n\
         [[merit]]\nkind = \"focus\"\ndetector = \"screen\"\n\
         [[merit]]\nkind = \"centring\"\ndetector = \"screen\"\n"
    )
}

#[test]
fn optimise_focuses_and_aligns_apart() {
    let scratch = Scratch::new("only");
    let text = lens_bench(
        "{ name = \"L_along\", kind = \"slide\", axis = [0, 0, 1], frame = \"local\", range = [-10.0, 10.0] },\
         { name = \"L_across\", kind = \"slide\", axis = [0, 1, 0], frame = \"local\", range = [-5.0, 5.0], value = 0.5 },\
         { name = \"L_tilt\", kind = \"tilt\", axis = [0, 1, 0], frame = \"local\", range = [-2.0, 2.0] }",
    );
    let moved = |only: &str| -> Vec<String> {
        let result = scratch
            .run("optimize", &text, json!({ "only": only }))
            .expect("optimised");
        assert_eq!(result["only"], only);
        result["dofs"]
            .as_array()
            .expect("dofs")
            .iter()
            .map(|d| d["name"].as_str().expect("a name").to_owned())
            .collect()
    };
    assert_eq!(moved("focus"), ["L_along"]);
    assert_eq!(moved("alignment"), ["L_across", "L_tilt"]);
    assert_eq!(moved("all"), ["L_along", "L_across", "L_tilt"]);
    // Without a DOF of the kind asked for, it says so.
    let across = lens_bench(
        "{ name = \"L_across\", kind = \"slide\", axis = [0, 1, 0], frame = \"local\", range = [-5.0, 5.0], value = 0.5 }",
    );
    let refused = scratch
        .run("optimize", &across, json!({ "only": "focus" }))
        .expect_err("nothing focuses");
    assert!(
        refused.contains("no free degree of freedom focuses"),
        "{refused}"
    );
    let wrong = scratch
        .run("optimize", &across, json!({ "only": "both" }))
        .expect_err("not a choice");
    assert!(wrong.contains("`only`"), "{wrong}");
}

//! M22: an ideal objective's drawn barrel clips. Reference values by hand, from the barrel's
//! own sizes (`optobench_scene::barrel`) and the launched rays' own directions: a beam across
//! the body stops on it at the body's radius; of a point's light within the NA, only what
//! meets the front plane inside the clear front lens, WD tan θ_NA · 6.1 / 6.0, is taken in.

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "optobench-barrel-clipping-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Self(path)
    }

    fn trace(&self, text: &str) -> Value {
        let path = self.0.join("design.optobench");
        std::fs::write(&path, text).expect("written");
        Registry::standard()
            .run(
                "trace",
                &json!({ "path": path.to_string_lossy(), "ray_paths": 100_000,
                         "data_directory": self.0.to_string_lossy() }),
            )
            .map_err(|e| e.message)
            .expect("traced")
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

/// A dry objective of f 8 mm and NA 0.25 looking up from z = 150 (its pupil) on hole
/// [4, 0], its front at 180 and the design focus at 185; its body Ø 20 mm.
const OBJECTIVE: &str = "[[element]]\nid = \"OBJ\"\nkind = \"objective\"\nhole = [4, 0]\nheight = 150.0\naxis = [0, 0, 1]\n\
    focal_length = 8.0\nna = 0.25\npupil_distance = 30.0\nworking_distance = 5.0\ndiameter = 20.0\n";

const HEAD: &str =
    "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n[table]\npitch = 25.0\n";

#[test]
fn a_beam_across_the_body_stops_on_it() {
    // 15 mm above the pupil is the body (radius 10): the shoulder is at the pupil, and the
    // body reaches 0.7 of the way to the nose, past 16 mm. Before the barrel clipped, the
    // beam crossed the objective to the screen.
    let scratch = Scratch::new("across");
    let traced = scratch.trace(&format!(
        "{HEAD}[[source]]\nid = \"beam\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 0.001\n\
         diameter = 2.0\nrings = 4\nhole = [0, 0]\nheight = 165.0\naxis = [1, 0, 0]\n\
         {OBJECTIVE}\
         [[detector]]\nid = \"screen\"\nhole = [8, 0]\nheight = 165.0\naxis = [1, 0, 0]\nsize = [40, 40]\npixels = [8, 8]\n"
    ));
    assert_eq!(number(&traced["detectors"][0]["power_w"]), 0.0);
    let clipped = &traced["clipping"][0];
    assert_eq!(clipped["id"], "OBJ");
    assert!(
        (number(&clipped["fraction"]) - 1.0).abs() < 1e-12,
        "{clipped}"
    );
    // Each ray ends on the body: 10 mm from the axis at x = 100, y = its own.
    for ray in traced["ray_paths"].as_array().expect("rays") {
        let end = ray["points"]
            .as_array()
            .expect("points")
            .last()
            .expect("an end");
        let (x, y) = (number(&end[0]), number(&end[1]));
        assert!(((x - 100.0).hypot(y) - 10.0).abs() < 1e-3, "{end}");
        // Within the beam's own radius of its height.
        assert!((number(&end[2]) - 165.0).abs() < 1.0 + 1e-3, "{end}");
    }
}

#[test]
fn light_within_the_na_outside_the_front_lens_stops_at_the_front() {
    // A point 20 mm in front of the front plane (15 mm past the design focus), its light
    // within the NA. It meets the front plane at r = 20 tan θ; only within the clear front
    // lens, 5 tan(asin 0.25) · 6.1 / 6.0, does it go on to the camera behind the pupil.
    let scratch = Scratch::new("front");
    let half_angle = 0.25_f64.asin().to_degrees();
    let s: f64 = 0.25;
    let traced = scratch.trace(&format!(
        "{HEAD}[[source]]\nid = \"point\"\nkind = \"isotropic\"\nwavelength_um = 0.55\npower_w = 0.001\n\
         half_angle_deg = {half_angle}\nrings = 24\nhole = [4, 0]\nheight = 200.0\naxis = [0, 0, -1]\n\
         {OBJECTIVE}\
         [[detector]]\nid = \"camera\"\nhole = [4, 0]\nheight = 100.0\naxis = [0, 0, -1]\nsize = [80, 80]\npixels = [8, 8]\n"
    ));
    let clear = 5.0 * s / (1.0 - s * s).sqrt() * 6.1 / 6.0;
    let (mut kept, mut cut, mut launched) = (0.0, 0, 0.0);
    for ray in traced["ray_paths"].as_array().expect("rays") {
        if ray["generation"] != 0 {
            continue;
        }
        let points = ray["points"].as_array().expect("points");
        let (a, b) = (&points[0], &points[1]);
        let d = [0, 1, 2].map(|k| number(&b[k]) - number(&a[k]));
        let tangent = d[0].hypot(d[1]) / -d[2];
        let power = number(&ray["power_w"]);
        launched += power;
        if 20.0 * tangent <= clear {
            kept += power;
        } else {
            cut += 1;
        }
    }
    // The source's power is over the whole sphere; its cone holds (1 − cos θ) / 2 of it.
    let cone = 0.001 * (1.0 - (1.0 - s * s).sqrt()) / 2.0;
    assert!(
        (launched / cone - 1.0).abs() < 1e-9,
        "every ray listed: {launched} against {cone}"
    );
    assert!(cut > 100 && kept > 0.0, "{cut} rays outside the front lens");
    let detected = number(&traced["detectors"][0]["power_w"]);
    // The ray paths' points are rounded to 1e-4 mm: no ray lies that near the edge here.
    assert!(
        (detected / kept - 1.0).abs() < 1e-9,
        "{detected} against {kept} by hand"
    );
    assert_eq!(traced["clipping"][0]["id"], "OBJ");
}

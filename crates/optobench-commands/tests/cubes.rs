//! M21b: filters, beamsplitters and filter cubes in layouts.
//!
//! The curves and sizes are made up. Reference values are worked out by hand from them
//! (products of R and T), or are closed forms named at the test: the sideways shift of a
//! beam through a tilted plate, t sin θ (1 − cos θ / √(n² − sin² θ)) (E. Hecht, Optics, ch.
//! 4: Snell's law at a plane-parallel plate).

use std::path::PathBuf;

use optobench_commands::Registry;
use serde_json::{Value, json};

/// A scratch data directory, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("optobench-cubes-{label}-{}", std::process::id()));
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

    fn import(&self, name: &str, rows: &str, angle: f64) {
        let file = self.0.join(format!("{name}.csv"));
        std::fs::write(
            &file,
            format!("Wavelength (nm),Transmission (0 to 1)\n{rows}"),
        )
        .expect("written");
        self.run(
            "import-curve",
            json!({ "path": file.to_string_lossy(), "name": name, "source": "made up",
                    "angle_of_incidence_deg": angle }),
        )
        .expect("imported");
    }

    /// An exciter, a dichroic and an emitter: flat tables around 470 and 530 nm.
    fn set(&self) {
        self.import("ex", "400,0.9\n490,0.9\n510,1e-4\n700,1e-4\n", 0.0);
        self.import("bs", "400,0.02\n490,0.02\n510,0.95\n700,0.95\n", 45.0);
        self.import("em", "400,1e-5\n490,1e-5\n510,0.92\n700,0.92\n", 0.0);
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("written");
        path.to_string_lossy().into_owned()
    }

    fn trace(&self, text: &str) -> Value {
        let path = self.write("design.optobench", text);
        let r = self
            .run("trace", json!({ "path": path }))
            .unwrap_or_else(|e| panic!("{e}\n{text}"));
        let launched = number(&r["ledger"]["launched_w"]);
        assert!(
            number(&r["ledger"]["imbalance_w"]).abs() <= 1e-9 * launched,
            "{}",
            r["ledger"]
        );
        r
    }

    fn refused(&self, text: &str) -> String {
        let path = self.write("design.optobench", text);
        self.run("trace", json!({ "path": path }))
            .expect_err("refused")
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

fn detector<'a>(r: &'a Value, id: &str) -> &'a Value {
    r["detectors"]
        .as_array()
        .expect("detectors")
        .iter()
        .find(|d| d["id"] == id)
        .expect("there")
}

const HEAD: &str = "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"table\"\n\
    [table]\npitch = 25.0\n[trace]\nsplit_cutoff = 1e-9\n";

/// A laser along +x at hole (0, 0), 1 W, and detectors where the cube at hole (4, 0) sends
/// light: up to the sample and straight on.
fn lamp(wavelength: f64) -> String {
    format!(
        "{HEAD}\n[[source]]\nid = \"lamp\"\nkind = \"collimated\"\nwavelength_um = {wavelength}\n\
         power_w = 1.0\ndiameter = 4.0\nhole = [0, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[detector]]\nid = \"sample\"\nhole = [4, 0]\nheight = 175.0\naxis = [0, 0, 1]\nsize = [30, 30]\npixels = [8, 8]\n\
         [[detector]]\nid = \"straight\"\nhole = [8, 0]\nheight = 75.0\naxis = [1, 0, 0]\nsize = [30, 30]\npixels = [8, 8]\n"
    )
}

/// Light coming down from the sample, 1 W, and a camera under the cube.
fn glow(wavelength: f64) -> String {
    format!(
        "{HEAD}\n[[source]]\nid = \"glow\"\nkind = \"collimated\"\nwavelength_um = {wavelength}\n\
         power_w = 1.0\ndiameter = 4.0\nhole = [4, 0]\nheight = 175.0\naxis = [0, 0, -1]\n\
         [[detector]]\nid = \"camera\"\nhole = [4, 0]\nheight = -25.0\naxis = [0, 0, -1]\nsize = [30, 30]\npixels = [8, 8]\n"
    )
}

const CUBE: &str = "[[cube]]\nid = \"GFP\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\n\
    excitation_port = [-1, 0, 0]\nexciter = { curve = \"ex\" }\nbeamsplitter = { curve = \"bs\" }\n\
    emitter = { curve = \"em\" }\n";

const HOUSING: &str = "housing = { side = 50, height = 55, axis_height = 30, port_diameter = 23, \
    exciter_seat = 16, emitter_seat = 17, emission_tilt_deg = 3 }\n";

/// The elements `CUBE` stands for, placed one by one.
const APART: &str = "[[element]]\nid = \"A\"\nkind = \"filter\"\ncurve = \"ex\"\nhole = [3.4, 0]\nheight = 75.0\naxis = [-1, 0, 0]\n\
    [[element]]\nid = \"B\"\nkind = \"beamsplitter\"\ncurve = \"bs\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n\
    [[element]]\nid = \"C\"\nkind = \"filter\"\ncurve = \"em\"\nhole = [4, 0]\nheight = 60.0\naxis = [0, 0, -1]\n";

#[test]
fn a_cube_reflects_and_transmits_as_by_hand() {
    let data = Scratch::new("hand");
    data.set();
    // Excitation: through the exciter, reflected by the beamsplitter, to the sample.
    let r = data.trace(&(lamp(0.47) + CUBE));
    let sample = detector(&r, "sample");
    close(&sample["power_w"], 0.9 * 0.98, 1e-12);
    // It is the beam itself, not a ghost.
    assert_eq!(sample["direct_power_w"], sample["power_w"]);
    close(&sample["direct_centroid_mm"][0], 0.0, 1e-9);
    close(&detector(&r, "straight")["power_w"], 0.9 * 0.02, 1e-12);
    // Emission: through the beamsplitter and the emitter.
    let r = data.trace(&(glow(0.53) + CUBE));
    close(
        &detector(&r, "camera")["direct_power_w"],
        0.95 * 0.92,
        1e-12,
    );
    // What comes back of the excitation: blocked by both, and still above the cutoff.
    let r = data.trace(&(glow(0.47) + CUBE));
    close(&detector(&r, "camera")["power_w"], 0.02 * 1e-5, 1e-18);
    // The defaults taken are told.
    let assumed = r["assumed"].as_array().expect("listed");
    assert_eq!(assumed.len(), 3);
    assert_eq!(assumed[0]["id"], "GFP_exciter");
    assert_eq!(
        assumed[1]["values"],
        json!([
            "thickness 1.05 mm",
            "material fused-silica",
            "size 25.2 × 35.6 mm",
            "clear aperture an ellipse, its axes 80 % of the sides"
        ])
    );
    assert_eq!(r["warnings"], json!([]));
}

#[test]
fn a_cube_is_its_three_elements() {
    let data = Scratch::new("apart");
    data.set();
    for start in [lamp(0.47), lamp(0.53), glow(0.47), glow(0.53)] {
        let a = data.trace(&(start.clone() + CUBE));
        let b = data.trace(&(start + APART));
        assert_eq!(a["rays"], b["rays"]);
        assert_eq!(a["clipping"], b["clipping"]);
        for (x, y) in a["detectors"]
            .as_array()
            .expect("list")
            .iter()
            .zip(b["detectors"].as_array().expect("list"))
        {
            close(&x["power_w"], number(&y["power_w"]), 1e-12);
            for k in 0..2 {
                close(&x["centroid_mm"][k], number(&y["centroid_mm"][k]), 1e-9);
            }
        }
    }
}

#[test]
fn a_tilted_plate_shifts_the_beam() {
    let data = Scratch::new("shift");
    for (n, t) in [(1.5, 1.05), (1.46, 3.0)] {
        let r = data.trace(&format!(
            "{}[[element]]\nid = \"B\"\nkind = \"beamsplitter\"\nreflectance = 0.5\nmaterial = {n}\nthickness = {t}\n\
             hole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n",
            lamp(0.55)
        ));
        let s = 45f64.to_radians().sin();
        let shift = t * s * (1.0 - s / (n * n - s * s).sqrt());
        let straight = detector(&r, "straight");
        close(&straight["direct_power_w"], 0.5, 1e-12);
        // Towards the plate's tilt: the light goes down, where the plate's normal does.
        close(&straight["direct_centroid_mm"][1], -shift, 1e-9);
        close(&straight["direct_centroid_mm"][0], 0.0, 1e-9);
        close(&detector(&r, "sample")["direct_power_w"], 0.5, 1e-12);
        close(&detector(&r, "sample")["direct_centroid_mm"][0], 0.0, 1e-9);
    }
}

#[test]
fn ghosts_stay_ghosts_and_splitting_off_keeps_both_branches() {
    let data = Scratch::new("ghosts");
    // Bare second face: its reflection is a ghost, R₂ off a normal-incidence window.
    let window = "[[element]]\nid = \"W\"\nkind = \"filter\"\ncoatings = [\"uncoated\", \"uncoated\"]\nmaterial = 1.5\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
         [[element]]\nid = \"B\"\nkind = \"beamsplitter\"\nreflectance = 0.3\ntransmittance = 0.6\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, -1]\n";
    let r = data.trace(&(lamp(0.55) + window));
    // Fresnel at n = 1.5: R = 0.04 a face (E. Hecht, Optics, ch. 4); the direct light went
    // straight through both.
    let through = 0.96 * 0.96;
    let sample = detector(&r, "sample");
    close(&sample["direct_power_w"], through * 0.3, 1e-12);
    assert!(number(&sample["power_w"]) > number(&sample["direct_power_w"]) * 1.001);
    close(
        &detector(&r, "straight")["direct_power_w"],
        through * 0.6,
        1e-12,
    );
    // Without splitting the ghosts go, the two branches stay.
    let off = (lamp(0.55) + window).replace("split_cutoff = 1e-9", "split = false");
    let r = data.trace(&off);
    for (id, share) in [("sample", 0.3), ("straight", 0.6)] {
        close(&detector(&r, id)["power_w"], through * share, 1e-12);
        close(&detector(&r, id)["direct_power_w"], through * share, 1e-12);
    }
}

#[test]
fn a_housing_clips_and_lets_its_ports_through() {
    let data = Scratch::new("housing");
    data.set();
    // The ports pass what they did without walls; the light transmitted by the
    // beamsplitter meets a closed wall.
    let r = data.trace(&(lamp(0.47) + CUBE + HOUSING));
    close(&detector(&r, "sample")["power_w"], 0.9 * 0.98, 1e-12);
    close(&detector(&r, "straight")["power_w"], 0.0, 0.0);
    let clip = &r["clipping"][0];
    assert_eq!(clip["id"], "GFP");
    close(&clip["power_w"], 0.9 * 0.02, 1e-12);
    // A beam beside the port meets the wall: 20 mm up is above the opening's 11.5.
    let beside = (lamp(0.47) + CUBE + HOUSING).replacen("height = 75.0", "height = 95.0", 1);
    let r = data.trace(&beside);
    close(&r["clipping"][0]["power_w"], 1.0, 1e-12);
    assert_eq!(r["clipping"][0]["id"], "GFP");
    // This cube lies on its side (its ports are in the plane of x and z): its base is
    // 30 mm towards −y, its top 25 mm towards +y, and 27.5 mm is past one only.
    let aside = |hole: &str| {
        (lamp(0.47) + CUBE + HOUSING).replacen("hole = [0, 0]", &format!("hole = {hole}"), 1)
    };
    assert_eq!(data.trace(&aside("[0, 1.1]"))["clipping"], json!([]));
    let r = data.trace(&aside("[0, -1.1]"));
    assert_eq!(r["clipping"][0]["id"], "GFP");
    close(&r["clipping"][0]["power_w"], 1.0, 1e-12);
}

#[test]
fn the_emission_seat_tilts_when_asked() {
    let data = Scratch::new("tilt");
    data.set();
    let text = glow(0.53) + CUBE + HOUSING + "tilted_emission = true\n";
    let path = data.write("design.optobench", &text);
    let view = data.run("view", json!({ "path": path })).expect("seen");
    let emitter = view["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["id"] == "GFP_emitter")
        .expect("there");
    close(&emitter["axis"][2], -3f64.to_radians().cos(), 1e-4);
    close(&emitter["origin"][2], 75.0 - 17.0, 1e-4);
    // In the plane of the ports, x and z.
    close(&emitter["axis"][1], 0.0, 1e-4);
    assert_eq!(emitter["role"], "filter");
    assert!(
        data.refused(&(glow(0.53) + CUBE + "tilted_emission = true\n"))
            .contains("emission_tilt_deg")
    );
}

#[test]
fn a_cube_moves_as_one() {
    let data = Scratch::new("move");
    data.set();
    let cube = CUBE.to_owned()
        + HOUSING
        + "dof = [ { name = \"GFP_turn\", kind = \"tilt\", axis = [0, 0, 1], range = [-180, 180] },\
           { name = \"GFP_x\", kind = \"slide\", axis = [1, 0, 0], range = [-50, 50] } ]\n";
    let path = data.write("design.optobench", &(lamp(0.47) + &cube));
    let moved = |dofs: Value| {
        data.run("trace", json!({ "path": path, "dofs": dofs }))
            .expect("traced")
    };
    let view = |dofs: Value| {
        data.run("view", json!({ "path": path, "dofs": dofs }))
            .expect("seen")["items"]
            .clone()
    };
    // Every part slides.
    let (here, there) = (view(json!({})), view(json!({ "GFP_x": 10.0 })));
    for (a, b) in here
        .as_array()
        .expect("items")
        .iter()
        .zip(there.as_array().expect("items"))
    {
        let id = a["id"].as_str().expect("id");
        let by = if id.starts_with("GFP") { 10.0 } else { 0.0 };
        close(&b["origin"][0], number(&a["origin"][0]) + by, 1e-3);
    }
    // The reflected beam moves with it, 10 mm along x.
    let r = moved(json!({ "GFP_x": 10.0 }));
    close(&detector(&r, "sample")["power_w"], 0.9 * 0.98, 1e-12);
    let c = &detector(&r, "sample")["direct_centroid_mm"];
    close(&json!(number(&c[0]).hypot(number(&c[1]))), 10.0, 1e-9);
    // Turned half round about the vertical through its centre, its closed back faces the
    // lamp.
    let r = moved(json!({ "GFP_turn": 180.0 }));
    assert_eq!(r["clipping"][0]["id"], "GFP");
    close(&r["clipping"][0]["power_w"], 1.0, 1e-12);
}

#[test]
fn the_ports_may_lie_either_way() {
    let data = Scratch::new("ports");
    data.set();
    // Flat on the table: excitation from −x, the sample along +y. The longer side of the
    // beamsplitter lies in that plane, so a 19 mm beam passes its 20.16 mm round view.
    let flat = "[[cube]]\nid = \"GFP\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 1, 0]\n\
        excitation_port = [-1, 0, 0]\nbeamsplitter = { curve = \"bs\" }\n";
    let start = lamp(0.47)
        .replace("diameter = 4.0", "diameter = 19.0")
        .replace(
            "hole = [4, 0]\nheight = 175.0\naxis = [0, 0, 1]",
            "hole = [4, 4]\nheight = 75.0\naxis = [0, 1, 0]",
        );
    let r = data.trace(&(start.clone() + flat));
    close(&detector(&r, "sample")["power_w"], 0.98, 1e-12);
    assert_eq!(r["clipping"], json!([]));
    // A wider one is clipped at the ellipse, the same all round.
    let r = data.trace(&(start.replace("diameter = 19.0", "diameter = 22.0") + flat));
    assert_eq!(r["clipping"][0]["id"], "GFP_beamsplitter");
    // The other way about: the excitation straight through, the emission reflected.
    let through = "[[cube]]\nid = \"GFP\"\nhole = [4, 0]\nheight = 75.0\naxis = [1, 0, 0]\n\
        excitation_port = [-1, 0, 0]\nemission_port = [0, 0, 1]\nbeamsplitter = { curve = \"bs\" }\n";
    let r = data.trace(&(lamp(0.53) + through));
    close(&detector(&r, "straight")["power_w"], 0.95, 1e-12);
    // Ports that do not fit, and a planar layout, are refused.
    for (wrong, why) in [
        (CUBE.replace("[-1, 0, 0]", "[0, 0, 1]"), "emission"),
        (CUBE.replace("[-1, 0, 0]", "[-1, 0, 1]"), "emission"),
        (
            CUBE.replace("axis = [0, 0, 1]", "axis = [0, 1, 1]"),
            "horizontal or vertical",
        ),
    ] {
        let message = data.refused(&(lamp(0.47) + &wrong));
        assert!(message.contains(why), "{message}");
    }
}

#[test]
fn a_planar_beamsplitter_folds_or_goes_straight() {
    let data = Scratch::new("planar");
    let design = |key: &str, at: f64| {
        format!(
            "format = \"optobench/1\"\nkind = \"layout\"\nlayout = \"planar\"\n\
             [[source]]\nid = \"S\"\nkind = \"collimated\"\nwavelength_um = 0.55\npower_w = 1.0\ndiameter = 4.0\nat = 0\n\
             [[element]]\nid = \"B\"\nkind = \"beamsplitter\"\nreflectance = 0.3\nat = 100.0\n{key}\n\
             [[detector]]\nid = \"D\"\nat = {at}\nsize = [20, 20]\npixels = [8, 8]\n"
        )
    };
    let r = data.trace(&design("fold = 90.0", 200.0));
    close(&detector(&r, "D")["direct_power_w"], 0.3, 1e-12);
    close(&detector(&r, "D")["direct_centroid_mm"][0], 0.0, 1e-9);
    let r = data.trace(&design("reflects = 90.0", 200.0));
    close(&detector(&r, "D")["direct_power_w"], 0.7, 1e-12);
    assert!(data.refused(&design("", 200.0)).contains("`fold`"));
    // A filter, by its window kind, in a planar layout.
    let r = data.trace(
        &design("reflects = 90.0", 200.0)
            .replace("beamsplitter", "filter")
            .replace("reflectance = 0.3", "coating = { transmittance = 0.4 }")
            .replace("reflects = 90.0\n", ""),
    );
    close(&detector(&r, "D")["direct_power_w"], 0.4, 1e-12);
}

#[test]
fn light_outside_a_curve_is_booked_and_told() {
    let data = Scratch::new("outside");
    data.set();
    let text = lamp(0.47).replace(
        "wavelength_um = 0.47",
        "spectrum = [[0.47, 3.0], [0.75, 1.0]]",
    ) + CUBE;
    let r = data.trace(&text);
    close(&r["ledger"]["outside_curves_w"], 0.25, 1e-12);
    close(&r["ledger"]["stopped_w"], 0.0, 0.0);
    let warnings = r["warnings"].as_array().expect("list");
    assert_eq!(warnings.len(), 1);
    let said = warnings[0].as_str().expect("text");
    for part in ["GFP_exciter", "`ex`", "750 nm", "400 to 700 nm"] {
        assert!(said.contains(part), "{said}");
    }
}

#[test]
fn a_curve_far_from_its_angle_is_told() {
    let data = Scratch::new("angle");
    data.set();
    // A filter's curve (0°) at 45°, and then 4.9° and 5.1° off.
    let at = |degrees: f64| {
        let a = degrees.to_radians();
        let r = data.trace(&format!(
            "{}[[element]]\nid = \"F\"\nkind = \"filter\"\ncurve = \"ex\"\nhole = [2, 0]\nheight = 75.0\naxis = [{}, 0, {}]\n",
            lamp(0.47),
            a.cos(),
            a.sin()
        ));
        r["warnings"].as_array().expect("list").clone()
    };
    assert!(at(4.9).is_empty());
    let said = at(5.1);
    assert_eq!(said.len(), 1);
    assert!(
        said[0]
            .as_str()
            .is_some_and(|s| s.contains("5.1°") && s.contains("`ex`")),
        "{said:?}"
    );
}

#[test]
fn library_parts_make_a_cube_and_embed_keeps_them() {
    let data = Scratch::new("library");
    data.set();
    let part = |name: &str, body: &str| {
        let file = data.write(
            &format!("{name}.toml"),
            &format!("format = \"optobench/1\"\nkind = \"part\"\npart = \"{name}\"\nvendor = \"Acme\"\nsource = \"made up\"\n{body}"),
        );
        data.run("import-part", json!({ "path": file }))
    };
    part(
        "C1",
        "type = \"cube\"\nside = 50\nheight = 55\naxis_height = 30\nport_diameter = 23\nexciter_seat = 16\nemitter_seat = 17\n",
    )
    .expect("imported");
    part(
        "E1",
        "type = \"filter\"\ndiameter = 25.0\nclear_aperture = 21.0\nthickness = [3.5]\nglass = [1.5]\ncoating = { curve = \"ex\" }\n",
    )
    .expect("imported");
    let bad = part(
        "C2",
        "type = \"cube\"\nside = 50\nheight = 20\naxis_height = 30\nport_diameter = 23\nexciter_seat = 16\nemitter_seat = 17\n",
    );
    assert!(bad.is_err_and(|e| e.contains("below its top")));
    let text = lamp(0.47)
        + &CUBE.replace("{ curve = \"ex\" }", "{ library = \"acme/E1\" }")
        + "library = \"acme/C1\"\n";
    let r = data.trace(&text);
    close(&detector(&r, "sample")["power_w"], 0.9 * 0.98, 1e-12);
    // The same cube, its housing written in the design.
    let written = text.replace("library = \"acme/C1\"", HOUSING.trim());
    assert_eq!(
        detector(&data.trace(&written), "sample")["power_w"],
        detector(&r, "sample")["power_w"]
    );
    // A cube is no element's part, and no mount.
    let wrong =
        data.refused(&(lamp(0.47) + &APART.replacen("curve = \"ex\"", "library = \"acme/C1\"", 1)));
    assert!(wrong.contains("[[cube]]"), "{wrong}");
    // Embedded, it needs neither the library nor the curves.
    let path = data.write("shared.optobench", &text);
    data.run("embed", json!({ "path": path, "include_restricted": true }))
        .expect("embedded");
    let elsewhere = Scratch::new("library-elsewhere");
    let alone = elsewhere
        .run("trace", json!({ "path": path }))
        .expect("traces alone");
    assert_eq!(
        detector(&alone, "sample")["power_w"],
        detector(&r, "sample")["power_w"]
    );
}

#[test]
fn a_gaussian_beam_is_followed_along_the_reflected_branch() {
    let data = Scratch::new("followers");
    data.set();
    let text = lamp(0.47)
        .replace("kind = \"collimated\"", "kind = \"gaussian\"")
        .replace("diameter = 4.0", "waist_diameter = 0.1")
        + &CUBE.replace(
            "exciter = { curve = \"ex\" }",
            "exciter = { curve = \"ex\", material = 1.5 }",
        );
    let path = data.write("design.optobench", &text);
    let g = data
        .run("gaussian", json!({ "path": path }))
        .expect("followed");
    // Reflected at the coated face, so of glass it meets the exciter's 2 mm: 200 mm less
    // 2 (1 − 1/n) of free space. W = w₀ √(1 + (z/z_R)²) (Siegman, Lasers, ch. 17).
    let z = 200.0 - 2.0 * (1.0 - 1.0 / 1.5);
    let w0 = 0.05;
    let expected = w0 * (1.0f64 + (z * 0.47e-3 / (core::f64::consts::PI * w0 * w0)).powi(2)).sqrt();
    let sample = g["planes"]
        .as_array()
        .expect("planes")
        .iter()
        .find(|p| p["id"] == "sample")
        .expect("reached");
    for k in 0..2 {
        close(&sample["radius_mm"][k], expected, 1e-5);
    }
}

#[test]
fn a_set_fills_a_cube() {
    let data = Scratch::new("set");
    // A made-up set in the vendor's way of writing one is read in `optobench-io`'s tests;
    // here its records are put in one set directly.
    data.set();
    let join = |names: &[&str]| {
        for name in names {
            let mut found = None;
            let mut pending = vec![data.0.clone()];
            while let Some(d) = pending.pop() {
                for e in std::fs::read_dir(d).expect("read").flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        pending.push(p);
                    } else if p
                        .file_name()
                        .is_some_and(|f| f == format!("{name}.json").as_str())
                    {
                        found = Some(p);
                    }
                }
            }
            let p = found.expect("its record");
            let mut r: Value =
                serde_json::from_str(&std::fs::read_to_string(&p).expect("read")).expect("JSON");
            r["sets"] = json!(["kit"]);
            std::fs::write(&p, r.to_string()).expect("written");
        }
    };
    join(&["ex", "bs", "em"]);
    let r = data
        .run("cube-set", json!({ "set": "kit" }))
        .expect("sorted");
    assert_eq!(
        r["cube"],
        json!({ "exciter": { "curve": "ex" }, "beamsplitter": { "curve": "bs" }, "emitter": { "curve": "em" } })
    );
    assert_eq!(r["choose"], json!([]));
    // A second exciter: the choice is the user's.
    data.import("ex2", "400,0.8\n480,0.8\n490,1e-4\n700,1e-4\n", 0.0);
    join(&["ex2"]);
    let r = data
        .run("cube-set", json!({ "set": "kit" }))
        .expect("sorted");
    assert_eq!(r["choose"], json!(["exciter"]));
    assert_eq!(r["exciters"].as_array().map(Vec::len), Some(2));
    assert!(
        data.run("cube-set", json!({ "set": "other" }))
            .is_err_and(|e| e.contains("kit"))
    );
}

/// The user's own filter sets (local only; skipped when absent).
#[test]
fn corpus_sets_fill_cubes() {
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/filters");
    let sets = [
        ("GFP-B-Basic.zip", (1, 1), 0),
        ("Cy5-B-Basic.zip", (1, 1), 0),
        ("DA_FI_TR_Cy5-A.zip", (1, 1), 0),
        ("DA_FI_TR_Cy5-4X4M-C.zip", (4, 4), 2),
    ];
    if !sets.iter().all(|(f, _, _)| corpus.join(f).is_file()) {
        return;
    }
    let data = Scratch::new("corpus");
    for (file, (exciters, emitters), choices) in sets {
        data.run(
            "import-curve",
            json!({ "path": corpus.join(file).to_string_lossy(), "source": "the user's corpus" }),
        )
        .expect("imported");
        let set = file.trim_end_matches(".zip");
        let r = data.run("cube-set", json!({ "set": set })).expect("sorted");
        assert_eq!(r["beamsplitters"].as_array().map(Vec::len), Some(1), "{r}");
        assert_eq!(
            r["exciters"].as_array().map(Vec::len),
            Some(exciters),
            "{r}"
        );
        assert_eq!(
            r["emitters"].as_array().map(Vec::len),
            Some(emitters),
            "{r}"
        );
        assert_eq!(r["choose"].as_array().map(Vec::len), Some(choices), "{r}");
    }
}

#[test]
fn mistakes_are_named() {
    let data = Scratch::new("mistakes");
    data.set();
    let base = "[[element]]\nid = \"F\"\nkind = \"filter\"\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n";
    for (more, why) in [
        ("", "what it does"),
        ("curve = \"ex\"\ncoating = \"ideal\"\n", "one of"),
        ("curve = \"none\"\n", "none"),
        ("curve = \"ex\"\nreflectance = 0.5\n", "reflectance"),
        ("curve = \"ex\"\nclear_aperture = 30\n", "clear aperture"),
        ("curve = \"ex\"\ndiameter = 10\n", "give `clear_aperture`"),
        (
            "curve = \"ex\"\ndiameter = 25\nsize = [10, 10]\n",
            "diameter",
        ),
        (
            "coating = { reflectance = 0.8, transmittance = 0.4 }\n",
            "at most 1",
        ),
    ] {
        let message = data.refused(&(lamp(0.47) + base + more));
        assert!(message.contains(why), "{more}: {message}");
    }
}

#[test]
fn an_ideal_filter_does_what_is_typed_and_says_so() {
    let data = Scratch::new("ideal");
    let filter = |coating: &str| {
        format!(
            "[[element]]\nid = \"F\"\nkind = \"filter\"\ncoating = {coating}\nhole = [2, 0]\nheight = 75.0\naxis = [1, 0, 0]\n"
        )
    };
    let band = "{ pass_um = [[0.5, 0.54]], transmittance = 0.95, blocking_od = 4 }";
    for (wavelength, t) in [
        (0.499, 1e-4),
        (0.5, 0.95),
        (0.52, 0.95),
        (0.54, 0.95),
        (0.541, 1e-4),
    ] {
        let r = data.trace(&(lamp(wavelength) + &filter(band)));
        close(&detector(&r, "straight")["power_w"], t, 1e-12);
        assert_eq!(r["ideal_filters"], json!(["F"]));
    }
    // Longpass, and a notch with the defaults: T 1, OD 6.
    let r = data.trace(&(lamp(1.2) + &filter("{ pass_um = [[0.6, \"inf\"]] }")));
    close(&detector(&r, "straight")["power_w"], 1.0, 1e-12);
    let notch = "{ pass_um = [[0, 0.53], [0.54, \"inf\"]] }";
    let r = data.trace(&(lamp(0.535) + &filter(notch)));
    close(&detector(&r, "straight")["power_w"], 1e-6, 1e-15);
    // An ideal dichroic in a cube; what it does not pass it reflects.
    let cube = "[[cube]]\nid = \"GFP\"\nhole = [4, 0]\nheight = 75.0\naxis = [0, 0, 1]\n\
        excitation_port = [-1, 0, 0]\nbeamsplitter = { coating = { pass_um = [[0.5, \"inf\"]], transmittance = 0.9 } }\n";
    let r = data.trace(&(lamp(0.47) + cube));
    close(&detector(&r, "sample")["direct_power_w"], 1.0 - 1e-6, 1e-12);
    assert_eq!(r["ideal_filters"], json!(["GFP_beamsplitter"]));
    // Other commands on the design say so too; a design without one does not.
    let path = data.write("design.optobench", &(lamp(0.47) + cube));
    let v = data.run("view", json!({ "path": path })).expect("seen");
    assert_eq!(v["ideal_filters"], json!(["GFP_beamsplitter"]));
    assert!(data.trace(&lamp(0.47)).get("ideal_filters").is_none());
    for (coating, why) in [
        ("{ pass_um = [] }", "pass_um"),
        ("{ pass_um = [[0.6, 0.5]] }", "pass_um"),
        ("{ pass_um = [[0.5, 0.6], [0.55, 0.7]] }", "pass_um"),
        ("{ blocking_od = 4 }", "pass_um"),
        (
            "{ pass_um = [[0.5, 0.6]], transmittance = 1.2 }",
            "transmittance",
        ),
        ("{ pass_um = [[0.5, 0.6]], curve = \"x\" }", "curve"),
    ] {
        let message = data.refused(&(lamp(0.47) + &filter(coating)));
        assert!(message.contains(why), "{coating}: {message}");
    }
    // It is no library part.
    let file = data.write("part.toml", "format = \"optobench/1\"\nkind = \"part\"\npart = \"I1\"\nvendor = \"Acme\"\nsource = \"made up\"\ntype = \"filter\"\ndiameter = 25\nthickness = [2]\nglass = [1.5]\ncoating = { pass_um = [[0.5, 0.54]] }\n");
    assert!(
        data.run("import-part", json!({ "path": file }))
            .is_err_and(|e| e.contains("real one"))
    );
}

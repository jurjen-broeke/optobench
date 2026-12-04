# M22 Objectives, sources and the signal

Drafted 2026-12-03, started the same day; M22a, M22b, M22c and M22d done the same day. Asked for by the user after building
layouts in the window (0.18.0):

- an objective that shows which way it faces and where its back aperture is, given by
  magnification and NA as makers give it, and kept in a library of one's own;
- each source's rays coloured by its own light, traced on their own, shown or hidden;
- the sample's fluorescence given in the window, the response to wavelength shown, and a
  merit on the detector that measures and optimises the light coming back.

Open questions keep their numbers; the answered ones are under Decided.

Proposed exit criterion, in the window alone:

- a 25×/1.10 water objective is added by magnification and NA, stored in the library and
  placed again from it, and drawn with its back aperture (Ø 17.6 mm for a 200 mm tube lens);
- of two sources, one is hidden and the other turned off, and each shows and traces as
  set;
- a made-up dye is given to the sample, and its signal on the camera against wavelength
  equals the curves folded by hand (1e-9);
- Optimise with an `irradiance` merit brings a sample on a slide to the design focus
  (1 µm), and a `signal` merit equals `fluorescence`'s signal at the same placements.

**Exit check (2026-12-03).** Met, every part in one window test,
`the_m22_exit_objectives_sources_and_the_signal_in_the_window`. The layout is built with the
Add controls: two lamps, a filter cube, the objective, a sample and a camera. It is placed and
filled by the edits Properties send, with made-up curves.

- **The objective:**
  - A 25×/1.10 water objective, with the drawing's tube lens, working distance and parfocal
    distance, is added by magnification and NA and kept in the library as
    `own/25x-1.10-water`.
  - It is placed again from the library; the first one is taken out.
  - Its values are f = 8 mm, a back aperture of 17.6 mm and the pupil 72.957 mm from the
    front. The back aperture is drawn as a ring of 8.8 mm in the pupil plane.
- **The sources:**
  - S1 is hidden: the view only, and it is still traced.
  - S2 is turned off by its switch: it is not traced, the trace says so, and the browser
    marks it off.
- **The test dye** is added from the sample's Properties.
- **Its response on the camera** equals the curves folded by hand to 1e-9 at all 696
  nodes where the curves are flat between their edges: the cone of NA 1.10 in index 1.33,
  through the beamsplitter (0.95 or 0.05) and the emitter (0.8 or 1e-6), counted by an
  efficiency rising linearly from 0.4 at 380 nm.
- **A `signal` term** where the design stands is `fluorescence`'s signal to 1e-12:
  6.593e9 photons/s.
- **An `irradiance` term**, 0.05 mm into the sample, moves the sample by −0.099991 mm against
  −0.1 by hand. The sample is in water, as the objective is designed for, and starts 0.1 mm
  from the design focus.

Two things the check made plain, neither a fault:

- **A dispersive sample.** The response launches each band of at most 20 nm with the cone at
  its middle wavelength, as `fluorescence` does. In water the cone at a node is then off by
  about 1e-3 at a band's ends. In a sample of constant index it is exact, so the check folds
  the response there and focuses in water.
- **A library objective takes no keys besides its placement, DOFs and dispersion**, so its
  immersion cannot be changed in a design. Another immersion is another part.

Two faults the user found in 0.22.0 with a layout of their own, fixed with the check:

- **A sample placed face down sent its dye's light away from the objective.**
  `fluorescence`, `response` and the `signal` term launched the emission towards the
  sample's first face (its local −z) always. With the sample's axis turned away from the
  objective, nothing was collected. The cone now opens towards the side the nearest
  objective's front is on, and towards the first face without an objective. The test
  `a_sample_placed_face_down_sends_its_light_to_the_objective_below_it` turns the response
  test's sample over: the response is the cone again, to 1e-9.
- **A camera could not be added in the window.** Its dialog listed only responses imported
  as a detector's, and the window had no way to import one; "Import a curve…" imports a
  filter. The camera's dialog now has "Import a response…". A detector's Properties
  choose its response, or import one, and a source's light list can import a spectrum.
  Tested by `a_cameras_response_and_a_sources_spectrum_are_imported_where_they_are_chosen`.

## Decided

With the user (2026-12-02 and 2026-12-03):

- Objectives are given by magnification and NA. The focal length follows from the tube
  lens the magnification is stated for: f = tube lens focal length / magnification. The
  tube lens defaults to 200 mm (Nikon, Leica, Thorlabs); 180 mm (Olympus, Evident) and
  165 mm (Zeiss) are offered
- When an objective is added, the window offers to store it in the user's library, named
  after its magnification
- The order: objectives (a), sources (b), then fluorescence and the merits (c). The
  milestone is written first
- Q1 (2026-12-03): the pupil at the shoulder is a fair estimate where the user gives no
  `pupil_distance`; not always right, but close for most objectives
- Q2 (2026-12-03): the barrel clips rays: its outside stops the light that meets it, and
  the front lets light through only within the front lens (M22d)
- Q3 (2026-12-03): `irradiance` from the RMS radius; and the graphs interpolated, so that
  they show a beam's shape rather than which pixels its rays fell in

## Scope

In: layouts (standalone) and the window. The ideal objective stays an ideal objective; its
barrel is drawn and, from M22d (Q2), clips the light that meets its outside.

Out, unless the user says otherwise: objectives from a prescription; vignetting inside the
objective; sidecars (CAD scenes), where the objective's own STEP body is drawn and clips
already.

## What is there, and what is missing

Checked in the code (0.18.0, 2026-12-03).

| Asked for | There today | Missing |
| --- | --- | --- |
| An objective's direction and back aperture | Two discs of one diameter: the pupil plane (its back aperture, f · NA) and the front plane | A drawing that is not symmetric; the back aperture marked |
| Magnification and NA | Focal length and NA, in the file and the Add form | Magnification with a tube lens; the parfocal distance |
| A library of objectives | Library parts of type lens, filter, mirror, mount and cube | Type `objective`; storing one from the Add form; adding one from the library |
| Rays coloured by their source's light | View › Colour by Wavelength, one switch for the window, by each ray's own wavelength | A choice per source; a ray does not record its source |
| Sources traced on their own, shown or hidden | Every source is traced together | Turning a source off; hiding its rays |
| The sample's fluorescence in the window | `[[fluorophore]]` in the file; `fluorescence` as a table | Adding a dye from the window (the M21 exit check found this); a made-up dye to test with |
| The response to wavelength | `detector-spectrum`, the spectrum on a detector | The signal on a detector against emission wavelength |
| A merit on the returned light | `power` (the excitation light reaching a detector), `backscatter` | The fluorescence signal; the peak irradiance |

## What the corpus shows

**The objective** (`corpus/cfi75_apochromat_25xc_w_25xc_w_1300-1.svg`, the maker's drawing
of the Nikon CFI75 Apo LWD 25×/1.10 W, added by the user on 2026-12-03). In mm, from the
drawing:

- **Length:** a parfocal distance of 75, from the shoulder to the focus. The front is
  72.96 from the shoulder (9.6 + 11.6 + 6.5 + 18.3 + 18.5 + 6.05 + 2.41), with a working
  distance of 2.043
- **Above the shoulder:** an M32 × 0.75 thread, 5 long
- **Body:** Ø 38 at most over the first 46
- **Lower barrel and nose:** a lower barrel of Ø 35.6 for 18.5, then a nose cone 6.05 long
  that narrows to Ø 13.6 at the front
- **Front lens:** Ø 6.1
- **Cover glass:** 0 to 0.17, set by a collar

What this gives the model:

- **The front lens is the cone of light.** n sin θ = 1.10 in water (n 1.333) over the
  working distance gives a cone Ø 2 · 2.043 · tan θ = 6.0 at the front, the front lens'
  Ø 6.1 to 2 %. So the front lens is drawn as that cone, and the nose front about twice
  it (13.6 / 6.1 = 2.2).
- **The back aperture.** With a 200 mm tube lens, f = 8 mm, so the back aperture is
  Ø 2 · 8 · 1.10 = 17.6. That is well inside the thread (Ø 30.8 inside) and the body.
- **The pupil position is not given.** The drawing does not say where the back focal plane
  is. The model puts it at the shoulder unless the user gives `pupil_distance`.

## M22a Objectives

Done 2026-12-03.

- [x] **Magnification and tube lens.** An objective may give `magnification` and `tube_lens`
      (mm, default 200) instead of `focal_length`: f = tube_lens / magnification. Files with
      `focal_length` read as before
- [x] **Parfocal distance.** `parfocal_distance` (mm, default 45: Olympus, Zeiss and Leica;
      Nikon's CFI60 uses 60, CFI75 75) is the distance from the shoulder to the design focus.
      Without `pupil_distance`, the pupil is at the shoulder:
      pupil_distance = parfocal − working distance − cover glass. `trace` lists what it
      assumed (`assumed`): the tube lens, the parfocal distance, the pupil
- [x] **The barrel**, drawn and not traced (`optobench_scene::barrel`):
  - a body of `diameter` from the shoulder, taking 0.7 of the length down to the nose;
  - a lower barrel of 0.94 of the body;
  - a nose cone at 40° to the front plane, down to the nose front (`front_diameter`;
    default 2.2 × the front lens, held between the front lens and the lower barrel);
  - the front lens: the design's cone of light at the front plane, its height the sum
    over the design layers of thickness · tan θ (n sin θ = NA, at the d line);
  - a thread above the shoulder, 5 long and 0.84 of the body, its top open to the back
    aperture;
  - the back aperture (2 f · NA) drawn as a ring at the pupil plane.

  The pupil face still decides what passes, as before. An objective in a sidecar that
  names its CAD body draws that body instead. The window shows the barrel see-through
- [x] **Immersion oil.** Immersion choices air, water and oil. Oil is the model glass
      { nd = 1.515, vd = 41 }: ISO 8036 type F gives ne = 1.518 and νe = 41, and nd is taken
      0.003 below ne. Its NA reaches 1.49
- [x] **Library objectives.** A part file of `type = "objective"` holds:
  - `magnification`, `na`, `tube_lens` (required in a part file) and `working_distance`;
  - `immersion`, `cover_glass`, `sample_medium`, `parfocal_distance` and
    `pupil_distance`, optional; a medium is a name, an index or `{ nd, vd }`;
  - `diameter` and `front_diameter`, optional;
  - `source`, the spec sheet the values come from.

  A layout's objective names it by `library = "<vendor>/<part>"`, and may then give only
  placement, `dof` and `group_delay_dispersion_fs2`
- [x] **Storing an objective.** `part-from-objective` writes that part file from the values,
      and stores it in the library when asked (`import`, `replace`). Its name defaults to
      the magnification, NA and immersion, `25x-1.10-water`; the vendor to `own`
- [x] **In the window:**
  - The Add form asks for magnification, NA, working distance, immersion, tube lens
    (200, 180 or 165 mm) and parfocal distance (45, 60 or 75 mm). It also offers
    "Keep in my library", with a name (empty: from the magnification) and a maker
    (default `own`).
  - "Objective from the library" lists the stored objectives with their magnification,
    NA, immersion, focal length and back aperture.
  - Properties edits the magnification, tube lens and parfocal distance, and shows the
    focal length, back aperture and pupil distance these give.

## M22b Sources

Done 2026-12-03.

- [x] Each traced ray records its source: `RayRecord::launch` names its launch, split-off rays
      included, and `Scene::launch_sources` the source of each; `trace`'s rays carry
      `source`
- [x] A source may be turned off (`enabled = false`, default true). It is left out as the
      design is read (`Scene::off`), so it is not traced and adds nothing to any analysis.
      `trace`, `illumination`, `leak`, `fluorescence` and `separation` say so in their
      warnings, and `trace` lists it (`off`). A command asked for it by name says it is
      off. A light path keeps its other sources; one whose sources are all off is left out,
      with a note
- [x] In the window:
  - the browser lists every source of the design, those turned off too, each with an eye
    that shows or hides its rays (the view only, not saved) and a switch that turns it on
    or off (saved);
  - Properties chooses its rays' colour, by how they ended (the default, as before) or by
    wavelength (`ray_colour`, saved);
  - View › Colour by Wavelength stays: when on, every source's rays are coloured by
    wavelength; when off, each source's as it says

## M22c Fluorescence at the sample, and the merits

Done 2026-12-03.

- [x] **Fluorescence on the sample.** A Fluorescence section in a sample's Properties:
  - it lists the sample's dyes with their concentration in each layer (µM, editable), and
    takes one out of a layer;
  - it adds the design's other dyes to the sample's last layer at 1 µM;
  - it adds a test dye (below);
  - it imports one from a file, FPbase's JSON or a table of spectra. A table asks for its
    quantum yield, extinction coefficient and source. The source's terms are shown first
    (`import-fluorophore`), and the dye goes into the design and the sample.
- [x] **A test dye**, made up and marked so: `gaussian = { excitation_nm = [peak, FWHM],
      emission_nm = [peak, FWHM] }` on a `[[fluorophore]]`, with its quantum yield and
      extinction coefficient as for any dye (the window starts at 488/30, 515/40, 0.8 and
      50 000). The reader writes the Gaussians as tables every nm out to 3 FWHM either side;
      without a `source` it says it is made up
- [x] **The response to wavelength** (`graph`, `of = "response"`;
      `optobench_analysis::response`):
  - **Method:** a point in the sample emits a spectrum flat in photons into the cone the
    objective takes in, carried in bands, so that every filter and beamsplitter acts on
    every wavelength. At each node the graph gives what arrives per nm over what was emitted
    per nm, times the quantum efficiency.
  - **Where it emits:** by default the first layer that holds a dye, 1 µm in, on the
    sample's axis. `sample`, `layer`, `depth_mm` and `range_nm` change that.
  - **Dyes:** each dye's emission is drawn relative to it, and the notes give the share of
    its photons counted.
- [x] **Merit terms**, both maximised, both scored against their own value where the
      design stands (`optobench_optimize::prepare`):
  - **`signal`:** the fluorescence photons per second a detector counts, of one dye
    (`fluorophore`) or of all, from every source that is on. Residual: the value where the
    design stands over the value now.
  - **`irradiance`:** the light going into a sample across `depth_mm` from its first face,
    with no detector. It is P / (π ⟨r²⟩) from the RMS radius about the centroid, which is a
    Gaussian beam's peak (Q3). Residual: √(start / now), which falls with the RMS radius.

  `optimize` reports both values where the design stands and where it ends (`start_value`,
  `end_value`). Neither is a tolerancing criterion. The window's Add a term offers both
- [x] **The rest of the M21 exit:** the browser lists light paths, actuators and dyes, and
      adds light paths (to image or to stimulate, with the first source) and actuators
      (from imported action spectra). Properties edits them: a light path's sources and
      detectors as check boxes, its purpose as a choice, an actuator's curve from the
      imported ones
- [x] **Smoother graphs** (asked for with Q3):
  - **Irradiance map:** each ray's power is spread as a Gaussian of 0.7 of the rays'
    typical spacing (the median nearest-neighbour distance), at least half a pixel, cut at
    4σ. That is even to about 1e-4 on a grid of rays, while an edge blurs by about σ. Each
    ray's share on the detector adds up to its power. `smooth = false` gives the pixels as
    counted.
  - **Window:** maps are drawn with linear interpolation between cells, not as hard
    squares.
  - **Spot diagram:** it now colours each ray by the source that launched it.

## M22d The barrel clips

Asked for by the user (Q2, 2026-12-03). Done 2026-12-03.

- [x] The drawn barrel's outside stops the light that meets it (`Barrel::walls`, as
      absorbers owned by the objective, so the clipping is reported under its id): the
      thread's top around the back opening, the thread, the shoulder, the body, the step to
      the lower barrel, the lower barrel, the nose cone and the front around the front lens.
- [x] The front lets light through only within the clear front lens, both ways: light
      from the sample that meets the front further out stops on the nose's metal, and light
      to the sample that would leave the front further out (a beam tilted far enough) is
      stopped. Inside the objective nothing more is vignetted: the pupil and the NA decide,
      as before.
- [x] The clear front lens and the back opening are 6.1 / 6.0 of the design's cone, the
      drawing's front lens over the cone (M22a). Without that margin, the marginal rays of
      wavelengths other than the d line would be clipped at the edge in a dispersive
      immersion such as water. The drawing still shows the cone.
- [x] The nose is a cone: the trace has a new face shape, `Shape::Cone`, a truncated cone
      around the local z axis.
- [x] Where a CAD body stands for the objective (a sidecar), the barrel is neither drawn nor
      traced: the body clips.

What it changes: light passing beside an objective close enough to meet its barrel now
stops there, and a sample far from the design focus loses the light that spreads beyond
the front lens. In the user's layout (`corpus/testbuild_microscopy`), whose sample stands
4 mm past the focus of a dry 20×/0.75, the objective now takes in about 5 % of what the NA
alone would. Every existing test is unchanged.

## Order

a, b, c, d. Each a pull request raising the minor version. a and b are independent; c needs the
merit terms on the analyses of M21f and M21d.

## Checks

Made-up values, closed forms and literature only.

- [x] a: f from magnification and tube lens; the pupil at the shoulder (parfocal − working
      distance − cover glass); the barrel's radii and lengths from the rules above; the
      25×/1.10 W against the drawing's numbers, as a regression (back aperture 17.6, front
      lens 6.0); a library objective traces as the same objective typed in; every existing
      golden result unchanged (`tests/objective_library.rs`, `barrel`, and the window test
      `an_objective_by_magnification_is_kept_in_the_library_and_placed_again`). The M21
      exit test keeps its objective: 20× with a 180 mm tube lens is its f = 9 mm
- [x] b: a source turned off traces as the design without it; each ray's source is the one
      that launched it, through splits (`tests/sources_on_and_off.rs`, and the window test
      `each_source_is_shown_hidden_turned_off_and_coloured_on_its_own`)
- [x] c: the response to wavelength against the curves folded by hand:
  - without filters it is (1 − cos θ) / 2 (1e-9);
  - an ideal bandpass keeps it inside and stops it outside;
  - a constant quantum efficiency scales it;
  - a Gaussian dye keeps erf(a / (σ √2)) through the band, to 2e-3 (the trapezium and the
    filter's edges between nodes).

  Further checks:
  - the test dye's rows against the Gaussian's closed form (1e-15);
  - `signal` equals `fluorescence`'s signal (1e-12);
  - `irradiance` equals P / (π ⟨r²⟩) of the launched rays for a collimated beam, rather
    than a Gaussian beam's closed form: the traced Gaussian source samples its rings, so
    the mean is the rays' own;
  - Optimise brings a sample to the design focus by `irradiance` to 1 µm;
  - the spread map is even to 0.1 % across an evenly filled disc and keeps its power to
    1e-12.

  Tests: `tests/response.rs`, `tests/merit_signal_irradiance.rs`, `graph` and the window
  test `a_sample_gets_its_dyes_and_the_design_its_light_paths_merits_and_response_in_the_window`
- [x] d, by hand from the barrel's sizes and the launched rays' own directions:
  - a beam across the body of a Ø 20 mm objective stops on it, 10 mm from its axis, where
    it crossed to the screen before;
  - of a point 20 mm in front of a dry NA 0.25 objective with a 5 mm working distance,
    only the rays that meet the front within 5 tan(asin 0.25) · 6.1 / 6.0 are detected
    (1e-9);
  - the cone wall meets rays where its radius does, from outside, from inside and along
    the axis, and its crossings and box are right (`nonsequential_reference`);
  - the walls follow the barrel's outline, with the openings' margins (`barrel`).

  Tests: `tests/barrel_clipping.rs`, `a_cone_wall_clips_where_its_radius_meets_the_ray`,
  `the_outline_runs_from_the_thread_to_the_front_lens`

## Open questions

- Names to pass `cargo xtask naming` and the read-aloud check when they are added:
  `magnification`, `tube_lens`, `parfocal_distance`, `front_diameter`,
  `part-from-objective`, `enabled`, `ray_colour`, `signal`, `irradiance`, `gaussian`,
  `response`, `smooth`.

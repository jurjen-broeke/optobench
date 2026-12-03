# M22 Objectives, sources and the signal

Drafted 2026-12-03, started the same day; M22a and M22b done the same day. Asked for by the user after building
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

## Scope

In: layouts (standalone) and the window. The ideal objective stays an ideal objective: its
barrel is drawn, not traced.

Out, unless the user says otherwise: objectives from a prescription; a barrel that clips
rays; vignetting inside the objective; sidecars (CAD scenes), where the objective's own STEP
body is drawn already.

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

- [ ] **Fluorescence on the sample.** A Fluorescence section in a sample's Properties lists
      its dyes, with a concentration per layer. It adds one from an imported table, from
      FPbase (`fpbase`), or as a test dye
- [ ] **A test dye** is made from typed values and marked as made-up:
  - excitation and emission peaks and widths, as Gaussians in wavelength;
  - a quantum yield and an extinction coefficient.

  For checking a filter set before the real dyes are at hand
- [ ] **The response to wavelength.** A graph per detector: the share of light emitted at
      each wavelength that the detector counts. It folds the collection cone, every filter
      and beamsplitter on the way, and the detector's quantum efficiency. A dye's signal is
      its emission spectrum weighted by this graph
- [ ] **Merit terms:**
  - `signal`: a dye's fluorescence on a detector (photons/s; `dye`, optional, default
    all), or the sum over a light path's detectors;
  - `irradiance`: the peak irradiance in a sample layer (W/mm²). As peak irradiance is not
    smooth enough for the optimiser, it is taken from the beam's RMS radius at the layer.

  Both are maximised. Residual: 1 − value / reference, where the reference is the value
  with no losses (the launched light, perfectly focused or collected)
- [ ] **The rest of the M21 exit:** light paths and actuators added and edited in the window

## Order

a, b, c. Each a pull request raising the minor version. a and b are independent; c needs the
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
- [ ] c: the response to wavelength against the curves folded by hand (1e-9); a test dye's
      Gaussians against their closed form; `signal` equals `fluorescence`; `irradiance`
      against a Gaussian beam's closed form at and off its waist

## Open questions

- **Q2** Should the barrel clip rays (vignetting by the nose and the body), or stay a drawing?
- **Q3** `irradiance` from the beam's RMS radius, or from the irradiance map's peak with a
  smoothing kernel?
- Names to pass `cargo xtask naming` and the read-aloud check when they are added:
  `magnification`, `tube_lens`, `parfocal_distance`, `front_diameter`,
  `part-from-objective`, `enabled`, `ray_colour`, `signal`, `irradiance`.

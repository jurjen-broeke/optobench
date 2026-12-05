# Changelog

All notable changes, newest first. File-format bumps (`optobench/<N>`) are always listed
with the release that introduced them.

## 0.26.0 (2026-12-04)

- **Why no direct light reaches a detector.** Terms on a detector (focus, centring,
  pointing, collimation, diameter) are measured on the sources' direct light, their main
  paths. In a fluorescence microscope the excitation's main path ends in the sample, so the
  camera gets none, while the dye's light drawn since 0.25.0 reaches it: Optimise said only
  "no direct light reaches detector". Now it says which term cannot be measured, what
  direct light is, where each source's direct light ends instead (the main ends with
  their share of its power), and what reaches the detector split off. The trace reports
  it per detector (`no_direct_light`) and then every source's ends (`direct_ends`). In the
  window, such a detector shows "direct: none" in red with the reason on hover in place of rows
  of zeros, its terms under Merit are marked "!" in red, with the reason on hover, and the dye's light is
  drawn dashed: it is drawn only and not traced with the sources' light.
- **Focus on a dye's light.** A focus, centring, pointing, collimation or diameter term
  can be measured on a dye's light instead of the sources' direct light: `emission =
  "<dye>"`, and optionally `source`, the one exciting it (default: the first that does).
  The light is the one drawn dashed, from the middle of what the source excites, over the
  cone the objective takes in, at the emission's peak, here with 6 rings (127 rays per
  excited layer); its main paths count. So a microscope's camera is focused on the image
  of a point in the sample. In the window: the term's "light" under Properties, and the
  term lists the dye. The optimise and tolerancing reports give `emission` and `source`.
  When none of the dye's light reaches the detector, the message says where it ends.

## 0.25.0 (2026-12-04)

- M24, aids to aligning a microscope, asked for by the user with a layout of their own:
  - **The dye's light is drawn.** Where a source excites a dye, a few rays of the light the
    dye gives off are traced from the middle of what is excited, in the band of its
    emission peak, over the cone the objective takes in, and drawn in their own colour with
    the source's rays. No extra source is needed to check the filters and the way back to
    the detector. Hiding a source hides the light it excites too.
  - **Every source is drawn.** The 400 rays drawn are shared out between the sources in
    turn. Before, they were the first 400 traced, so the first source could take them all.
  - **Optimise can focus and align apart.** Under Merit, "Optimise moves": all, focus only
    or alignment only; the `optimize` command's `only`. Focusing moves are slides along an
    item's own optical axis (within 10°) and correction collars; aligning moves are every
    other one. The others are held where they stand.
  - **Backfill.** The trace reports, per objective and source, how the light fills the
    back aperture: the beam's diameter in the pupil plane (2√2 × its RMS radius, an even
    disc's edge or a Gaussian's 1/e²) over 2 f NA, in %; 100 % fills it, above is overfilled
    and below underfilled. With it come the share of the power inside the aperture and how
    far the beam is off the axis. Light the barrel stops just behind the pupil counts where
    it would have crossed. Shown under the detectors, and a `backfill` merit term
    (`objective`, optional `source`, `target` in %, default 100) fills it by Optimise.

## 0.24.0 (2026-12-04)

- M22d, an objective's barrel clips (Q2). The barrel drawn in a layout stops the light
  that meets its outside (thread, shoulder, body, lower barrel, nose cone and front), and
  the front lets light through only within the front lens, both ways. The clipping is
  reported under the objective's id. The trace has a new face shape, a truncated cone, for
  the nose. A sample far from the design focus now loses the light that spreads beyond the
  front lens.

## 0.23.0 (2026-12-03)

- Mirror, in the Move panel of a table layout: choose X, Y or Z and press "Mirror in …".
  The selection is reflected across the plane through the selected item, square to that
  axis: the item stays on its hole with that part of its axis reversed (and a cube's
  ports), and a group's other members go to the other side of the plane. It is written at
  once, and waits while a move is pending.
- M22's exit check, as a window test. A 25×/1.10 water objective is kept in the library
  and placed again from it, with its back aperture drawn. One source is hidden and one
  turned off. A test dye's response on the camera equals the curves folded by hand (1e-9).
  The `signal` term equals `fluorescence`'s signal, and `irradiance` brings the sample to the
  design focus to 9 nm.
- Fixed: a sample placed face down, its axis away from the objective, sent its dye's light
  away from it, so `fluorescence`, `response` and the `signal` term found no light on the
  detector. The emission is now collected towards the objective's side.
- Fixed: a camera could not be added in the window, as no response could be imported there.
  The camera's dialog imports one ("Import a response…"). A detector's Properties choose or
  import its response, and a source's light list can import a spectrum.

## 0.22.0 (2026-12-03)

- M23, the browser by the toolbar's categories:
  - Optics has subsections Lenses, Filters, Mirrors and Microscopy, each with its count
    (0 when empty) and a box that shows or hides all of it, overriding the items' own
    boxes.
  - A filter cube is one entry under Filters, with its optics beneath it.
  - Irises and tubes join a sidecar's CAD bodies under Mechanics.

## 0.21.0 (2026-12-03)

- M22c: a sample's dyes in its Properties. It lists them with their concentration per layer,
  adds the design's other dyes, adds a made-up test dye, and imports one from FPbase's JSON
  or a table of spectra, its terms shown first.
- A test dye in a design: `gaussian = { excitation_nm = [peak, FWHM], emission_nm = [peak,
  FWHM] }` on a `[[fluorophore]]`, marked as made up.
- The response to wavelength (`graph`, `of = "response"`): of the light a point in the
  sample emits at each wavelength, the share a detector counts. Each dye's emission is drawn
  beside it, with the share of its photons counted.
- Merit terms that Optimise maximises:
  - `signal`: the fluorescence a detector counts;
  - `irradiance`: the light's concentration where it enters a sample, from its RMS radius.

  Both are scored against the design as it stands; `optimize` reports their values.
- The browser lists light paths, actuators and dyes, and adds light paths and actuators;
  Properties edits a light path's sources and detectors.
- Smoother graphs:
  - the irradiance map spreads each ray over a Gaussian of 0.7 of the rays' spacing, its
    power kept (`smooth = false` for the pixels as counted);
  - the window draws maps interpolated;
  - the spot diagram colours rays by the source that launched them.
- `view` passes the design's dyes, light paths and actuators on to the window.
- M23 drafted: the browser by the toolbar's categories (docs/milestones).

## 0.20.0 (2026-12-03)

- M22b, sources on their own: a source can be turned off (`enabled = false`). It is then not
  traced and adds to no analysis; the results say so, and a light path keeps its other
  sources, or is left out when all are off.
- Each traced ray names the source that launched it, split-off rays too (`trace`'s rays,
  `source`).
- In the window, every source in the browser has an eye that shows or hides its rays (the
  view only) and a switch that turns it on or off. Properties colours its rays by how they
  ended or by wavelength (`ray_colour`); View › Colour by Wavelength still colours every
  source's.

## 0.19.0 (2026-12-03)

- M22a, objectives as their makers give them: magnification and NA with the tube lens the
  magnification is for (`magnification`, `tube_lens`, default 200 mm; `focal_length` still
  reads), and the parfocal distance (`parfocal_distance`, default 45 mm), with the pupil at
  the shoulder unless `pupil_distance` is given; what was assumed is listed by `trace`.
- An objective is drawn as its barrel: thread, body, lower barrel and nose, narrowing to a
  front lens as wide as the design's cone of light, with the back aperture (2 f · NA) as a
  ring at the pupil plane; see-through in the window. It is drawn, not traced.
- Objectives in the parts library (`type = "objective"`), placed by `library` and made by
  `part-from-objective` (named after the magnification, NA and immersion, such as
  `25x-1.10-water`). The window's Ideal objective asks for magnification, NA, working
  distance, immersion (air, water or oil), tube lens and parfocal distance, and can keep it in
  the library; Objective from the library places it again. Properties shows the focal
  length, back aperture and pupil distance.
- A library glass may be a model glass `{ nd, vd }`.
- M22 drafted: objectives, sources and the signal (docs/milestones).

## 0.18.0 (2026-12-02)

- M21's exit check: a layout with two filter cubes and a stimulation path, built in the
  window, gives the light at the sample, the leak onto the camera and each dye's signal as
  the curves folded by hand (1e-9; a window test); the corpus filter sets give the numbers
  in the milestone again with `leak`, to 0.01 OD.
- Fixed: a dye's emission table, relative photons per nm, was interpolated in power between
  its points, and its bands weighed by its points alone; a dye partly in an emitter's band
  was off by up to 1e-4.
- Fixed: light between reflectors that face each other (a mirror across filters that reflect
  what they do not pass) split without end and ran out of memory. A ray now splits into at
  most 256 branches; the rest is followed no further, booked as `unfollowed_w`, and said.
- `leak` warns when the light left below its cutoff could change a leak (a tenth of it or
  more), with the cutoff to lower.
- The edits the window sends (`edit`) add, change and remove `[[fluorophore]]`,
  `[[actuator]]` and `[[light_path]]` entries.

## 0.17.0 (2026-12-02)

- M21h, the window: rays coloured by wavelength (View › Colour by Wavelength); the
  design's spectra in one graph (sources, filters, quantum efficiencies, dyes, actuators;
  also as OD) and the spectrum on a detector; a source's light and a filter's curve chosen in
  Properties; a cube's exciter, beamsplitter and emitter chosen there, and the cube moved and
  turned by its handles; `separation` (a button), `illumination`, `leak`, `fluorescence` and
  `combinations` (Trace's menu, with a form) shown as tables; `trace`'s warnings in Messages.
- Changed: in the Layout ribbon Apply moved into Trace's menu (Simulate keeps its button).

## 0.16.0 (2026-12-01)

- `import-fluorophore` reads tables too: the CSV FPbase's website exports, or plain two-column
  text, with the columns found by name (several that fit are refused), and the quantum yield
  and extinction coefficient given by the user with their source.
- Fixed: `import-curve` took a title line with the word "wavelength" for the header, and then
  found no numbers (CoolLED's LED spectra).
- `import-curve` warns when a detector's, source's or actuator's file has several columns of
  values and none was chosen.

## 0.15.0 (2026-12-01)

- M21f, `fluorescence`: one-photon fluorescence of dyes in a sample, excited by any source
  (widefield or focused): excitations, emission, collection, what each detector gets and
  counts, the crosstalk between dyes, and the signal against dyes, leak and dark counts with
  shot noise.
- M21g, independent light paths: `[[light_path]]` (sources that are on, and what for) and
  `[[actuator]]` (a relative action spectrum, such as an opsin's). `separation` gives per path
  the light in the sample by depth with its spot, what actuators take up, the dyes it excites
  and its light on the detectors; `combinations` tries every combination of candidate filters
  and ranks them by a goal with limits.
- No file-format change: older versions refuse the new tables.

## 0.14.0 (2026-12-01)

- M21d, the light at the sample: passive detectors (`passive = true`) record what crosses
  them, each way apart, and change no other result; `illumination` gives per source the
  power, spectrum and irradiance there, the share outside its exciter's band and each
  fluorophore's one-photon excitation rate. `trace` gives a detector's light by wavelength
  (`light`), `graph` draws it (`of = "detector-spectrum"`), and `quantum_efficiency` may be an
  imported response (`{ curve = "…" }`), which the Add controls offer as a camera.
- M21e, `leak`: the excitation light that reaches the detectors, by reflection (followed to
  1e-12 of the launched power) and scattered back by the sample (`diffuse_reflectance`),
  which filters held it back by how many OD, whether that is a bound, and the OD still needed.
- Spectra are summed more finely where a curve is steep and at the points of responses and
  dyes: a sparsely given curve's edge could be 0.4 % wrong.
- No file-format change: older versions refuse the new keys.

## 0.13.0 (2026-12-01)

- M21c, sources with a continuous spectrum: `spectrum_table`, an imported one
  (`import-curve`, kind source) or points in the design, relative power per nm; and a
  laser's `line_width_nm`. The geometry is traced in bands of at most 20 nm (`step_nm`),
  while every curve acts on wavelengths at most 1 nm apart, so filters cut the spectrum as
  they should. `embed` keeps the spectrum (`[resolved.spectrum]`).
- A source's `polarization` ("s" or "p") and coatings with a curve for each
  (`curve = { s = "…", p = "…" }`); where only their average is known, `trace` warns with
  what R and T may be.
- No file-format change: older versions refuse the new keys.

## 0.12.0 (2026-12-01)

- M21i, the Layout ribbon's Add controls by category: Lens, Filters, Source, Mirror,
  Detector, Microscopy and Mechanics, each with its types in a menu; the button adds the
  type last used. A type asks for what it needs before it is placed: a lens its focal
  length, diameter and glass (its radii are worked out), a source its wavelength and power,
  a filter which imported curve or part of its class. Objectives, samples, ideal lenses,
  curved mirrors, filters, beamsplitters and cubes can now be added in the window. The
  Simulate workspace has the same menus.
- Ideal filters: `coating = { pass_um = [[0.5, 0.54]], transmittance = 0.95, blocking_od = 6 }`,
  typed bands instead of a real part's curve. Every result of a design with one names them
  (`ideal_filters`). No file-format change: older versions refuse the coating.
- In Properties, all six kinds of source, and changing the kind leaves a design that reads.
  The `parts` command names a filter part's curve.
- Fixed: the ribbon's section menus were cut off below it. In the Layout ribbon the standard
  views and Export Placements are now in their sections' menus.

## 0.11.0 (2026-12-01)

- M21b, filters and beamsplitters as elements (`kind = "filter"`, `"beamsplitter"`): flat
  plates from a curve, a library part or, for a beamsplitter, a constant reflectance, round
  or rectangular, with a round or elliptical clear aperture. What a design does not give is
  a default and listed (`assumed` in `trace`). A beamsplitter's reflected light is a main
  path like the transmitted (`direct_power_w`, spots, footprints, the optimiser), and PSF,
  Gaussian beams, pulses and fields follow the branch that reaches their detector.
- `[[cube]]` in table layouts: an exciter, a beamsplitter at 45° and an emitter placed and
  moved as one, with a housing that clips (a new library part, `type = "cube"`, or its sizes
  in the design) and an optionally tilted emission seat. `cube-set` finds which curves of
  an imported filter set go where.
- `trace` warns about light outside an R/T curve's range, now booked as `outside_curves_w`
  (it was in `stopped_w`), and about a curve without an effective index met more than 5°
  from the angle it is for. Coatings may be constant (`{ reflectance = 0.5 }`).
- In Properties, changing an element's kind to filter, beamsplitter, lens or mirror leaves a
  design that reads (`filter` was offered and then refused). No file-format change: older
  versions refuse the new kinds and tables.

## 0.10.0 (2026-12-01)

- M21a, filters' curves measured: `curve-properties` gives a curve's class (bandpass with
  its number of bands, longpass, shortpass, notch, neutral), bands, edges and their widths,
  blocking and reflectance over stated wavelengths, and what a polarised beam may get where
  only an average is known; `graph` draws curves as T, R or OD (`of = "curve"`). A curve's
  floor (the least value a vendor's table ends at) makes an OD a lower bound, said so.
- `import-curve` asks what a table is (`kind`: filter, detector, source or actuator), keeps
  the kinds apart, and warns when a file imported as a filter says it is a camera's or a
  detector's (shown in the window too). The record keeps every set a curve came in, its
  polarisation, cone and floor, and whether it is a design.
- A curve moves with the angle of incidence when imported with its coating's effective index
  and where that comes from (`effective_index`, `effective_index_source`); `embed` keeps it.
  No file-format change: older versions refuse an embedded `effective_index` rather than
  trace without it.
- Changed: between its points a curve's T is interpolated in optical density, not linearly.
  Curves with closely spaced points change little (and blocking becomes right between
  points); a coarse table changes on its edges: halfway between T 0.1 and 0.9 it now gives
  0.3, where it gave 0.5.

## 0.9.0 (2026-11-27)

- Backscatter on the detector you choose: Add a term → backscatter puts the term on the
  detector selected in the browser or the view, and Properties has a "returning" tick
  for any detector. On a returning detector in the beam, `backscatter` is now what comes
  back over what goes through it (`through_w`, `backscatter_percent` in `trace`; above
  100 % more comes back than goes through, shown in red); at a laser, where all the
  launched power goes through, that is the value M17e gave. On a screen (behind a part,
  catching spill) it is the share of the launched power reaching it, where it was
  refused before. Older versions read the same files but measure a returning detector
  away from the laser against the launched power.
- An iris's opening as a degree of freedom (`kind = "opening"`: the change in its hole's
  diameter, mm), and a soft rim for it (`edge`, mm, on a `plate`: the light passed falls
  from all to none across it), so the power through the iris changes smoothly and the
  optimiser can set it; the "opening" button in an iris's Properties adds both. Proxies
  (irises, tubes) also take slides and tilts, and follow their group's degrees of
  freedom. Field propagation keeps an iris's exact edge. No file-format change: older
  versions refuse `edge`, `opening` and a proxy's `dof` rather than misread them.
- The results strip scrolls when its columns do not fit, instead of growing over the
  view (many detectors made the view too small to use).

## 0.8.0 (2026-11-25)

- Release builds: when a merged pull request raises the version, CI builds `optobench` and
  `optobench-ui` for Linux (x86_64, aarch64), macOS (Apple silicon, Intel) and Windows
  (x86_64) and publishes them as the GitHub release `v<version>`, with that version's
  changelog as its notes, a `SHA256SUMS.txt`, and the third-party licence notices
  (`THIRD-PARTY-LICENSES.txt`, made by cargo-about from `about.toml`) in every archive.

## 0.7.0 (2026-11-22)

- M20 the ends of guides: a free slide stops where a part would leave what guides it (a
  plate its rods, a post its holder, a lens its tube), not only where it would overlap
  another part; the `clearance` command says which stops are the end of a guide
  (`end_of_guide`) and takes `guide_gap` (the most play a guide may have, 0.5 mm), and the
  window shows "at the end of …". The layout stand-ins' cylinders are whole and a tube's
  bore and an iris's hole are now there for the clearance (their faces' loops ran the
  wrong way).
- Open and New ask where in the system's file dialog (Open also on ⌘O / Ctrl+O, starting
  in the open design's folder; New saves where chosen, adding `.optobench`); the title
  bar's path field is gone (it shows the design's name, its path on hover), and the data
  directory has a folder button.

## 0.6.0 (2026-11-21)

- M19 groups of CAD parts and the clearance in the window: an untagged CAD part's
  Properties have "moves with" (a lens's mount in the lens's group, made `<lens>
  assembly` when it has none); the browser lists a group with its CAD parts and opens its
  Properties, where free slides along X, Y and Z are added; under a free DOF, Find the
  space runs the clearance and shows how far it can go each way and what stops it.

## 0.5.0 (2026-11-21)

- M18 rough placement, then fine adjustment: a DOF with `range = "free"` is limited only
  by the space around its parts, found by the new `clearance` command (how far each way
  before a part sinks more than 0.05 mm into another, and which part stops it). In a
  sidecar a `[[group]]` takes `occurrences`: CAD parts, such as a lens's mount, that move
  with it. In a layout the items stand in as discs, boxes, tubes and plates. Optimise
  works in two stages: the free DOFs first, every adjuster held in the middle of its
  travel, then the adjusters alone; the window says so, and a DOF's range has a "free"
  checkbox. The move report no longer fails for groups whose DOFs have followers.

## 0.4.0 (2026-11-20)

- M13 writing into SolidCraft: a DOF may be bound to a user parameter or a joint value
  (`binding = { parameter = "…" }` or `{ joint = "…", index = … }`); `cad-moves` says what
  DOF values change in the CAD design (each part's move from where the design stands, or
  its bound parameters' and joints' changes). The live link writes them: a checkpoint,
  one batch, every value and placement read back, and the checkpoint restored when
  anything differs; the sidecar's CAD DOFs are then set back to 0. `optobench write-back
  {"path", "dofs"}` does it from the command line; in the window, Apply in SolidCraft
  (Align, with Live on) writes the last optimisation's values after asking. A contract
  test runs every command the link sends against an installed SolidCraft, nightly in CI
  against the latest release. After a write, each adjuster's range moves by the travel
  it used, so repeated writes stay within a mount's limits.

## 0.3.0 (2026-11-20)

- M12 the live link to SolidCraft, read only: `optobench-bridge` finds the running app
  (its control folder's token files, or `SOLIDCRAFT_CONTROL_PORT` and
  `SOLIDCRAFT_CONTROL_TOKEN`), checks the contracts of the commands it reads and refuses
  a SolidCraft whose contract changed, and reads the design: occurrences with their
  placements in the world, joints, parameters, its revision. `optobench live
  {"path": "<sidecar>"}` traces the sidecar against a STEP export of the design open in
  SolidCraft, again after each change (one JSON line per trace); in the window, Live
  (CAD) does the same and shows the parts where SolidCraft has them. `trace`, `view`,
  `optimize` and `graph` take `step`, a STEP file read in place of the one a sidecar
  names. SolidCraft must have Preferences › Assistant › Let AI agents connect on.
  When only placements changed (a part moved), the last export is traced with those
  occurrences moved instead of exporting again (`trace`, `view`, `optimize` and `graph`
  take `moves`), and the STEP files read lately stay converted in memory.
- The application has an icon: the title bar's mark, a lens outline with the beam
  through it, on a dark rounded square.

## 0.2.0 (2026-11-20)

- M17 table layouts, follow-ups: Aim in Properties turns a mirror so the light from one
  item goes to another (its normal halves the turn), and lenses, irises, tubes and
  screens to face the light from an item. Iris and Tube are added from the Layout's ADD
  section like the other items (on a clicked hole on a table layout), the browser lists
  them, and a proxy switches between plate and tube in Properties. An item's `mount` is
  chosen in Properties from the file's `[[mount]]` tables and the parts library, with
  the degrees of freedom it gives listed. A glass can be given by its catalogue numbers,
  `material = { nd = …, vd = … }` (a two-term Cauchy model); `view` gives each lens
  glass's nd and Vd. The lens editor designs a cemented achromat from its focal length
  and two glasses (thin-lens powers, then corrected for the thicknesses on the paraxial
  trace: f at the d line, one f at F and C). No file-format change: older versions refuse
  `{ nd, vd }` rather than misread it. A detector with `returning = true` stops nothing
  and records the light coming back across its plane (placed at a laser, what returns
  into it), with a Gaussian-weighted `returned` power; merit term `backscatter` (% of the
  launched power) makes the optimiser tilt or move faces until their reflections pass
  the laser by. Added from the window's Add a term, with a returning detector at the
  first source when there is none.

## 0.1.0 (2026-11-14)

The first numbered version: everything up to and including M16. From here each merged
pull request raises the version (AGENTS.md, Versions).

- M16 table layouts in the interface: Properties shows positions as X, Y, Z in mm (typed
  on a table layout), with labelled vectors and units; the breadboard is drawn under
  the items (`[table]` `columns`, `rows`, `corner`, optional) with a post from each item
  to its hole, and its pitch and size are set in Properties; Move puts arrows and rings
  on the selected item, snapped to the pitch or a typed step; Graph asks which graphs to
  draw, shows one at a time with a switcher, marks those out of date and redraws them;
  `trace` on a table layout says where to put two alignment irises on the bench.
  New items are placed by clicking a hole (Enter: after the last item). A lens shows its
  shape, focal length and back focal length, is designed from its focal length, and is
  edited radius by radius; doublets and triplets come from the parts library, and a
  lens's STEP file (`part-from-step`, or dropped on the window) becomes a library part.
  Merit term `diameter` (a target in mm: 2√2 × the RMS radius); a 5× beam expander is
  placed by the optimiser and checked against thick-lens theory. Groups: `group = "<id>"`
  on items, `[[group]]` DOFs that move every member; Move moves a whole group. Merit
  terms are added from the browser in the Layout workspace. The lens editor goes name,
  type, f, R, tc, glass, diameter, its values kept consistent (the diameter limited by
  the edge thickness), and Flip turns a lens round. On a table layout, degrees of
  freedom are added along and about the board's X, Y and Z (or along an item's axis),
  their ranges edited in Properties. `collimated` and `point` sources weight their rays
  by area, for even beams (results with them change slightly: less weight at the rim).
- Mounts in the parts library: a part file of `type = "mount"` keeps a mount's
  adjusters and ranges from its spec sheet; designs name it by key
  (`mount = "thorlabs/CXY1A"`), a design's own `[[mount]]` of that id taking precedence.
  `parts` lists mounts with their adjusters, `embed` keeps the ones a design uses.
- Rays in parallel (M7): the non-sequential trace runs its rays on every core
  (`[trace] threads`, default 0 for every core; 1 for the calling thread), with records
  and power ledger the same bit for bit as on one thread; wasm32 stays on one. The
  Thorlabs expander periscope traces 5.8× faster on 6 cores (0.065 s), its optimisation
  4.9×.
- M15d light by Monte Carlo: `fluence` and `heating` (and their graphs) take
  `transport = "monte-carlo"` (`packets`, `seed`, `gpu`, `threads`), run on the GPU when
  one is found, else on the CPU's threads; diffusion stays the default. The brain heating
  benchmark with Monte Carlo light gives 0.58 K per 100 mW (diffusion 0.47, measured
  1.86 ± 0.25).
- M15b tissue Monte Carlo on the GPU: new crate `optobench-gpu` runs the photon walk as a
  wgpu compute kernel (f32, xoshiro128**, deposits in exact 64-bit fixed point), with the
  CPU walk when no adapter is found. It meets the published slab benchmarks and equals
  the CPU within statistical error; about 30× one CPU core on a laptop GPU.
- M15a tissue Monte Carlo: `optobench_analysis::photon` walks weighted photon packets
  through a sample's layers (Henyey–Greenstein scattering, Fresnel at index steps, Russian
  roulette), launched from the traced rays where they enter the sample, recording
  absorbed power and fluence on the r–z grid, reflectance and transmittance. Checked
  against an absorbing slab's multiple reflections and Chandrasekhar's semi-infinite
  reflectance, and against the published slab benchmarks (van de Hulst's tables and
  Giovanelli's semi-infinite reflectance, as MCML and Prahl et al. quote them) and the
  transport equation's deep-fluence decay. The seeded generator moved to
  `optobench_math::random`.
- Mounts: `[[mount]]` tables describe a mount's adjusters once (kind, axis, `range` or
  `travel`, `source`); `mount = "<id>"` on an element, source or detector gives it those
  DOFs before the solve. DOFs take `travel` (the part placed in its middle) and
  `source`. `trace`, `optimize` and `tolerance` warn about slides that adjust 1 mm or
  less either way (`small_range_mm`).
- M14d adjustment range: merit term `headroom` keeps adjusters near the middle of their
  ranges where the optics leave a choice; `optimize` and the move report give each
  ranged DOF's adjustment room (travel used and left, the range after adjusting, a
  status, re-placement advice, warnings; `headroom_warning`); in tolerancing a
  compensator that runs out of range fails the trial, and the Monte Carlo reports each
  compensator's travel with advice.
- M14c tolerance report and graphs: `tolerance` writes `<design>.tolerance.json` and
  `.tolerance.md` with `report`; graph kinds `tolerance-histogram`,
  `tolerance-sensitivity` and `tolerance-yield`. Monte Carlo shares are now taken over
  each criterion's residual components, which keeps the ranking stable; sidecar
  tolerances can name a CAD element by its id. Exit check met on the golden periscope;
  runtimes recorded in the milestone.
- M14b Monte Carlo: new command `tolerance` (sensitivity, or `mode = "monte-carlo"` with
  `trials`, `seed`, `threads`): trials in parallel, each from its own random stream (the
  same results for any number of threads), per-criterion statistics, the yield and its
  error, and each tolerance's first-order share of each criterion's variance with the
  ranking.
- M14a tolerances: layouts and sidecars take `[[tolerance]]` (placement slides and tilts,
  DOF errors, lens radius, thickness and index, ideal-lens focal length; uniform, normal
  or end-point) and `[tolerancing]` (criteria with pass limits, compensators). New
  `optobench_optimize::tolerance`: a seeded generator (xoshiro256**), applying errors,
  evaluation with compensators re-optimised, and one-at-a-time sensitivities with RSS and
  ranking.
- M11 heating benchmark against Podgorski and Ranganathan (2016): the depth and
  field-size dependences agree; the absolute rise per 100 mW is about 4× lower than
  measured (0.47 against 1.86 ± 0.25 °C), reported in the milestone with where the gap
  may lie. The light in a sample now uses the delta-Eddington primary by default (the
  forward-scattered part kept in the primary beam), which the benchmark showed is needed
  for strongly forward-scattering tissue; `fluence` takes `primary = "ballistic"` for the
  former behaviour.
- M11d2 heating of a sample: sample layers take `thermal` properties (with their source)
  and samples `thermal_boundaries`; new command `heating` gives the temperature rise from
  the light the sample absorbs, steady or in time, parked or over a scanned field, with
  perfusion: power at the surface and the focal plane, peak and field-averaged rise, the
  heat balance, warnings; graph kinds `temperature-map` and `temperature-time`. Fixed:
  `fluence` refused a sample with no scattering layer.
- M11d1 the thermal solver: `optobench_analysis::thermal` gives the temperature rise from
  an absorbed power density, steady or in time (Crank–Nicolson, with an on/off or duty
  drive), with Pennes perfusion and fixed, insulated or heat-transfer boundaries, on a
  graded grid of rings; checked against the Gaussian source, its time course, the image
  method and the Pennes kernel.
- M11c emitters through the excited volume: `emission` with `excited_by`, `focus` and
  `fluorophore` spreads the emitter over a grid around a laser's focus weighted by I²,
  its photons those of the two-photon excitation, and adds up the budgets. The PSF can
  give intensities on a grid around its peak (`cloud`).
- M11b3 FPbase: new command `import-fluorophore` reads a fluorescent protein from the
  JSON the user downloaded from FPbase's API (spectra, extinction coefficient, quantum
  yield, lifetime, primary reference), shows FPbase's terms first, stores the files with
  their provenance and gives (or appends to a design) a `[[fluorophore]]` entry carrying
  FPbase's citation and the protein's DOI. The API has no two-photon data: a two-photon
  excitation spectrum exported from FPbase's website is imported from its own file
  (`two_photon`, the protein's `2P` column of FPbase's CSV export; relative with a
  cited peak, applied at the wavelength it was quoted at, or in GM). Fluorophores take
  `two_photon_spectrum` (relative) shaped by a peak cross-section. Licence review entry
  for FPbase.
- M11b2 the excitation volume: new command `excitation` gives a fluorophore's one- and
  two-photon excitation at a laser's focus (rates per molecule at the peak, saturation
  and per-pulse checks, two-photon excitations in the focus and photons emitted,
  one-photon excitations per depth, the pulse width at the focus). New graph kinds
  `excitation-depth`, `excitation-map` and `pulse-width`. The PSF can attenuate each
  plane wave by its ray's ballistic loss (`attenuated`), reports that transmission and
  the widths of I², and integrates I and I² over planes and the whole depth (`volume`);
  checked against Xu and Webb's (1996) thick-sample closed forms.
- M11b1 fluorophores, lasers and excitation rates: layouts and sidecars take
  `[[fluorophore]]` entries (quantum yield, lifetime, extinction coefficient with a
  relative excitation spectrum or a one-photon cross-section, two-photon cross-section
  in GM or as an action cross-section η σ₂, emission spectrum, concentrations in sample layers; a `source` is required).
  Sources take `pulse = { repetition_rate_mhz, width_fs, shape, prechirp_fs2 }`;
  objectives take `group_delay_dispersion_fs2`. New `optobench_materials::dispersion`
  (group index and group-velocity dispersion from a material's own formula; tables are
  refused) and `optobench_analysis::excitation` (one- and two-photon rates, pulse
  factors, Gaussian pulse broadening, the dispersion along a pulsed source's chief ray).
  Ray records gain `media`.
- M11c emission and photon budget: new command `emission` traces an emitter in a sample
  on its own and gives its photon budget in watts and photons per second: emitted,
  collected by the objective, lost in each part of the sample, at each element's faces
  (Fresnel, filter rejection) and clipped by each item, arriving at and counted by each
  detector, and where the rest ended; it closes. New source kind `isotropic` (equal
  solid angles into a cone of up to 180°; `power_w` is the total over all directions);
  layout sources may be `reversed`; detectors take an optional `quantum_efficiency`
  (number or table, with its source). An ideal objective now also takes light back from
  the sample through its front plane within its NA (sine condition reversed), where it
  used to clip it; a source inside a sample layer starts in that layer's medium. Ray
  records gain `face_losses`.
- M11a2 diffuse light: new command `fluence` gives the light in a sample, the direct beam
  from the traced rays and the diffuse light it scatters (diffusion approximation on rings
  about the axis, partial-current faces from the index step), with the absorbed power by
  layer and its density; new `graph` kinds `fluence-depth` and `absorption` (an x–z map on
  a log scale). Map colours are now computed once for files and the window alike.
- M11a1 turbid sample layers: a sample layer may give absorption µa, scattering µs and
  anisotropy g (numbers or spectra, with their source); the direct beam loses power at
  µa + µs, and the trace reports what it left in each part of each sample (absorbed,
  scattered); the power ledger gains `scattered_w`. The bundled water absorption is
  verified against Hale & Querry's Table I.
- M10c rays to fields and back: new command `field` carries a beam as a field from the
  source (its exact field) or a detector (from the traced rays) to a target detector,
  through ideal lenses and mechanics (plates, tube bores), with fibre coupling at the
  target and rays on from it through the rest of the scene. New `graph` kinds `field`,
  `field-phase` and `field-difference` (field minus rays on the target's pixels). Fixed:
  an ideal lens now adds the optical path of a perfect lens (rays unchanged); it is
  recorded twice in ray records, like an objective. M10's exit criterion is met.
- M10c (completed): absorbing bodies from CAD cut the field at nine planes through their
  depth, by counting crossings with their own faces; a lens or mirror body on the way is
  refused. Fields onto planes tilted about x or y, exactly (no interpolation), with the
  oblique incidence carried as a tilt and the obliquity in irradiance and power; `field`
  targets may be tilted. The sampling check now looks at the share of the lit field at
  coarse phase steps, so a hard edge's diffraction passes. M10 Field propagation and
  graphs is complete.
- M10b fields and propagation: new engine crate `optobench-field` (L4). Sampled fields
  with a spherical reference; propagation by the angular spectrum or Fresnel's integral
  in one transform, chosen from the grid's Fresnel number, through foci and past them;
  apertures with exact edges, thin lenses, Zernike phase maps; exact Gaussian beams;
  irradiance and phase maps. Checked against the q law, Fresnel's on-axis formula for a
  circular aperture, the Airy pattern, a truncated Gaussian, the Talbot effect and
  Maréchal's approximation. New dependency `rustfft` (MIT OR Apache-2.0), behind the
  crate's own transform interface.
- M10a2 more graphs, and graphs in the window: `graph` draws a Gaussian beam along its
  path, sweeps over a DOF, the wavefront error at the PSF peak and the optimiser's
  progress (`optimize` now returns its `history`). The window's Graph button (CAD,
  Layout, Simulate) draws the kind chosen in the results strip, with readouts, zoom, pan,
  map cursors with row and column profiles, and cursors linked across graphs. The
  `graph` command's saved-graph parameter is `saved`.
- M10a1 graphs: any result as a graph, built as data in the engine
  (`optobench_analysis::graph`, colours in `optobench_analysis::colour`) and written by
  the new command `graph` as SVG, CSV and JSON: PSF along the focus line, across the peak
  and as an x–z section, axial crossings by ray height, spot diagrams and irradiance
  maps. Graphs compare with saved graphs on shared axes, with a reference curve, or as
  a difference. Units are chosen for reading (nm, µm, mm; powers of ten taken out),
  colours have one job each (series, magnitude, difference, phase) and keep neighbours
  apart for colour-blind readers. Saved JSON now reads back bit for bit (`serde_json`
  exact float parsing).
- Roadmap: new milestone M10 Field propagation and graphs, before the sample. Fields are
  propagated between chosen planes where diffraction matters (apertures, pinholes, fibre
  coupling): rays are turned into a sampled field, propagated, and turned back into rays.
  Every result can be drawn as a graph and compared with theory, another design or an
  earlier run. The sample, fluorescence and heating milestone and those after it are now
  M11–M15; roadmap figure redrawn. docs/milestones/M10-field-propagation-and-graphs.md.
- M9c2 vectorial PSF and the exit check: new command `psf` gives the Richards–Wolf
  vectorial PSF behind an objective through the layers in front of it (stratified media),
  fed by the traced pupil field: peak irradiance, Strehl ratio, widths, axial and lateral
  profiles, for x, y, circular, radial or azimuthal pupil polarization. New DOF kind
  `collar`: an objective's correction collar, the change in the cover-glass thickness it
  corrects for. The focal shift into water matches the depth-dependent scaling of Loginov
  et al. (2024) to within 1 % for a dry NA 0.85 and an oil NA 1.4 objective. M9
  Microscopy is complete.
- M9c1 objectives in CAD and Gaussian beams: sidecars place `objective` and `sample`
  elements (an objective may name its CAD bodies, which the ideal model replaces); new
  command `gaussian` gives a Gaussian source's radius, curvature and waist at every
  element and detector, and an objective's pupil fill, from the traced system's ABCD and
  the q law. Fixed: ray records after an objective attributed points to the wrong faces;
  records now carry the optical path at every point.
- M9b scanning and relays: layout element `ideal_lens` (a perfect thin lens); new command
  `sweep` traces over a DOF's values and reports per value the detectors and each
  source's chief ray element by element (pupil walk, scan slopes, landing point and
  angle). The 4f galvo relay into an ideal objective matches the hand calculation to
  1e-9.
- M9a ideal objective and immersion: layout elements `objective` (focal length, NA,
  pupil distance, working distance, design immersion, cover glass and sample medium; the
  Abbe sine condition, rays stopped beyond f · NA) and `sample` (flat layers with the
  medium above and below). Design rays are traced backwards from the design focus and
  forwards through the layers actually present, so focal shift, spherical aberration and
  loss of aperture from index mismatch come from the trace; optical path is set for the
  PSF. New command `focus`: axial crossings by ray height, paraxial, marginal and best
  focus. Checked per ray for matched, dry-into-water, oil-into-water, dipping and
  well-plate cases.
- Fixed: on strongly curved exact faces (a torus patch 180° round its tube) the inside
  test accepted points across the surface from the face, so a lone curved face could
  block rays it should not. Such points are now decided in the face's parameter plane
  (the tessellation's boundary regions, with a grid for speed). The corpus assemblies
  trace exactly as before, within 3 % of the time.
- M8c3 icons and exit test: optobench's own icon set in SolidCraft's icon language
  (40 icons, drawn with egui's painter; an optics `beam` role), on every ribbon button and
  workspace tile; DOF buttons name their frame (a layout item's own axes, a sidecar's
  scene axes); the M8 exit test drives the window with `egui_kittest`: a layout built,
  traced, optimised and saved, and the golden periscope tagged, given DOFs, optimised with
  its move report and realigned, from the window alone. M8 Interface is complete.
- M8c2 editors: the interface edits designs through `edit`: every key of the selected
  entry, its degrees of freedom, New and Undo, adding lenses, mirrors, sources and
  detectors to a layout, the Simulate stages' editors and a runs strip, tagging CAD bodies
  as lenses or (by the face clicked) mirrors, applying optimised values, and importing
  files dropped on the window. `view` also returns the file's entries (`design`) and each
  CAD body's axes.
- M8c1 editing: new command `edit` changes a layout or sidecar in place and keeps its
  comments (`optobench_io::edit`, on `toml_edit`): set or unset keys of entries by id
  (merit terms by index, degrees of freedom by name), add and remove entries and DOFs,
  replace the whole text (undo), or start a new planar or table layout. An edit is
  written only when the design still reads, and returns the previous text.
- M8b shaded 3D view: the interface draws the scene shaded on wgpu (depth, 4× multisampling,
  edges and rays as lines, lenses as translucent glass), picks and highlights items under
  the pointer, switches between perspective and orthographic, and cuts the scene with a
  section plane across x, y or z. Exact faces are tessellated for display
  (`BrepFace::tessellate`, `optobench_io::mesh`; constrained Delaunay triangulation from
  the `spade` crate); `view` with `mesh` returns the triangles. The tessellated STEP
  fixtures enclose their volumes to 0.5 %.
- M8a interface frame: a desktop app, `optobench-ui [design.optobench] [--data-directory
  <dir>]` (egui 0.37, eframe, wgpu), in SolidCraft's dark theme with three workspaces:
  CAD and Layout as ribbons of tabs and sections, Simulate as stages with Trace as the
  primary button. Every button runs a command of the registry in the background; a
  browser (sources, optics, detectors, DOFs, mechanics), a view with the scene's
  wireframe and the traced rays (orbit, pan, zoom, pick, view gizmo), properties and a
  results strip (messages, power ledger, detectors). Commands now carry a label, an icon
  name and whether they write files (`commands` lists them). New command `view`: the
  scene's outlines for drawing (`optobench_io::wireframe`). `trace` takes `ray_paths` and
  returns the paths of that many rays. A missing material now names the data directory
  that was searched.
- M7a performance: the inside test of trimmed faces (91 % of trace time) now uses a
  bounding-volume tree of boundary segments, and on flat faces a row grid with crossing
  counts (the exact test still decides next to edges); faces skip surface hits beyond the
  nearest hit found so far. The Thorlabs beam-expander periscope traces in 0.40 s instead
  of 3.4 s and optimises in 50 s instead of about 25 minutes, with unchanged results.
  `examples/trace_timing` times a design. Design decisions for the interface recorded.
- Roadmap: two milestones after M6, M7 Performance (converted-face cache, parallel rays,
  faster B-spline seeding, fewer traces per optimiser step; exit: the Thorlabs
  beam-expander periscope optimised in under 2 minutes) and M8 Interface (a stand-alone
  desktop app in SolidCraft's style with CAD, LAYOUT and SIMULATE workspaces). The
  microscopy pack and later milestones are now M9–M14; roadmap figure redrawn.
- M6c move report and re-export diff: `optimize` with `report` writes
  `<design>.moves.json` and `.moves.md` (per DOF the current and suggested value; per
  moved part the move from its STEP pose as translation, axis and angle, 3 × 4 matrix and
  SolidCraft `occurrence.move` command; for layouts the DOF values to set). The new
  command `check-moves` compares every body of a re-exported assembly with the report and
  gives the merit as it is now. Golden periscope fixtures (`periscope*.step`: two 45°
  mirrors and a 2× Galilean expander, aligned, misaligned and realigned by the report's
  moves): the M6 exit criterion holds. `Scene::movement`, `Scene::dof_targets`.
- M6b optimiser: damped least squares (Levenberg–Marquardt with bounds,
  `optobench_optimize::lm`) over a scene's free DOFs; merit terms focus, centring,
  pointing, collimation and power (`[[merit]]` in layout and sidecar files, or the
  command's `merit`); the `optimize` command returns each DOF's start and suggested value
  and every term before and after. Detectors report the direct beam's mean slope and RMS
  slope spread (`direct_mean_slope_mrad`, `direct_rms_slope_mrad`). Fixed: a scene's poses
  now always match its DOF values (`Scene::placed` at reading, `moved` by the change), so
  moving twice no longer adds the offsets twice.
- M6a degrees of freedom (`optobench_scene::dof`): `dof = [...]` on elements, sources and
  detectors in layout and sidecar files: slides and tilts about a pivot, with ranges,
  `locked`, and coupled DOFs (`follows`, `ratio`). In a sidecar a DOF moves the element's
  whole CAD occurrence. `trace` takes `dofs` values (mm, degrees) and reports them. The
  closest-key hint counts swapped letters as one edit (`rnage` → `range`).
- M5c3 embedded parameters: the `embed` command writes a `[resolved]` section at the end
  of a layout or sidecar with the library parts, R/T curves and imported materials the
  trace used, each with its file's SHA-256 (`optobench_io::resolved`). Readers use
  embedded values first, so a shared design traces as saved without the library; `trace`
  reports how each compares with the user's data (`embedded`). Values from sources marked
  `redistribute = false` are listed, not embedded, unless `include_restricted`. Curve
  units are converted by division, so round values stay round. M5 is complete.
- `import-curve` imports a vendor's filter set from a ZIP archive of tables, one curve
  per table named after its file (`name` becomes an optional prefix), and reads filter
  spectra as text with a described format (`Data format: Wavelength (nm) <tab>
  Transmission (0 to 1)`, as Semrock publishes them). The record keeps the angle of
  incidence the curve is for (`AOI: 45`) and the set it came from; note lines are kept
  whole. `name` is optional for single files too (named after the file). Checked on
  Semrock FF03-525/50 and the LF488/561-2X2M-C set (two exciters, two emitters, the
  Di03-R488/561 dichroic at 45°).
- `import-curve` reads spreadsheets (`.xlsx`) as vendors publish measured curves, with
  our own ZIP reader (APPNOTE), Deflate (RFC 1951), CRC-32 and a small XML reader for the
  sheet cells (`optobench_io::xlsx`); no new dependencies. Columns and units now come from
  a header row naming the wavelength (`Wavelength (nm) | Optical Density |
  % Transmission`), for delimited text too, which also reads quoted cells. New parameter
  `sheet`; the record keeps the header and the vendor's notes (description, disclaimer,
  citation request). Checked on Thorlabs' MVF52A data: CWL 525.5 nm, FWHM 39 nm.
- M5c2 coatings in files: `coating` is `"uncoated"`, `"ideal"`, `{ curve = "<name>" }`
  or `{ layers = [...] }` (thickness in nm or a quarter wave at a wavelength, listed from
  the air side), and `coatings` gives one per surface, in part, layout and sidecar files.
  On a filter part, and on the new sidecar element kind `filter`, a curve is the whole
  filter's measured response: it goes on one face and the others are ideal, so it counts
  once. Library parts' coatings land on the STEP faces that are each surface. New
  commands `import-curve` (vendor tables as CSV: nm or µm, percent or fraction, R = 1 − T
  or 0 without a reflectance column, noise clipped and reported) and `curves`. The scene
  model takes per-surface coatings (`ElementKind::Lens::coatings`,
  `SolidRole::Lens::face_coatings`).
- M5c1 parts library: part files (`kind = "part"`: prescription, glasses, outline, spec
  sheet source) in `<user data directory>/optobench/library/parts/<vendor>/`; commands
  `import-part` and `parts`. Layout elements take `library = "<vendor>/<part>"` (with
  `reversed`); sidecar lens elements take `library` and pick the part's glass bodies by
  shape, leaving its mount to absorb. STEP products named after a part are tagged
  automatically (`[library] automatic = false` to switch off). Radii, centre thicknesses
  and diameters read from STEP are checked against the part and differences above
  0.05 mm reported in the trace report (`parts`). `optobench-library` gets its first
  content: `Part`, `Library`, `profile`, `compare`.
- M5b sources and detectors: Gaussian beams (1/e² waist diameter, M²; the ray bundle's
  second-moment width follows w(z) = w₀√(1 + (z/z_R)²) exactly), fiber ends (core
  diameter, NA) and Lambertian LEDs (square emitter), each with an optional `spectrum` of
  weighted lines sharing the power; source kinds `gaussian`, `fiber`, `led` in layout and
  sidecar files. Detectors report the power by angle from their normal in 5° bins
  (`angular_power_w` in the trace report).
- M5a power physics: ray splitting at partly reflecting faces down to a cutoff (default
  1e-6 of the source power, `[trace]` in layout and sidecar files), with the power
  ledger gaining "below cutoff"; coatings as thin-film stacks (characteristic matrices,
  absorbing layers) and measured R/T curves (`optobench_trace::coating`); footprints of
  the direct beam on every optical element; detectors report the direct image beside the
  total. `optobench_math::Complex`. Splitting is on by default, so reports change: total
  detector power now includes ghosts.
- M4d: golden cage relay from SolidCraft primitives with its sidecar and expected report
  (committed), re-export test, and the `export-placements` command (poses and a sidecar
  skeleton from a layout). The geometry fingerprint now includes the body's size. M4 is
  complete.
- SVG layout view of CAD scenes: one outline (convex hull) per optical element and per
  component occurrence instead of every face edge; optical elements labelled. The golden
  Thorlabs view went from 16 MB to 33 KB. Exact silhouettes and STEP performance are on
  the roadmap (design.md, Improvements).
- M4c sidecar v1 (`optobench_io::sidecar`): lens and mirror elements on STEP bodies
  matched by product, occurrence path or geometry fingerprint; sources and detectors in
  the STEP frame or relative to a body; untagged bodies absorb. `trace` takes sidecars;
  new command `bodies`. Non-sequential trace: coincident faces of touching solids
  (cemented doublets) refract once, glass to glass. Scene model: `Solid` with absorber,
  lens and mirror roles. Material import accepts the database's `PROPERTIES` block. SVG
  view thins solid outlines.
- M4b exact geometry: `optobench_surfaces::brep` (trimmed B-rep faces on analytic,
  B-spline, revolution and extrusion surfaces; closed-form, bracketed or Newton ray
  intersection with the residual of every hit; 3D trimming by the nearest boundary
  segment), `optobench_trace::bvh` and its use in the non-sequential trace (`Shape::Brep`,
  `build_index`), and `optobench_io::step::faces` (STEP bodies to placed exact faces,
  seams left out of the boundary). Golden assembly: worst residual 3.7e-10 mm over 20 000
  rays.
- M4a STEP reader (`optobench_io::step`), our own: ISO 10303-21 exchange structure
  (simple and complex entities, typed parameters, encoded strings); AP203/AP214/AP242
  products, assembly tree and placements; length and angle units per context to mm and
  radians; B-rep solids and surface models with plane, cylinder, cone, sphere, torus,
  B-spline (rational too), surfaces of revolution and linear extrusion, and line,
  circle, ellipse and B-spline edges; unsupported entities counted by type. STEP test
  fixtures made by SolidCraft from committed scripts.
- M3c scene files and the `trace` command: the `.optobench` layout file (TOML; format tag
  and kind on the first two lines; strict keys naming the closest valid key; planar and
  table layouts; materials by bundled or imported name, or by index); `trace` reports
  detectors, clipping per element or proxy and the power ledger, and writes a top or
  side SVG layout view. Example scenes in `examples/`. New dependency: `toml` (MIT OR
  Apache-2.0).
- M3b scene model (`optobench-scene`): lenses (inline surfaces, thicknesses, materials,
  diameter, clear aperture, ground edge as an absorber), mirrors, collimated and point
  sources, tube and plate proxies, detectors with irradiance maps; planar layouts along a
  folded axis and table layouts on a breadboard grid; building the non-sequential system,
  launching rays, per-detector results and a clipping list per item.
- M3a non-sequential trace (`optobench_trace::nonsequential`): faces (surface profile or
  cylinder, placed and bounded by a disk, annulus, rectangle or square with hole) between
  two media; refracting (Fresnel loss, total internal reflection followed), mirror,
  absorber and detector roles; clear-aperture clipping at element edges; nearest-hit
  search; ray history and end state; power ledger over all rays.
- M2c import: commands `import-material` (a refractiveindex.info YAML file the user
  downloaded; first call shows its notice and references, `accept_licence: true` stores
  it under `<data directory>/optobench/sources/refractiveindex.info/<sha256>/`, marked
  `redistribute = false` unless asked) and `materials` (bundled and imported).
  `optobench-materials`: all nine refractiveindex.info dispersion formulas
  (`DispersionFormula`) and `Composite` (n and k from separate models).
  `optobench-io`: strict reader for the database's YAML subset, the material store, and
  SHA-256 (FIPS 180-4) for checksums. No network download (decided 2026-11-07).
- M2c licence review (`docs/licence-review.md`), decided 2026-11-07: four literature
  datasets bundled as CC0 transcriptions from the refractiveindex.info database, not yet
  verified against the original papers; manufacturer catalogues are fetch-only.
  `optobench_materials::bundled`: fused silica (Malitson), standard air (Ciddor), water
  at 19–24 °C (index Daimon & Masumura, extinction Hale & Querry) and the Hale & Querry
  table, each with its provenance. First bundled asset: the water n,k table.
- M2b analyses (`optobench-analysis`): aperture stop, paraxial entrance and exit pupils,
  fields as angles (object at infinity), paraxial or real ray aiming; spot diagram
  (hexapolar sampling, centroid, RMS and geometric radius); tangential and sagittal ray
  fans; OPD against a reference sphere on the chief ray's image point; Zernike fit in
  ANSI/OSA order with unit-RMS normalisation. Supporting changes: Householder QR least
  squares in `optobench-math`, `trace_ignoring_apertures`, and a 1e-9 mm edge tolerance
  on clear apertures.
- M2a dispersion models and power on rays:
  - `optobench-materials`: `Material` trait (n, k, absorption coefficient; errors outside
    the valid range), models Constant, Sellmeier, Schott, Cauchy and Tabulated n,k.
  - `optobench-trace`: Fresnel s/p amplitude and power coefficients; media are
    materials evaluated at each ray's wavelength; uncoated surfaces lose the Fresnel
    reflection, media absorb by Beer–Lambert, and every ray carries a power ledger.
  - API change: `object_index`/`index_after` become `object_medium`/`medium_after`
    (a plain `f64` still works), and paraxial analysis takes a wavelength.
  - Literature citations now name the chapter, not the section.
- M1 sequential core:
  - `optobench-math`: `Rotation` (axis-angle), rigid `Transform`, `Frame`, degree helpers
    for the boundary, Newton and bracket-safeguarded Newton root finding.
  - `optobench-surfaces`: `Surface` trait (sag, slope, normal, intersection); plane,
    sphere, conic (closed form, vertex-sheet root) and even asphere (Newton from the base
    conic); circular clear aperture with hit / vignetted / miss.
  - `optobench-trace`: `Ray`; vector Snell's law with total internal reflection;
    sequential real-ray trace with optical path length; paraxial y-nu trace and cardinal
    points (EFL, BFL, FFL, principal planes), mirrors by the signed-index convention.
  - Reference tests: lensmaker, thick lens to 1e-9, parabola focus < 1e-12 mm, Snell,
    Brewster, critical angle, Lagrange invariant, equal optical path to a perfect focus.
- M0: workspace with layered crates, `optobench version`, repository checks
  (`cargo xtask check`: layers, naming deny-list, bundled assets), CI, design note.
- File format: `optobench/1` (defined, not yet written by any command).
- M0: command registry (`optobench-commands`): JSON parameters in, JSON result out, strict
  parameter keys, JSON errors with stable codes. Commands `version` and `commands`; the
  CLI is `optobench <command> [parameters]`. First third-party dependency: `serde_json`.
- CI: checks on GitHub Actions; `cargo xtask naming` also checks command ids.

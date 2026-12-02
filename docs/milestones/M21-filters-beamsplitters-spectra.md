# M21 Filters, beamsplitters and spectra

Drafted 2026-11-30, started 2026-12-01 (M21a). Asked for by the user: filters and beamsplitters in
standalone scenes, with their reflectance, transmittance and spectral response; the light
that reaches the sample, what comes back, and the fluorescence on the detector; and
combinations of filters that keep independent light paths apart (optogenetics while
imaging). Open questions keep their numbers; the answered ones are under Decided.

Proposed exit criterion: in a table layout built in the window, with two filter cubes and
a stimulation path, the spectrum and power at the sample, the excitation light leaking
onto each detector, and each fluorophore's signal on each detector equal the products of
the curves folded by hand (made-up curves, 1e-9); and the filter sets the user supplies
(`corpus/filters`) are read and measured, with the numbers under What the corpus shows.

**Exit check (2026-12-02).** Met, but for one control the window lacks. The layout is
built with the Add controls (two lamps, two cubes, an ideal objective, a sample, a camera, a
passive detector) and placed, filled and given its light by the edits its Properties send.
Made-up curves, flat where light falls with every edge on a whole nm. Results, in the window
test `the_m21_exit_layout_is_built_in_the_window_and_folds_as_by_hand`:

- **Equal to the hand fold at 1e-9:** `separation`, `fluorescence`, `leak` and
  `illumination` give the power, photons, mean wavelength and spectrum at the sample, the
  opsin's uptake, the leak onto the camera and the OD each filter took, and each dye's share
  through the filters and signal on the camera.
- **Excitations, the one exception:** the ratio of the dyes' excitations equals the fold to
  1e-12 on the stimulation path and to 1e-7 on the imaging path. The imaging light crosses
  C2's beamsplitter plate at 45°, and the plate shifts each band by its own index.
- **Two faults found and fixed:**
  - A dye's emission was interpolated in power, not photons (1e-4 off).
  - Facing reflectors split without end and ran out of memory (see the CHANGELOG).
- **Missing in the window:** no control adds dyes from tables, actuators or light paths.
  The test adds them with the `edit` operations the window sends, which now take those
  tables.

The corpus sets were measured again with `leak` (see What the corpus shows).

## Decided

With the user (2026-11-30):

- Widefield and laser scanning both (Q1): one-photon emitters fill the illuminated layer
  or follow a focused beam
- Polarisation by s and p curves; polarised ray tracing stays out (Q4). Every curve in the
  corpus is an average (`Polarization: A`), the dedicated laser dichroic included, so s and
  p stay optional: without them the average is used, with the bounds of the method
- Backscatter starts with a diffuse reflectance the user gives; Monte Carlo exits follow
  later and are not part of the exit (Q6)
- Beamsplitters stand at 45° to the beam; exciters and emitters are perpendicular to it.
  Usually they sit in a cube like Thorlabs' DFM1; other vendors' cubes follow the same
  principle with other dimensions
- A cube's tilted seat is on the emission port only, against reflections, and mostly for
  laser systems: an option, off by default (Q11)
- Filters default to 2.0 mm thick with a 21 mm clear aperture, where the user gives neither
  (Q12). From the user, as Semrock's product pages give them: 461/41 and 529/42 are 2.0 mm
  with at least 21 mm, and most multiband exciters the same
- Beamsplitters default to 25.2 × 35.6 mm, 1.05 mm thick, fused silica, with an 80 %
  elliptical clear aperture (Q13, Q14): the thickness and aperture are the user's values
  for the GFP and the multiband dichroic. The product page says "elliptical" without saying
  of what; taken as an ellipse with axes 80 % of the sides, 20.2 × 28.5 mm, which at 45°
  shows as a circle of 20.1 mm
- Reference cases (Q2): GFP and RFP fluorophores with channelrhodopsins, standard and
  red-shifted; camera responses from a file or a vendor's spec sheet. The first one:
  jRGECO imaged while the 470 nm LED of a Spectra X stimulates ChR2 coupled to BFP
- Optogenetics is reported as the light received in the sample, with the beam taken as
  properly focused: no threshold and no judgement of what is enough (Q8). Multiphoton
  uncaging is an option for later

With the user (2026-12-01), for M21i: placing a type of filter no imported curve has offers
the import, or an ideal filter from typed values, marked as ideal (Q15); the categories are
those listed, with beamsplitters and cubes under Filters (Q16).

## Scope

In: layouts (standalone). Single-band, multiband, longpass, shortpass and notch filters,
dichroic and neutral beamsplitters; steady light; one-photon excitation (two-photon stays
as M11b has it).

Out, unless the user says otherwise: sidecars (CAD scenes) beyond what they get from
sharing the reader; designing thin-film stacks; interference between light paths;
polarised ray tracing (Q4); autofluorescence of filters and glass; opsin kinetics and
activation thresholds; bleaching.

Later: multiphoton uncaging, on M11b's two-photon excitation (a cage needs a two-photon
uncaging cross-section, from the user), and the infrared blocking it asks of the filters.

## What is there, and what is missing

Checked in the code and, where marked †, by tracing a made-up layout (0.9.0, 2026-11-30).

| Asked for | There today | Missing |
| --- | --- | --- |
| Filter and dichroic curves | `import-curve` (text, spreadsheets, a vendor's ZIP set; Semrock's format read, its angle of incidence kept), `Coating::Curve`, library parts of `type = "filter"` | Any measurement of a curve (bands, edges, blocking); a curve at other angles, or for s and p; R is taken as 1 − T when a file gives only T; T is interpolated linearly, also where it spans decades |
| Filters and beamsplitters as elements | A `lens` plate with a curve on one face | Kinds of their own; a filter cube. The window offers kind `filter`, which the reader refuses † |
| A light path that branches | Both branches are traced and the power is right | The reflected branch counts as a ghost: at a 98 % reflecting dichroic the detector gets 0.98 W with `direct_power_w` 0 † , so spot, pointing, footprints and the optimiser do not see it. Planar layouts have one axis |
| Light outside a curve's range | The power is booked as `stopped` | No warning † |
| Light sources | Gaussian, collimated, point, fibre, LED, isotropic; `spectrum` as weighted lines | A continuous spectrum from a table; what coherent means for each kind |
| Light at the sample | Objective, sample layers, detectors | A detector absorbs, so nothing can be measured at the sample while the light goes on; no detector reports a spectrum |
| Backscatter | `returning` detectors, Fresnel reflections from faces, Monte Carlo's total reflected power (M15) | Light scattered in the sample does not come back as rays, so its leak through an emission filter cannot be traced; paths below `split_cutoff` (1e-6 of the launched power) are dropped, about where blocking matters |
| Fluorescence on the detector | `emission`: photon budget through filters with quantum efficiency; spread through the focus for two-photon | One-photon excitation by a source with a spectrum (`excitation` refuses one); where one-photon light is emitted; the spectrum on the detector; crosstalk between fluorophores |
| Combinations | None | Sources, fluorophores and detectors as a matrix; comparing filter choices |

## The method

1. **Trace the geometry, fold the spectrum.** A filter's edge is a few nm wide and its
   blocking spans many decades, so tracing one ray per nm costs much and still undersamples.
   Rays are traced at a few wavelengths (dispersion is smooth) and each recorded path
   remembers the curves it met and at what angle. The path's response is their product on
   a fine grid: every breakpoint of the curves and spectra involved. One trace then serves
   every wavelength, and every choice of filter for the same geometry (M21g).
2. **Amounts.** Spectral power in W/nm, photons/(s nm) and their integrals, by the
   trapezium rule on the merged grid.
3. **Blocking.** OD = −log₁₀ T, never infinite: a value at or below the file's floor is
   reported as "OD at least", with the floor. Floors carry through products: a result
   that rests on floor values is a bound, and the share of it that does is reported. T is
   interpolated in OD where both neighbours are positive, linearly otherwise (Q3,
   decided 2026-12-01).
4. **Angle.** For a curve known at θ₀ and an effective index n, the curve at θ is the one
   at λ₀ with λ = λ₀ √((n² − sin² θ) / (n² − sin² θ₀)) (θ₀ = 0: the usual blue shift;
   H. A. Macleod, *Thin-Film Optical Filters*, 4th ed.). It needs the user's n with its
   source; without it, the curve is used as measured with a warning beyond 5° from θ₀.
   The formula moves a curve and does not split s from p, so at 45° curves given for s
   and p are used when there are any.
   **Polarisation.** With only an average curve, a linearly polarised beam's T and R are
   bounded, not guessed: T_s and T_p lie in 0 to 1 and average to T, so each lies between
   max(0, 2T − 1) and min(1, 2T), and so does any mixture of them (R likewise). A source
   may say its polarisation (`s`, `p` or none, default none); with s and p curves it is
   used, without them the average and its bounds are reported.
5. **Range.** A leak is stated with the wavelengths it was summed over, by default where
   the source emits and the detector counts. Where either is not given, the report says
   so: the corpus sets open again in the infrared (below).
6. **Coherence.** Power from different paths and lines is always added, never interfered.
   Coherent kinds (`collimated`, `gaussian`) may also feed `psf` and `field`, which keep
   refusing the incoherent ones (`led`, `fiber`, `point`, and any source with a spectrum).

## What the corpus shows

Read on 2026-11-30 with `import-curve` (0.9.0): 20 different curves in sets and
single files (`BLP01-664R`, `SP01-633RU`, `Di01-R405/488/532/635`, `GFP-B-Basic`, `Cy5-B-Basic`, and one quad set
twice: `DA_FI_TR_Cy5-A` with multiband exciter and emitter, `DA_FI_TR_Cy5-4X4M-C` with
four of each; both with the same dichroic, the same data). Bands and ODs from a scratch
calculation (linear interpolation, flat spectrum), to be done again by M21a.

**Measured again on 2026-12-02 with `leak`**: a flat lamp, the set in a cube, a reflector of
R 0.01 where the sample would be (a perfect mirror makes a cavity with the filters), and
`cutoff` 1e-18. Every OD below is the same to 0.01 OD, and so are the floor shares:

| Set | OD 350–900 nm | Floor share | OD 350–1100 nm |
| --- | --- | --- | --- |
| GFP | 8.58 | 100 % | 2.80 |
| Cy5 | 8.49 | 98 % | 2.09 |
| quad A | 7.95 | 100 % | 3.75 |

The camera table and the 4 × 4 pair table also agree to 0.01 OD.

The cutoff matters: at the default 1e-12 the light from the weak reflector fell below it,
and `leak` reported 9.5 instead of 8.6 for GFP. It now warns when the light below its
cutoff is a tenth of a leak or more.

- **The data are the vendor's theoretical designs**, 200–2700 nm in steps of 0.1 nm, T
  only, averaged polarisation, 0° (filters) or 45° (dichroics), no cone (`CHA: 0`). So
  every R here is 1 − T, and a real part with an angular spread may block less.
- **Everything has a floor of 1e-7** (OD 7). In the GFP and Cy5 sets over 350–900 nm, 100 %
  and 98 % of the leak rests on it, so "OD 8.6" and "OD 8.5" (the excitation reflected by
  the dichroic, returned whole, and passed by dichroic and emitter) are bounds.
- **The infrared leaks.** The same sum to 1100 nm gives OD 2.8 (GFP), 2.1 (Cy5) and 3.8
  (quad A); exciter and emitter each transmit there (Cy5: 0.51 together at 1051 nm). A
  source or camera that reaches the infrared needs an extra blocker.
- **Names are not 50 % edges.** 461/41 has its 50 % points at 437.5 and 483.8 nm (46.3 nm
  apart), `BLP01-664R` at 677.9 nm, `SP01-633RU` at 627.9 nm. A data sheet's band is a
  guaranteed one: M21a measures 50 % edges and the band above a given T, and
  a sheet is compared with its own definition.
- **Shared dichroic, split filters: pairs matter.** Excitation OD through dichroic and
  emitter, 350–900 nm, flat spectrum (rows exciters, columns emitters):

  | | 440/40 | 525/30 | 607/36 | 684/24 |
  | --- | --- | --- | --- | --- |
  | 387/11 | 7.8 | 5.2 | 7.4 | 6.5 |
  | 485/20 | 7.9 | 7.6 | 7.9 | 7.1 |
  | 560/25 | 8.1 | 4.3 | 8.1 | 8.2 |
  | 650/13 | 7.9 | 7.8 | 7.7 | 7.9 |

  The 525/30 emitter is the weak one, with the 560/25 and 387/11 exciters: their product
  reaches OD 1.6 near 543 and 382 nm, and the dichroic has to block the rest. Pairs used
  one at a time keep the diagonal; light on together needs the whole table. This is what
  `combinations` and `separation` (M21g) must find, and the set makes a test of it.
- **The laser dichroic** (`Di01-R405/488/532/635`, 45°, average) reflects 0.9999 at 405 nm,
  0.968 at 488, 0.970 at 532 and 0.980 at 635, and passes 561 nm (R 0.04), with 50 % points
  at 422.4–466.0, 497.8–522.9, 541.6–621.8 and 656.0–831.6 nm in 350–900 nm. For a polarised
  laser its average alone gives R between 0.936 and 1 at 488 nm and 0.940 and 1 at 532 nm.
- One dichroic is in two sets, and `import-curve` records one `set` per curve: the second
  import replaces the first. M21a makes it a list.

**The cube.** Thorlabs' DFM1 STEP file (TTN042093-E0W, fetched from the link the user gave;
read by our reader, one body, 335 faces, no skipped faces) has its optical axes crossing
31.75 mm above its base in a 50.8 mm square, a 45° dichroic seat, and on one port a seat
plane pair tilted 3° from the beam (sin 3° = 0.0523, 14.5 and 18.4–19.1 mm from the axes'
crossing). The user says that seat is the emission port's, tilted against reflections. By the angle
model 3° moves a 500 nm edge by about 0.2 nm (n = 1.8).

**The camera.** A Hamamatsu ORCA-Flash4.0 V3 response (tab-separated, 69 rows, 400–998 nm,
greatest 0.83 at 568 nm, its sources in `%` lines).

- `import-curve` takes it as a filter: transmittance = QE, R = 1 − QE, and no warning.
  Quantum efficiency can only be typed into a design today. M21a and M21d
- It counts the infrared less, but not to nothing (7 % at 998 nm). The leak above, summed
  over 400–998 nm (flat spectrum, light counted over light on the sample):

  | | 400–900 nm | 400–998 nm | 400–998 nm without the camera |
  | --- | --- | --- | --- |
  | GFP | 8.7 | 7.6 | 6.5 |
  | Cy5 | 8.6 | 7.6 | 6.6 |
  | quad A | 8.0 | 6.8 | 5.8 |

- It starts at 400 nm, so the 387/11 exciter lies outside it: a response is never extended
  without saying so, and light it does not cover is reported apart

**Reference cases and their hard part.** Standard channelrhodopsins absorb blue light, where
GFP is excited, so GFP imaging drives them: a filter choice cannot separate the two.
Separable pairs to set up are RFP imaging with a standard channelrhodopsin, and GFP imaging
with a red-shifted one, whose absorption still reaches into the blue. How far apart they
come is what `separation` reports, from the user's action spectra; no values are assumed.

**The first reference case on these filters** (jRGECO, ChR2-BFP, 470 nm LED). The LED's
spectrum is not in the corpus; a flat 458–482 nm stands in for it (an assumption: the
engine's filters are exchangeable). Leaks are over the light that reaches the sample.

| Dichroic | 470 nm band reflected | its leak through 607/36 | 560/25 reflected |
| --- | --- | --- | --- |
| quad, FF410/504/582/669 | 0.69 | OD 8.0 | 0.993 |
| laser quad, Di01-R405/488/532/635 | 0.66 | OD 8.0 | 0.04 |
| GFP, FF498 | 0.9999 | OD 10.9 | 0.02 |

- The quad dichroic carries both lights and 607/36 keeps the 470 nm light out (a bound: every
  point of it is on the floor), but its edge is at 465.1 nm, inside the band: R is 0.06 at
  460 nm and 0.94 at 470 nm, so about 31 % of the stand-in band is lost. Through 485/20 as
  exciter only 0.37 of it reaches the sample. The 560/25 exciter's own leak through quad and
  607/36 is OD 8.1
- The laser quad and the GFP dichroic pass 560/25, so they cannot carry the imaging light;
  another layout (the stimulation light joined by its own dichroic) can. A case for
  `combinations`
- BFP through 440/40 sees the 470 nm band at OD 1.8 (the 458–462 nm end), so BFP is imaged
  while the LED is off, or the LED is cut above 462 nm
- Not a filter's matter: blue light photoswitches jRGECO1a itself, lowering its signal
  (H. Dana et al., eLife 5, e12727 (2016), figure legends, as found by a web search and not
  read in full; to be read before it is cited in a test). M21g therefore also reports each
  path's light reaching each fluorophore. Yellow imaging light also drives ChR2 somewhat;
  the action spectrum decides how much

## M21a Measuring curves

- [x] A curve keeps its floor, its angle, its cone half-angle, its polarisation (average, s
      or p), whether it is measured or a design, the sets it belongs to, and whether R was
      measured or taken as 1 − T; every result that rests on 1 − T or on the floor says so
      (`import-curve`'s record; `curve-properties`: `reflectance_from`,
      `least_is_lower_bound`, `floor_share`). The floor is the least T where it is a
      plateau of three rows or more
- [x] Classified as bandpass (with its number of bands), longpass, shortpass, notch or
      neutral, from the curve alone; an ambiguous one is reported as such. A dichroic is a
      use, not a class. The range is 350 to 900 nm unless given: `SP01-633RU` is a shortpass
      up to 750 nm and ambiguous up to 900 nm, where it opens again
- [x] Measured: per band the peak, mean T, 50 % edges, centre and FWHM; per edge the 50 %
      wavelength and the 10–90 % width; the band above a given T; least and mean OD over a
      given range; reflectance over a given range for a beamsplitter
- [x] `import-curve` asks what the file is (`kind`: filter, as now and by default, or
      detector, source, actuator), keeps each kind apart, and warns when a file's own notes
      (camera, detector, quantum efficiency) say otherwise; `%` note lines kept as sources
- [x] Command `curve-properties`; graph kind `curve` (T, R or OD, several curves together)
- [x] T interpolated in OD (Q3): tests that expected the linear value on coarse tables now
      expect √(T₁ T₂) halfway
- [x] The angle model of the method, in traces too, for curves imported with an effective
      index and its source
- [x] s and p curves imported with their polarisation and measured as a pair (`s`, `p` of
      `curve-properties`); a polarised source in a trace came with M21c
- [x] The warning beyond 5° from the curve's angle for curves without an effective index, in
      `trace` (the main paths' light; a curve that does not say its angle gets none)
- [ ] Curves shown in the window (M21h's curve view; the import's warnings are)
- [x] Licence review entry for vendors' filter spectra: never bundled,
      `redistribute = false`, tests never need them

## M21b Elements and cubes

- [x] Element kinds `filter` and `beamsplitter`, from a library part or a curve with
      thickness (default 2.0 mm), clear aperture and material; the defaults are 2.0 mm and
      21 mm for a filter (25 mm diameter, fused silica); 25.2 × 35.6 × 1.05 mm, fused silica
      and the 80 % ellipse for a beamsplitter; what was defaulted is listed in the results
      (`assumed` in `trace`); `beamsplitter` also with constant R and T. A curve still
      counts once for the whole part, and so do constant values: the second face is then
      ideal. The substrate's shift comes from the trace; its back reflection only where the
      second face is given its own coating (`coatings`), as a curve already holds it
- [x] Rectangular plates with an elliptical clear aperture in layouts; outside it the light
      clips. The longer side lies in the plane of the 45° tilt: the horizontal one where the
      normal is horizontal, else the vertical one, or as `long_side` says
- [x] Both branches of a beamsplitter are main paths, also with `split = false`; a reflection
      at any other face stays a ghost. Designs without a beamsplitter trace exactly as
      before. What follows one path (PSF, Gaussian beam, pulses, excitation, fields, the
      sweep's chief ray, alignment irises) takes the branch that reaches the detector asked
      for, or of several the one with the most power
- [x] A `[[cube]]` in table layouts: exciter, beamsplitter and emitter, each optional,
      placed as one by its centre and port directions: beamsplitter at 45°, exciter and
      emitter perpendicular to their beams, the emission seat with an optional tilt
      (`tilted_emission`, default false). Either the excitation or the emission is the
      reflected light. It slides and turns as a group (`dof`); its walls clip (a `housing`
      proxy, open at the ports used). The plane of its ports is horizontal or vertical. The
      same three elements placed one by one trace identically
- [x] Cubes from the parts library: a part of `type = "cube"` with its outline, axis
      height, port openings, seat distances and emission seat tilt, from the vendor's
      drawing or STEP file. The user adds others; none is bundled. Without one a cube has no
      walls and seats its filters at 15 mm
- [x] A set imported as one (a ZIP) fills a cube: `cube-set` finds the 45° curve and tells
      exciters (more reflected by it than transmitted) from emitters; where a set has
      several of each it lists them to choose from
- [x] Planar layouts: a beamsplitter may `fold` the axis, or leave it straight
      (`reflects`); the other branch needs a table layout (Q5)
- [x] The ledger books light outside a curve's range apart from `stopped`
      (`outside_curves_w`), with a warning naming the curve and the wavelengths. The
      window's `filter` kind works, and `beamsplitter`: changing an element's kind leaves a
      design that reads
- [ ] In the window: adding filters, beamsplitters and cubes (M21i), and moving a cube by its
      handles (M21h)

## M21c Sources

- [x] `spectrum_table` (relative, W/nm) beside the lines of `spectrum`, from a file the
      user imports (`import-curve`, kind source) or in the design, with its `source`; kept
      by `embed`; a laser's line width (`line_width_nm`, a Gaussian's FWHM)
- [x] LED and lamp sources use it (any kind of source may); pulsed, PSF and field
      calculations go on refusing a spectrum, a line width included
- [x] The wavelengths to trace chosen from the spectrum (bands of at most 20 nm, `step_nm`)
      and the nodes of each band from the spectrum and the curves in the scene, at most
      1 nm apart (`optobench_scene::spectrum`)
- [x] The folding, done in the tracer rather than afterwards: each ray carries its band's
      nodes and every curve it meets acts on each of them, so splitting, its cutoff, the
      power ledger and light outside a curve are right for the whole spectrum. A detector's
      result holds its spectrum (`DetectorResult::spectra`); reporting it is M21d's. Other
      filters on the same geometry are traced again (M21g decides whether that is enough)
- [x] A polarised source (`polarization`, from M21a) with s and p curves
      (`curve = { s = …, p = … }`); with only an average it is used, and `trace` warns with
      the bounds. Bare and constant faces go on treating light as unpolarised
- [ ] A source's spectrum chosen in the window (M21h)

## M21d The light at the sample

- [x] A detector with `passive = true`: records what goes through and stops nothing
      (both ways apart): a plane the rays cross uncut, so it changes no other result. It is
      drawn in the window, and added there (Detector › Passive detector)
- [x] Every detector: spectral power and photons, mean and peak wavelength, the share in a
      given band (`light` in `trace`, where a continuous spectrum arrives or the detector is
      passive; `band_nm` in `illumination`); graph kind `detector-spectrum`
- [x] `quantum_efficiency` also from an imported response (`{ curve = "<name>" }`), kept by
      `embed`; light outside its range reported apart. A camera in the Add controls (M21i)
- [x] Report `illumination`: power, irradiance and spectrum at the sample through the
      objective; per source the share outside its exciter's band (where T is at least half
      its greatest); per fluorophore the excitation rate ∫ σ₁(λ) Φ(λ) dλ at the greatest and
      the mean irradiance, with M11b's saturation check
- [x] The grid of M21c refined: nodes also at the points of responses, dyes and diffuse
      reflectances, and where a curve is steep (at most 0.05 in ln T between nodes); a sparse
      curve's edge was summed 0.4 % wrong before

## M21e Backscatter and blocking

- [x] Reflections from cover glass and sample faces followed far enough: a cutoff of their
      own for leak calculations (1e-12 of the launched power, `cutoff`), its cost measured: a
      GFP cube, an objective and a cover glass, 0.05 s for one wavelength (30 000 rays) and
      0.24 s for a 350–900 nm lamp (110 000 rays). The result stands from 1e-9 to 1e-15 with a
      housing. Without one the light that the exciter sends back goes round the emitter, and
      a cutoff of 1e-9 misses it (OD 12.4 instead of 9.4): leaks need the housing in the
      design
- [x] Light scattered back by the sample: a user-given diffuse reflectance (Lambertian, with
      its source, `diffuse_reflectance` with the layer that scatters), launched as rays into
      the objective's cone; the rest is reported, and scattered light is not scattered again
- [ ] Later, not part of the exit: Monte Carlo exits by position and angle (M15 extended;
      it keeps only totals today) in its place
- [x] Report `leak`: per source and detector, the excitation light arriving on main paths, by
      reflection and scattered, its spectrum, which filter took how many OD (averaged over
      the paths by the power they bring), the share that rests on a curve's floor, and the OD
      still needed for a wanted signal to background ratio (`signal_w`, `ratio`). The angle
      model applies, as blocking falls off axis

## M21f Fluorescence on the detector

- [x] One-photon emitters placed where the traced rays cross a layer with the dye, so through
      the illuminated layer (widefield) and along a focused beam (laser scanning) alike,
      weighted by the local excitation rate and gathered into slices and cells; their
      emission spectrum (relative photons per nm) carried back to each detector
- [x] Per fluorophore and detector: photons/s arriving and counted (QE), the spectrum, and
      the share of the emission that gets through, split into collection, filters and QE
      (`fluorescence`)
- [x] Crosstalk matrix, fluorophores by detectors. Signal to background from the other dyes,
      leak (M21e, main paths included) and a user-given dark rate, with shot noise:
      S / √(S + B) over an exposure (Q7: photons per second on the detector; read noise and
      pixels are not in it)

## M21g Independent light paths

- [x] `[[light_path]]`: the sources that are on and what they are for (image, stimulate),
      each calculated alone; light adds up, so together they are their sums
- [x] The light received in the sample per path: power (W), irradiance (W/mm²) with the
      spot's size, spectrum and photons, against depth, for a properly focused beam (the spot
      no smaller than 0.61 λ / NA). No threshold. Ballistic light only: M11a's diffuse light
      is for one wavelength and not in it
- [x] `[[actuator]]` (a channelrhodopsin): a relative action spectrum, user data with its
      `source` or imported (kind actuator). Beside the plain power it gives the share of each
      path's light the actuator takes up, ∫ E(λ) a(λ) dλ / ∫ E(λ) dλ, to compare paths only
- [x] Report `separation`: stimulation light on each imaging detector, imaging light
      taken up by each actuator, fluorescence each path excites and collects, and the
      excitation of each fluorophore by each path
- [x] Stacked filters and beamsplitters in any order, the same part more than once
      (reflections between stacked filters follow the split cutoff, which is a share of all
      the light while each of many rays carries little of it: lower it where they matter)
- [x] Command `combinations`: candidates from the library per slot, every combination
      ranked by the user's goal (signal, leak, crosstalk, signal to noise or the light an
      actuator takes up, with limits); all are listed with their values (Q9). The count is
      given before it runs (`count_only`, at most `most`); every combination is traced for
      itself

## M21h In the window

- [x] Parts picked from the library with a small curve preview (M21i); light paths coloured by
      wavelength (View › Colour by Wavelength: a band's middle; a hue to tell wavelengths
      apart, not a colorimetric rendering)
- [x] A cube moved and turned by its handles as one, its ports with it; its Properties
      choose its exciter, beamsplitter and emitter among the imported filters, or none
- [x] Spectra shown together: sources, filters and beamsplitters (T, or their OD), quantum
      efficiencies, dyes' excitation and emission, actuators' action (graphs `spectra`,
      `spectra-od`, and `detector-spectrum` for what arrives)
- [x] A source's light chosen in its Properties: one wavelength with a line width, or an
      imported spectrum; a filter's curve among the imported filters
- [x] The reports as tables with their warnings: `separation` (a button), `illumination`,
      `leak`, `fluorescence` and `combinations` (Trace's menu), the last with a form for the
      filter to try, its candidates and the goal; `trace`'s warnings in the messages

## M21i The Add controls

Asked for by the user (2026-12-01): one button per category, with the types in it, so that
similar items are grouped, the interface is less cluttered, and an item is placed as the
right type from the start instead of being adjusted afterwards.

Today the ribbon has six Add buttons, one type each: Lens (opens the library's lenses, or a
biconvex singlet), Mirror (flat), Source (collimated), Detector (screen), Iris and Tube.
Objectives, samples, ideal lenses, filters, beamsplitters and cubes cannot be added there.
Properties offers three of the six kinds of source.

- [x] A category button shows its types in a menu, with an icon, a name and one line of help
      each. Clicking the button itself adds the type last used (its icon on the button); the
      arrow opens the menu. The choice is remembered per category while the window is open
- [x] **Lens**: biconvex, plano-convex, plano-concave, biconcave, meniscus, cemented doublet,
      ideal lens, from the library. A singlet asks for its focal length, diameter, glass and,
      where its sides differ, the one facing the light; a doublet for focal length and
      diameter. The radii come from the lens editor's own design, the thickness from the
      diameter
- [x] **Filters**: bandpass, multiband, longpass, shortpass, notch, neutral; beamsplitter
      (dichroic, or neutral with its reflectance); filter cube, from an imported set
      (`cube-set`) or an ideal one. A type lists the imported curves and library parts of
      that class (`curve-properties`), with a small preview, and those whose class is not
      clear. When there is none, it offers the import first, and as the alternative an ideal
      filter (Q15)
- [x] An ideal filter as a kind of coating (`pass_um`, `transmittance`, `blocking_od`): what
      it does not pass it reflects, at every angle; named in every result worked out from the
      design (`ideal_filters`), in the window too. No library part can be one
- [x] **Source**: collimated, Gaussian, point, fibre, LED, isotropic, each with its own
      values filled in, and asked for wavelength and power; all six also in Properties, where
      changing the kind leaves a design that reads
- [x] **Mirror**: flat, concave, convex, from the library
- [x] **Detector**: screen, returning
- [x] A camera from an imported response, and a passive detector (with M21d)
- [x] **Microscopy**: ideal objective, sample
- [x] **Mechanics**: iris, tube
- [x] Every type is added in both layouts where it exists there (a cube: table layouts
      only, said in its help), placed on the hole clicked as before, and undone in one step.
      The Simulate workspace's Add buttons are the same menus; in a sidecar, tagging a body
      keeps its own controls
- [x] Found on the way: the ribbon's section menus (Remove, Reload) were cut off below the
      ribbon, and its right end off the window; a cube can be selected and removed

Checks: every type, in both layouts, adds an item whose design reads and traces, its power
balanced (a test over the whole list); the focal length asked for is the one the paraxial
trace gives, to 1e-6; a curved mirror gathers or spreads as R/2 says; a category remembers
its last type; the window tests press the menus.

## Order

Done in that order: a, b, i, c, d with e, f with g, then h (2026-12-02). The smallest useful release is a to d:
measured filters, a cube and the spectrum at the sample. Largest unknowns: the emitters
for both microscopes in f, and the size of `combinations` in g.

## Checks

Made-up curves, closed forms and literature only. Filter vendors' simulation software and
web tools are not used for reference values (AGENTS.md, clean-room).

- [x] a: trapezoid curves with exact centre, FWHM, edges and OD; two and three bands
      found; a constant OD kept exactly between points. The angle model against our own
      transfer-matrix stack of quarter-wave layers, 0–20°, its error reported (a
      single cavity: the index from its move at 10°, the peak at 5°, 15° and 20° predicted to
      2 × 10⁻⁴ of the wavelength); the polarisation bounds hold for a quarter-wave mirror's
      own s and p at 45°
- [x] b: a cube reflects R and transmits T (1 − R) per face as by hand; `[[cube]]` equals
      separate elements; the substrate's shift t sin θ (1 − cos θ / √(n² − sin² θ)); power
      conserved to 1e-9; every existing golden result unchanged
- [x] c: a carried spectrum against a trace at the grid's wavelengths (every seventh), one by
      one, with curves that move with the angle too: to 1e-9 where the index is constant;
      with dispersion the difference reported (a fused-silica window: 1.6e-5 for 80 nm in
      one band, of second order in the band's width)
- [x] d: LED spectrum × exciter × beamsplitter × objective, folded by hand; a passive
      detector changes no other result
- [x] e: exciter and emitter of OD 6 in series with a known reflector: the leak to 1e-9
      relative, with none lost to the cutoff; Lambertian collection NA² / n² (n sin θ =
      NA, source under index n)
- [x] f: M11c's collection cone times ∫ emission × T × QE; crosstalk of two made-up dyes
      by hand; S / √(S + B)
- [x] g: two disjoint paths separate exactly, two overlapping ones leak by the overlap
      integral; `combinations` finds the best of a set small enough to enumerate by hand
- [x] g: power received in the sample against the beam's own area and Beer–Lambert; the
      share taken up by a made-up action spectrum by hand
- [ ] Corpus (skipped when absent): the 20 curves and the camera read; their classes and numbers of bands
      (four for the quad exciter and emitter in 350–750 nm); the numbers under What the
      corpus shows, as regressions (the calculation's own, not references); bands agree
      with data sheets where the user adds them, by the sheets' definitions

## Corpus

`corpus/` is git-ignored. Filters and a camera are in `corpus/filters/` (user, 2026-11-30;
the camera would go under `detectors`). Still wanted,
each folder with a `README.md` giving the source and date of every file:

```text
corpus/filters/        s and p curves of the dichroics and measured R, if the vendor gives
                       them; data sheets (band and blocking by the vendor's definitions)
corpus/cubes/          cube STEP files or drawings (DFM1)
corpus/sources/        the Spectra X 470 nm LED and the imaging line, with the filters in the
                       engine; other LED, lamp and laser spectra
corpus/fluorophores/   FPbase downloads of jRGECO1a and the BFP (M11b3 reads them); a GFP later
corpus/actuators/      the action spectrum of ChR2 (and its variant), with the paper; a
                       red-shifted one later
corpus/detectors/      quantum efficiencies (from a file or a spec sheet, with its source)
```

## Open questions

- **Q2** Answered (2026-12-01, `corpus/optogenetics`): one-photon imaging by a CoolLED pE-4000
  (channel A for the BFP, C for jRGECO1a; B unused) with the triple set DA/FI/TR-3X-A, its
  exciters in the light engine; stimulation by a Lumencor cyan LED through FF01-475/28, in a
  second layer above the imaging cube with its own beamsplitter, to be determined; a Prime 95B
  camera; EBFP, jRGECO1a and ChR2 (C1) from the files. Powers and concentrations are adjusted
  to expression, so only ratios are reported. No other ChR2 spectrum is to be had: the table
  ends at 400 and 559 nm, so what the BFP light and the red part of the jRGECO1a light do to it
  stays unknown. The BFP is one static image, taken with the stimulation beamsplitter out (the
  user, 2026-12-01), so a longpass near 500 nm is enough for the rest: it reflects the cyan
  light and passes 95 % of jRGECO1a's signal (`FF498-Di01`; in and out, as calculated). To
  image the BFP with it in place it would have to reflect one band only, about 458 to 494 nm,
  and pass 380 to 450 nm and from 505 nm (`tests/optogenetics.rs`, local). The stimulation
  light also makes jRGECO1a itself glow, about 0.3 of the imaging signal per launched mW,
  which no filter removes
- **Q5** Must planar layouts branch, or are table layouts enough for cubes?
- **Q7** Photons per second on the detector are in, with an exposure and shot noise; are read
  noise and pixels wanted too?
- **Q9** `combinations` ranks by one goal with limits and lists every combination's values; is a
  trade-off view (signal against leak) wanted besides?
- **Q10** Should sidecars (CAD scenes) get filters and cubes in this milestone?
- Names to pass `cargo xtask naming` and the read-aloud check when they are added: `cube`,
  `light_path`, `actuator`, `passive`, `curve-properties`, `illumination`, `leak`,
  `separation`, `combinations`.

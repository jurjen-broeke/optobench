# M24 Aids to aligning a microscope

Drafted 2026-12-04, built the same day. Asked for by the user after M22, with a microscope
layout of their own (`corpus/testbuild_microscopy/layout-microscope.optobench`), to make
the design process clearer:

1. Draw the beams of the fluorescence, to see that everything is aligned. The user had
   placed an extra source, "emission", at the sample to check the filters and the way back
   to the detector.
2. With several sources, only the first one was drawn; the ones below it showed only with
   the ones above turned off. Show all sources at once, even where that looks busy.
3. An option to optimise the focus apart from the alignment.
4. A measure of how well the light fills the objective's back aperture, and a way to
   improve it: 100 % filled, above overfilled (light lost outside it, or scattered), below
   underfilled.

Exit criterion: in the window, a dye's light is drawn from the sample to the objective with
the light exciting it; every source's light is drawn; the backfill is shown; and Optimise
moves only the focus when asked.

## Decided

Not asked about; each is said in the CHANGELOG and can be changed:

- **The dye's light is drawn from one place per layer**, the middle of what the source
  excites there, at the band of the emission's peak, 3 rings over the cone the objective
  takes in (37 rays per source and dye). It goes towards the objective as `fluorescence`
  launches it, so it shows what that analysis counts. It is drawn in its wavelength's
  colour, always, to tell it from the light exciting it, and with that source: hiding the
  source hides it too. The drawing is not counted in the power ledger.
- **The rays drawn are shared out between the sources in turn** (main paths before
  split-off ones), still 400 in all.
- **Focus and alignment.** A slide focuses when its axis is within 10° of its item's
  optical axis (the item's local +z), and an objective's correction collar focuses. Every
  other DOF aligns: slides across the axis, tilts, an iris's opening, and any move of a CAD
  occurrence, which has no optical axis. The choice is the window's, per design while it is
  open, not written in the file.
- **Backfill is a diameter ratio.** The beam's diameter in the pupil plane is 2√2 times its
  power-weighted RMS radius about its centroid: the edge of an evenly filled disc, the 1/e²
  diameter of a Gaussian beam, as the `diameter` merit term. The ratio to 2 f NA is the
  fill; 100 % with a Gaussian passes 86 % of its power. "Filled" is shown within ±5 %.
  The share inside the aperture and the offset from the axis are given apart.
- **What counts.** Each ray's first meeting with the objective from behind: its pupil, or
  the drawn barrel's back ring, followed along its line to the pupil plane. Light that
  meets the barrel's sides, or misses the objective, is not light into the back aperture.

## Scope

- [x] `trace`'s `ray_paths` shared out between the sources.
- [x] `optobench_analysis::fluorescence::emission_paths`, and `ray_paths` entries with
      `emission` (the dye's id); the window draws them in their wavelength's colour. The
      fluorescence analysis's emission launch is shared with it (`emitter`,
      `cone_launches`), its results unchanged.
- [x] `Scene::focuses`; `optobench_optimize::Moves` and `only`; the `optimize` command's
      `only` (`all`, `focus`, `alignment`), reported back; "Optimise moves" under Merit in
      the window, and the message says "focus only" or "alignment only".
- [x] `optobench_analysis::backfill`; `trace`'s `backfill` list; a Backfill list under the
      detectors in the window, with the beam's and the aperture's diameters, the share
      inside and the offset on hover.
- [x] A `backfill` merit term (`objective`, optional `source`, `target` in %, default 100),
      in files, the `optimize` command and Add a term (the first objective, the first
      source reaching it in the last trace). Not a tolerancing criterion: those are
      measured at a detector.

## Checks

- [x] `tests/alignment_aids.rs`:
  - two sources, ten rays drawn: five of each, in turn;
  - a dye's light: 37 rays from inside the layer on the axis, down towards the objective
    within n sin θ ≤ NA, within half a band of the peak, with the exciting source's id;
  - backfill of collimated beams of Ø 10 and Ø 24 mm, and of Ø 10 mm 1 mm off the axis,
    against the sums by hand over their launch points (1e-5, the points rounded to
    1e-4 mm); the share inside to 1e-9; Ø 24 mm overfilled with the light the barrel's
    back ring stops counted;
  - Optimise brings a diverging source's fill to 100 % (within 0.1 %);
  - `only`: focus moves the slide along the lens's axis alone, alignment the slide across
    and the tilt; without a focusing DOF it says so.
- [x] The window test `a_microscopes_emission_backfill_and_focus_alone_in_the_window`.
- [x] Every existing test passes; the fluorescence and response results are unchanged.

## On the user's layout

Traced with 0.24.0 and these changes: the 20×/0.75 has a back aperture of Ø 15 mm. The
imaging fibre fills it to 144 % and the stimulation fibre to 137 %; about half of each
beam's power lands outside it (55 % and 51 % inside).

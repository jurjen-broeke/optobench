# M23 The browser by category

Drafted 2026-12-03, done the same day. Asked for by the user after M22: the browser lumps every optical item
together under Optics, while the toolbar's Add controls group them by category. The browser
should follow the toolbar, with the categories as subcategories under Optics. Open questions
keep their numbers; the answered ones are under Decided.

Proposed exit criterion: in a table layout with at least one item of every category, each
item is listed under its own toolbar category, the same as the Add control that would make
it. A cube is one entry under Filters. Selecting, showing, hiding and removing work as
before.

## Decided

With the user (2026-12-03):

- The toolbar's categories become subcategories under Optics in the browser: lenses under
  Lenses, filters, beamsplitters and filter cubes under Filters, and so on
- An empty subsection stays, with a count of 0, as a placeholder for what can be added (Q1)
- Each subsection has a show/hide box for all of its items at once. Each item's own box
  stays. The subsection's box overrides them: it shows or hides every item in it, whatever
  each was set to; afterwards each item can be toggled again on its own (Q2)
- Sources and Detectors stay sections of their own: they are not optics (Q3)

## What is there

Checked in the code (0.21.0, 2026-12-03):

- **The browser's sections:** Sources; Optics (lenses, mirrors, filters, beamsplitters,
  objectives and samples, in the scene's order); Irises and tubes; Detectors; Light paths,
  Actuators and Dyes; Merit; and the degrees of freedom.
- **The toolbar's categories** (`add::Category`): Lens, Filters, Source, Mirror, Detector,
  Microscopy and Mechanics, each with its types (`add::Type`).
- **Cubes:** a cube is read as its exciter, beamsplitter and emitter elements and a
  housing. The browser shows those elements one by one, not the cube.

## Scope

- [x] Under Optics, one subsection per toolbar category that holds optics:
  - Lenses: singlets, doublets, ideal lenses and library lenses;
  - Filters: filters, beamsplitters and filter cubes;
  - Mirrors;
  - Microscopy: objectives and samples.

  Each is named for its toolbar category, in the plural where the button's name is
  singular (Lens, Mirror).
- [x] Each item goes under the category of the Add control that makes it, which is its role:
      lens, filter or beamsplitter, mirror, objective or sample. A sidecar's tagged CAD
      bodies go the same way.
- [x] A filter cube is one entry under Filters, closed at first, its exciter, beamsplitter
      and emitter beneath it. Selecting the cube selects one of its optics, so that Move
      and Properties take the whole cube, as they do for any of its optics. Its own box
      shows or hides its optics and housing.
- [x] Sources and Detectors stay sections of their own (Q3). The toolbar's Mechanics,
      irises and tubes, and a sidecar's CAD bodies by occurrence now share one Mechanics
      section; it was two, Irises and tubes, and Mechanics for the CAD bodies.
- [x] Each subsection shows its count, an empty one with 0 (Q1); Optics counts entries, a
      cube once.
- [x] A subsection's box shows or hides all of its items, overriding their own boxes. It
      shows as ticked when all are shown, mixed when some are and empty when none are. A
      click shows them all, or hides them all when all were shown. Each item's box still
      toggles it alone afterwards (Q2).
- [x] Selection and Remove work as before.

## Checks

- [x] The window test `the_browser_lists_the_optics_by_the_toolbars_categories`:
  - a lens, a filter, a cube, a sample and an iris are listed under Lenses, Filters
    (the cube as one entry, its optics beneath it, closed), Microscopy and Mechanics;
  - an empty Mirrors (0) is listed;
  - the Filters box hides the filter and the whole cube and nothing else;
  - with one filter hidden by hand, the box shows them all again;
  - the cube's own box hides its optics alone;
  - selecting the cube selects one of its optics.
- [x] Every existing window test still passes. Three that add merit terms now scroll the
      browser to Add a term first, as it is longer.

## Open questions

None open. Names to pass `cargo xtask naming` and the read-aloud check: the subsections'
names, which are the toolbar's.

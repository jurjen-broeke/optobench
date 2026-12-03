# M23 The browser by category

Drafted 2026-12-03. Asked for by the user after M22: the browser lumps every optical item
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

- [ ] Under Optics, one subsection per toolbar category that holds optics, named as the
      toolbar names it:
  - Lenses: singlets, doublets, ideal lenses and library lenses;
  - Filters: filters, beamsplitters and filter cubes;
  - Mirrors;
  - Microscopy: objectives and samples.
- [ ] Each item goes under the category of the Add control that makes it. An item a file
      gives without one (a CAD body in a sidecar, say) goes by its role: lens, mirror,
      filter or beamsplitter.
- [ ] A filter cube is one entry under Filters, its exciter, beamsplitter and emitter
      beneath it. Selecting the cube selects it as a whole for Move.
- [ ] Sources, Detectors and Mechanics (irises and tubes) stay sections of their own, named
      as the toolbar names them.
- [ ] Each subsection shows its count. An empty one is left out (Q1).
- [ ] The show/hide boxes, selection and Remove work as before; a subsection's box shows or
      hides all of it (Q2).

## Checks

- [ ] A window test:
  - with one item of each type the Add controls offer, every item is listed under its
    toolbar category;
  - a cube is one entry with its three optics beneath it;
  - hiding a subsection hides its items in the view and nothing else.
- [ ] Every existing window test still passes.

## Open questions

- **Q1** Should an empty subsection be left out, or shown with a count of 0 as a hint of what
  can be added?
- **Q2** Should a subsection have a show/hide box of its own, for all of its items at once?
- **Q3** Should Sources and Detectors move under Optics too, so the browser mirrors the
  toolbar exactly, or stay as sections of their own (the proposal)?
- Names to pass `cargo xtask naming` and the read-aloud check: the subsections' names, which
  are the toolbar's.

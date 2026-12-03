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
- [ ] Each subsection shows its count; an empty one stays, with 0 (Q1).
- [ ] A subsection's show/hide box shows or hides all of its items, overriding their own
      boxes; each item's box still toggles it alone afterwards. The subsection's box shows
      as mixed when its items differ (Q2).
- [ ] Selection and Remove work as before.

## Checks

- [ ] A window test:
  - with one item of each type the Add controls offer, every item is listed under its
    toolbar category;
  - a cube is one entry with its three optics beneath it;
  - hiding a subsection hides all of its items in the view, those shown and those already
    hidden alike, and nothing else; showing it shows them all; one item toggled afterwards
    changes that item alone;
  - an empty subsection is listed with 0.
- [ ] Every existing window test still passes.

## Open questions

None open. Names to pass `cargo xtask naming` and the read-aloud check: the subsections'
names, which are the toolbar's.

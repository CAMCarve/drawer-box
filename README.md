# CAMCarve Drawer Box

A SolidCraft plugin that draws the parts of a drawer box laid flat on the sheet, with their corner
joints, the bottom's groove and the slide's notches. It models them in 3D, both as cut and
assembled, and writes the toolpaths into the design's routing job with the app's own routing
commands, so each is a toolpath like one made from the Routing tab's forms.

It is built like CAMCarve Lightbox Frame: Rust compiled to a WebAssembly component.

**Status:** being built. The first release's features are tracked in this repository's issues.

## Corners

- **Dado** (the default): the front and back sit in dados across the sides.
  - The dados are as wide as the front and back are thick.
  - Their depth and their setback from the sides' ends are fields.
  - They run through, or stop short of the top. Stopped dados end in dogbones, and the front's and back's top corners are cut back over them.
- **Box joint:** equal fingers up each corner. The sides hold the bottom one and, with an odd count, the top one. The fingers must be wider than the joint bit.
- **Butt:** the front and back between the sides, for screws or glue.

With **Dogbone corner relief** on (the default), each inside corner a square part seats in gets a
dogbone sized for the joint bit. The dogbone code is Lightbox Frame's. Either way, a dado's open
ends run past the side's edges by the bit's radius and 0.25 mm, and the reply warns when the gap
between parts is narrower than that.

## Bottom

- **In a groove** (the default): a groove round all four parts.
- **Slid in under the back:** grooves in the sides and front. The back stands on the bottom, which slides in from the back and is screwed up into it. Not with a box joint.
- **In a rabbet:** a rabbet round the bottom edges, the bottom screwed up into it.

Fields:

- **Groove depth:** how deep the groove goes into the parts.
- **Groove height:** the groove's lower face above the parts' bottom edge. With Blum slides it starts at Blum's 13 mm recess, and the reply warns when they differ.
- **Bottom play:** how much smaller than groove to groove the bottom is made, in total each way.

The grooves are drawn in the sketch `DB_Grooves`. They stop out of sight behind the front and back,
and the reply warns when one is too deep to, or when the grooves'
and dados' run-out is wider than the gap between parts. A bottom of another thickness than the sides is
drawn in `DB_Bottom`, below the job's material, to be cut from its own sheet.

## Front

- **Box front, for a false front** (the default): the false front is screwed on later from inside,
  through clearance holes drilled in the box front. Their count a row, rows (one centred, or two),
  diameter and inset from the ends and edges are fields.
- **Integral:** the box's front is the drawer's show face. No screw holes.

**Pull:** none, a knob (one hole), a handle (two holes at a set spacing), or a finger-pull cutout
down from the middle of the top edge. Holes are centred along the front, and at half the front's
height or a set distance below the top. The holes are drawn in `DB_Holes`, and
the reply lists them from the front's bottom-left corner. Holes that would fall in a joint, the
groove, a cutout or each other are refused with the reason.

## 3D model

With **Make a 3D model** on (the default), each part becomes a solid, named `DB Left side`,
`DB Front` and so on: its outline extruded down its thickness from the material's top, with the
dados, the bottom's grooves (or rabbets) and the front's holes cut to their depths.

With **Assemble the drawer** on (the default), a copy of each part (`DB Assembled …`) is put where it
goes in the drawer, beside the layout: the front and back in their dados or between the sides, the
bottom in its grooves, a slid-in bottom's back standing on it. The run then checks every pair of
parts: those that overlap, and mating parts that don't touch, are listed in the reply
(`overlaps`, `gaps`) and its warnings. A re-run replaces the model.

## Toolpaths

With **Create toolpaths** on (the default), the run writes the toolpaths into the design's routing
job, each named `DB - …` with its depth and editable from the Routing tab, in cutting order:

1. the bottom's grooves (or rabbets) and the dados, pocketed;
2. the front's holes, drilled, one toolpath for each hole size;
3. the parts cut free by an outside profile with tabs. The slides' notches are part of the back's
   outline, so the profile cuts them.

A bottom of another thickness than the sides gets its own profile, written turned off: cut it from
its own sheet, with a job of that thickness.

**Cutting tool** picks one of the design's end mills, defaulting to its 1/8 in end mill. Its
diameter sizes the joints, dogbones and grooves. With None, the run adds its own `DB_EndMill` at the
Joint bit diameter. The holes are drilled with the run's own drills, `DB_ScrewDrill` and
`DB_PullDrill`, at the holes' sizes. The run's own bits take their speeds and feeds from the
matching starter tool, as Lightbox Frame's do. **Material** sets the job's material. Each pocket
is one toolpath with one tool.

A re-run deletes the last run's toolpaths, sketches and drawings first. The run's own bits stay in the design, to be reused
and set to the form's sizes by the next run; they are never offered as a Cutting tool. The holes are
drilled 1 mm past the parts' underside, so cut on a spoilboard.

## Part labels

With **Engraved part labels** on (off by default), each part's name — LEFT SIDE, RIGHT SIDE, FRONT,
BACK, BOTTOM — is drawn on its inside face in Lightbox Frame's single-stroke capitals, in the
`DB_Labels` sketch (`DB_BottomLabel` for a bottom on its own sheet). Each label sits along the
part's middle, between the bottom's groove and the top, clear of the joints; the front's moves a
quarter of the way along to miss its holes. **Text height** and **Engrave depth** size them; a label
that doesn't fit, or an engraving as deep as the thinnest part, is refused.

With toolpaths, the labels are engraved (`DB - Part Labels Engrave`) after the holes and before the
parts are cut free, with the **Engraving tool**: a V-bit or ball nose from the design's tools,
never the cutting bit. It is required with the labels on. The bottom's label on its own sheet is
engraved turned off, with that sheet's profile.

## Starters

**Starter** fills in a common drawer and holds its fields while it is picked (Custom frees them).
A run made without the dialog (a script or an assistant) fills in only the fields it leaves out:
a size it gives is used, and where it differs from the starter's the reply warns. Each is sized by
its opening, so its slide fills in the clearances from the maker's sheet:

| Starter | Sides | Bottom | Slides | Corners |
|---|---|---|---|---|
| Kitchen base drawer (inches) | 1/2 in | 1/4 in | Blum 563H | dados |
| Kitchen base drawer (mm) | 15 mm | 6 mm | Blum 563H | dados |
| Shop drawer (inches) | 3/4 in | 1/4 in | Accuride 3832E | box joints |
| Shop drawer (mm) | 18 mm | 6 mm | Accuride 3832E | box joints |

Blum's sheet takes sides 13 to 16 mm (1/2 to 5/8 in) thick, so the metric kitchen drawer has 15 mm
sides, not 12 mm.

## Suggested sizes

Where the slide's sheet, the bottom's groove or the bit asks for another size than the form has,
the reply lists it in `suggestions`: the field, its size now, the size suggested and why. The sizes
suggested are:
- a Blum drawer length for the box's depth (or, sized by the opening, the back clearance that
  leaves one);
- Blum's or Accuride's side clearance, and Blum's top clearance;
- Blum's 13 mm groove height;
- a groove depth that stops out of sight;
- a gap as wide as the bit.

The sizes entered are used as they are unless **Apply suggested sizes** is on (it is off by
default): then the run uses the suggested sizes and names each change in `applied`.

The cut list also says each part's joint (its dados, tongues or fingers) and its groove or rabbet.

## Slides

The **Slides** field fills in the clearances from the slide maker's published spec sheet. Numbers
you type stay as typed. The run says in its warnings where the box breaks the maker's rules, and
never changes a size you entered.

- **Blum TANDEM plus BLUMOTION 563H (undermount).** From Blum's 2017 catalog, pages 14 and 15:
  - The inside width is the opening less 42 mm.
  - The sides are 13 to 16 mm thick.
  - The box is at most the opening's height less 21 mm, with 14 mm under it and at least 7 mm over it.
  - Drawer lengths are 229, 305, 381, 457 and 533 mm (9 to 21 in), each with the least cabinet depth it needs.
  - The back is notched 35 mm from the box's outside face by 13 mm high at each bottom corner.
  - Blum's 2013 edition gives the opening less 20 mm and 6 mm over; the newer figures are used.
  - The locking devices' bores are left to Blum's template.
- **Accuride 3832E (side-mount).** From Accuride's 3832E/3834E quick reference (2016):
  - 1/2 in each side, up to 1/32 in more.
  - The slide is 1.8 in high.
  - Lengths run 6 to 28 in. The reply names the longest slide the box takes.

## Building

- `cargo test` and `cargo clippy --all-targets -- -D warnings` run the drawer's sizing and the
  form's reading natively.
- `tools/package.sh` builds the WebAssembly component and `dist/drawer-box.zip`. It needs the
  `wasm32-unknown-unknown` target and `wasm-tools`.
- `solidcraft-cli plugin test dist/drawer-box.zip` runs every case in `tests/` on the host. Until a
  SolidCraft release has the routing commands, the host is the `routing-cli` pre-release of
  CAMCarve/routing, as in CI.
- The form's fields are written in `tools/manifest.py`. Run `python3 -I tools/manifest.py plugin.json`
  after changing them; it also writes `src/defaults.json`.

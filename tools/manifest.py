# Writes plugin.json, the manifest, with the dialog's fields: edit the fields here, then run
#   python3 -I tools/manifest.py plugin.json
import json, os, sys
LEN = "a number in the form's units, a fraction (3/4, 1 1/2) or with its unit (19 mm, 3/4 in)"
props = {}
last_section = [None]
def f(key, section, title, desc, **kw):
    # A field naming a section starts a new heading: name it on the section's first field only.
    d = {"title": title, "description": desc}
    if section != last_section[0]:
        d["x-solidcraft-section"] = section
        last_section[0] = section
    d.update(kw); props[key] = d
def length(key, section, title, default, desc, **kw):
    f(key, section, title, f"{desc}: {LEN}", type="string", default=default, **kw)
def choice(key, section, title, default, opts, desc, **kw):
    f(key, section, title, desc, type="string", default=default, oneOf=[{"const": c, "title": t} for c, t in opts], **kw)
OPENING = {"x-solidcraft-visible-when": {"field": "size_by", "eq": "opening"}}
STARTERS = [("kitchen_in", "Kitchen base drawer: 1/2 in sides, 1/4 in bottom, Blum 563H, dados (inches)"),
            ("kitchen_mm", "Kitchen base drawer: 15 mm sides, 6 mm bottom, Blum 563H, dados (mm)"),
            ("shop_in", "Shop drawer: 3/4 in sides, 1/4 in bottom, Accuride 3832E, box joints (inches)"),
            ("shop_mm", "Shop drawer: 18 mm sides, 6 mm bottom, Accuride 3832E, box joints (mm)")]
S = "Drawer"
choice("starter", S, "Starter", "custom", [("custom", "Custom: the sizes below")] + STARTERS, "A common drawer to start from: it fills in the units, the opening's size, the parts' thickness, the slide and the joint, and holds them while it is picked. Pick Custom to change them from there")
choice("units", S, "Units", "in", [("in", "Inches"), ("mm", "Millimetres")], "Units for the sizes below: a plain number is in these; a written unit (19 mm, 3/4 in) always wins")
choice("size_by", S, "Size by", "box", [("box", "The box"), ("opening", "The opening")], "The box: the sizes below are the drawer box's outside. The opening: they are the cabinet opening's, and the box is the opening less the clearances below")
choice("slide", S, "Slides", "none", [("none", "None: clearances as entered"), ("blum_563h", "Blum TANDEM plus BLUMOTION 563H (undermount)"), ("accuride_3832e", "Accuride 3832E (side-mount)")], "The slides the drawer runs on. A slide fills in the clearances below from its maker's spec sheet (numbers you typed stay), notches the back for undermount runners, and the reply says where the box breaks the maker's rules. Nothing you entered is changed")
length("width", S, "Width", "16 in", "The box's outside width side to side, or the opening's")
length("height", S, "Height", "6 in", "The box's outside height, or the opening's")
length("depth", S, "Depth", "21 in", "The box's outside depth front to back, or the opening's (to the cabinet's back)")
length("side_clearance", S, "Side clearance", "1/2 in", "The room each side of the box, for the slide: the box is the opening's width less two of these. A slide fills it in", **OPENING)
length("top_clearance", S, "Top clearance", "1/2 in", "The room above the box", **OPENING)
length("bottom_clearance", S, "Bottom clearance", "0 in", "The room under the box", **OPENING)
length("back_clearance", S, "Back clearance", "1 in", "The room behind the box, to the cabinet's back", **OPENING)
NOTCHED = {"x-solidcraft-visible-when": {"field": "slide", "eq": "blum_563h"}}
length("notch_length", S, "Back notch length", "35 mm", "Undermount slides: the notch at each of the back's bottom corners, from the box's outside face. The slide fills it in from its sheet", **NOTCHED)
length("notch_height", S, "Back notch height", "13 mm", "Undermount slides: the notch's height, up from the back's bottom edge", **NOTCHED)
length("thickness", S, "Side thickness", "1/2 in", "The thickness of the sides, front and back: the material the job is cut from")
length("bottom_thickness", S, "Bottom thickness", "1/4 in", "The bottom's thickness")
f("apply_suggestions", S, "Apply suggested sizes", "Where the slide's sheet, the bottom's groove or the bit asks for another size (a Blum drawer length, the slide's clearances, the groove's height or depth, the gap), the reply lists each with its reason. On: the run uses those sizes instead, and the reply names each it changed. Off (the default): the sizes entered are used as they are", type="boolean", default=False)
S = "Corners"
choice("joint", S, "Joint", "dado", [("dado", "Dado"), ("box", "Box joint"), ("butt", "Butt")], "How the front and back meet the sides. Dado: they sit in dados across the sides. Box joint: interlocking fingers up each corner. Butt: between the sides, for screws or glue")
DADO = {"field": "joint", "eq": "dado"}
length("dado_depth", S, "Dado depth", "1/4 in", "How deep the dados go into the sides", **{"x-solidcraft-visible-when": DADO})
length("dado_setback", S, "Dado setback", "1/4 in", "How far the dados are in from the sides' ends: the sides run this far past the front and back", **{"x-solidcraft-visible-when": DADO})
f("dado_blind", S, "Stopped dados", "Stop the dados short of the sides' top, so the joint doesn't show there; the front's and back's top corners are cut back to cover the dados' ends. Off: the dados run through", type="boolean", default=False, **{"x-solidcraft-visible-when": DADO})
length("blind_stop", S, "Stop short of the top by", "1/2 in", "Stopped dados: how far short of the sides' top they end", **{"x-solidcraft-visible-when": {"all": [DADO, {"field": "dado_blind", "eq": True}]}})
f("fingers", S, "Fingers", "How many equal fingers up each corner: the sides hold the bottom one (and, with an odd count, the top one), the front and back the others", type="string", default="5", **{"x-solidcraft-visible-when": {"field": "joint", "eq": "box"}})
length("joint_bit", S, "Joint bit diameter", "1/8 in", "The end mill the drawer is cut with, when Toolpaths › Cutting tool is None: the dados, the bottom's grooves and the fingers must be wider than it, the dogbones are sized for it, and it cuts the parts out. A picked cutting tool's diameter takes its place", **{"x-solidcraft-visible-when": {"any": [{"field": "create_toolpaths", "eq": False}, {"field": "cut_tool", "eq": "none"}, {"field": "cut_tool", "eq": "auto"}]}})
f("corner_relief", S, "Dogbone corner relief", "A round bit can't cut a square inside corner: each corner a square part seats in gets a dogbone sized for the joint bit. Pockets run out past the parts' edges either way", type="boolean", default=True)
S = "Bottom"
choice("bottom_fit", S, "Bottom held", "groove", [("groove", "In a groove"), ("slide_in", "Slid in under the back"), ("rabbet", "In a rabbet")], "In a groove: a groove round all four parts holds the bottom. Slid in: grooves in the sides and front; the back stops on top of the bottom, which slides in from the back and is screwed up into it (not with a box joint). In a rabbet: a rabbet round the bottom edges, the bottom screwed up into it")
length("groove_depth", S, "Groove depth", "1/4 in", "How deep the groove (or rabbet) goes into the parts. It stops out of sight behind the mating part: no deeper than the parts' thickness less the joint bit's radius")
length("groove_height", S, "Groove height", "1/2 in", "From the parts' bottom edge to the groove's lower face: where the bottom's underside sits. An undermount slide fills it in", **{"x-solidcraft-visible-when": {"not": {"field": "bottom_fit", "eq": "rabbet"}}})
length("bottom_play", S, "Bottom play", "1/16 in", "How much smaller the bottom is made than groove to groove, in total each way, so it drops in")
S = "Front"
choice("front_style", S, "Front", "box", [("box", "Box front, for a false front"), ("integral", "Integral: the show face")], "Box front: a false front is screwed on later from inside, through clearance holes drilled in the box front. Integral: the box's front is the drawer's show face")
f("screw_count", S, "Screws a row", "How many screw holes in each row, spread evenly between the insets", type="string", default="2", **{"x-solidcraft-visible-when": {"field": "front_style", "eq": "box"}})
f("screw_rows", S, "Rows of screws", "1: one row, centred up the front above the bottom's groove. 2: a row near the bottom and one near the top", type="string", default="1", **{"x-solidcraft-visible-when": {"field": "front_style", "eq": "box"}})
length("screw_diameter", S, "Screw hole diameter", "3/16 in", "The screws' clearance holes, drilled through the box front", **{"x-solidcraft-visible-when": {"field": "front_style", "eq": "box"}})
length("screw_inset", S, "Screw inset", "1 1/2 in", "The screw holes' centres in from the front's ends, and with two rows from its top and bottom edges: the lower row must clear the bottom's groove", **{"x-solidcraft-visible-when": {"field": "front_style", "eq": "box"}})
PULLED = {"x-solidcraft-visible-when": {"any": [{"field": "pull", "eq": "knob"}, {"field": "pull", "eq": "handle"}]}}
FINGER = {"x-solidcraft-visible-when": {"field": "pull", "eq": "finger"}}
choice("pull", S, "Pull", "none", [("none", "None"), ("knob", "Knob: one hole"), ("handle", "Handle: two holes"), ("finger", "Finger pull cutout")], "Holes for a knob or handle, drilled through the front at its centre, or a finger-pull cutout down from the middle of its top edge. With a box front, the false front takes the same")
length("pull_spacing", S, "Handle hole spacing", "3 in", "The handle's two holes, centre to centre", **{"x-solidcraft-visible-when": {"field": "pull", "eq": "handle"}})
length("pull_diameter", S, "Pull hole diameter", "3/16 in", "The pull's screw holes, drilled through", **PULLED)
choice("pull_at", S, "Pull height", "centre", [("centre", "Centred up the front"), ("top", "A set distance below the top")], "Where the pull's holes are up the front: at half its height, or a set distance below the top edge", **PULLED)
length("pull_drop", S, "Pull below the top", "1 1/2 in", "The pull's holes' centre below the front's top edge", **{"x-solidcraft-visible-when": {"all": [PULLED["x-solidcraft-visible-when"], {"field": "pull_at", "eq": "top"}]}})
length("finger_width", S, "Finger pull width", "3 in", "The cutout's width, centred along the front's top edge", **FINGER)
length("finger_depth", S, "Finger pull depth", "3/4 in", "How far down from the top edge the cutout goes. The profile rounds its bottom corners with the bit", **FINGER)
S = "Part Labels"
f("labels_enable", S, "Engraved part labels", "Each part's name (LEFT SIDE, RIGHT SIDE, FRONT, BACK, BOTTOM) engraved on its inside face in single-stroke capitals, between the bottom's groove and the top, clear of the joints and the front's holes. With toolpaths, engraved by the Engraving tool", type="boolean", default=False)
LB = {"x-solidcraft-visible-when": {"field": "labels_enable", "eq": True}}
length("label_height", S, "Text height", "1/2 in", "The capitals' height", **LB)
length("label_depth", S, "Engrave depth", "1/32 in", "How deep the labels are cut, less than the thinnest part", **LB)
S = "Parts on the Sheet"
length("gap", S, "Gap between parts", "1/2 in", "Space between the parts laid out, and round them to the material's edge")
S = "3D Model"
f("create_model", S, "Make a 3D model", "Build each part as a solid with its dados, grooves and holes cut, named DB Left side, DB Front…; running it again replaces them", type="boolean", default=True)
f("model_assembled", S, "Assemble the drawer", "Also put a copy of each part where it goes in the drawer, beside the layout, the bottom in its grooves, and check the joints: parts that overlap, and mating parts that don't touch (each side with the front and back, the bottom with each part holding it), are listed in the reply's warnings", type="boolean", default=True, **{"x-solidcraft-visible-when": {"field": "create_model", "eq": True}})
S = "Toolpaths"
TP = {"x-solidcraft-visible-when": {"field": "create_toolpaths", "eq": True}}
f("create_toolpaths", S, "Create toolpaths", "Have the design's routing commands make the toolpaths over the drawings, each named with its depth: the bottom's grooves and the dados pocketed, the front's holes drilled, the part labels engraved, then the parts cut free with tabs (a bottom on its own sheet gets its own profile, turned off). The run also sets the job's material: big enough for the parts and the gap round them, never made smaller", type="boolean", default=True)
f("cut_tool", S, "Cutting tool", "The end mill that pockets the grooves and dados and cuts the parts out, from the design's routing tools (the ones the Routing tab holds): only end mills are offered, and the line under the field shows the picked tool's size, speeds and feeds the design holds for it. Defaults to the design's 1/8\" end mill. None: the Joint bit diameter, in Corners. The front's holes are drilled with the run's own drills, at the holes' sizes", **{"$ref": "#/$defs/end_mill", **TP})
f("engrave_tool", S, "Engraving tool", "The tool the part labels are engraved with, from the design's routing tools: V-bits, ball noses and tapered ball noses are offered. Required with the labels on: the labels' toolpath must name an engraving tool", **{"$ref": "#/$defs/tool", "x-solidcraft-visible-when": {"all": [TP["x-solidcraft-visible-when"], LB["x-solidcraft-visible-when"]]}})
f("material", S, "Material", "The material the job is cut from, out of Routing's material database. Starts on the job's; picking another changes the job's, for every toolpath in the design, and the reply names the others it affects. The line under the field says which bits have no cutting data for it", **{"$ref": "#/$defs/material", **TP})
man = {
 "id": "drawer-box", "name": "CAMCarve Drawer Box", "version": "0.1.0", "min_host_version": "0.65.0",
 "description": "A drawer box's parts laid flat on the sheet: set the box's size, or the opening's and its slides' clearances, and its sides, front, back and bottom are drawn on the job's material, with a cut list, a 3D model and toolpaths.",
 "capabilities": ["commands@0.2", "dialog@0.1"],
 "$defs": {"tool": {"type": "string", "default": "none", "x-solidcraft-choices": "hook"},
           # "auto": not touched yet, so the form can tell its default from a None picked by hand.
           "end_mill": {"type": "string", "default": "auto", "x-solidcraft-choices": "hook"},
           "material": {"type": "string", "default": "job", "x-solidcraft-choices": "hook"}},
 "runtime": {
  "module": "drawerbox.wasm",
  "commands": sorted(["document.inspect", "routing.job_setup", "routing.library.list", "routing.list", "routing.material.list", "routing.tool.add", "routing.tool.delete",
                      "routing.tool.edit", "routing.toolpath.delete", "routing.toolpath.drill", "routing.toolpath.enable", "routing.toolpath.pocket",
                      "routing.toolpath.profile", "routing.toolpath.quick_engrave", "routing.toolpath.regenerate", "inspect.clearance", "sketch.circle.center", "solid.extrude", "solid.move", "sketch.create", "sketch.finish", "sketch.line", "timeline.delete"]),
  "limits": {"fuel": 100000000000, "memory_mib": 128, "deadline_ms": 30000},
  "entries": [{
   "name": "drawer-box", "kind": "command", "effect": "edit", "dialog_hook": True,
   "slots": [{"kind": "ribbon", "name": "Routing", "label": "Drawer Box", "model_group": False}, {"kind": "menu", "name": "Drawer Box"}],
   "input_schema": {"type": "object", "description": "A drawer box's parts, laid flat on the sheet",
     "x-solidcraft-icon": "icons/drawer-box.svg", "x-solidcraft-field-order": "declared", "x-solidcraft-sections": "collapsible", "x-solidcraft-preview": False,
     "properties": props}}]}}
json.dump(man, open(sys.argv[1], "w"), indent=2, ensure_ascii=False); open(sys.argv[1], "a").write("\n")
# The form's hook reads each field's default from here: the whole manifest costs too much of its fuel.
defaults = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "defaults.json")
json.dump({k: p["default"] for k, p in props.items() if "default" in p}, open(defaults, "w"), separators=(",", ":"), ensure_ascii=False)
open(defaults, "a").write("\n")

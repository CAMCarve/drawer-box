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
S = "Drawer"
choice("units", S, "Units", "in", [("in", "Inches"), ("mm", "Millimetres")], "Units for the sizes below: a plain number is in these; a written unit (19 mm, 3/4 in) always wins")
length("width", S, "Box width", "16 in", "The drawer box's outside width, side to side")
length("height", S, "Box height", "6 in", "The drawer box's outside height")
length("depth", S, "Box depth", "21 in", "The drawer box's outside depth, front to back")
length("thickness", S, "Side thickness", "1/2 in", "The thickness of the sides, front and back: the material the job is cut from")
length("bottom_thickness", S, "Bottom thickness", "1/4 in", "The bottom's thickness")
S = "Parts on the Sheet"
length("gap", S, "Gap between parts", "1/2 in", "Space between the parts laid out")
man = {
 "id": "drawer-box", "name": "CAMCarve Drawer Box", "version": "0.1.0", "min_host_version": "0.65.0",
 "description": "A drawer box's parts laid flat on the sheet: set the box's size and thicknesses, and its sides, front, back and bottom are drawn as sketches.",
 "capabilities": ["commands@0.2", "dialog@0.1"],
 "runtime": {
  "module": "drawerbox.wasm",
  "commands": sorted(["document.inspect", "sketch.create", "sketch.finish", "sketch.line", "timeline.delete"]),
  "limits": {"fuel": 100000000000, "memory_mib": 128, "deadline_ms": 30000},
  "entries": [{
   "name": "drawer-box", "kind": "command", "effect": "edit", "dialog_hook": True,
   "slots": [{"kind": "ribbon", "name": "Routing", "label": "Drawer Box", "model_group": False}, {"kind": "menu", "name": "Drawer Box"}],
   "input_schema": {"type": "object", "description": "A drawer box's parts, laid flat on the sheet",
     "x-solidcraft-field-order": "declared", "x-solidcraft-sections": "collapsible", "x-solidcraft-preview": False,
     "properties": props}}]}}
json.dump(man, open(sys.argv[1], "w"), indent=2, ensure_ascii=False); open(sys.argv[1], "a").write("\n")
# The form's hook reads each field's default from here: the whole manifest costs too much of its fuel.
defaults = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "defaults.json")
json.dump({k: p["default"] for k, p in props.items() if "default" in p}, open(defaults, "w"), separators=(",", ":"), ensure_ascii=False)
open(defaults, "a").write("\n")

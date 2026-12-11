#!/usr/bin/env python3
"""Read the checked-in KiCad STEP using stdlib only; no CAD dependency.

This is deliberately scoped to this export, not a general STEP geometry engine.
It reports BREP vertices, the explicit J1 placement, front rim and hole cylinders.
"""
import hashlib
import json
from pathlib import Path
import re
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
archive = ROOT / "_refs/dabao/dabao_v3c_step.zip"
with ZipFile(archive) as source:
    raw = source.read("dabao_v3c.step")
entities = {int(key): value for key, value in re.findall(
    r"#(\d+)\s*=\s*(.*?);", raw.decode(), re.S)}


def point(entity):
    value = entities[entity]
    match = re.search(r",\s*\((.*?)\)\s*\)", value, re.S)
    return tuple(float(number) for number in match[1].split(","))


def vertices(first, last):
    return [point(int(re.search(r"#(\d+)", value)[1]))
            for key, value in entities.items()
            if first <= key < last and value.startswith("VERTEX_POINT")]


def bounds(points):
    return [[round(min(p[i] for p in points), 6),
             round(max(p[i] for p in points), 6)] for i in range(3)]


assert "'12402012E212A'" in entities[3571], "Unexpected STEP export: re-inspect entity IDs"
assert "'dabao_v3c_PCB'" in entities[49327], "Unexpected PCB export"
assert entities[57].startswith("DIRECTION('',(1.224646799147E-16,1."), "J1 orientation changed"
usb_local = vertices(3575, 30592)
pcb = vertices(49331, 53699)
placement = point(56)


def usb_assembly(p):
    # #55: local X -> -assembly X, local Y -> +assembly Z,
    # local Z -> +assembly Y. Sub-nanometre rotation residues omitted.
    return (placement[0]-p[0], placement[1]+p[2], placement[2]+p[1])


rim = [usb_assembly(p) for p in usb_local if abs(p[2]-4.8) < 1e-5]
holes = []
for key, value in entities.items():
    if 49331 <= key < 53699 and value.startswith("CYLINDRICAL_SURFACE"):
        match = re.search(r"#(\d+),([\d.]+)", value)
        if match and abs(float(match[2])-1.1) < 1e-6:
            axis = entities[int(match[1])]
            holes.append(point(int(re.search(r"#(\d+)", axis)[1]))[:2])
result = {
    "step_sha256": hashlib.sha256(raw).hexdigest(),
    "units": "mm; STEP assembly X/Y/Z, Y has opposite sign to KiCad",
    "pcb_vertex_bounds_xyz": bounds(pcb),
    "usb_assembly_vertex_bounds_xyz": bounds([usb_assembly(p) for p in usb_local]),
    "usb_front_rim_bounds_xyz": bounds(rim),
    "mounting_hole_diameter": 2.2,
    "mounting_hole_centres_xy": sorted(holes),
}
print(json.dumps(result, indent=2))

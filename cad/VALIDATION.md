# Enclosure validation — 2026-12-11

**COMPILED / SIMULATED.** OpenSCAD **2021.01** ran from locally extracted Ubuntu packages.

| Check | Result |
|---|---|
| `python3 cad/inspect_dabao_step.py` | Exit **0**; output saved as `dabao_step_evidence.json` |
| Repeat extraction and `cmp` with evidence | Exit **0**; identical output |
| `openscad -o /tmp/signet_base.stl -D 'PART="base"' cad/signet_enclosure.scad` | Exit **0**; CGAL `Simple: yes`, 1,923 vertices |
| `openscad -o /tmp/signet_lid.stl -D 'PART="lid"' cad/signet_enclosure.scad` | Exit **0**; CGAL `Simple: yes`, 2,754 vertices |
| `openscad -o /tmp/signet_wafer.stl cad/fit_check_wafer.scad` | Exit **0**; CGAL `Simple: yes`, 320 vertices |
| `openscad -o cad/preview_enclosure.png --imgsize=1200,900 --viewall --autocenter cad/signet_enclosure.scad` | Exit **0**; visually inspected assembled face, distinct labels, separate vent and apertures |
| `openscad -o cad/preview_wafer.png --imgsize=1200,900 --viewall --autocenter --camera=0,0,0,0,0,0,500 cad/fit_check_wafer.scad` | Exit **0**; visually inspected full-size flat outline and five openings |
| Additional base-only image in `/tmp` | Exit **0**; visually inspected open cavity, left USB notch, corner bosses and board supports |

The named OpenSCAD commands were run with the extracted executable and its process-local `LD_LIBRARY_PATH`. STL outputs stayed in `/tmp`; the two requested PNGs are kept in `cad/`.

The default rear face margin was increased to 25 mm to separate the inclined perfboard supports from the rear lid bosses. The piezo vents were placed at (27,84), on the assumed perfboard and away from Dabao's outline and the OLED aperture. The shell's open-top USB and expansion notches avoid bridge roofs. Support-free printing remains a design intent until sliced and printed on the actual machine.

**PENDING ON SILICON:** slicer duration, physical printing, screw pilot tolerance, cable overmould fit, real component positions, OLED/frame clearance, actuator reach, socket/body heights, hand access and post-assembly electrical checks. The wafer is an XY fit proof only. No board was flashed, wired or powered for this work.

## 2026-12-12 — control coupon

**COMPILED / SIMULATED.** OpenSCAD 2021.01 returned exit 0 and CGAL `Simple: yes` for the [coupon, wafer and lid exports](README.md#cli-exports) with temporary output paths. The default coupon had 304 vertices. A top-view PNG render (exit 0) showed two round openings and one square opening. A second coupon export with `-D ENCODER_THREAD_D=8 -D LID_T=3` also exited 0.

A Python comparison of ASCII STL vertex coordinates (exit 0) confirmed identical lid and wafer vertex sets before and after the shared cutout change. The coupon measured 60 × 20 × 2.4 mm with 7.4, 6.4 and 12.4 mm opening widths. The second export changed thickness to 3 mm and encoder width to 8.4 mm, leaving other widths unchanged.

**PENDING ON SILICON.** No slicing, printing or hardware trial. Replace placeholder dimensions before relying on fit.

# Signet enclosure — first print

**COMPILED / SIMULATED design; physical fit is PENDING ON SILICON.** Print the small control coupon first, then use the 2 mm [fit wafer](fit_check_wafer.scad) to check placement before committing to the full case. The model has a 20° face, a wedge base and a flat screw-on lid, recessed OK / DENY / STOP labels, an oversized left USB cable notch, PB2 piezo slots and an optional right expansion cable notch. Rounded corners, a restrained face and a compact near-square footprint take proportion cues from desktop instruments and Playdate. [Validation evidence](VALIDATION.md) records rendered geometry and remaining fit checks.

The two printed parts use four M3 screws into PLA pilot bosses; there are no snaps, glued seams or heat-set inserts. The removable perfboard carries the socketed Dabao and OLED. Encoder and STOP switch mount with their own panel nuts and flexible leads, following the [perfboard guide](../docs/PERFBOARD_GUIDE.md). The model does not add wiring or reassign pins.

## Measure and edit

Edit the variables at the top of [signet_enclosure.scad](signet_enclosure.scad). Both files share this source. Coordinates are millimetres from the lid's front-left corner when looking down from outside; X goes right and Y goes toward the high rear edge. The perfboard sits parallel to the lid.

Before soldering, record `PERFBOARD_W/L`, `OLED_CX/CY`, and the two panel bushing diameters: all in millimetres. Then confirm encoder, toggle and button centres using the wafer. All five named `*_CX/CY` pairs remain independently editable. Default positions and cutout sizes are layout placeholders, not measurements of the owned parts.

**A flat fit check cannot validate height.** Measure `PERFBOARD_TO_PANEL`, `HEADER_STACK_H`, button cap/actuator reach, OLED body/header height and encoder/toggle body and nut clearances before printing the shell. The default 22 mm perfboard-to-lid gap accommodates the assumed Dabao socket stack, but ordinary short 12×12 mm tact switches will require taller actuators/caps. No actuator extender is included. Do not bend the board or preload a button to make it reach. If the measured stack is incompatible, adjust the hardware mounting before the full print.

`PERFBOARD_X=2.8` places its USB edge against the left cavity wall; `DABAO_Y` sets its transverse position. `HEADER_STACK_H` plus the STEP mouth centre determines USB notch height. The notch opens upward to avoid a printed bridge. The 15 mm width also gives a cable overmould room; test the actual cable unpowered. The default dimensions produce a 134 × 114.64 mm base, 30 mm front height and 71.73 mm rear height, with a 134 × 122 mm lid. The case grows for larger perfboards.

## First print — test loose controls at lid thickness

Measure the threaded bushings and widest moving button cap with calipers. Set `ENCODER_THREAD_D`, `TOGGLE_THREAD_D`, `BUTTON_CAP_W` and `BUTTON_CAP_L` to the actual dimensions. The model adds `CLEARANCE` once across each opening. Select `PART="coupon"` and render with F6 or use the export below. Slice flat at 100% in the same orientation and profile as the lid. Check the default **60 × 20 × 2.4 mm** bounds in the slicer. Larger controls can increase the footprint.

Hold the square opening on the right. Try one unpowered part at a time.

| Position | Default opening | Pass condition |
|---|---|---|
| Left | Ø7.4 mm | Encoder bushing slides in, washer and nut seat by hand, shaft turns freely |
| Middle | Ø6.4 mm | STOP bushing fits with its mounting hardware and switch travels fully |
| Right | 12.4 mm square | Both button caps pass separately through the whole thickness without rubbing |

If a part binds, compare the actual opening and component to the model. Correct the measured parameter or printer compensation and repeat. Avoid scaling the whole lid or changing global clearance to fix one hole, since it also affects screw fit. Keep the coupon to check nut engagement. The thinner wafer tests placement only.

## Print and assemble

1. Open `fit_check_wafer.scad`, render (F6), export STL, and slice in Bambu Studio with the printer's normal **Bambu PLA, 0.20 mm layer** profile. Set supports off. About 15 minutes is a target, not a measured duration; inspect the slicer estimate. The full-size 2 mm wafer may take longer.
2. With USB unplugged, place the wafer over the actual assembled controls. Confirm screen visibility, cap travel, bushing fit, nut access and hand spacing. Mark changes and regenerate the wafer if needed.
3. Measure the vertical stack described above. Check that PROG and RESET remain accessible after removing the four lid screws. This case has no external PROG/RESET pushers.
4. Export the base with `PART="base"` and the lid with `PART="lid"`. Print the base on its broad floor, opening up; print the lid flat with engraved face up. Use **0.20 mm layers, 0.4 mm nozzle, 3 walls, 4 top/bottom layers, 15% infill, supports off**. Keep the 2.4 mm shell thicknesses. Preview layer paths at the angled bosses and notches before starting.
5. Test one M3 screw in a pilot boss by hand. The nominal 2.7 mm pilot and 3.4 mm clearance hole assume 0.4 mm total clearance (0.2 per side). Tune for your printer/fastener if it binds. Do not use a power driver. Choose pan-head screw length from the sliced/printed lid thickness plus **6–8 mm engagement**, staying below the 10 mm blind depth; nominal M3×10 is a starting point.
6. With boards removed, provide four Ø3.4 mm perfboard fixing holes at the parametrized inset if that layout is clear of copper and components. Match existing holes instead where available. Deburr and inspect before soldering. Mount using four M3 screws with washers, approximately 5 mm engagement in the 7 mm board pilots; choose length for the actual board/washer thickness. Support the board when tightening.
7. Install socketed boards and panel controls with slack flexible leads. Leave VBUS/VSYS and reserved pins untouched. Follow the [mandatory unpowered continuity checks](../docs/PERFBOARD_GUIDE.md#4-mandatory-5-point-multimeter-check-before-seating-dabao--oled-or-applying-power) before seating electronics or applying USB power. Close the lid only after the actual hardware checks pass.

`EXPANSION_PORT=false` leaves the right wall solid; setting it true adds an open-top 13 mm cable bay for the future 1×4 harness. This is a cable outlet, not a removable breakaway membrane or a validated ESP32-C6 module cradle. It carries no present authorization to wire the bridge. The canonical future order is PC11, PB3, 3.3V, GND. PB2 piezo vent position is adjustable; locate the physical piezo beneath it with strain relief.

## Exploded diagram (judge materials)

Mission Control embeds the [interactive WebGL viewer](exploded.html) at `/exploded` (Enclosure). The [static sheet](exploded.svg) and viewer use the separate [Hero v3 model](signet_enclosure_v3_hero.scad) (130 × 154 × 37 mm). The first-print instructions above apply only to `signet_enclosure.scad`. After changing Hero v3, regenerate both outputs before rebuilding Mission Control.

```sh
python3 cad/make_exploded.py
```

**COMPILED / SIMULATED.** Hero v3 fit remains **PENDING ON SILICON**. The first-print wafer cannot establish fit for this variant.

## CLI exports

From the repository root, with OpenSCAD installed:

```sh
openscad -o /tmp/signet_coupon.stl -D 'PART="coupon"' cad/signet_enclosure.scad
openscad -o /tmp/signet_base.stl -D 'PART="base"' cad/signet_enclosure.scad
openscad -o /tmp/signet_lid.stl -D 'PART="lid"' cad/signet_enclosure.scad
openscad -o /tmp/signet_wafer.stl cad/fit_check_wafer.scad
python3 cad/make_exploded.py # exploded.html (interactive) + exploded.svg (static sheet)
openscad -o cad/preview_enclosure.png --imgsize=1200,900 --viewall --autocenter cad/signet_enclosure.scad
openscad -o cad/preview_wafer.png --imgsize=1200,900 --viewall --autocenter cad/fit_check_wafer.scad
python3 cad/inspect_dabao_step.py
```

Keep sliced projects, STLs and printer-specific outputs local. [STEP dimensions and their coordinate system](dabao_dimensions.md) distinguish source geometry from unmeasured socket and component fit. The JSON evidence is reproducible with Python's standard library.

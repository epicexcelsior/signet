# Print the Signet enclosure

Start with the [control coupon](../cad/README.md#first-print--test-loose-controls-at-lid-thickness) at actual lid thickness, then print the **2 mm fit wafer** and keep USB disconnected while fitting parts. The [CAD guide](../cad/README.md) contains the editable measurements, Bambu PLA settings, assembly steps and export commands. Edit only [signet_enclosure.scad](../cad/signet_enclosure.scad); both tests share the lid’s control dimensions.

The two-piece design uses a 20° face, screw bosses, a left USB-C cable notch, OK/DENY/STOP labels and piezo vents. The optional right-side outlet reserves a future 1×4 expansion harness. [Dabao STEP dimensions](../cad/dabao_dimensions.md) fix the bare board and USB geometry. Perfboard size, socket height, button actuator reach, OLED aperture and panel-control dimensions still require measurement. A flat wafer proves spacing and cutouts; it does not prove component height, electrical safety or full-case fit.

**PENDING ON SILICON:** physical print, fit trial and post-assembly checks. Follow the [perfboard continuity procedure](PERFBOARD_GUIDE.md) and [canonical pinout](HARDWARE_PINOUT.md). Preserve access to PROG/RESET by removing the lid, keep controls on flexible leads and do not move the verified circuit into the case until the measured stack fits without pressure on the glass, PCB or button actuators.

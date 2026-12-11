# Dabao v3c mechanical reference

Source: `_refs/dabao/dabao_v3c_step.zip`, member `dabao_v3c.step`, KiCad export timestamp **2025-11-11 07:37:33**. [Reproducible extraction](inspect_dabao_step.py) reads BREP vertices, J1's explicit rigid placement and the PCB mounting-hole cylinders. [Raw output and source SHA-256](dabao_step_evidence.json) record the source used. This is source geometry, not a measurement of the assembled lab board or cable.

The STEP assembly uses millimetres, X right, negative Y toward the far end of the source PCB, and Z above its underside. KiCad's Y has the opposite sign. Its PCB footprint is X=121.5–142.5 and Y=−100.5…−59.5.

| Feature | Source result |
|---|---|
| Bare PCB rectangle | **21.000 × 41.000 mm** |
| PCB thickness | STEP dielectric BREP **1.510 mm**; KiCad declared finished board **1.600 mm**; top component placement Z=1.595 mm. Retain the finished-board nominal for assembly. |
| USB front shell rim | X=127.555…136.495; Y=−58.315; Z=1.610…4.770 mm (rounded to 0.001 mm) |
| USB shell mouth | **8.940 × 3.160 mm**, centre **X=132.025, Z=3.190 mm** |
| USB transverse centre | **10.525 mm** from the X=121.5 PCB edge; 10.475 mm from the opposite edge (0.025 mm off PCB midline) |
| USB height above underside | **3.190 mm** to mouth centre; **1.590 mm above nominal 1.600 mm finished PCB top** |
| USB forward overhang | **1.185 mm** beyond the PCB's Y=−59.5 edge |
| Full connector vertex bounds | X=127.555…136.495, Y=−65.915…−58.315, Z=0.610…4.770 mm; includes tabs/features, not just shell mouth |
| Mounting holes | Four **Ø2.200 mm**, suitable for M2, not M3 |
| Hole centres, source X/Y | (125.8,−61.475), (138.2,−61.475), (125.8,−98.5), (138.2,−98.5) |
| Hole grid | **12.400 × 37.025 mm**; width-edge margins 4.300 mm; USB-end margin 1.975 mm and far-end margin 2.000 mm |

For the enclosure's USB-on-left orientation: board +X runs along the 41 mm length away from USB, and board +Y runs across the 21 mm width. Relative to the PCB's left/front corner, M2 centres are **(1.975,4.300), (1.975,16.700), (39.000,4.300), (39.000,16.700)**. The USB mouth centre is **(−1.185,10.525,3.190)**.

The source assembly contains no soldered female sockets, perfboard or installed pin headers. Their height is therefore a measurement parameter. The case mounts the **perfboard**, while the Dabao is retained by its sockets per the assembly guide; it does not put M3 screws through Dabao's M2 holes. The cable overmould, OLED dimensions and controls remain physical fit checks.

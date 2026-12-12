# Transfer Signet to a socketed USB perfboard

**PENDING ON SILICON.** Keep the working breadboard intact as a fallback. Move only the removable parts after the new carrier passes all five meter checks. Unplug USB-C before moving leads or modules. Use **3.3 V logic and common ground**. Keep VBUS (40, 5 V), VSYS (39) and [reserved pins](HARDWARE_PINOUT.md#3-reserved-dabao-pins-do-not-reassign) isolated.

## 1. Lay out the component side before soldering

- [ ] Photograph the working breadboard, including OLED pin 1 and both ends of each control lead. Record the installed image if known and the result of a USB `doctor` while armed. Keep any [keystore test](../scripts/patches/README.md) on the original wiring separate from this transfer.
- [ ] Pack the known data cable, meter, calipers, marker, sockets, insulated wire, flexible leads, heat shrink, soldering tools and wick. Check the perfboard copper pattern with the meter. This plan assumes **isolated pads**. Stop if neighbouring holes share strips or buses.
- [ ] Mark the USB edge, Dabao 1 and 40, OLED 1 and the mounting holes on both faces. Photograph each face with a ruler. Use the [fit wafer and stack measurements](../cad/README.md#measure-and-edit) to check screw clearance, display visibility, actuator travel and cable reach before fixing positions.
- [ ] Set two 1×16 female rows at the measured Dabao spacing with USB-C over the left edge. Preserve PROG and RESET access. Place the 1×20 OLED socket beside it. Check socket alignment against the actual header spacing. Keep both modules off the carrier while soldering.
- [ ] Meter each tactile switch loose. Mark two legs that connect **only** when pressed. Identify the red toggle pair that opens in the intended STOP position. Use detachable two-pin STOP and three-pin encoder leads. Label both ends. Leave slack and strain relief for the panel encoder and toggle.
- [ ] Reserve four empty pads for future expansion. Leave them unwired and keep the C6 separate. The [future order](HARDWARE_PINOUT.md#expansion-header) is PC11, PB3, 3V3, GND. Neither signal is a native UART here.
- [ ] Tack one end of each socket, check alignment, then finish the row. Wire the ground bus, supply, OLED signals, buttons, piezo, encoder and STOP in order. Check each group against the [pinout](HARDWARE_PINOUT.md) before adding the next. Use insulated jumpers wherever wires cross.

## 2. Mirror-Safe Dabao Header Maps (Top View vs. Flipped Bottom Solder View)

### A. TOP VIEW — Component Side (Looking Down at Silkscreen, USB-C on LEFT)

**Top Row (Left → Right, Pins 40 down to 25):**

| Pos | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 40 | 39 | 38 | 37 | **36** | 35 | 34 | **33** | **32** | **31** | 30 | **29** | **28** | 27 | 26 | 25 |
| **Name** | `VBUS` | `VSYS` | `GND` | `ON` | **`3V3`** | `PB5` | `PB4` | **`GND`** | **`PB3`** | **`PB2`** | `RUN` | **`PB1`** | **`GND`** | `PB11` | `PB12` | `GND` |
| **Role** | **NO 5V!** | Empty | GND rail | Empty | **3.3V rail** | Spare | RSVD | Piezo `−` | Spare | **PIEZO `+`** | **EMPTY!** | **DENY A** | DENY `−` | RSVD I2C | RSVD I2C | Unused GND |

**Bottom Row (Left → Right, Pins 1 up to 16):**

| Pos | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 1 | **2** | **3** | **4** | **5** | **6** | **7** | **8** | **9** | **10** | **11** | **12** | **13** | **14** | 15 | 16 |
| **Name** | `PC13` | **`PC12`** | **`GND`** | **`PC11`** | **`PC10`** | **`PC9`** | **`PC8`** | **`GND`** | **`PC7`** | **`PC3`** | **`PC2`** | **`PC1`** | **`GND`** | **`PC0`** | `PB14` | `PB13` |
| **Role** | **RSVD!** | **OLED RST** | **ENC C** | Spare | **ENC A** | **ENC B** | **KILL SW** | OK/STOP `−` | **OK A** | **OLED CS** | **OLED DC** | **OLED D1** | **OLED VSS** | **OLED D0** | RSVD TX | RSVD RX |

---

### B. BOTTOM VIEW — Solder Side (Board FLIPPED Left-to-Right, USB-C Now on RIGHT!)

> **Check your anchor before touching the iron:** On the solder side, **`VBUS` (Pin 40, 5V)** is at the **TOP-RIGHT** corner (next to USB-C) and **`PC13` (Pin 1)** is at the **BOTTOM-RIGHT** corner. Count **5 holes inward from the USB-C right edge on the top row** to reach **`3V3` (Pin 36)**!

**Top Row on Solder Side (Left → Right, Pins 25 up to 40):**

| Hole (L→R) | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 25 | 26 | 27 | **28** | **29** | 30 | **31** | **32** | **33** | 34 | 35 | **36** | 37 | **38** | 39 | 40 |
| **Name** | `GND` | `PB12` | `PB11` | **`GND`** | **`PB1`** | `RUN` | **`PB2`** | **`PB3`** | **`GND`** | `PB4` | `PB5` | **`3V3`** | `ON` | **`GND`** | `VSYS` | `VBUS` |
| **Solder To** | — | **EMPTY** | **EMPTY** | GND bus | **DENY A** | **EMPTY!** | **PIEZO `+`** | Spare | GND bus | **EMPTY** | — | **3.3V bus** | **EMPTY** | GND bus | **EMPTY** | **EMPTY!** |

**Bottom Row on Solder Side (Left → Right, Pins 16 down to 1):**

| Hole (L→R) | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 16 | 15 | **14** | **13** | **12** | **11** | **10** | **9** | **8** | **7** | **6** | **5** | **4** | **3** | **2** | 1 |
| **Name** | `PB13` | `PB14` | **`PC0`** | **`GND`** | **`PC1`** | **`PC2`** | **`PC3`** | **`PC7`** | **`GND`** | **`PC8`** | **`PC9`** | **`PC10`** | **`PC11`** | **`GND`** | **`PC12`** | `PC13` |
| **Solder To** | **EMPTY** | **EMPTY** | **OLED P7** | GND bus | **OLED P8** | **OLED P4** | **OLED P15** | **OK A** | GND bus | **KILL SW** | **ENC B** | **ENC A** | Spare | GND bus | **OLED P16** | **EMPTY!** |

---

## 3. Complete Point-to-Point Netlist (11 Signals + Power)

| Subsystem | From (Dabao Female Socket) | To (Peripheral / Socket Pin) | Notes |
|---|---|---|---|
| **Power (`3.3V`)** | `3V3` (Pin 36) | OLED Pin 2 (`VDD`) | OLED only. |
| **Ground bus** | `GND` (Pins 3, 8, 13, 28, 33, 38) | OLED Pin 1 (`VSS`), OK leg B, DENY leg B, Piezo `−`, ENC `C` (center), STOP return | Tie all grounds to one continuous solid bus wire. |
| **OLED SPI2 (5)** | `PC0` (14), `PC1` (12), `PC2` (11), `PC3` (10), `PC12` (2) | OLED Pins **7 (`D0`)**, **8 (`D1`)**, **4 (`A0`)**, **15 (`CS`)**, **16 (`RST`)** | Leave OLED Pins 3, 5, 6, 9–14, 17–20 completely unconnected. |
| **Step 3 Controls (3)** | `PC7` (9), `PB1` (29), `PB2` (31) | `OK` button marked leg A, `DENY` button marked leg A, passive piezo marked `+` | Internal pull-ups on `PC7`/`PB1`; optional 100–220 Ω series resistor on `PB2`. |
| **Step 4 Controls (3)** | `PC10` (5 / `BIO26`), `PC9` (6 / `BIO25`), `PC8` (7 / `BIO24`) | ALPS outer `A`, ALPS outer `B`, STOP signal contact | Flexible leads; closed to GND (`LOW`) = `ARMED`, open (`HIGH`) = `KILL_SWITCH`. |

---

## 4. Mandatory 5-Point Multimeter Check (BEFORE Seating Dabao / OLED or Applying Power)

Remove both modules and disconnect all power. Use the meter’s resistance setting. Touch the probes together and record the lead resistance. **Closed** means near that reading for a direct wire. **Open** means OL on the appropriate range. Check the reading even if the meter is silent. [Fluke’s continuity instructions](https://media.fluke.com/eed82003-a2b3-4b59-9ec2-b10800bdf530_original%20file.pdf#page=12) illustrate why the beep threshold matters.

1. **Isolate power.** Check 36 against ground, 40 against 36 and 40 against ground. All three must be open.
2. **Check unused pads.** Verify pins 1, 4, 15, 16, 25, 26, 27, 30, 32, 34, 35, 37, 39 and 40 are open to 3V3, ground and their neighbours. Check the four empty expansion pads too.
3. **Trace the rails.** Confirm 36 reaches OLED 2. Check ground from 13 to every bus connection in section 3, including OLED 1.
4. **Trace each signal.** Check all 11 paths in section 3 end to end. If fitted, expect the series resistor value across the PB2 path. Check for bridges between neighbours on both headers and the OLED socket with buttons released and STOP open. **Encoder contacts can close to ground at rest**, connecting pins 5 and 6 through common. Disconnect the encoder harness or isolate the contacts before concluding those pads are bridged. Check again with the harness connected while slowly rotating the shaft. Never accept an unexplained short.
5. **Test each control at the Dabao socket.** Pin 9 to ground closes only during OK, pin 29 only during DENY. Pin 7 to ground must be open in STOP, closed in ARMED and open with the switch harness disconnected. Reconnect it and leave STOP open. Recheck while gently flexing the leads. If a reading changes unexpectedly, repair and repeat all five checks.

## 5. Prove the transfer before closing the case

1. With USB disconnected, seat Dabao with pin 40 at upper left and OLED VSS on pin 1. Check for a one-hole offset at both ends. Leave STOP open. On the existing Signet image, the first powered check is a stopped OLED with the toggle open. If BAOCHIP mounts, sync and cleanly unmount before pressing PROG. If the screen stays blank or reports armed after boot, disconnect and recheck the carrier.
2. Close to ARMED and repeat the same USB `doctor`. Follow the [local scratch-remote STOP procedure](SANDBOX_GATEWAYS.md#check-physical-stop-over-usb). Flip STOP during review. Require the stopped screen, exit 1, unsigned `KILL_SWITCH|0`, unchanged Git ref and unchanged spend. A timeout is inconclusive.
3. For a complete control check when flashing is authorized, use the [unified smoke procedure](HARDWARE_PINOUT.md#monday-bring-up). Start with STOP open and look for `KILL SWITCH LOCKED`. Tap OK, hold OK for over a second and tap DENY. Listen for both chimes. Arm, turn both ways and check `CW` and `CCW` against actual direction. Expect `ALL PASS! READY!`. Reopen STOP to confirm lock. Restore the [full paired Signet build](SANDBOX_GATEWAYS.md#flash-and-test-fresh-starts) and repeat steps 1–2. A smoke image cannot verify Signet approvals.
4. Power down before fitting the lid. Repeat the control and STOP checks after mounting. Verify neither button is held down by the panel. Record photos, meter exceptions, image identifiers, commands, exit codes and before/after refs in the [lab log](LAB_LOG.md). Leave untested gates pending. If a fault follows the carrier, return to the photographed breadboard with USB disconnected.

# Signet Perfboard Assembly Reference (Mirror-Safe Solder Checklist)

> **SAFETY WARNING:** Strict **3.3V logic only**. Never route **`VBUS` (Pin 40, 5V)** or `VSYS` (Pin 39) to any signal pin, OLED rail, or expansion header. Solder **female pin headers** onto the perfboard and complete the entire **5-point multimeter check** BEFORE seating the CrossBar Dabao or OLED into their sockets.

Canonical pinout source of truth: [docs/HARDWARE_PINOUT.md](HARDWARE_PINOUT.md) and `_refs/dabao/docs/pinout/pins.csv`.

---

## 1. Mechanical Layout (Top / Component Side)

- **CrossBar Dabao (`2 × 16` female headers):** Mount **flush on the left edge** of the perfboard so the USB-C connector protrudes cleanly with zero mechanical strain on the header pins. Leave clearance for both onboard `PROG` and `RESET` buttons.
- **2.42" OLED (`JOY-IT COM-OLED2.42`, `1 × 20` female header):** Mount as a **removable plug-in socket** beside the Dabao so the glass display is never exposed to iron heat and can be pulled during continuity checks.
- **Tactile Buttons (`12×12 mm`) & Passive Piezo:** Solder directly onto the perfboard right of/below the OLED (use **diagonal corners** on both 4-pin tactile switches so switch orientation can never short).
- **ALPS Rotary Encoder (`EC11`/`EC12`) & Red Toggle (`KILL_SWITCH`):** Solder **flexible stranded/silicone leads** (or a 2.54 mm JST/Dupont header) from the perfboard to panel-mount leads so mechanical torque on the dial and toggle switch never stresses solder joints.
- **Sprint 2 Expansion Header (`1 × 4` female or shrouded male header, parked for Sprint 2):** Reserve 4 adjacent pins near the Dabao's spare edge for the future ESP32-C6 bridge:
  - Pin 1: **`PC11`** (Dabao Pin 4 / `BIO27`)
  - Pin 2: **`PB3`** (Dabao Pin 32 / `BIO3`)
  - Pin 3: **`3.3V`** (Dabao Pin 36)
  - Pin 4: **`GND`** (shared star ground)

---

## 2. Mirror-Safe Dabao Header Maps (Top View vs. Flipped Bottom Solder View)

### A. TOP VIEW — Component Side (Looking Down at Silkscreen, USB-C on LEFT)

**Top Row (Left → Right, Pins 40 down to 25):**

| Pos | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 40 | 39 | 38 | 37 | **36** | 35 | 34 | **33** | **32** | **31** | 30 | **29** | **28** | 27 | 26 | 25 |
| **Name** | `VBUS` | `VSYS` | `GND` | `ON` | **`3V3`** | `PB5` | `PB4` | **`GND`** | **`PB3`** | **`PB2`** | `RUN` | **`PB1`** | **`GND`** | `PB11` | `PB12` | `GND` |
| **Role** | **NO 5V!** | Empty | GND rail | Empty | **3.3V rail** | Spare | RSVD | Piezo `−` | S2 Exp P2 | **PIEZO `+`** | **EMPTY!** | **DENY A** | DENY `−` | RSVD I2C | RSVD I2C | GND |

**Bottom Row (Left → Right, Pins 1 up to 16):**

| Pos | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 1 | **2** | **3** | **4** | **5** | **6** | **7** | **8** | **9** | **10** | **11** | **12** | **13** | **14** | 15 | 16 |
| **Name** | `PC13` | **`PC12`** | **`GND`** | **`PC11`** | **`PC10`** | **`PC9`** | **`PC8`** | **`GND`** | **`PC7`** | **`PC3`** | **`PC2`** | **`PC1`** | **`GND`** | **`PC0`** | `PB14` | `PB13` |
| **Role** | **RSVD!** | **OLED RST** | **ENC C** | S2 Exp P1 | **ENC A** | **ENC B** | **KILL SW** | OK/SW `−` | **OK A** | **OLED CS** | **OLED DC** | **OLED D1** | **OLED VSS** | **OLED D0** | RSVD TX | RSVD RX |

---

### B. BOTTOM VIEW — Solder Side (Board FLIPPED Left-to-Right, USB-C Now on RIGHT!)

> **Check your anchor before touching the iron:** On the solder side, **`VBUS` (Pin 40, 5V)** is at the **TOP-RIGHT** corner (next to USB-C) and **`PC13` (Pin 1)** is at the **BOTTOM-RIGHT** corner. Count **5 holes inward from the USB-C right edge on the top row** to reach **`3V3` (Pin 36)**!

**Top Row on Solder Side (Left → Right, Pins 25 up to 40):**

| Hole (L→R) | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 25 | 26 | 27 | **28** | **29** | 30 | **31** | **32** | **33** | 34 | 35 | **36** | 37 | **38** | 39 | 40 |
| **Name** | `GND` | `PB12` | `PB11` | **`GND`** | **`PB1`** | `RUN` | **`PB2`** | **`PB3`** | **`GND`** | `PB4` | `PB5` | **`3V3`** | `ON` | **`GND`** | `VSYS` | `VBUS` |
| **Solder To** | — | **EMPTY** | **EMPTY** | GND bus | **DENY A** | **EMPTY!** | **PIEZO `+`** | S2 Exp P2 | GND bus | **EMPTY** | — | **3.3V bus** | **EMPTY** | GND bus | **EMPTY** | **EMPTY!** |

**Bottom Row on Solder Side (Left → Right, Pins 16 down to 1):**

| Hole (L→R) | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Pin #** | 16 | 15 | **14** | **13** | **12** | **11** | **10** | **9** | **8** | **7** | **6** | **5** | **4** | **3** | **2** | 1 |
| **Name** | `PB13` | `PB14` | **`PC0`** | **`GND`** | **`PC1`** | **`PC2`** | **`PC3`** | **`PC7`** | **`GND`** | **`PC8`** | **`PC9`** | **`PC10`** | **`PC11`** | **`GND`** | **`PC12`** | `PC13` |
| **Solder To** | **EMPTY** | **EMPTY** | **OLED P7** | GND bus | **OLED P8** | **OLED P4** | **OLED P15** | **OK A** | GND bus | **KILL SW** | **ENC B** | **ENC A** | S2 Exp P1 | GND bus | **OLED P16** | **EMPTY!** |

---

## 3. Complete Point-to-Point Netlist (11 Locked Signals + 4-Pin Expansion + Power)

| Subsystem | From (Dabao Female Socket) | To (Peripheral / Socket Pin) | Notes |
|---|---|---|---|
| **Power (`3.3V`)** | `3V3` (Pin 36) | OLED Pin 2 (`VDD`) + S2 Exp Pin 3 | Only two loads on `3V3`; zero wires on `VBUS` (Pin 40). |
| **Star Ground** | `GND` (Pins 3, 8, 13, 28, 33, 38) | OLED Pin 1 (`VSS`), OK leg B, DENY leg B, Piezo `−`, ENC `C` (center), KILL_SW outer, S2 Exp Pin 4 | Tie all grounds to one continuous solid bus wire. |
| **OLED SPI2 (5)** | `PC0` (14), `PC1` (12), `PC2` (11), `PC3` (10), `PC12` (2) | OLED Pins **7 (`D0`)**, **8 (`D1`)**, **4 (`A0`)**, **15 (`CS`)**, **16 (`RST`)** | Leave OLED Pins 3, 5, 6, 9–14, 17–20 completely unconnected. |
| **Step 3 Controls (3)** | `PC7` (9), `PB1` (29), `PB2` (31) | `OK` button diag leg A, `DENY` button diag leg A, Passive Piezo `+` (long leg) | Internal pull-ups on `PC7`/`PB1`; optional 100–220 Ω series resistor on `PB2`. |
| **Step 4 Controls (3)** | `PC10` (5 / `BIO26`), `PC9` (6 / `BIO25`), `PC8` (7 / `BIO24`) | ALPS outer `A`, ALPS outer `B`, Red Toggle center pin | Flexible leads; closed to GND (`LOW`) = `ARMED`, open (`HIGH`) = `KILL_SWITCH`. |
| **Sprint 2 Header (2)** | `PC11` (4), `PB3` (32) | S2 Exp Pin 1 (`PC11`), S2 Exp Pin 2 (`PB3`) | Leave disconnected. [Dabao UART status](HARDWARE_PINOUT.md#expansion-header) |

---

## 4. Mandatory 5-Point Multimeter Check (BEFORE Seating Dabao / OLED or Applying Power)

Perform all 5 checks in **continuity (beep) / Ω mode** with **both boards REMOVED** from their female headers and **USB-C UNPLUGGED**:

1. **Power-rail isolation (anti-short):** Probe Dabao socket `3V3` (Pin 36) ↔ `GND` bus. Must read **OPEN (`OL` / no beep / >10 kΩ)**. Probe `VBUS` (Pin 40) ↔ `3V3` (Pin 36) and `VBUS` ↔ `GND` — both must be **OPEN**.
2. **Reserved-pin isolation (anti-mirror):** Verify zero continuity from `VBUS` (40), `VSYS` (39), `ON` (37), `RUN` (30), `PC13` (1), `PB13` (16), `PB14` (15), `PB11` (27), `PB12` (26), and `PB4` (34) to `3V3`, `GND`, or either adjacent pin.
3. **Power & star-ground continuity:** Confirm **0 Ω beep** from Dabao socket `3V3` (36) → OLED socket Pin 2 (`VDD`) → S2 Exp Pin 3; confirm **0 Ω beep** from Dabao socket `GND` (13/38) → OLED Pin 1 (`VSS`) → OK `−` → DENY `−` → Piezo `−` → ALPS `C` → Red Toggle `−` → S2 Exp Pin 4.
4. **Signal netlist & bridge sweep:** Confirm **0 Ω beep** on all 11 locked signals (`PC0`→OLED 7, `PC1`→8, `PC2`→4, `PC3`→15, `PC12`→16, `PC7`→OK A, `PB1`→DENY A, `PB2`→Piezo `+`, `PC10`→ENC A, `PC9`→ENC B, `PC8`→KILL center) + S2 Exp (`PC11`→P1, `PB3`→P2), and confirm **OPEN** between every adjacent pair of pins on both Dabao headers and the OLED socket.
5. **Switch actuation check (unpowered):**
   - `PC7` (9) ↔ `GND`: **OPEN** at rest, **0 Ω beep** only while pressing `OK`.
   - `PB1` (29) ↔ `GND`: **OPEN** at rest, **0 Ω beep** only while pressing `DENY`.
   - `PC8` (7) ↔ `GND`: **OPEN** when red toggle is flipped to `KILL_SWITCH`, **0 Ω beep** when flipped to `ARMED`.

Only after all 5 checks pass: seat the OLED (align Pin 1 `VSS` carefully) and Dabao (USB-C on left edge, `VBUS` top-left matching empty Pin 40), plug USB-C in, and run `./scripts/flash_dabao.sh bench-all-smoke`.

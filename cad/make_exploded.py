#!/usr/bin/env python3
"""Generate Signet Hero v3's exploded enclosure diagram from signet_enclosure_v3_hero.scad.

Single source of truth: the parameters at the top of cad/signet_enclosure_v3_hero.scad.
Edit a coordinate or dimension there, re-run this script, and the interactive HTML page,
the static SVG sheet, every callout, dimension and layout check follow.

Outputs (next to this script):
  exploded.html  offline WebGL enclosure viewer - served by Mission Control at /exploded
  exploded.svg   static Hero v3 exploded + faceplate + section sheet for print/submission

Standard library only.
"""
import json
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCAD = HERE / "signet_enclosure_v3_hero.scad"

REQUIRED = [
    "CASE_W", "CASE_L", "WALL", "FLOOR", "LID_T",
    "M3_PILOT_D", "M3_CLEAR_D",
    "PERFBOARD_W", "PERFBOARD_L", "PERFBOARD_THICKNESS", "BOARD_HOLE_INSET",
    "PERFBOARD_X", "PERFBOARD_Y", "POST_H", "PERFBOARD_TO_PANEL",
    "HEADER_STACK_H", "DABAO_OFFSET_X", "DABAO_Y",
    "USB_PORT_W", "USB_PORT_H",
    "BUTTON_H", "OK_CX", "OK_CY", "BUTTON_PITCHES",
    "CAP_W", "CAP_CLEAR", "FLANGE_W", "FLANGE_H", "PROTRUSION",
    "ENCODER_CX", "ENCODER_CY", "ENCODER_THREAD_D", "ENCODER_CLEAR", "ENCODER_DEPTH",
    "TOGGLE_CX", "TOGGLE_CY", "TOGGLE_THREAD_D", "TOGGLE_CLEAR", "TOGGLE_DEPTH",
    "PIEZO_CX", "PIEZO_CY", "PIEZO_H",
    "OLED_CX", "OLED_CY", "OLED_W", "OLED_L", "OLED_T",
    "OLED_SEAT_H", "PAD_T", "EDGE_PLAY", "GLASS_DY", "GLASS_H",
    "OLED_WINDOW_W", "OLED_WINDOW_L", "DUPONT_H",
    "TILT", "SEAT", "BOARD_PILOT_D", "BOARD_PLUG_H",
    "B", "P", "H", "D", "DX", "UY", "UZ", "S", "O", "K", "KEY_H", "DENY_CX",
]

# Brand palette (docs/brand/README.md)
INK = "#221e22"
IVORY = "#f4f0ea"
STONE = "#eae4db"
PAPER = "#faf7ef"
MUTED = "#5f585a"
OXBLOOD = "#692933"
OXBLOOD_DARK = "#4b1c24"
OXBLOOD_LIGHT = "#833844"
CRIMSON = "#9c2434"
CHARCOAL_TOP = "#48424a"
CHARCOAL_LEFT = "#332e35"
CHARCOAL_FRONT = "#3d3840"
GREEN = "#167653"

# Official single-fill Signet lockup paths (docs/brand/cipher-lockup.svg, viewBox 0 0 402 116)
LOCKUP_PATHS = (
    '<path transform="translate(12.75 20.2) scale(.574)" d="M 103 8 C 94 23 82 27 66 24 '
    'C 49 21 39 25 39 33 C 40 44 57 46 75 54 C 92 61 102 73 100 88 C 97 110 69 122 44 113 '
    'C 32 109 22 112 12 119 C 21 103 32 99 47 101 C 66 104 80 99 80 90 C 79 80 62 75 44 68 '
    'C 24 60 15 49 18 35 C 21 13 49 4 72 12 C 83 16 93 15 103 8 Z"/>'
    '<path d="M100.17 83.41 L107.91 84.62 L107.91 87 L83.83 87 L83.83 84.62 L91.55 83.41 '
    'L91.55 30.31 L83.83 29.14 L83.83 26.77 L107.91 26.77 L107.91 29.14 L100.17 30.31 Z"/>'
    '<path d="M175.32 83.86 C171.84 85 168.23 85.95 164.48 86.73 C160.74 87.52 156.71 87.91 '
    '152.4 87.91 C142.64 87.91 135.04 85.27 129.59 80 C124.14 74.72 121.42 67.25 121.42 57.58 '
    'C121.42 47.04 124.06 39.15 129.34 33.92 C134.62 28.7 142.37 26.08 152.59 26.08 C159.89 26.08 '
    '166.94 26.98 173.75 28.78 L173.75 41.72 L170.73 41.72 L169.53 34.27 C167.45 32.8 164.97 31.67 '
    '162.07 30.88 C159.19 30.07 156.14 29.67 152.95 29.67 C145.28 29.67 139.67 31.96 136.12 36.53 '
    'C132.57 41.09 130.79 48.08 130.79 57.48 C130.79 66.32 132.62 73.02 136.28 77.59 C139.93 82.16 '
    '145.34 84.44 152.5 84.44 C155.02 84.44 157.65 84.14 160.4 83.55 C163.16 82.95 165.26 82.23 '
    '166.7 81.39 L166.7 64.27 L158.96 63.09 L158.96 60.67 L181.2 60.67 L181.2 63.09 L175.32 64.27 Z"/>'
    '<path d="M243.77 30.31 L235.67 29.14 L235.67 26.77 L256.2 26.77 L256.2 29.14 L248.48 30.31 '
    'L248.48 87 L244.12 87 L206.97 32.83 L206.97 83.41 L215.06 84.62 L215.06 87 L194.53 87 '
    'L194.53 84.62 L202.25 83.41 L202.25 30.31 L194.53 29.14 L194.53 26.77 L212.77 26.77 L243.77 71.36 Z"/>'
    '<path d="M267.77 84.62 L275.49 83.41 L275.49 30.31 L267.77 29.14 L267.77 26.77 L312.96 26.77 '
    'L312.96 41.17 L309.99 41.17 L308.55 31.44 C305.2 31.01 300.35 30.8 294.01 30.8 L284.16 30.8 '
    'L284.16 54.34 L300.43 54.34 L301.82 47.16 L304.7 47.16 L304.7 65.66 L301.82 65.66 L300.43 58.39 '
    'L284.16 58.39 L284.16 82.95 L296.02 82.95 C303.75 82.95 308.81 82.71 311.21 82.23 L313.77 71.09 '
    'L316.73 71.09 L315.88 87 L267.77 87 Z"/>'
    '<path d="M339.87 87 L339.87 84.62 L349.43 83.41 L349.43 30.62 L347.13 30.62 C339.56 30.62 '
    '334.38 30.92 331.6 31.52 L330.38 40.91 L327.37 40.91 L327.37 26.77 L380.38 26.77 L380.38 40.91 '
    'L377.32 40.91 L376.12 31.52 C375.22 31.31 373.26 31.12 370.23 30.97 C367.2 30.8 363.9 30.72 '
    '360.3 30.72 L358.1 30.72 L358.1 83.41 L367.66 84.62 L367.66 87 Z"/>'
)

CIPHER_PATH = (
    'M 103 8 C 94 23 82 27 66 24 C 49 21 39 25 39 33 C 40 44 57 46 75 54 '
    'C 92 61 102 73 100 88 C 97 110 69 122 44 113 C 32 109 22 112 12 119 '
    'C 21 103 32 99 47 101 C 66 104 80 99 80 90 C 79 80 62 75 44 68 '
    'C 24 60 15 49 18 35 C 21 13 49 4 72 12 C 83 16 93 15 103 8 Z'
)


def load_params(text):
    """Evaluate simple `NAME = expr;` assignments from signet_enclosure_v3_hero.scad."""
    env = {
        "max": max, "min": min,
        "cos": lambda d: math.cos(math.radians(d)),
        "sin": lambda d: math.sin(math.radians(d)),
        "tan": lambda d: math.tan(math.radians(d)),
    }
    body = re.sub(r"//[^\n]*", "", text)
    body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
    for stmt in re.split(r"[;{}\n]", body):
        m = re.match(r"^\s*([A-Z][A-Z0-9_]*)\s*=\s*(.+?)\s*$", stmt)
        if not m:
            continue
        name, expr = m.group(1), m.group(2).strip()
        if any(tok in expr for tok in ("[", "]", "{", "}", "translate",
                                       "rotate", "cube", "cylinder", "color", '"')):
            continue
        try:
            env[name] = eval(expr, {"__builtins__": {}}, dict(env))  # noqa: S307 - own repo file
        except Exception:
            continue
    missing = [k for k in REQUIRED if k not in env]
    if missing:
        sys.exit(f"make_exploded: missing Hero v3 SCAD variables: {', '.join(missing)}")
    # hardware() uses literal dimensions for the Dabao PCB.
    env["DABAO_L"] = 41.0
    env["DABAO_W"] = 21.0
    env["DABAO_PCB_T"] = 1.6
    env["TOTAL_H"] = env["H"] + env["LID_T"]
    env["OLED_HEADROOM"] = env["H"] - env["O"]
    env["DABAO_HEADROOM"] = env["H"] - (env["D"] + env["DABAO_PCB_T"])
    return env


def fmt(v):
    return f"{v:.2f}".rstrip("0").rstrip(".") if abs(v - round(v)) > 1e-6 else str(int(round(v)))


def f1(v):
    return f"{v:.1f}"


def checks(p):
    """Exact mechanical assertions mirrored from lines 78-82 of signet_enclosure_v3_hero.scad."""
    out = []
    out.append((
        p["OLED_HEADROOM"] >= max(14, p["DUPONT_H"]),
        f"OLED DuPont headroom: {fmt(p['OLED_HEADROOM'])} mm (≥ {fmt(p['DUPONT_H'])} mm target)"
    ))
    out.append((
        p["H"] - p["UZ"] >= p["USB_PORT_H"] / 2,
        f"USB-C notch clearance below lid: {fmt(p['H'] - p['UZ'])} mm (≥ {fmt(p['USB_PORT_H'] / 2)} mm)"
    ))
    oled_gap = (p["OLED_CY"] - p["OLED_L"] / 2 - p["EDGE_PLAY"] - 2) - (p["PERFBOARD_Y"] + p["PERFBOARD_L"])
    out.append((
        oled_gap > 0,
        f"Perfboard-to-OLED cradle clearance: {fmt(oled_gap)} mm (non-overlapping bays)"
    ))
    toggle_gap = (p["TOGGLE_CX"] - 7) - (p["PERFBOARD_X"] + p["PERFBOARD_W"])
    out.append((
        toggle_gap > 0 and p["H"] - p["TOGGLE_DEPTH"] > p["FLOOR"],
        f"STOP toggle bay clear of perfboard by {fmt(toggle_gap)} mm; {fmt(p['H'] - p['TOGGLE_DEPTH'] - p['FLOOR'])} mm above floor"
    ))
    out.append((
        p["PERFBOARD_TO_PANEL"] > p["ENCODER_DEPTH"],
        f"Encoder depth {fmt(p['ENCODER_DEPTH'])} mm fits under {fmt(p['PERFBOARD_TO_PANEL'])} mm panel gap"
    ))
    key_pitch = p["DENY_CX"] - p["OK_CX"]
    out.append((
        key_pitch > p["FLANGE_W"] > p["CAP_W"] + p["CAP_CLEAR"],
        f"Captive key pitch {fmt(key_pitch)} mm > {fmt(p['FLANGE_W'])} mm flange, {fmt(p['PROTRUSION'])} mm rise"
    ))
    out.append((
        p["DABAO_HEADROOM"] > 8,
        f"Dabao top clearance to lid underside: {fmt(p['DABAO_HEADROOM'])} mm"
    ))
    return out


# ---------------------------------------------------------------- geometry
# Hero 3/4 isometric projection (matching signet_v3_hero_preview.png panel 02):
#   +X (width, SELECT -> ALLOW -> DENY -> STOP) goes right-and-up
#   +Y (length, front controls -> SIGNET -> OLED) goes left-and-up
#   +Z (height) goes straight up
# Visible vertical walls: left wall (x = x_min, shows USB-C + flutes) & front wall (y = y_min).
C30 = math.cos(math.radians(30))
S30 = math.sin(math.radians(30))


def iso(x, y, z):
    return ((x - y) * C30, -(x + y) * S30 - z)


def pts_str(pts):
    return " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)


def rounded_rect_pts(x0, y0, w, l, r, steps=5):
    pts = []
    for cx, cy, a0 in (
        (x0 + r, y0 + r, 180),
        (x0 + w - r, y0 + r, 270),
        (x0 + w - r, y0 + l - r, 0),
        (x0 + r, y0 + l - r, 90),
    ):
        for i in range(steps + 1):
            a = math.radians(a0 + i * (90.0 / steps))
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def iso_box(x, y, w, l, z0, z1, top, left, front, op=1.0, sw=0.55, stroke=INK):
    g = []
    if z1 > z0:
        # Left face (x = x)
        g.append(
            f'<polygon points="{pts_str([iso(x, y, z0), iso(x, y + l, z0), iso(x, y + l, z1), iso(x, y, z1)])}" '
            f'fill="{left}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round" opacity="{op}"/>'
        )
        # Front face (y = y)
        g.append(
            f'<polygon points="{pts_str([iso(x, y, z0), iso(x + w, y, z0), iso(x + w, y, z1), iso(x, y, z1)])}" '
            f'fill="{front}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round" opacity="{op}"/>'
        )
    # Top face (z = z1)
    g.append(
        f'<polygon points="{pts_str([iso(x, y, z1), iso(x + w, y, z1), iso(x + w, y + l, z1), iso(x, y + l, z1)])}" '
        f'fill="{top}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round" opacity="{op}"/>'
    )
    return "\n".join(g)


def iso_slab(x0, y0, w, l, r, z0, z1, top, left, front, sw=0.75, op=1.0):
    """Rounded rectangular prism with crisp left (-X), front (-Y), and top (+Z) faces."""
    g = []
    if z1 > z0:
        # Left wall (x = x0, y from y0+r to y0+l-r) + front-left corner bevel
        g.append(
            f'<polygon points="{pts_str([iso(x0, y0 + r, z0), iso(x0, y0 + l - r, z0), iso(x0, y0 + l - r, z1), iso(x0, y0 + r, z1)])}" '
            f'fill="{left}" stroke="{INK}" stroke-width="{sw}" stroke-linejoin="round" opacity="{op}"/>'
        )
        # Front wall (y = y0, x from x0+r to x0+w-r)
        g.append(
            f'<polygon points="{pts_str([iso(x0 + r, y0, z0), iso(x0 + w - r, y0, z0), iso(x0 + w - r, y0, z1), iso(x0 + r, y0, z1)])}" '
            f'fill="{front}" stroke="{INK}" stroke-width="{sw}" stroke-linejoin="round" opacity="{op}"/>'
        )
        # Smooth corner skirt around front-left (x0+r, y0+r), front-right (x0+w-r, y0+r), rear-left (x0+r, y0+l-r)
        for cx, cy, a0, a1, col in (
            (x0 + r, y0 + r, 180, 270, front),
            (x0 + w - r, y0 + r, 270, 315, front),
            (x0 + r, y0 + l - r, 135, 180, left),
        ):
            arc_b = []
            arc_t = []
            for i in range(6):
                a = math.radians(a0 + (a1 - a0) * i / 5)
                px, py = cx + r * math.cos(a), cy + r * math.sin(a)
                arc_b.append(iso(px, py, z0))
                arc_t.append(iso(px, py, z1))
            g.append(
                f'<polygon points="{pts_str(arc_b + list(reversed(arc_t)))}" '
                f'fill="{col}" stroke="{INK}" stroke-width="{sw * 0.75:.2f}" stroke-linejoin="round" opacity="{op}"/>'
            )
    top_pts = [iso(px, py, z1) for px, py in rounded_rect_pts(x0, y0, w, l, r)]
    g.append(
        f'<polygon points="{pts_str(top_pts)}" fill="{top}" stroke="{INK}" stroke-width="{sw}" '
        f'stroke-linejoin="round" opacity="{op}"/>'
    )
    return "\n".join(g)


def iso_cyl(cx, cy, r, z0, z1, top, side, sw=0.55):
    top_pts = []
    bot_pts = []
    n = 28
    for i in range(n):
        a = 2 * math.pi * i / n
        px, py = cx + r * math.cos(a), cy + r * math.sin(a)
        top_pts.append(iso(px, py, z1))
        bot_pts.append(iso(px, py, z0))
    # Build clean visible silhouette for cylinder body
    g = []
    if z1 > z0:
        # Find leftmost and rightmost projected points
        xs = [pt[0] for pt in top_pts]
        i_min = xs.index(min(xs))
        i_max = xs.index(max(xs))
        # Walk bottom arc facing viewer (higher screen y)
        arc1, arc2 = [], []
        idx = i_min
        while True:
            arc1.append(bot_pts[idx])
            if idx == i_max:
                break
            idx = (idx + 1) % n
        idx = i_max
        while True:
            arc2.append(bot_pts[idx])
            if idx == i_min:
                break
            idx = (idx + 1) % n
        avg1 = sum(pt[1] for pt in arc1) / len(arc1)
        avg2 = sum(pt[1] for pt in arc2) / len(arc2)
        front_bot = arc1 if avg1 > avg2 else list(reversed(arc2))
        body = [top_pts[i_min]] + front_bot + [top_pts[i_max]]
        g.append(f'<polygon points="{pts_str(body)}" fill="{side}" stroke="{INK}" stroke-width="{sw}" stroke-linejoin="round"/>')
    g.append(f'<polygon points="{pts_str(top_pts)}" fill="{top}" stroke="{INK}" stroke-width="{sw}"/>')
    return "\n".join(g)


def callout(anchor, lx, ly, title, subtitle="", align="start"):
    ax, ay = anchor
    # Clean orthogonal elbow leader line
    elbow_x = lx - 6 if align == "start" else lx + 6
    text_x = lx + (3 if align == "start" else -3)
    out = [
        f'<polyline points="{f1(ax)},{f1(ay)} {f1(elbow_x)},{f1(ly)} {f1(lx)},{f1(ly)}" '
        f'fill="none" stroke="{INK}" stroke-width="0.7" opacity="0.88"/>',
        f'<circle cx="{f1(ax)}" cy="{f1(ay)}" r="1.6" fill="{OXBLOOD}" stroke="{PAPER}" stroke-width="0.6"/>',
        f'<text x="{f1(text_x)}" y="{f1(ly + 1.8)}" font-size="6.0" text-anchor="{align}" '
        f'fill="{INK}" font-weight="bold" style="paint-order:stroke" stroke="{IVORY}" stroke-width="2.0">{title}</text>',
    ]
    if subtitle:
        out.append(
            f'<text x="{f1(text_x)}" y="{f1(ly + 8.0)}" font-size="4.6" text-anchor="{align}" '
            f'fill="{MUTED}" style="paint-order:stroke" stroke="{IVORY}" stroke-width="1.6">{subtitle}</text>'
        )
    return "\n".join(out)


def layer_groups(p):
    """Return [(id, explode_shift_mm, svg_markup)] bottom-to-top for Hero v3."""
    W, L = p["CASE_W"], p["CASE_L"]
    H, LID_T = p["H"], p["LID_T"]
    B, P, D, O, K = p["B"], p["P"], p["D"], p["O"], p["K"]
    groups = []

    # 1. OXBLOOD 20° DESK STAND (rendered beneath base, drops down on explode)
    g = []
    # Base cross-ties
    g.append(iso_box(6, 3, W - 12, 6, -14, -11.6, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.5))
    g.append(iso_box(6, 124, W - 12, 6, -14, -11.6, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.5))
    # Left & right side runners + front stops + rear cradle cheeks
    for sx in (5, W - 11):
        g.append(iso_box(sx, -6, 6, 143, -14, -11.6, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.5))
        # Twin front stops
        g.append(iso_box(sx, -6, 14 if sx == 5 else 6, 6, -11.6, -2.5, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.55))
        # Inclined rear support risers (symbolic 20° cradle)
        g.append(iso_box(sx, 20, 4, 20, -11.6, -5, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.45))
        g.append(iso_box(sx, 68, 4, 20, -11.6, -1, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.45))
        g.append(iso_box(sx, 114, 4, 24, -11.6, 4, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.45))
    # Left tapered cheek with recessed S cipher motif
    g.append(iso_box(-6, 110, 6, 24, -14, 14, OXBLOOD_LIGHT, OXBLOOD_DARK, OXBLOOD, sw=0.6))
    # Subtle ivory cipher engraving on outer left cheek
    cheek_c = iso(-6, 122, 0)
    g.append(
        f'<g transform="translate({f1(cheek_c[0] - 4)},{f1(cheek_c[1] - 7)}) scale(0.085)" opacity="0.82">'
        f'<path d="{CIPHER_PATH}" fill="{IVORY}"/></g>'
    )
    g.append(callout(iso(10, -4, -7), 96, -8, "DESK STAND (20°)", "Oxblood PLA · cipher cheeks", "start"))
    groups.append(("stand", -48.0, "\n".join(g)))

    # 2. FLUTED CHARCOAL BASE SHELL (130 x 154 x 34.6 mm)
    g = []
    g.append(iso_slab(0, 0, W, L, 5, 0, H, CHARCOAL_TOP, CHARCOAL_LEFT, CHARCOAL_FRONT, sw=0.8))
    # Recessed interior cavity floor
    g.append(iso_slab(p["WALL"], p["WALL"], W - 2 * p["WALL"], L - 2 * p["WALL"], 2.8,
                      p["FLOOR"], p["FLOOR"], "#2b272d", "#242026", "#272329", sw=0.55))
    # External side flutes on left wall (x=0, y=84..116 step 4)
    for fy in range(84, 117, 4):
        p0 = iso(0, fy, 1.5)
        p1 = iso(0, fy, H - 1.5)
        g.append(f'<line x1="{f1(p0[0])}" y1="{f1(p0[1])}" x2="{f1(p1[0])}" y2="{f1(p1[1])}" '
                 f'stroke="#1c191e" stroke-width="0.85" opacity="0.85"/>')
    # Left wall USB-C port notch (centred at UY, UZ)
    uy, uz = p["UY"], p["UZ"]
    uw, uh = p["USB_PORT_W"], p["USB_PORT_H"]
    notch = [
        iso(0, uy - uw / 2, uz - uh / 2),
        iso(0, uy + uw / 2, uz - uh / 2),
        iso(0, uy + uw / 2, H),
        iso(0, uy - uw / 2, H),
    ]
    g.append(f'<polygon points="{pts_str(notch)}" fill="{IVORY}" stroke="{INK}" stroke-width="0.65"/>')
    # 4 corner M3 bosses
    for sx in (7, W - 7):
        for sy in (7, L - 7):
            g.append(iso_cyl(sx, sy, 5.0, p["FLOOR"], H, "#554e57", "#3d3840", sw=0.45))
            g.append(iso_cyl(sx, sy, p["M3_PILOT_D"] / 2, H, H, "#1c191e", "#1c191e", sw=0.35))
    # 4-corner OLED cradle lands
    for ix in (-1, 1):
        for iy in (-1, 1):
            cx = p["OLED_CX"] + ix * (p["OLED_W"] / 2 - 2)
            cy = p["OLED_CY"] + iy * (p["OLED_L"] / 2 - 3)
            g.append(iso_box(cx - 2.5, cy - 3.5, 5, 7, p["FLOOR"], p["S"], "#635b66", "#3d3840", "#4a444d", sw=0.4))
    g.append(callout(iso(0, uy, uz), -114, -44, "FLUTED BASE SHELL", f"{fmt(W)}×{fmt(L)}×{fmt(H)} mm · USB-C", "end"))
    groups.append(("base", -20.0, "\n".join(g)))

    # 3. INTERNAL ELECTRONICS STACK (Perfboard + Dabao + 2.42" OLED + Switches + Piezo)
    g = []
    # Perfboard (90 x 70 x 1.2 mm)
    px, py = p["PERFBOARD_X"], p["PERFBOARD_Y"]
    pw, pl = p["PERFBOARD_W"], p["PERFBOARD_L"]
    g.append(iso_box(px, py, pw, pl, B, P, "#24704f", "#184f37", "#1e5f43", sw=0.6))
    # Subtle perfboard copper-pad grid lines
    for gx_i in range(8, int(pw) - 4, 9):
        a0, a1 = iso(px + gx_i, py + 4, P), iso(px + gx_i, py + pl - 4, P)
        g.append(f'<line x1="{f1(a0[0])}" y1="{f1(a0[1])}" x2="{f1(a1[0])}" y2="{f1(a1[1])}" stroke="#123d2a" stroke-width="0.3" opacity="0.5"/>')
    # Female header rows + CrossBar Dabao PCB (41 x 21 x 1.6 mm) + USB-C shell
    dx, dy = p["DX"], p["DABAO_Y"]
    g.append(iso_box(dx, dy + 1, 40.6, 2.5, P, D, "#24345a", "#17223d", "#1e2c4d", sw=0.4))
    g.append(iso_box(dx, dy + 17.5, 40.6, 2.5, P, D, "#24345a", "#17223d", "#1e2c4d", sw=0.4))
    g.append(iso_box(dx, dy, p["DABAO_L"], p["DABAO_W"], D, D + p["DABAO_PCB_T"], "#2d68c4", "#1b4384", "#2354a3", sw=0.6))
    # Baochip-1x QFN package on Dabao
    g.append(iso_box(dx + 16, dy + 6, 9, 9, D + p["DABAO_PCB_T"], D + p["DABAO_PCB_T"] + 1.0, "#242228", "#151418", "#1c1b20", sw=0.45))
    # Silver USB-C receptacle facing -X
    g.append(iso_box(dx - 1.5, uy - 4.4, 6.5, 8.8, D + 1.6, D + 4.8, "#d5d8dc", "#9aa0a6", "#b8bec4", sw=0.5))
    # 2.42" OLED module (70 x 50 mm PCB + glass + warm amber active area)
    ox, oy = p["OLED_CX"] - p["OLED_W"] / 2, p["OLED_CY"] - p["OLED_L"] / 2
    g.append(iso_box(ox, oy, p["OLED_W"], p["OLED_L"], O - p["OLED_T"], O, "#1b6b6e", "#114749", "#16595c", sw=0.55))
    gx, gy = p["OLED_CX"] - 31, p["OLED_CY"] + p["GLASS_DY"] - 20
    g.append(iso_box(gx, gy, 62, 40, O, O + p["GLASS_H"], "#1f2a38", "#121821", "#18212d", sw=0.55))
    ax, ay = p["OLED_CX"] - 27.5, p["OLED_CY"] + p["GLASS_DY"] - 13.75
    g.append(iso_box(ax, ay, 55, 27.5, O + p["GLASS_H"], O + p["GLASS_H"] + 0.3, "#ffbe57", "#d99834", "#ebb046", sw=0.4))
    # Piezo buzzer
    g.append(iso_cyl(p["PIEZO_CX"], p["PIEZO_CY"], 6, P, P + p["PIEZO_H"], "#363744", "#23242e", sw=0.5))
    # Tactile switch bodies under ALLOW / DENY
    for kx in (p["OK_CX"], p["DENY_CX"]):
        g.append(iso_box(kx - 6, p["OK_CY"] - 6, 12, 12, P, P + p["BUTTON_H"] - 1.5, "#6b6e75", "#47494f", "#585b61", sw=0.45))
        g.append(iso_cyl(kx, p["OK_CY"], 2.8, P + p["BUTTON_H"] - 1.5, K, "#d8b44c", "#a88628", sw=0.35))
    g.append(callout(iso(dx + 20, dy + 10, D + 2), -114, -96, "DABAO + PERFBOARD", f"Baochip-1x · {fmt(pw)}×{fmt(pl)} carrier", "end"))
    g.append(callout(iso(p["OLED_CX"] + 25, p["OLED_CY"], O + 3), 96, -118, "2.42\" OLED (SSD1309)", f"{fmt(p['OLED_HEADROOM'])} mm wire headroom", "start"))
    groups.append(("electronics", 16.0, "\n".join(g)))

    # 4. CAPTIVE PLUNGERS & PANEL CONTROLS
    g = []
    # Encoder body + dark knurled knob
    g.append(iso_box(p["ENCODER_CX"] - 7.5, p["ENCODER_CY"] - 7.5, 15, 15, H - p["ENCODER_DEPTH"], H, "#4c3b73", "#32264d", "#3f3160", sw=0.45))
    g.append(iso_cyl(p["ENCODER_CX"], p["ENCODER_CY"], 7.5, H + LID_T, H + LID_T + 13, "#2f343f", "#1e222b", sw=0.6))
    # ALLOW (emerald) & DENY (coral/crimson) captive plungers (flange + cap)
    for kx, top_c, left_c, front_c in (
        (p["OK_CX"], "#19b885", "#0f7a57", "#14996e"),
        (p["DENY_CX"], "#e06d4a", "#a3472b", "#c25a3a"),
    ):
        g.append(iso_box(kx - p["FLANGE_W"] / 2, p["OK_CY"] - p["FLANGE_W"] / 2,
                         p["FLANGE_W"], p["FLANGE_W"], K, K + p["FLANGE_H"], top_c, left_c, front_c, sw=0.45))
        g.append(iso_box(kx - p["CAP_W"] / 2, p["OK_CY"] - p["CAP_W"] / 2,
                         p["CAP_W"], p["CAP_W"], K + p["FLANGE_H"], K + p["KEY_H"], top_c, left_c, front_c, sw=0.55))
    # STOP toggle body + crimson bat
    g.append(iso_box(p["TOGGLE_CX"] - 6.5, p["TOGGLE_CY"] - 6, 13, 12, H - p["TOGGLE_DEPTH"], H, "#33548c", "#213860", "#2a4676", sw=0.45))
    g.append(iso_cyl(p["TOGGLE_CX"], p["TOGGLE_CY"], 4.4, H + LID_T, H + LID_T + 15, "#c92b3f", "#8a1a28", sw=0.6))
    g.append(callout(iso(p["TOGGLE_CX"] + 4, p["TOGGLE_CY"], H + 10), 96, -64, "CAPTIVE CONTROLS", "SELECT · ALLOW/DENY · STOP", "start"))
    groups.append(("controls", 44.0, "\n".join(g)))

    # 5. BRANDED IVORY FACEPLATE LID (130 x 154 x 2.4 mm)
    g = []
    z_lid = H + LID_T
    g.append(iso_slab(0, 0, W, L, 5, H, z_lid, IVORY, "#d8d0c4", "#e3dcd2", sw=0.85, op=0.97))
    # Project exact 2D faceplate graphics onto top surface (z = z_lid) via affine matrix:
    #   sx = C30*u - C30*v
    #   sy = -S30*u - S30*v - z_lid
    face_items = []
    # OLED bezel & clear aperture (59 x 33 mm)
    ow, ol = p["OLED_WINDOW_W"], p["OLED_WINDOW_L"]
    ocx, ocy = p["OLED_CX"], p["OLED_CY"] + p["GLASS_DY"]
    face_items.append(
        f'<rect x="{f1(ocx - ow / 2 - 2.5)}" y="{f1(ocy - ol / 2 - 2.5)}" width="{f1(ow + 5)}" height="{f1(ol + 5)}" '
        f'rx="2.2" fill="#e2dbd0" stroke="{INK}" stroke-width="0.65"/>'
    )
    face_items.append(
        f'<rect x="{f1(ocx - ow / 2)}" y="{f1(ocy - ol / 2)}" width="{f1(ow)}" height="{f1(ol)}" '
        f'rx="1.0" fill="#222a33" stroke="{INK}" stroke-width="0.7" opacity="0.22"/>'
    )
    # Piezo sound grille slots
    for i in range(-2, 3):
        sl = 9 - 2 * abs(i)
        face_items.append(
            f'<rect x="{f1(p["PIEZO_CX"] + 2.4 * i - 0.6)}" y="{f1(p["PIEZO_CY"] - sl / 2)}" '
            f'width="1.2" height="{f1(sl)}" rx="0.5" fill="{INK}" opacity="0.65"/>'
        )
    # Official Signet lockup wordmark in oxblood (exact SCAD position: x=70, y=69, scale=0.169)
    face_items.append(
        f'<g transform="translate(70,69) scale(0.169,-0.169) translate(-201,-58)" fill="{OXBLOOD}">'
        f'{LOCKUP_PATHS}</g>'
    )
    # Encoder radial tick marks around (ENCODER_CX, ENCODER_CY)
    for i in range(-10, 11):
        ang = i * 14
        tl = 3.2 if i % 5 == 0 else 1.75
        face_items.append(
            f'<rect x="-0.45" y="9" width="0.9" height="{tl}" fill="{OXBLOOD}" '
            f'transform="translate({f1(p["ENCODER_CX"])},{f1(p["ENCODER_CY"])}) rotate({ang})"/>'
        )
    face_items.append(
        f'<circle cx="{f1(p["ENCODER_CX"])}" cy="{f1(p["ENCODER_CY"])}" r="{f1((p["ENCODER_THREAD_D"] + p["ENCODER_CLEAR"]) / 2)}" '
        f'fill="{CHARCOAL_LEFT}" stroke="{INK}" stroke-width="0.6"/>'
    )
    # ALLOW & DENY square apertures
    cw = p["CAP_W"] + p["CAP_CLEAR"]
    for kx in (p["OK_CX"], p["DENY_CX"]):
        face_items.append(
            f'<rect x="{f1(kx - cw / 2)}" y="{f1(p["OK_CY"] - cw / 2)}" width="{f1(cw)}" height="{f1(cw)}" '
            f'rx="0.9" fill="{CHARCOAL_LEFT}" stroke="{INK}" stroke-width="0.6" opacity="0.88"/>'
        )
    # STOP oxblood safety frame & toggle hole
    face_items.append(
        f'<rect x="{f1(p["TOGGLE_CX"] - 11)}" y="{f1(25 - 15.5)}" width="22" height="31" rx="5" '
        f'fill="none" stroke="{OXBLOOD}" stroke-width="1.1"/>'
    )
    face_items.append(
        f'<circle cx="{f1(p["TOGGLE_CX"])}" cy="{f1(p["TOGGLE_CY"])}" r="{f1((p["TOGGLE_THREAD_D"] + p["TOGGLE_CLEAR"]) / 2)}" '
        f'fill="{CHARCOAL_LEFT}" stroke="{INK}" stroke-width="0.6"/>'
    )
    # Engraved control legends (flipped Y inside faceplate coord space so text reads upright)
    for lbl, lx, ly in (
        ("SELECT", p["ENCODER_CX"], 15),
        ("ALLOW", p["OK_CX"] - 1, 15),
        ("DENY", p["DENY_CX"] + 1, 15),
        ("STOP", p["TOGGLE_CX"], 15),
    ):
        face_items.append(
            f'<text x="{f1(lx)}" y="{f1(-ly)}" transform="scale(1,-1)" font-size="4.3" font-weight="bold" '
            f'text-anchor="middle" dominant-baseline="central" fill="{OXBLOOD}" letter-spacing="0.35">{lbl}</text>'
        )
    # 4 corner M3 counterbore screw heads
    for sx in (7, W - 7):
        for sy in (7, L - 7):
            face_items.append(
                f'<circle cx="{f1(sx)}" cy="{f1(sy)}" r="2.7" fill="#c9c2b8" stroke="{INK}" stroke-width="0.5"/>'
            )
    g.append(
        f'<g transform="matrix({C30:.4f},{-S30:.4f},{-C30:.4f},{-S30:.4f},0,{f1(-z_lid)})">'
        + "\n".join(face_items)
        + "</g>"
    )
    g.append(callout(iso(20, L - 18, z_lid), -114, -148, "IVORY FACEPLATE LID", f"{fmt(LID_T)} mm · oxblood lockup", "end"))
    groups.append(("lid", 74.0, "\n".join(g)))

    return groups


def iso_bounds(p, explode_frac=1.0):
    W, L, H = p["CASE_W"], p["CASE_L"], p["TOTAL_H"]
    xs, ys = [], []
    for x in (-12, W + 8):
        for y in (-8, L + 6):
            for z in (-16, H + 18):
                sx, sy = iso(x, y, z)
                xs.append(sx)
                ys.append(sy)
    return (
        min(xs) - 88,
        min(ys) - 82 * explode_frac - 16,
        max(xs) + 102,
        max(ys) + 52 * explode_frac + 14,
    )


def plan_svg(p):
    """2D top faceplate view (Hero v3, 130 x 154 mm, true branding & dimensions)."""
    W, L = p["CASE_W"], p["CASE_L"]
    ox, oy = 18.0, 14.0

    def tx(x):
        return ox + x

    def ty(y):
        return oy + (L - y)

    g = []
    # Outer lid outline
    g.append(f'<rect x="{f1(ox)}" y="{f1(oy)}" width="{f1(W)}" height="{f1(L)}" rx="5" fill="{IVORY}" stroke="{INK}" stroke-width="1.1"/>')
    # Dashed internal bay outlines (perfboard + Dabao + OLED PCB)
    g.append(
        f'<rect x="{f1(tx(p["PERFBOARD_X"]))}" y="{f1(ty(p["PERFBOARD_Y"] + p["PERFBOARD_L"]))}" '
        f'width="{f1(p["PERFBOARD_W"])}" height="{f1(p["PERFBOARD_L"])}" fill="none" stroke="{GREEN}" '
        f'stroke-width="0.6" stroke-dasharray="2.5 1.8" opacity="0.7"/>'
    )
    g.append(
        f'<rect x="{f1(tx(p["DX"]))}" y="{f1(ty(p["DABAO_Y"] + p["DABAO_W"]))}" '
        f'width="{f1(p["DABAO_L"])}" height="{f1(p["DABAO_W"])}" fill="none" stroke="#2d68c4" '
        f'stroke-width="0.65" stroke-dasharray="2 1.5" opacity="0.8"/>'
    )
    # USB-C port indicator on left wall
    g.append(
        f'<rect x="{f1(ox - 2.5)}" y="{f1(ty(p["UY"] + p["USB_PORT_W"] / 2))}" '
        f'width="3.5" height="{f1(p["USB_PORT_W"])}" fill="#2d68c4" stroke="{INK}" stroke-width="0.5"/>'
    )
    g.append(
        f'<text x="{f1(ox - 4.5)}" y="{f1(ty(p["UY"]) + 1.5)}" font-size="4.0" font-weight="bold" '
        f'text-anchor="end" fill="#2d68c4">USB-C</text>'
    )
    # OLED bezel + clear aperture
    ow, ol = p["OLED_WINDOW_W"], p["OLED_WINDOW_L"]
    ocx, ocy = p["OLED_CX"], p["OLED_CY"] + p["GLASS_DY"]
    g.append(
        f'<rect x="{f1(tx(ocx - ow / 2 - 2.5))}" y="{f1(ty(ocy + ol / 2 + 2.5))}" '
        f'width="{f1(ow + 5)}" height="{f1(ol + 5)}" rx="2" fill="#e2dbd0" stroke="{INK}" stroke-width="0.65"/>'
    )
    g.append(
        f'<rect x="{f1(tx(ocx - ow / 2))}" y="{f1(ty(ocy + ol / 2))}" '
        f'width="{f1(ow)}" height="{f1(ol)}" rx="1" fill="#202830" stroke="{INK}" stroke-width="0.8"/>'
    )
    g.append(
        f'<text x="{f1(tx(ocx))}" y="{f1(ty(ocy) + 1.6)}" font-size="4.4" font-weight="bold" '
        f'text-anchor="middle" fill="#ffbe57">OLED {fmt(ow)}×{fmt(ol)} mm</text>'
    )
    # Piezo slots
    for i in range(-2, 3):
        sl = 9 - 2 * abs(i)
        g.append(
            f'<rect x="{f1(tx(p["PIEZO_CX"] + 2.4 * i - 0.6))}" y="{f1(ty(p["PIEZO_CY"] + sl / 2))}" '
            f'width="1.2" height="{f1(sl)}" rx="0.5" fill="{INK}" opacity="0.65"/>'
        )
    # Official Signet lockup in oxblood
    g.append(
        f'<g transform="translate({f1(tx(70))},{f1(ty(69))}) scale(0.169) translate(-201,-58)" fill="{OXBLOOD}">'
        f'{LOCKUP_PATHS}</g>'
    )
    # Encoder radial ticks + hole
    ecx, ecy = tx(p["ENCODER_CX"]), ty(p["ENCODER_CY"])
    for i in range(-10, 11):
        ang = i * 14
        tl = 3.2 if i % 5 == 0 else 1.75
        g.append(
            f'<rect x="-0.45" y="-{f1(9 + tl)}" width="0.9" height="{tl}" fill="{OXBLOOD}" '
            f'transform="translate({f1(ecx)},{f1(ecy)}) rotate({ang})"/>'
        )
    g.append(f'<circle cx="{f1(ecx)}" cy="{f1(ecy)}" r="{f1((p["ENCODER_THREAD_D"] + p["ENCODER_CLEAR"]) / 2)}" fill="{CHARCOAL_LEFT}" stroke="{INK}" stroke-width="0.7"/>')
    # ALLOW & DENY keys
    cw = p["CAP_W"] + p["CAP_CLEAR"]
    for kx, fill_c in ((p["OK_CX"], "#19b885"), (p["DENY_CX"], "#e06d4a")):
        g.append(
            f'<rect x="{f1(tx(kx - cw / 2))}" y="{f1(ty(p["OK_CY"] + cw / 2))}" '
            f'width="{f1(cw)}" height="{f1(cw)}" rx="1" fill="{fill_c}" stroke="{INK}" stroke-width="0.7"/>'
        )
    # STOP safety frame + toggle
    g.append(
        f'<rect x="{f1(tx(p["TOGGLE_CX"] - 11))}" y="{f1(ty(25 + 15.5))}" width="22" height="31" rx="5" '
        f'fill="none" stroke="{OXBLOOD}" stroke-width="1.1"/>'
    )
    g.append(f'<circle cx="{f1(tx(p["TOGGLE_CX"]))}" cy="{f1(ty(p["TOGGLE_CY"]))}" r="{f1((p["TOGGLE_THREAD_D"] + p["TOGGLE_CLEAR"]) / 2)}" fill="{CRIMSON}" stroke="{INK}" stroke-width="0.7"/>')
    # Engraved legends
    for lbl, lx, ly in (
        ("SELECT", p["ENCODER_CX"], 15),
        ("ALLOW", p["OK_CX"] - 1, 15),
        ("DENY", p["DENY_CX"] + 1, 15),
        ("STOP", p["TOGGLE_CX"], 15),
    ):
        g.append(
            f'<text x="{f1(tx(lx))}" y="{f1(ty(ly) + 1.4)}" font-size="4.2" font-weight="bold" '
            f'text-anchor="middle" fill="{OXBLOOD}" letter-spacing="0.3">{lbl}</text>'
        )
    # 4 corner M3 holes
    for sx in (7, W - 7):
        for sy in (7, L - 7):
            g.append(f'<circle cx="{f1(tx(sx))}" cy="{f1(ty(sy))}" r="{f1(p["M3_CLEAR_D"] / 2)}" fill="{PAPER}" stroke="{INK}" stroke-width="0.6"/>')
    # Dimension lines
    g.append(f'<line x1="{f1(ox)}" y1="{f1(oy - 6)}" x2="{f1(ox + W)}" y2="{f1(oy - 6)}" stroke="{INK}" stroke-width="0.55"/>')
    g.append(f'<text x="{f1(ox + W / 2)}" y="{f1(oy - 8)}" font-size="4.6" font-weight="bold" text-anchor="middle" fill="{INK}">FACEPLATE WIDTH {fmt(W)} mm</text>')
    g.append(f'<line x1="{f1(ox + W + 6)}" y1="{f1(oy)}" x2="{f1(ox + W + 6)}" y2="{f1(oy + L)}" stroke="{INK}" stroke-width="0.55"/>')
    g.append(
        f'<text x="{f1(ox + W + 10)}" y="{f1(oy + L / 2)}" font-size="4.6" font-weight="bold" text-anchor="middle" '
        f'fill="{INK}" transform="rotate(90 {f1(ox + W + 10)} {f1(oy + L / 2)})">LENGTH {fmt(L)} mm</text>'
    )
    # Legend strip at bottom
    g.append(
        f'<text x="{f1(ox)}" y="{f1(oy + L + 9)}" font-size="3.8" fill="{MUTED}">'
        f'Dashed: emerald = perfboard ({fmt(p["PERFBOARD_W"])}×{fmt(p["PERFBOARD_L"])}) · blue = Dabao ({fmt(p["DABAO_L"])}×{fmt(p["DABAO_W"])})</text>'
    )
    return "\n".join(g)


def section_svg(p):
    """Side cross-section (Y horizontal 0..154, Z vertical 0..37) showing internal clearance stack."""
    L, H, LID_T = p["CASE_L"], p["H"], p["LID_T"]
    ox, base_y = 20.0, 62.0

    def sy(z):
        return base_y - z

    g = []
    # Title
    g.append(f'<text x="{f1(ox)}" y="9" font-size="5.0" font-weight="bold" fill="{INK}">INTERNAL CLEARANCE SECTION (SIDE ELEVATION · mm)</text>')
    # Outer charcoal base shell cross-section
    g.append(f'<rect x="{f1(ox)}" y="{f1(sy(H))}" width="{f1(L)}" height="{f1(H)}" fill="{CHARCOAL_FRONT}" stroke="{INK}" stroke-width="0.9"/>')
    # Interior cavity
    g.append(f'<rect x="{f1(ox + p["WALL"])}" y="{f1(sy(H))}" width="{f1(L - 2 * p["WALL"])}" height="{f1(H - p["FLOOR"])}" fill="{PAPER}" stroke="{INK}" stroke-width="0.55"/>')
    # Ivory lid
    g.append(f'<rect x="{f1(ox)}" y="{f1(sy(H + LID_T))}" width="{f1(L)}" height="{f1(LID_T)}" fill="{IVORY}" stroke="{INK}" stroke-width="0.9"/>')
    # Perfboard on 7 mm posts (Y = 17..87)
    g.append(f'<rect x="{f1(ox + p["PERFBOARD_Y"] + 2)}" y="{f1(sy(p["B"]))}" width="5" height="{f1(p["POST_H"])}" fill="#6e6770" stroke="{INK}" stroke-width="0.4"/>')
    g.append(f'<rect x="{f1(ox + p["PERFBOARD_Y"] + p["PERFBOARD_L"] - 7)}" y="{f1(sy(p["B"]))}" width="5" height="{f1(p["POST_H"])}" fill="#6e6770" stroke="{INK}" stroke-width="0.4"/>')
    g.append(f'<rect x="{f1(ox + p["PERFBOARD_Y"])}" y="{f1(sy(p["P"]))}" width="{f1(p["PERFBOARD_L"])}" height="{f1(p["PERFBOARD_THICKNESS"])}" fill="#24704f" stroke="{INK}" stroke-width="0.5"/>')
    # Tactile switch + ALLOW plunger rising 2.5 mm above lid
    g.append(f'<rect x="{f1(ox + p["OK_CY"] - 6)}" y="{f1(sy(p["K"]))}" width="12" height="{f1(p["BUTTON_H"])}" fill="#6b6e75" stroke="{INK}" stroke-width="0.4"/>')
    g.append(f'<rect x="{f1(ox + p["OK_CY"] - p["FLANGE_W"] / 2)}" y="{f1(sy(p["K"] + p["FLANGE_H"]))}" width="{f1(p["FLANGE_W"])}" height="{f1(p["FLANGE_H"])}" fill="#19b885" stroke="{INK}" stroke-width="0.45"/>')
    g.append(f'<rect x="{f1(ox + p["OK_CY"] - p["CAP_W"] / 2)}" y="{f1(sy(p["K"] + p["KEY_H"]))}" width="{f1(p["CAP_W"])}" height="{f1(p["KEY_H"] - p["FLANGE_H"])}" fill="#19b885" stroke="{INK}" stroke-width="0.5"/>')
    # Headers + Dabao (Y = 44.04..65.04)
    g.append(f'<rect x="{f1(ox + p["DABAO_Y"])}" y="{f1(sy(p["D"]))}" width="{f1(p["DABAO_W"])}" height="{f1(p["HEADER_STACK_H"])}" fill="#24345a" stroke="{INK}" stroke-width="0.45"/>')
    g.append(f'<rect x="{f1(ox + p["DABAO_Y"])}" y="{f1(sy(p["D"] + p["DABAO_PCB_T"]))}" width="{f1(p["DABAO_W"])}" height="{f1(p["DABAO_PCB_T"])}" fill="#2d68c4" stroke="{INK}" stroke-width="0.5"/>')
    # OLED cradle + OLED PCB + glass (Y = 92..142)
    oy0 = p["OLED_CY"] - p["OLED_L"] / 2
    g.append(f'<rect x="{f1(ox + oy0)}" y="{f1(sy(p["S"]))}" width="7" height="{f1(p["OLED_SEAT_H"])}" fill="#6e6770" stroke="{INK}" stroke-width="0.4"/>')
    g.append(f'<rect x="{f1(ox + oy0 + p["OLED_L"] - 7)}" y="{f1(sy(p["S"]))}" width="7" height="{f1(p["OLED_SEAT_H"])}" fill="#6e6770" stroke="{INK}" stroke-width="0.4"/>')
    g.append(f'<rect x="{f1(ox + oy0)}" y="{f1(sy(p["O"]))}" width="{f1(p["OLED_L"])}" height="{f1(p["OLED_T"])}" fill="#1b6b6e" stroke="{INK}" stroke-width="0.5"/>')
    g.append(f'<rect x="{f1(ox + p["OLED_CY"] + p["GLASS_DY"] - 20)}" y="{f1(sy(p["O"] + p["GLASS_H"]))}" width="40" height="{f1(p["GLASS_H"])}" fill="#202830" stroke="{INK}" stroke-width="0.5"/>')
    # Headroom dimension callouts
    hx = ox + p["OLED_CY"] + 16
    g.append(f'<line x1="{f1(hx)}" y1="{f1(sy(p["O"]))}" x2="{f1(hx)}" y2="{f1(sy(H))}" stroke="{OXBLOOD}" stroke-width="0.65"/>')
    g.append(f'<text x="{f1(ox + L + 4)}" y="{f1(sy((p["O"] + H) / 2) + 1.5)}" font-size="4.1" font-weight="bold" fill="{OXBLOOD}">{fmt(p["OLED_HEADROOM"])} mm OLED headroom</text>')
    g.append(f'<text x="{f1(ox + L + 4)}" y="{f1(sy(H + LID_T) + 2)}" font-size="4.1" fill="{INK}">{fmt(p["TOTAL_H"])} mm total shell</text>')
    g.append(f'<text x="{f1(ox + L + 4)}" y="{f1(sy(p["P"]) + 2)}" font-size="4.0" fill="{GREEN}">Perfboard @ Z={fmt(p["P"])}</text>')
    g.append(f'<text x="{f1(ox + p["OK_CY"])}" y="{f1(sy(p["K"] + p["KEY_H"]) - 2.5)}" font-size="3.9" font-weight="bold" text-anchor="middle" fill="#167653">+{fmt(p["PROTRUSION"])} mm rise</text>')
    g.append(f'<text x="{f1(ox + p["DABAO_Y"] + p["DABAO_W"] / 2)}" y="{f1(sy(p["D"] + p["DABAO_PCB_T"]) - 2.5)}" font-size="3.8" font-weight="bold" text-anchor="middle" fill="#2d68c4">Dabao ({fmt(p["DABAO_HEADROOM"])} mm clear)</text>')
    g.append(f'<text x="{f1(ox)}" y="{f1(base_y + 8)}" font-size="3.9" fill="{MUTED}">Front (Y=0) → Controls (Y={fmt(p["OK_CY"])}) → Dabao (Y={fmt(p["DABAO_Y"])}) → OLED (Y={fmt(p["OLED_CY"])}) → Rear (Y={fmt(L)}) · sits on 20° oxblood desk stand</text>')
    return "\n".join(g)


def components_table(p):
    rows = [
        ("Hero v3 shell", f"{fmt(p['CASE_W'])} × {fmt(p['CASE_L'])} × {fmt(p['TOTAL_H'])} mm · fluted charcoal base + {fmt(p['LID_T'])} mm ivory lid"),
        ("Desk stand", f"{fmt(p['TILT'])}° presentation angle · twin front stops · recessed S-cipher cheeks (oxblood)"),
        ("Branding", "Engraved Signet cipher-lockup wordmark, radial SELECT ticks, STOP frame (0.6 mm depth)"),
        ("OLED 2.42\" SSD1309", f"{fmt(p['OLED_WINDOW_W'])} × {fmt(p['OLED_WINDOW_L'])} mm clear aperture · {fmt(p['OLED_HEADROOM'])} mm DuPont headroom"),
        ("CrossBar Dabao", f"{fmt(p['DABAO_L'])} × {fmt(p['DABAO_W'])} mm on {fmt(p['HEADER_STACK_H'])} mm headers · open {fmt(p['USB_PORT_W'])} × {fmt(p['USB_PORT_H'])} mm USB-C notch"),
        ("Perfboard carrier", f"{fmt(p['PERFBOARD_W'])} × {fmt(p['PERFBOARD_L'])} × {fmt(p['PERFBOARD_THICKNESS'])} mm on {fmt(p['POST_H'])} mm standoffs"),
        ("SELECT encoder", f"({fmt(p['ENCODER_CX'])}, {fmt(p['ENCODER_CY'])}) · Ø{fmt(p['ENCODER_THREAD_D'] + p['ENCODER_CLEAR'])} mm bore · {fmt(p['ENCODER_DEPTH'])} mm body"),
        ("ALLOW / DENY keys", f"Captive {fmt(p['CAP_W'])} × {fmt(p['CAP_W'])} mm plungers · {fmt(p['FLANGE_W'])} mm flange · {fmt(p['PROTRUSION'])} mm rise"),
        ("STOP kill switch", f"({fmt(p['TOGGLE_CX'])}, {fmt(p['TOGGLE_CY'])}) · Ø{fmt(p['TOGGLE_THREAD_D'] + p['TOGGLE_CLEAR'])} mm bore · oxblood guard frame"),
    ]
    return "\n".join(f"<tr><td>{k}</td><td>{v}</td></tr>" for k, v in rows)


PAGE = r"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Signet Hero v3 · Enclosure assembly</title>
<style>
:root{
  --wine:#692933; --ink:#302931; --paper:#f9f7f3; --hair:#d8d0c7;
  --mono:ui-monospace,"Liberation Mono",monospace;
  color:var(--ink); background:var(--paper); font:14px/1.5 system-ui,sans-serif;
}
*{box-sizing:border-box}
body,h1,h2,ul{margin:0}
header,.tools,.group,.dock,.pin,.actions,button{display:flex;align-items:center}
header{border-top:3px solid var(--wine);border-bottom:1px solid var(--hair);padding:15px 3.6%;gap:12px}
h1{display:flex;width:132px;margin-right:10px}
h1 svg{width:100%;fill:var(--wine)}
.chip{display:flex;align-items:center;gap:8px;font:600 11px var(--mono);letter-spacing:.055em;
  border:1px solid var(--hair);border-radius:20px;padding:7px 12px;color:#625854}
.pending{margin-left:auto}
.pending:before,.source:before{content:"";width:6px;height:6px;border-radius:50%;background:#c17a32}
.source:before{background:#31806a}
#stage{height:min(76vh,720px);min-height:480px;position:relative;overflow:hidden;
  background:radial-gradient(ellipse at 50% 46%,#f4f0ea 0%,#e5ddd2 100%)}
#stage:fullscreen{height:100%;min-height:0}
canvas,#leaders,#pins{position:absolute;inset:0;width:100%;height:100%}
canvas{touch-action:none;cursor:grab}
canvas:active{cursor:grabbing}
#leaders,#pins{pointer-events:none;transition:opacity .25s}
#leaders{stroke:#774a50;stroke-width:1;fill:none}
#leaders circle{fill:var(--wine);stroke:#fffaf4;stroke-width:1.6}
.pin{position:absolute;top:0;left:0;gap:11px;white-space:nowrap;line-height:1.4}
.pin.left{flex-direction:row-reverse;text-align:right}
.pin b{font-size:15px;letter-spacing:-.025em;font-weight:620}
.pin small{display:block;color:#675d58;font:12px/1.65 var(--mono)}
.pin i{color:var(--wine);border:1px solid #69293355;background:#fffaf385;
  padding:6px 5px;border-radius:6px;font:600 12px var(--mono)}
.tools{position:absolute;top:21px;left:2.6%;right:2.6%;justify-content:space-between;pointer-events:none}
.hint{display:flex;align-items:center;gap:9px;color:#675e5a;font-size:12px}
.actions{gap:7px;pointer-events:auto}
button{border:none;background:none;cursor:pointer;justify-content:center;height:36px;border-radius:9px;
  padding:0 12px;gap:7px;color:inherit;font:560 13px system-ui;white-space:nowrap;
  transition:background .18s,color .18s}
button:hover{background:#e8e1da}
button:focus-visible,input:focus-visible{outline:2px solid #96384a;outline-offset:3px}
button[aria-pressed=true]{color:var(--wine);background:#eededf}
.actions button{background:#fffaf38a;border:1px solid #cac0b7;border-radius:50%;width:36px;padding:0}
.actions button:hover{background:#fff}
.tools svg,.dock svg{width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:1.65;stroke-linecap:round;stroke-linejoin:round}
.dock{position:absolute;bottom:22px;left:50%;transform:translateX(-50%);background:#fffdf8e8;
  border:1px solid #ffffff;box-shadow:0 8px 26px #4735291a,0 1px 3px #47352920;
  padding:10px;border-radius:19px;backdrop-filter:blur(16px);gap:12px}
.group{gap:3px}
#animate{background:var(--wine);color:white;min-width:106px}
#animate:hover{background:#843743}
#animate svg{fill:currentColor;stroke:none}
#explode{width:clamp(100px,10vw,190px);margin:0 6px;cursor:pointer;appearance:none;
  background:linear-gradient(to right,var(--wine) var(--amount,58%),#d6cec5 0);height:4px;border-radius:5px}
#explode::-webkit-slider-thumb{appearance:none;background:var(--wine);width:15px;height:15px;border-radius:50%;
  box-shadow:0 0 0 2px var(--paper),0 1px 5px #39242a66}
#explode::-moz-range-thumb{background:var(--wine);border-color:white}
output{font:bold 12px var(--mono);color:var(--wine);width:4ch;text-align:right}
#views{border-left:1px solid var(--hair);padding-left:12px}
#views button{border-radius:20px}
#views button[aria-pressed=true]{background:var(--ink);color:white}
#notice{position:absolute;top:38%;width:100%;text-align:center}
.specs{display:grid;grid-template-columns:1.18fr 1fr;gap:4vw;padding:36px 4% 52px;max-width:1440px;margin:auto}
h2{font-size:21px;letter-spacing:-.04em;font-weight:610;margin-bottom:18px}
table{width:100%;border-collapse:collapse;font-size:13px;color:#605755}
td{border-top:1px solid var(--hair);padding:11px 10px 11px 0;vertical-align:top}
td:first-child{width:30%;font-weight:600;color:var(--ink)}
aside{border:1px solid var(--hair);background:#f3efe9;padding:22px 26px;border-radius:15px;align-self:start}
ul{list-style:none;padding:0;font-size:13px}
li{display:flex;gap:10px;margin:12px 0}
li:before{content:"✓";font-weight:700;color:#187056}
li.bad:before{content:"!";color:#b42b3c}
aside p{color:#675e5a;border-top:1px solid var(--hair);padding-top:15px;margin:19px 0 0;font-size:12px}
@media(max-width:1180px){
  .dock{flex-wrap:wrap;width:max-content;max-width:96%;justify-content:center;gap:6px}
  .dock button{padding:0 8px;font-size:12px}
  #views{padding-left:6px}
}
@media(max-width:1020px){
  .dock{width:660px;bottom:12px}
  #views{border:0;padding:0;width:100%;justify-content:center}
  #explode{width:135px}
  .pin small{display:none}
  .pin b{font-size:13px}
  .pin{gap:6px}
  .chip{font-size:10px}
}
@media(max-width:800px){
  header{gap:6px;flex-wrap:wrap;padding:9px 3%}
  h1{width:108px;margin-right:auto}
  .chip{padding:5px 8px;letter-spacing:.01em}
  .pending{margin-left:0}
  .specs{grid-template-columns:1fr}
  .pin{flex-direction:column!important;gap:3px}
  .pin b{font-size:10px}
  .pin i{font-size:10px;padding:5px}
  .hint{font-size:11px}
  .tools{top:10px}
}
@media(max-width:660px){
  .dock{width:414px;padding:6px;gap:3px}
  .dock button{font-size:11px;padding:0 6px;height:31px;gap:4px}
  #animate{min-width:88px}
  #explode{width:24vw;max-width:130px}
  .group{gap:0}
  .group:first-child{width:100%;justify-content:center}
  .chip{font-size:9px}
  .pin span{max-width:18vw;text-align:center;white-space:normal;line-height:1}
  #views{flex-wrap:wrap}
}
@media(prefers-reduced-motion:reduce){*{transition:none!important}}
</style>
</head>
<body>
<header>
  <h1><svg viewBox="0 0 402 116" role="img" aria-label="Signet">__LOCKUP__</svg></h1>
  <span class="chip">HERO v3 · __ANGLE__° DESK CONSOLE</span>
  <span class="chip pending">PRINTED SHELL · BENCH FIT PENDING</span>
  <span class="chip source">PARAMETRIC · SCAD</span>
</header>
<main>
<section id="stage" aria-label="Interactive Hero v3 assembly">
  <canvas id="model" aria-label="Signet enclosure, five layers on a tilted desk stand"></canvas>
  <svg id="leaders" aria-hidden="true"></svg>
  <div id="pins"></div>
  <div class="tools">
    <span class="hint"><svg viewBox="0 0 24 24"><rect x="5" y="2" width="14" height="20" rx="7"/><path d="M12 6v4"/></svg>Drag to orbit · Scroll to zoom</span>
    <div class="actions">
      <button id="reset" title="Reset view (R or double-click)" aria-label="Reset view"><svg viewBox="0 0 24 24"><path d="M3 5v6h6M3 11a9 9 0 1 1 2 7"/></svg></button>
      <button id="full" title="Full screen" aria-label="Full screen"><svg viewBox="0 0 24 24"><path d="M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6"/></svg></button>
    </div>
  </div>
  <div class="dock" role="group" aria-label="Assembly controls">
    <div class="group">
      <button id="assembled">Assembled</button>
      <input id="explode" type="range" min="0" max="100" value="58" aria-label="Explode">
      <output for="explode">58%</output>
      <button id="exploded">Exploded</button>
    </div>
    <div class="group">
      <button id="animate" title="Animate (Space)"><svg viewBox="0 0 24 24"><path d="M5 3l16 9-16 9Z"/></svg><span>Animate</span></button>
      <button id="orbit" title="Turntable (O)"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><ellipse cx="12" cy="12" rx="11" ry="6" transform="rotate(-32 12 12)"/></svg>Orbit</button>
      <button id="labels" title="Layer labels (L)"><svg viewBox="0 0 24 24"><path d="M3 4h9l9 9-8 8-10-10Z"/><circle cx="8" cy="9" r="1.3"/></svg>Labels</button>
    </div>
    <div class="group" id="views" role="group" aria-label="Camera presets">
      <button title="Hero (1)">Hero</button><button title="Faceplate (2)">Faceplate</button>
      <button title="USB &amp; Flutes (3)">USB &amp; Flutes</button><button title="Internals (4)">Internals</button>
      <button title="Side (5)">Side</button>
    </div>
  </div>
  <div id="notice" role="status"></div>
</section>
<div class="specs">
  <section><h2>Hero v3 Assembly Specs</h2><table>__TABLE__</table></section>
  <aside><h2>SCAD Clearance Checks</h2><ul>__CHECKS__</ul>
    <p>Dimensions in millimetres from <code>signet_enclosure_v3_hero.scad</code>. Final fit requires a bench check. The OLED shows a simulated review.</p>
  </aside>
</div>
</main>
<script>
'use strict';
const PARAMS = __PARAMS__;
const $ = selector => document.querySelector(selector);
const canvas = $('#model'), gl = canvas.getContext('webgl',{antialias:true,alpha:true});
if (gl) studio();
else {
  $('#notice').textContent = 'WebGL is unavailable. Enable graphics acceleration to view the enclosure.';
  $('.dock').style.display='none';
}

function studio(){
const p=PARAMS, {CASE_W:W,CASE_L:L,H,B,P,D,DX,UY,UZ,O,K,WALL,FLOOR,TOTAL_H:T,
  ENCODER_CX:ex,ENCODER_CY:ey,TOGGLE_CX:tx,TOGGLE_CY:ty,PIEZO_CX:px,PIEZO_CY:py,
  OLED_CX:ox,OLED_CY:oy,OK_CY:ky,PERFBOARD_X:bx,PERFBOARD_Y:by,
  PERFBOARD_W:bw,PERFBOARD_L:bl,OLED_WINDOW_W:ww,OLED_WINDOW_L:wl}=p;
const keys=[p.OK_CX,p.DENY_CX], gy=oy+p.GLASS_DY, screws=[],posts=[];
for(const x of [7,W-7]) for(const y of [7,L-7]) screws.push([x,y]);
const inset=p.BOARD_HOLE_INSET;
for(const x of [inset,bw-inset]) for(const y of [inset,bl-inset]) posts.push([bx+x,by+y]);
const {sin,cos,PI,abs,min,max}=Math, rad=PI/180, tilt=p.TILT*rad, ct=cos(tilt), st=sin(tilt);
const wine='#692933',ivory='#f4f0ea',coal='#353038',black='#17171f',silver='#c5c6c8',gold='#ecb759';
const clamp=(v,a,b)=>max(a,min(v,b));
const sub=(a,b)=>a.map((v,i)=>v-b[i]);
const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const unit=a=>a.map(v=>v/(Math.hypot(...a)||1));
const rotate=([x,y,z])=>[x,ct*y-st*z,st*y+ct*z];
const seat=([x,y,z])=>[x,ct*y-st*z,p.SEAT+st*y+ct*z];

// Orthographic projection keeps the parallel edges and the callout anchors aligned.
const program=gl.createProgram();
function shader(type,source){
  const s=gl.createShader(type);
  gl.shaderSource(s,source);
  gl.compileShader(s);
  if(!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
  gl.attachShader(program,s);
}
shader(gl.VERTEX_SHADER,`
  attribute vec3 position, normal, color;
  attribute vec2 uv;
  attribute float finish;
  uniform mat4 projection;
  uniform vec3 shift;
  varying vec3 N, albedo, point;
  varying vec2 coord;
  varying float material;
  void main(){
    gl_Position=projection*vec4(position+shift,1.);
    N=normal;
    albedo=color;
    coord=uv;
    point=position;
    material=finish;
  }`);
shader(gl.FRAGMENT_SHADER,`
  precision highp float;
  varying vec3 N, albedo, point;
  varying vec2 coord;
  varying float material;
  uniform vec3 eye;
  uniform sampler2D paint;
  uniform float glow, amount;
  uniform vec4 controls, keys;
  uniform vec2 size;
  float contact(vec2 at, vec2 extent) {
    vec2 d=abs(at)-extent;
    return exp(-.28*length(max(d,0.)));
  }
  void main(){
    vec4 tex=texture2D(paint,coord);
    if(material < -0.5){
      gl_FragColor=vec4(.155,.084,.093,tex.a*(1.-.27*amount));
      return;
    }
    vec3 n=normalize(N);
    vec3 base=albedo*tex.rgb;
    vec3 key=normalize(vec3(-.6,-.52,1.));
    vec3 fill=normalize(vec3(.82,.18,.52));
    vec3 edge=normalize(vec3(.2,.94,.36));
    float ndv=clamp(dot(n,eye),0.,1.);
    float rim=pow(1.-ndv,3.);
    vec3 light=vec3(.54+.085*n.z)
      +vec3(.38,.36,.33)*max(0.,dot(n,key))
      +vec3(.18,.20,.24)*max(0.,dot(n,fill))
      +vec3(.14)*max(0.,dot(n,edge));
    float metal=step(.5,material)*(1.-step(1.5,material));
    float glass=step(1.5,material)*(1.-step(3.5,material));
    float rough=mix(.76,.19,metal+glass);
    float spec=pow(max(0.,dot(n,normalize(key+eye))),mix(110.,7.,rough));
    vec3 reflection=reflect(-eye,n);
    float strip=smoothstep(.72,.99,cos(reflection.x*7.+reflection.z*3.));
    float grain=fract(52.982*fract(dot(gl_FragCoord.xy,vec2(.06711,.00584))))-.5;
    vec3 result=base*light + (.046+.38*metal+.13*glass)*spec
      + (.06+.14*metal+.08*glass)*rim + .009*grain;
    if(metal>.5){
      float brushed=sin(point.y*57.+point.z*8.)*.025;
      float polished=.62+.46*strip+.17*reflection.z+.18*cos(reflection.y*9.)+brushed;
      result=mix(result,base*polished+.4*spec+.27*rim+.032*grain,.88);
    }
    if(glass>.5) result+=vec3(.065,.086,.11)*strip;
    if(material>2.5 && material<3.5) result=base*glow+vec3(.019,.024,.036)*strip;
    // The soft contact marks recede as the panel separates from its controls.
    if(material>3.5 && material<4.5){
      vec2 p=vec2(coord.x,1.-coord.y)*size;
      float occlusion=contact(p-keys.xy-.6,vec2(5.5))+contact(p-keys.zw-.6,vec2(5.5));
      occlusion+=1.35*exp(-.25*max(0.,length(p-controls.xy-1.6)-7.));
      occlusion+=1.25*exp(-.27*max(0.,length(p-controls.zw-1.3)-4.5));
      result*=1.-.26*occlusion*max(0.,1.-amount*7.);
      result*=.973+.03*coord.x-.025*coord.y;
      float border=min(min(p.x,p.y),min(size.x-p.x,size.y-p.y));
      result*=.94+.06*smoothstep(.8,2.1,border);
    }
    if(material>4.5 && material<5.5){
      // Raking strip light and cavity darkening in the machined grooves.
      float slope=abs(n.x);
      result*=.55+.45*slope;
      result+=.14*pow(max(0.,dot(n,normalize(vec3(sign(n.x),.95,.22)))),10.);
    }
    if(material<2.5 || material>4.5){
      float bounce=smoothstep(0.,65.,point.z);
      result*=.82+.18*bounce;
      result+=.043*pow(max(0.,dot(n,normalize(vec3(-1.,.04,.24)))),12.);
    }
    gl_FragColor=vec4(result,1.);
  }`);
gl.linkProgram(program);
if(!gl.getProgramParameter(program,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
gl.useProgram(program);
const uniform=name=>gl.getUniformLocation(program,name);
const projection=uniform('projection'),shift=uniform('shift'),eye=uniform('eye'),
      glow=uniform('glow'),amount=uniform('amount');
gl.uniform4f(uniform('controls'),ex,ey,tx,ty);
gl.uniform4f(uniform('keys'),keys[0],ky,keys[1],ky);
gl.uniform2f(uniform('size'),W,L);
gl.enable(gl.DEPTH_TEST);
gl.blendFunc(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA);

// All textures are made once. Canvas row zero maps to v=0 (the rear of each board).
function texture(width,height,draw){
  const c=document.createElement('canvas');
  c.width=width;c.height=height;
  draw(c.getContext('2d'));
  const t=gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D,t);
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,c);
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
  const aniso=gl.getExtension('EXT_texture_filter_anisotropic');
  if(aniso) gl.texParameterf(gl.TEXTURE_2D,aniso.TEXTURE_MAX_ANISOTROPY_EXT,
    min(8,gl.getParameter(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
  return t;
}
const white=texture(1,1,c=>{c.fillStyle='white';c.fillRect(0,0,1,1)});
const lockup=[...document.querySelectorAll('h1 path')].map(e=>new Path2D(e.getAttribute('d')));
const face=texture(2048,2048,c=>{
  c.scale(2048/W,2048/L);
  c.fillStyle=ivory;c.fillRect(0,0,W,L);
  c.fillStyle=c.strokeStyle=wine;
  c.save();
  c.translate(70,L-69);c.scale(.169,.169);c.translate(-200,-56);
  c.lineWidth=2.56;c.lineJoin='round';
  for(const [i,path] of lockup.entries()){
    c.save();
    if(!i){c.translate(12.75,20.2);c.scale(.574,.574);c.lineWidth/=.574}
    c.fill(path);c.stroke(path);c.restore();
  }
  c.restore();
  c.font='bold 4.65px Arial, sans-serif';c.textAlign='center';c.textBaseline='middle';
  for(const [word,x] of [['SELECT',ex],['ALLOW',keys[0]-1],['DENY',keys[1]+1],['STOP',tx]])
    c.fillText(word,x,L-15);
  for(let i=-10;i<=10;i++){
    c.save();c.translate(ex,L-ey);c.rotate(i*14*rad);
    c.fillRect(-.45,-9,.9,i%5?-1.75:-3.2);c.restore();
  }
  c.lineWidth=.9;c.beginPath();c.roundRect(tx-10.55,L-25-15.05,21.1,30.1,4.55);c.stroke();
  for(let i=-2;i<=2;i++) c.fillRect(px+i*2.4-.7,L-py-4.6+abs(i),1.4,9.2-2*abs(i));
});
const cipher=texture(512,1024,c=>{
  c.scale(512/24,1024/54);c.fillStyle=wine;c.fillRect(0,0,24,54);
  c.translate(12,20);c.scale(.154,.154);c.translate(-57.5,-63.5);
  c.strokeStyle='#41111d';c.lineWidth=5;c.stroke(lockup[0]);c.fillStyle=ivory;c.fill(lockup[0]);
});
const pads=texture(1024,1024,c=>{
  c.scale(1024/bw,1024/bl);c.fillStyle='#087354';c.fillRect(0,0,bw,bl);
  for(let x=0;x<30;x++) for(let y=0;y<24;y++){
    for(const [r,color] of [[.885,'#dfa659'],[.46,'#143332']]){
      c.fillStyle=color;c.beginPath();c.arc(bw/2+(x-14.5)*2.54,bl/2+(y-11.5)*2.54,r,0,2*PI);c.fill();
    }
  }
  c.save();
  c.filter='blur(19px)';c.fillStyle='#061d27a0';
  for(const [x,y,w,l] of [[DX, p.DABAO_Y,41,21],[px-6,py-6,12,12],...keys.map(x=>[x-6,ky-6,12,12])])
    c.fillRect(x-bx+1,bl+by-y-l-1,w,l);
  c.restore();
  c.strokeStyle='#a1cc99';c.lineWidth=.28;c.strokeRect(5,3,bw-10,bl-6);
});
const display=texture(1024,512,c=>{
  c.fillStyle='#100f15';c.fillRect(0,0,1024,512);
  c.fillStyle='#ffbd50';c.shadowColor='#ff8400';c.shadowBlur=22;
  c.font='bold 93px monospace';c.fillText('REVIEW [T2]',60,106);
  c.font='bold 108px monospace';c.fillText('5bc8aebf...',60,237);
  c.font='bold 82px monospace';c.fillText('5/5',818,345);
  for(let i=0;i<5;i++) c.fillRect(60+149*i,298,137,28);
  c.font='bold 101px monospace';c.fillText('HOLD OK / DENY',60,464);
});

// Batch triangles by layer and surface map. Dimensions stay in SCAD coordinates
// until upload. The only per-frame model transform is the layer translation.
const batches=new Map(), rgb=new Map(), up=[0,0,1],down=[0,0,-1];
let layer=0,paint=white,uv=()=>[.5,.5],finish=0;
function map(t=white,coords=()=>[.5,.5]){
  paint=t;uv=coords;
}
function vertex(v,n,col){
  if(!rgb.has(col)) rgb.set(col,col.slice(1).match(/../g).map(h=>parseInt(h,16)/255));
  if(!batches.has(paint)) batches.set(paint,new Map());
  const group=batches.get(paint);
  if(!group.has(layer)) group.set(layer,[]);
  group.get(layer).push(...(layer?seat(v):v),...(layer?rotate(n):n),...rgb.get(col),...uv(v),finish);
}
function tri(a,b,c,col,n,m=n,k=n){
  vertex(a,n,col);vertex(b,m,col);vertex(c,k,col);
}
function quad(a,b,c,d,col,n=unit(cross(sub(b,a),sub(d,a))),m=n){
  tri(a,b,c,col,n,m,m);tri(a,c,d,col,n,m,n);
}
function ring(x,y,r,z,count=48){
  return Array.from({length:count},(_,i)=>[x+r*cos(i*2*PI/count),y+r*sin(i*2*PI/count),z]);
}
function rect(x,y,w,l,z,r=0){
  const corners=[[x+w/2-r,y+l/2-r],[x-w/2+r,y+l/2-r],[x-w/2+r,y-l/2+r],[x+w/2-r,y-l/2+r]];
  if(!r) return corners.map(([a,b])=>[a,b,z]);
  const pts=[];
  corners.forEach(([a,b],i)=>{
    for(let j=0;j<=10;j++){
      const t=(i+j/10)*PI/2;
      pts.push([a+r*cos(t),b+r*sin(t),z]);
    }
  });
  return pts;
}
function cap(loop,col,n){
  for(let i=1;i<loop.length-1;i++) tri(loop[0],loop[i],loop[i+1],col,n);
}
function band(lo,hi,col,smooth=false,inward=false){
  const normals=lo.map((a,i)=>{
    const normal=unit(cross(sub(lo[(i+1)%lo.length],a),sub(hi[i],a)));
    return inward?normal.map(v=>-v):normal;
  });
  const soft=normals.map((n,i)=>{
    const prev=normals[(i+lo.length-1)%lo.length];
    return unit(n.map((v,k)=>v+prev[k]));
  });
  lo.forEach((v,i)=>{
    const j=(i+1)%lo.length;
    quad(v,lo[j],hi[j],hi[i],col,smooth?soft[i]:normals[i],smooth?soft[j]:normals[i]);
  });
}
function solid(lo,hi,col,smooth=false){
  cap(lo,col,down);band(lo,hi,col,smooth);cap(hi,col,up);
}
function box(x,y,z,w,l,h,col,r=0){
  solid(rect(x,y,w,l,z,r),rect(x,y,w,l,z+h,r),col,!!r);
}
function rod(x,y,z,d,h,col,count=40){
  solid(ring(x,y,d/2,z,count),ring(x,y,d/2,z+h,count),col,count>10);
}
function boss(x,y,z,d,h,bore,depth,col){
  const top=ring(x,y,d/2,z+h),hole=ring(x,y,bore/2,z+h),bottom=ring(x,y,bore/2,z+h-depth);
  band(ring(x,y,d/2,z),top,col,true);band(top,hole,col);
  band(bottom,hole,black,true,true);cap(bottom,black,up);
}
function topMap(t,x,y,w,l){
  map(t,([a,b])=>[.5+(a-x)/w,.5-(b-y)/l]);
}
function surface(t,x,y,z,w,l){
  topMap(t,x,y,w,l);cap(rect(x,y,w,l,z),'#ffffff',up);map();
}

// Split at each contour vertex. Each scan band is a set of trapezoids,
// leaving the lens, switch bores and grille open all the way through.
function panel(contours,z,col,n){
  const levels=new Set(),edges=[];
  for(const loop of contours) loop.forEach(([x,y],i)=>{
    const [u,v]=loop[(i+1)%loop.length];
    levels.add(y);
    if(abs(y-v)>1e-8) edges.push({low:min(y,v),high:max(y,v),at:b=>x+(u-x)*(b-y)/(v-y)});
  });
  const ys=[...levels].sort((a,b)=>a-b);
  for(let i=1;i<ys.length;i++){
    const a=ys[i-1],b=ys[i],mid=(a+b)/2;
    if(b-a<1e-8) continue;
    const active=edges.filter(e=>e.low<mid&&e.high>mid).sort((l,r)=>l.at(mid)-r.at(mid));
    for(let j=0;j<active.length;j+=2){
      const l=active[j].at,r=active[j+1].at;
      quad([l(a),a,z],[r(a),a,z],[r(b),b,z],[l(b),b,z],col,n);
    }
  }
}

function stand(){
  // Stand profiles are extruded across X, in world space.
  for(const side of [1,-1]){
    const X=x=>side===1?x:W-x;
    function profile(x,w,pts){
      const loop=a=>pts.map(([y,z])=>[X(a),y,z]);
      const near=loop(x),far=loop(x+w);
      cap(near,wine,[-side,0,0]);cap(far,wine,[side,0,0]);band(near,far,wine,false,side<0);
    }
    const slope=Math.tan(tilt),height=y=>p.SEAT+y*slope;
    box(X(8),65.5,0,6,143,2.4,wine);
    for(const [a,b] of [[0,21],[32,43],[65,77],[96,108],[121,137]])
      profile(6,3.2,[[a,0],[b,0],[b,height(b)],[a,height(a)]]);
    profile(5,17,[[-6,0],[0,0],[0,p.SEAT],[-7*slope,p.SEAT+7],[-6,p.SEAT+7]]);
    box(X(3),122,0,12,22,2.4,wine);
    const brace=z=>[[0,0],[3.2,0],[3.2,133],[0,133]].map(([x,y])=>
      [X(7+x*cos(27*rad)+y*sin(27*rad)),3-x*sin(27*rad)+y*cos(27*rad),z]);
    const lo=brace(0),hi=brace(2);
    cap(lo,wine,down);cap(hi,wine,up);band(lo,hi,wine,false,side<0);
    const cheek=z=>[[X(-11+.16*z),110,z],[X(-.5),110,z],[X(-.5),134,z],[X(-11+.16*z),134,z]];
    const a=cheek(0),b=cheek(54);
    cap(a,wine,down);cap(b,wine,up);
    for(let i=0;i<4;i++){
      const j=(i+1)%4;
      if(i===3) map(cipher,([x,y,z])=>[.5-side*(y-122)/24,1-z/54]);
      quad(a[i],a[j],b[j],b[i],i===3?'#ffffff':wine,
        unit(cross(sub(a[j],a[i]),sub(b[i],a[i]))).map(v=>v*side));
      map();
    }
  }
  for(const y of [3,124]) box(W/2,y+3,0,118,6,2.4,wine);

  // Blur footprints on the desk itself so they foreshorten with the turntable.
  const shadow=texture(512,512,c=>{
    c.scale(1.6,1.6);c.translate(160-W/2,90);
    for(const [blur,alpha] of [[40,.27],[15,.18],[4,.34]]){
      c.filter='blur('+blur+'px)';c.globalAlpha=alpha;
      if(blur===40) c.fillRect(-6,-8,W+22,154);
      else {
        for(const x of [5,W-11]) c.fillRect(x,-6,6,143);
        for(const y of [3,124]) c.fillRect(6,y,118,6);
        for(const x of [-11,W-.5]) c.fillRect(x,110,11,24);
      }
    }
  });
  finish=-1;map(shadow,([x,y])=>[.5+(x-W/2)/320,(y+90)/320]);
  cap(rect(W/2,70,320,320,-.08),black,up);map();finish=0;
}

// Side rail segments share a scalloped outline from the underside up to the rim.
// Only the left USB segment terminates early, at the floor of the open notch.
function shell(){
  const low=UY-p.USB_PORT_W/2, high=UY+p.USB_PORT_W/2, sill=UZ-p.USB_PORT_H/2;
  const outer=rect(W/2,L/2,W,L,0,5),inner=rect(W/2,L/2,W-2*WALL,L-2*WALL,0,5-WALL);
  const bottom=[],floorEdge=[];
  for(let i=0;i<outer.length;i++){
    const j=(i+1)%outer.length;
    const [x,y]=outer[i],[u,v]=outer[j];
    const side=abs(v-y)>L/2, left=side&&x<W/2;
    const samples=[[x,y]];
    if(side){
      if(left) samples.push([0,low],[0,high]);
      for(let f=84;f<=116;f+=4) for(let k=0;k<=12;k++){
        const angle=k*PI/12;
        samples.push([x+(left?1:-1)*.6*sin(angle),f-.6*cos(angle)]);
      }
    }
    samples.push([u,v]);samples.sort((a,b)=>abs(a[1]-y)-abs(b[1]-y));
    const at=(a,z)=>[a[0],a[1],z];
    for(let k=1;k<samples.length;k++){
      const a=samples[k-1],b=samples[k];
      const c=side?[inner[i][0],a[1]]:inner[i],d=side?[inner[j][0],b[1]]:inner[j];
      const h=left&&a[1]===high?sill:H;
      bottom.push(at(a,0));floorEdge.push(at(c,FLOOR));
      if(side&&abs(a[0]-b[0])>.0001) finish=5;
      quad(at(a,0),at(b,0),at(b,h),at(a,h),coal);
      finish=0;
      quad(at(d,FLOOR),at(c,FLOOR),at(c,h),at(d,h),'#2d2932');
      quad(at(a,h),at(b,h),at(d,h),at(c,h),'#49434d',up);
      if(h===sill){
        quad(at(a,h),at(c,h),at(c,H),at(a,H),coal,[0,-1,0]);
        quad(at(d,h),at(b,h),at(b,H),at(d,H),coal,[0,1,0]);
      }
    }
  }
  panel([bottom],0,coal,down);
  const cavity=texture(512,512,c=>{
    c.scale(512/W,512/L);c.fillStyle='#3d3842';c.fillRect(0,0,W,L);
    c.filter='blur(19px)';c.strokeStyle='#120f17';c.lineWidth=20;c.strokeRect(0,0,W,L);
    c.fillStyle='#141118';
    for(const [x,y] of [...posts,...screws]) c.fillRect(x-7,L-y-7,14,14);
  });
  topMap(cavity,W/2,L/2,W,L);panel([floorEdge],FLOOR,'#ffffff',up);map();
  for(const [x,y] of screws) boss(x,y,0,10,H,p.M3_PILOT_D,10,coal);
  for(const [x,y] of posts) boss(x,y,FLOOR,6.4,p.POST_H,p.BOARD_PILOT_D,6,'#48424a');
  for(const i of [-1,1]) for(const j of [-1,1]){
    const x=ox+i*p.OLED_W/2,y=oy+j*p.OLED_L/2,e=p.EDGE_PLAY;
    function land(a,b,w,l,h){
      box(x+i*(a+w/2),y+j*(b+l/2),FLOOR-.1,w,l,h,coal);
    }
    land(-4,-7,6+e,9+e,p.OLED_SEAT_H+.1);
    land(e,-7,2,9+e,p.OLED_SEAT_H+4);
    land(-4,e,5+e,2,p.OLED_SEAT_H+4);
    box(x-i*2,y-j*3.5,p.S,4,7,p.PAD_T,'#b2a497');
  }
}

function electronics(){
  const royal='#235ac9',emerald='#086247',teal='#087984',night='#16244a';
  box(bx+bw/2,by+bl/2,B,bw,bl,p.PERFBOARD_THICKNESS,emerald);
  surface(pads,bx+bw/2,by+bl/2,P+.01,bw,bl);
  for(const [x,y] of posts){
    finish=1;rod(x,y,P,5.4,.65,silver);finish=0;
    rod(x,y,P+.65,2,.05,black,6);
  }
  const gx=i=>bx+bw/2+(i-15.5)*2.54,row=i=>by+bl/2+(12.5-i)*2.54;
  for(const r of [8,15]){
    for(let i=1;i<=16;i++){
      const x=gx(i),y=row(r);
      finish=1;box(x,y,P,.7,.7,3,gold);finish=0;
      box(x,y,P+3,2.52,2.54,p.HEADER_STACK_H-3,night,.28);
      finish=1;rod(x,y,D+p.DABAO_PCB_T,1.58,.22,gold,12);finish=0;
    }
  }
  for(const [r,a,b] of [[2,12,18],[19,13,15],[16,29,30]]){
    for(let i=a;i<=b;i++){
      box(gx(i),row(r),P,2.5,3,p.BOARD_PLUG_H,'#493569',.26);
      box(gx(i),row(r),P+p.BOARD_PLUG_H,1.25,1.25,.04,black);
    }
  }
  const chipX=DX+21,chipY=p.DABAO_Y+10.5,pcb=D+p.DABAO_PCB_T;
  box(DX+p.DABAO_L/2,chipY,D,p.DABAO_L,p.DABAO_W,p.DABAO_PCB_T,royal,.75);
  finish=1;
  for(const x of [DX+1.975,DX+39]) for(const y of [p.DABAO_Y+4.3,p.DABAO_Y+16.7])
    boss(x,y,pcb,3.3,.14,2.2,.12,gold);
  for(let i=-5;i<=5;i++) for(const s of [-1,1]){
    box(chipX+i*.75,chipY+s*4.6,pcb,.38,1,.28,silver);
    box(chipX+s*4.6,chipY+i*.75,pcb,1,.38,.28,silver);
  }
  for(const x of [DX+9,DX+30,DX+35]) for(let i=-2;i<=2;i++)
    box(x,chipY+i*2.35,pcb,2.3,1,.7,i%2?silver:'#c7a582');
  finish=0;
  box(chipX,chipY,pcb,9,9,1.35,black,.35);
  rod(chipX-3.5,chipY-3.5,pcb+1.35,.8,.02,'#99999d');
  const qfn=texture(256,256,c=>{
    c.fillStyle=black;c.fillRect(0,0,256,256);c.fillStyle='#cec9c5';c.textAlign='center';
    c.font='bold 50px monospace';c.fillText('BAOCHIP',128,116);c.fillText('1x',128,180);
  });
  surface(qfn,chipX,chipY,pcb+1.36,8,8);
  // USB mouth is recessed behind the wall by the PCB setback less its overhang.
  const mouth=DX-1.185;
  const port=(x,i)=>rect(UY,UZ,8.94-2*i,3.16-2*i,x,1.46-i).map(([y,z,x])=>[x,y,z]);
  const rim=port(mouth,0),throat=port(mouth,.25),inside=port(mouth+4,.25);
  finish=1;
  band(rim,port(mouth+6,0),silver,true);band(throat,rim,silver);
  finish=0;band(throat,inside,black,true,true);cap(inside,black,[-1,0,0]);
  box(mouth+2.35,UY,UZ-.25,3.4,6.6,.5,'#566078');
  for(let i=0;i<12;i++) box(mouth+1.65,UY+(i-5.5)*.49,UZ,1.65,.24,.05,gold);

  box(ox,oy,O-p.OLED_T,p.OLED_W,p.OLED_L,p.OLED_T,teal,.6);
  const hy=oy+p.OLED_L/2-3;
  for(let i=0;i<20;i++){
    const x=ox+(i-9.5)*2.54;
    rod(x,hy,O,1,7,gold,12);
    if([0,1,3,6,7,14,15].includes(i)) box(x,hy,O+2,2.4,2.5,12,night,.16);
  }
  for(const i of [-1,1]) for(const j of [-1,1])
    boss(ox+i*(p.OLED_W/2-2.5),oy+j*(p.OLED_L/2-2.5),O,4,.1,2.6,.08,gold);
  finish=2;box(ox,gy,O,62,40,p.GLASS_H,'#111722',1.25);
  finish=3;surface(display,ox,gy,O+p.GLASS_H+.05,55,27.5);
  finish=0;
  for(const x of keys){
    box(x,ky,P,12,12,p.BUTTON_H-1.5,'#43424a',.6);
    finish=1;box(x,ky,K-1.75,11.8,11.8,.26,silver,.65);
    rod(x,ky,K-1.5,6,1.5,gold);finish=0;
    for(const a of [-4,4]) for(const b of [-4,4]) rod(x+a,ky+b,K-1.49,1.3,.13,black,12);
  }
  boss(px,py,P,12,p.PIEZO_H,2.8,2,'#26262c');
}

function controls(){
  for(const [i,x] of keys.entries()){
    const color=i?'#e06d4a':'#19b885',w=p.CAP_W,f=p.FLANGE_W,z=K+p.KEY_H;
    box(x,ky,K,f,f,p.FLANGE_H,color,.7);
    const top=rect(x,ky,w-1.6,w-1.6,z,.45);
    band(rect(x,ky,w,w,K+p.FLANGE_H,.7),rect(x,ky,w,w,z-.8,.7),color,true);
    band(rect(x,ky,w,w,z-.8,.7),top,color,true);
    if(i) cap(top,color,up);
    else {
      const radius=Math.sqrt(400-19.5*19.5),lip=ring(x,ky,radius,z);
      panel([top,lip],z,color,up);
      let prev=lip;
      for(let j=1;j<=8;j++){
        const r=radius*(1-j/8),next=ring(x,ky,r,z+19.5-Math.sqrt(400-r*r));
        band(prev,next,color,true);prev=next;
      }
    }
  }
  box(ex,ey,H-p.ENCODER_DEPTH,16,16,p.ENCODER_DEPTH,'#35314f',1);
  box(tx,ty,H-p.TOGGLE_DEPTH,14,12,p.TOGGLE_DEPTH,'#26488a',1);
  finish=1;
  rod(ex,ey,H,p.ENCODER_THREAD_D,p.LID_T+1,silver);
  rod(tx,ty,H,p.TOGGLE_THREAD_D,p.LID_T+3,silver);
  rod(tx,ty,T,9,1.7,silver,6);
  rod(tx,ty,T+1.7,7,1.5,silver);
  rod(tx,ty,T+3.2,3.3,3,silver);
  finish=0;
  const red='#c92b3f',bat=ring(tx,ty,3.2,T+15);
  solid(ring(tx,ty,2.25,T+5),bat,red,true);
  band(bat,ring(tx,ty,2.4,T+16),red,true);cap(ring(tx,ty,2.4,T+16),red,up);
  const dial='#242530';
  rod(ex,ey,T,14,1,dial);
  const ridges=z=>ring(ex,ey,7.5,z,120).map((v,i)=>i%2?
    [ex+(v[0]-ex)*.94,ey+(v[1]-ey)*.94,z]:v);
  const lip=ring(ex,ey,6.8,T+14,120);
  solid(ridges(T+.9),ridges(T+13.4),dial);
  band(ridges(T+13.4),lip,dial);cap(lip,'#30303b',up);
  box(ex,ey+4.25,T+14,1,4.7,.1,ivory,.25);
}

function lid(){
  const outline=(z,i=0)=>rect(W/2,L/2,W-2*i,L-2*i,z,5-i);
  const rim=outline(T-.8),top=outline(T,.8),base=outline(H);
  band(base,rim,ivory,true);band(rim,top,ivory,true);
  const window=rect(ox,gy,ww,wl,H),ledge=rect(ox,gy,ww,wl,T-.8);
  const recess=rect(ox,gy,ww+4,wl+4,T-.8,1.8),frame=rect(ox,gy,ww+5.6,wl+5.6,T,2.6);
  band(window,ledge,'#b3a797',false,true);band(recess,frame,'#d7cdbf',true,true);
  panel([recess,ledge],T-.8,'#e2d9ce',up);
  const holes=[ring(ex,ey,(p.ENCODER_THREAD_D+p.ENCODER_CLEAR)/2,H),
    ring(tx,ty,(p.TOGGLE_THREAD_D+p.TOGGLE_CLEAR)/2,H)];
  const w=p.CAP_W+p.CAP_CLEAR;
  for(const x of keys) holes.push(rect(x,ky,w,w,H));
  for(let i=-2;i<=2;i++) holes.push(rect(px+i*2.4,py,1.2,9-2*abs(i),H));
  for(const loop of holes) band(loop,loop.map(([x,y])=>[x,y,T]),'#91857a',false,true);
  for(const [x,y] of screws){
    holes.push(ring(x,y,p.M3_CLEAR_D/2,H));
    finish=1;
    rod(x,y,H,p.M3_CLEAR_D,p.LID_T,silver);
    band(ring(x,y,p.M3_CLEAR_D/2,T-1.2),ring(x,y,2.9,T),silver,true);
    band(ring(x,y,2.9,T),ring(x,y,2.65,T+.32),silver,true);
    boss(x,y,T+.32,5.3,.03,2.4,.01,silver);
    finish=0;
    rod(x,y,T+.35,2.5,.01,'#414049',6);
  }
  panel([base,window,...holes],H,'#dfd6cc',down);
  finish=4;topMap(face,W/2,L/2,W,L);panel([top,frame,...holes],T,'#ffffff',up);map();finish=0;
}

stand();layer=1;shell();layer=2;electronics();layer=3;controls();layer=4;lid();
const draws=[],data=[];
for(const [texture,group] of batches) for(const [id,vertices] of group){
  draws.push({texture,id,start:data.length/12,count:vertices.length/12,shadow:vertices[11]===-1});
  for(const value of vertices) data.push(value);
}
gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(data),gl.STATIC_DRAW);
batches.clear();data.length=0;
for(const [name,size,offset] of [['position',3,0],['normal',3,3],['color',3,6],['uv',2,9],['finish',1,11]]){
  const index=gl.getAttribLocation(program,name);
  gl.enableVertexAttribArray(index);gl.vertexAttribPointer(index,size,gl.FLOAT,false,48,offset*4);
}

// Azimuth, elevation and initial separation. Internals slides the upper two
// layers out of shot to keep the board visible even when looking straight down.
const presets=[[-48,19,.58],[0,90-p.TILT,0],[-86,9,0],[-14,58,.26],[90,4,.43]];
const stage=$('#stage'),dock=$('.dock'),slider=$('#explode'),output=$('output'),
  views=[...$('#views').children], leaders=$('#leaders'),pins=$('#pins');
const reduced=matchMedia('(prefers-reduced-motion: reduce)');
let yaw=presets[0][0],pitch=presets[0][1],zoom=1,spread=.58,cut=0;
let targetYaw=yaw,targetPitch=pitch,targetZoom=1,targetSpread=spread,targetCut=0;
let hero=true,orbit=false,speed=0,animate=false,labels=true,drag=null,phase=0,start=0,end=0;
const pressed=(button,on)=>button.setAttribute('aria-pressed',String(on));
function select(i){views.forEach((v,j)=>pressed(v,i===j))}
function spin(on){
  orbit=on;pressed($('#orbit'),on);
  if(on){hero=false;select(-1)}
}
function play(on){
  if(on&&targetCut) preset(0);
  animate=on;pressed($('#animate'),on);
  $('#animate span').textContent=on?'Pause':'Animate';
  $('#animate path').setAttribute('d',on?'M5 4h5v16H5ZM14 4h5v16h-5Z':'M5 3l16 9-16 9Z');
  if(on){
    phase=0;start=spread;end=spread>.39?0:.78;
  } else targetSpread=spread;
}
function setSpread(value){
  play(false);targetSpread=value;
  if(targetCut){targetCut=0;select(-1)}
}
function preset(i){
  spin(false);play(false);select(i);hero=i===0;
  const [a,e,s]=presets[i];
  targetYaw=a+360*Math.round((yaw-a)/360);targetPitch=e;
  targetZoom=1;targetCut=i===3?1:0;targetSpread=s;
}
function toggleLabels(){
  labels=!labels;pressed($('#labels'),labels);
  pins.style.opacity=leaders.style.opacity=labels?'1':'0';
}
function reset(){preset(0)}
$('#assembled').onclick=()=>setSpread(0);
$('#exploded').onclick=()=>setSpread(1);
slider.oninput=()=>setSpread(+slider.value/100);
$('#animate').onclick=()=>play(!animate);
$('#orbit').onclick=()=>spin(!orbit);
$('#labels').onclick=toggleLabels;
$('#reset').onclick=canvas.ondblclick=reset;
$('#full').disabled=!document.fullscreenEnabled;
$('#full').onclick=async()=>{
  try{
    if(document.fullscreenElement) await document.exitFullscreen();
    else await stage.requestFullscreen();
  } catch {
    $('#notice').textContent='Full screen is unavailable in this window.';
    setTimeout(()=>$('#notice').textContent='',2500);
  }
};
views.forEach((button,i)=>button.onclick=()=>preset(i));
canvas.onpointerdown=e=>{
  if(e.button!==0||drag) return;
  canvas.setPointerCapture(e.pointerId);
  drag={id:e.pointerId,x:e.clientX,y:e.clientY};spin(false);
};
canvas.onpointermove=e=>{
  if(!drag||drag.id!==e.pointerId) return;
  hero=false;select(-1);
  targetYaw-=(e.clientX-drag.x)*.36;
  targetPitch=clamp(targetPitch+(e.clientY-drag.y)*.31,2,89);
  drag.x=e.clientX;drag.y=e.clientY;
};
canvas.onlostpointercapture=()=>drag=null;
canvas.addEventListener('wheel',e=>{
  if(e.ctrlKey) return;
  e.preventDefault();
  targetZoom=clamp(targetZoom*Math.exp(-.0012*e.deltaY*(e.deltaMode?16:1)),.52,3.8);
},{passive:false});
document.addEventListener('keydown',e=>{
  if(e.metaKey||e.ctrlKey||e.altKey||e.repeat) return;
  const key=e.key.toLowerCase();
  if(key===' '){e.preventDefault();play(!animate)}
  else if(key==='o') spin(!orbit);
  else if(key==='l') toggleLabels();
  else if(key==='r') reset();
  else if(/^[1-5]$/.test(key)) preset(+key-1);
});
reset();pressed($('#labels'),true);
let width,height,room,topMargin,dpr;
function resize(){
  width=stage.clientWidth;height=stage.clientHeight;
  topMargin=width<800?54:15;
  room=max(1,dock.offsetTop-topMargin-12);
  dpr=Math.min(window.devicePixelRatio || 1, 2);
  if(canvas.width!==Math.round(width*dpr)) canvas.width=Math.round(width*dpr);
  if(canvas.height!==Math.round(height*dpr)) canvas.height=Math.round(height*dpr);
  gl.viewport(0,0,canvas.width,canvas.height);
}
const observer=new ResizeObserver(resize);
observer.observe(stage);observer.observe(dock);resize();

const layers=[
  ['Desk stand',p.TILT+'° · Oxblood',-1,.85,[-11,-6,0,W+11,137,54]],
  ['Base shell',H+' mm · Charcoal',1,.70,[0,0,0,W,L,H]],
  ['Electronics','Dabao + SSD1309',-1,.47,[bx,by,B,ox+p.OLED_W/2,oy+p.OLED_L/2,O+14]],
  ['Panel controls','Dial · Keys · STOP',1,.34,[ex-8,ky-8,K,tx+7,ky+8,T+16]],
  ['Faceplate',p.LID_T+' mm · Ivory',-1,.14,[0,0,H,W,L,T]]
];
const svgNode=name=>leaders.appendChild(document.createElementNS(leaders.namespaceURI,name));
const callouts=layers.map(([title,detail,side,row,bounds],i)=>{
  const pin=pins.appendChild(document.createElement('div'));
  pin.className='pin'+(side<0?' left':'');
  pin.appendChild(document.createElement('i')).textContent='0'+(5-i);
  const label=pin.appendChild(document.createElement('span'));
  label.appendChild(document.createElement('b')).textContent=title;
  label.appendChild(document.createElement('small')).textContent=detail;
  const path=svgNode('path'),dot=svgNode('circle');dot.setAttribute('r',3.8);
  const [x,y,z,u,v,w]=bounds,corners=[];
  for(const a of [x,u]) for(const b of [y,v]) for(const c of [z,w])
    corners.push(i?seat([a,b,c]):[a,b,c]);
  return {pin,path,dot,side,row,corners};
});
const spring=(a,b,k,dt)=>reduced.matches||abs(a-b)<.00001?b:b+(a-b)*Math.exp(-k*dt);
function update(dt){
  if(animate){
    phase+=dt;
    const t=min(1,phase/3.5);
    targetSpread=start+(end-start)*t*t*t*(10+t*(-15+6*t));
    if(phase>5.6){phase=0;start=end;end=end===0?.78:0}
  }
  speed=spring(speed,orbit?8:0,4,dt);
  if(orbit) targetYaw+=speed*dt;
  spread=spring(spread,targetSpread,animate?12:7,dt);
  // Move closer to the window normal for the assembled beat of the hero shot.
  if(hero){
    const t=clamp(1-spread/.52,0,1),reveal=t*t*(3-2*t);
    targetYaw=presets[0][0]+360*Math.round((yaw-presets[0][0])/360)+21*reveal;
    targetPitch=presets[0][1]+40*reveal;
  }
  yaw=spring(yaw,targetYaw,drag?19:7,dt);
  pitch=spring(pitch,targetPitch,drag?19:7,dt);
  cut=spring(cut,targetCut,5,dt);
  zoom=spring(zoom,targetZoom,11,dt);
  const pct=Math.round((animate?spread:targetSpread)*100);
  if(slider.style.getPropertyValue('--amount')!==pct+'%'){
    slider.value=pct;output.textContent=pct+'%';slider.style.setProperty('--amount',pct+'%');
    pressed($('#assembled'),pct===0);pressed($('#exploded'),pct===100);
  }
}
function draw(time,moved){
  const a=yaw*rad,e=pitch*rad;
  const view=[sin(a)*cos(e),-cos(a)*cos(e),sin(e)];
  const right=[cos(a),sin(a),0],vertical=cross(view,right);
  const shifts=[ [0,0,-72*spread], [0,0,0], rotate([0,0,126*spread]),
    rotate([0,0,203*spread]), rotate([0,0,316*spread]) ];
  const offsets=shifts.map(v=>[dot(v,right),dot(v,vertical)]);
  let left=Infinity,bottom=Infinity,rightmost=-Infinity,highest=-Infinity;
  for(const [i,{corners}] of callouts.entries()){
    for(const point of corners){
      const x=dot(point,right)+offsets[i][0],y=dot(point,vertical)+offsets[i][1];
      left=min(left,x);rightmost=max(rightmost,x);bottom=min(bottom,y);highest=max(highest,y);
    }
  }
  // Frame the assembly independently of the shadow plane and annotation text.
  const scale=zoom*min(room*.95/(highest-bottom),width*(width<800 ? .71 : width<1250 ? .57 : .66)/(rightmost-left));
  const cx=width/2-scale*(left+rightmost)/2,cy=topMargin+room/2+scale*(bottom+highest)/2;
  const matrix=[];
  for(let i=0;i<3;i++) matrix.push(right[i]*2*scale/width,vertical[i]*2*scale/height,-view[i]/800,0);
  matrix.push(2*cx/width-1,1-2*cy/height,0,1);
  gl.uniformMatrix4fv(projection,false,matrix);
  gl.uniform3fv(eye,view);gl.uniform1f(amount,spread);
  gl.uniform1f(glow,reduced.matches?1.06:1.06+.045*sin(time*.002));
  gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
  for(const {texture,id,start,count,shadow} of draws){
    if(id>2&&cut>.999) continue;
    if(shadow) gl.enable(gl.BLEND);
    const delta=shifts[id];
    gl.uniform3fv(shift,id>2?delta.map((s,i)=>s+right[i]*cut*(width/scale+180)):delta);
    gl.bindTexture(gl.TEXTURE_2D,texture);
    gl.drawArrays(gl.TRIANGLES,start,count);
    if(shadow) gl.disable(gl.BLEND);
  }
  if(!labels||!moved) return;
  const span=min(width/2-(width>1020?190:160),max(248,(rightmost-left)*scale*.54+40));
  for(const [i,{pin,path,dot:circle,side,row}] of callouts.entries()){
    const across=Math.tanh(5*cos(a)*side),along=Math.tanh(5*sin(a)*side);
    const elevation=clamp(dot(view,rotate(up)),0,1);
    const anchor=[
      [W/2+across*(W/2+5),122,16],
      [W/2+across*(W/2-12),L/2+along*L/2,H*.55],
      [ox+across*32,oy,O+1],
      [(tx+ex)/2+Math.tanh(9*cos(a))*(tx-ex)/2,ty,T+8],
      [W/2+across*(W/2-10),L/2+(along+elevation*(1-abs(along)))*(L/2-15),T]
    ][i];
    const v=i?seat(anchor):anchor;
    const x=cx+scale*(dot(v,right)+offsets[i][0]),y=cy-scale*(dot(v,vertical)+offsets[i][1]);
    const narrow=width<800;
    const endX=width/2+side*(narrow?width*.326:span);
    const stacked=clamp(1-spread*3,0,1);
    const level=clamp((y-topMargin)/room,.1,.9);
    const track=.34+stacked*(i===0||i===1 ? .06 : .43);
    const endY=topMargin+room*(row+(level-row)*track);
    const visible=(i===0||i===1)?1-stacked*clamp((elevation-.82)*7,0,1):1;
    const fade=visible*(i>2?max(0,1-6*cut):1)*(i===2?min(1,spread*6+cut):1);
    pin.style.opacity=path.style.opacity=circle.style.opacity=fade;
    const labelX=narrow?width/2+side*width*.397:endX+side*9;
    pin.style.transform='translate('+labelX+'px,'+endY+'px) translate('+(narrow?'-50%':side<0?'-100%':'0')+',-50%)';
    path.setAttribute('d','M'+x+' '+y+' L'+(endX-side*abs(x-endX)*.53)+' '+endY+' H'+endX);
    circle.setAttribute('cx',x);circle.setAttribute('cy',y);
  }
}
let previous=performance.now(),lastDraw=-Infinity,lastPose=[];

function frame(now){
  const dt=clamp((now-previous)/1000,0,.1);previous=now;
  update(dt);
  const pose=[yaw,pitch,spread,zoom,cut,width,height,room,dpr,labels];
  const moved=pose.some((v,i)=>v!==lastPose[i]);
  // At rest only the slow OLED pulse needs a refresh.
  if(moved||(!reduced.matches&&now-lastDraw>=80)){
    draw(now,moved);lastPose=pose;lastDraw=now;
  }
  requestAnimationFrame(frame);
}
frame(previous);
}
</script>
</body>
</html>
"""


def main():
    p = load_params(SCAD.read_text())
    groups = layer_groups(p)
    plan_w, plan_h = p["CASE_W"] + 34, p["CASE_L"] + 30
    sec_w, sec_h = p["CASE_L"] + 88, 76
    table = components_table(p)
    checks_html = "\n".join(
        f'<li class="{"bad" if not ok else ""}">{msg}</li>'
        for ok, msg in checks(p)
    )
    params = {name: v for name, v in p.items() if isinstance(v, (int, float))}
    page = (
        PAGE.replace("__LOCKUP__", LOCKUP_PATHS)
        .replace("__ANGLE__", fmt(p["TILT"]))
        .replace("__PARAMS__", json.dumps(params, allow_nan=False, separators=(",", ":")))
        .replace("__TABLE__", table)
        .replace("__CHECKS__", checks_html)
    )
    (HERE / "exploded.html").write_text(page)

    # Static submission sheet: iso at 68% + faceplate + side section
    shifted = [f'<g transform="translate(0,{f1(-sh * 0.68)})">{markup}</g>' for _, sh, markup in groups]
    x0s, y0s, x1s, y1s = iso_bounds(p, 0.68)
    iso_w, iso_h = x1s - x0s, y1s - y0s
    total_w = max(iso_w, plan_w + sec_w + 10)
    total_h = iso_h + max(plan_h, sec_h) + 46
    sheet = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {fmt(total_w)} {fmt(total_h)}" '
        f'font-family="Courier New,monospace">'
        f'<rect x="0" y="0" width="{fmt(total_w)}" height="{fmt(total_h)}" fill="{IVORY}"/>'
        f'<rect x="0" y="0" width="{fmt(total_w)}" height="3" fill="{OXBLOOD}"/>'
        f'<text x="10" y="15" font-size="7.2" font-weight="bold" fill="{INK}">SIGNET HERO v3 ENCLOSURE — EXPLODED (PARAMETRIC · FIT PENDING ON SILICON)</text>'
        f'<g transform="translate({f1(-x0s + (total_w - iso_w) / 2)},{f1(-y0s + 22)})">{"".join(shifted)}</g>'
        f'<g transform="translate(10,{f1(iso_h + 30)})">{plan_svg(p)}</g>'
        f'<g transform="translate({f1(plan_w + 16)},{f1(iso_h + 44)})">{section_svg(p)}</g>'
        f'</svg>'
    )
    (HERE / "exploded.svg").write_text(sheet)
    print(
        f"Hero v3 exploded.html + exploded.svg written · "
        f"CASE={fmt(p['CASE_W'])}x{fmt(p['CASE_L'])}x{fmt(p['TOTAL_H'])} mm · "
        f"OLED headroom={fmt(p['OLED_HEADROOM'])} mm · Dabao headroom={fmt(p['DABAO_HEADROOM'])} mm"
    )


if __name__ == "__main__":
    main()

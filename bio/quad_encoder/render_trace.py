#!/usr/bin/env python3
"""Check and render the GPIO and FIFO signals captured by Baochip bio-sim."""

import argparse
from dataclasses import dataclass
from pathlib import Path
import re
from xml.sax.saxutils import escape


PS_PER_US = 1_000_000
BIO = "TOP.bio_bdma_wrapper.bio_bdma"
SIGNALS = {
    "TOP.gpio_in": "gpio",
    f"{BIO}.mach_regfifo_wr[0]": "write",
    f"{BIO}.regfifo_wdata[0]": "data",
    f"{BIO}.regfifo_level[0]": "level",
    f"{BIO}.trap": "trap",
}
DELTAS = [1, 1, -1]
A, B = 26, 25


@dataclass
class Trace:
    gpio: list[tuple[int, int]]
    pushes: list[tuple[int, int]]


def vcd_changes(path):
    """Yield grouped changes to the selected signals from fst2vcd's VCD."""
    scopes = []
    codes = {}
    with path.open(encoding="ascii") as vcd:
        for line in vcd:
            fields = line.split()
            if not fields:
                continue
            if fields[0] == "$scope":
                scopes.append(fields[2])
            elif fields[0] == "$upscope":
                scopes.pop()
            elif fields[0] == "$var":
                signal = SIGNALS.get(".".join([*scopes, fields[4]]))
                if signal:
                    codes[fields[3]] = signal
            elif fields[0] == "$timescale":
                if next(vcd).strip() != "1ps":
                    raise ValueError(f"{path}: expected a 1 ps VCD timescale")
            elif fields[0] == "$enddefinitions":
                break
        if set(codes.values()) != set(SIGNALS.values()):
            raise ValueError(f"{path}: missing expected BIO RTL signals")

        time = 0
        changes = {}
        for line in vcd:
            value = line.strip()
            if value.startswith("#"):
                if changes:
                    yield time, changes
                    changes = {}
                time = int(value[1:])
            elif value and value[0] in "b01xXzZ":
                bits, code = value[1:].split() if value[0] == "b" else (value[0], value[1:])
                if code in codes:
                    changes[codes[code]] = int(bits, 2)
        if changes:
            yield time, changes


def read_trace(path, log_path, debounce_samples):
    gpio, pushes, init_words = [], [], []
    state = {}
    for time, changes in vcd_changes(path):
        if "gpio" in changes:
            gpio.append((time, changes["gpio"]))
        # A push takes effect when the level rises on the edge after Core 0
        # drives the FIFO0 write bit. Host initialization uses the same FIFO.
        if changes.get("level", 0) == state.get("level", 0) + 1:
            word = state["data"]
            if state["write"] & 1:
                delta = word - (1 << 32) if word & (1 << 31) else word
                pushes.append((time, delta))
            else:
                init_words.append(word)
        state.update(changes)
        if state.get("trap", 0) & 1:
            raise ValueError(f"{path}: BIO Core 0 trapped at {time} ps")

    if init_words != [A, B, debounce_samples]:
        raise ValueError(f"{path}: expected FIFO0 initialization [26, 25, {debounce_samples}]")

    log = log_path.read_text(encoding="ascii")
    drained = re.findall(r"^\[fifo_drain\]\s+\[\d+\] = 0x([0-9a-f]{8})", log, re.MULTILINE)
    if (
        drained != [f"{delta & 0xFFFFFFFF:08x}" for delta in DELTAS]
        or "[fifo_drain] bank 0 level=3, reading 3" not in log
        or "actual=10000000 Hz" not in log
        or not re.search(r"^\[done\].*\(34000 cycles\)$", log, re.MULTILINE)
        or [delta for _, delta in pushes] != DELTAS
    ):
        raise ValueError(f"{path}: expected a full 10 MHz run with three matching FIFO0 pushes and reads")
    return Trace(gpio, pushes)


def edge_times(gpio, start, stop, state):
    return [
        time for time, pins in gpio
        if start * PS_PER_US < time < stop * PS_PER_US and (pins >> B) & 3 == state
    ]


def check_bounce(baseline, control):
    """Each expected push follows its own final edge, with no extra pushes."""
    if baseline.gpio != control.gpio:
        raise ValueError("the two runs must use the same GPIO stimulus")
    pulsed, settled = edge_times(baseline.gpio, 16.5, 17.4, 0)
    recovered, = edge_times(baseline.gpio, 16.5, 17.4, 2)
    clean_end, = edge_times(baseline.gpio, 30, 31, 0)
    ccw_end, = edge_times(baseline.gpio, 40, 41, 0)

    windows = [(settled, 20), (clean_end, 33), (ccw_end, 44)]
    if any(
        not start < time < stop * PS_PER_US
        for (time, _), (start, stop) in zip(baseline.pushes, windows)
    ):
        raise ValueError("the four-sample run wrote FIFO0 outside a settled detent window")
    if not pulsed < control.pushes[0][0] < settled:
        raise ValueError("the one-sample run did not demonstrate a premature write")
    if any(
        not start < time < stop * PS_PER_US
        for (time, _), (start, stop) in zip(control.pushes[1:], windows[1:])
    ):
        raise ValueError("the one-sample run wrote FIFO0 during noise or an illegal transition")
    return pulsed, recovered, settled


def label(x, y, value, css="label", anchor="start"):
    return f'<text x="{x:.2f}" y="{y}" class="{css}" text-anchor="{anchor}">{escape(value)}</text>'


def scale(start, stop):
    return lambda time: 182 + (time / PS_PER_US - start) * 904 / (stop - start)


def waveform(gpio, pin, left, right, x, high, low, css):
    start, end = round(left * PS_PER_US), round(right * PS_PER_US)
    pins = next(value for time, value in reversed(gpio) if time <= start)
    bit = (pins >> pin) & 1
    path = f"M{x(start):.2f} {high if bit else low}"
    for time, pins in gpio:
        new_bit = (pins >> pin) & 1
        if start < time < end and new_bit != bit:
            bit = new_bit
            path += f"H{x(time):.2f}V{high if bit else low}"
    return f'<path d="{path}H{x(end):.2f}" class="{css} wave"/>'


def grid(x, ticks, top, bottom):
    lines = []
    for tick in ticks:
        where = x(tick * PS_PER_US)
        lines.append(f'<path d="M{where:.2f} {top}V{bottom}" class="grid"/>')
        suffix = " µs" if tick == ticks[-1] else ""
        lines.append(label(where, bottom + 17, f"{tick:g}{suffix}", "tick", "middle"))
    return lines


def push(time, delta, x, y, css):
    where = x(time)
    return [
        f'<path d="M{where:.2f} {y}v-12" class="{css} marker"/>',
        f'<circle cx="{where:.2f}" cy="{y - 12}" r="4" class="{css} dot"/>',
        label(where + 9, y - 8, f"{delta:+d}  ·  {time / PS_PER_US:.2f} µs".replace("-", "−"), css),
    ]


def render(baseline, control, pulse):
    x = scale(8, 58)
    zoom = scale(16.4, 18.2)
    out = ['''<svg xmlns="http://www.w3.org/2000/svg" width="1136" height="565" viewBox="0 0 1136 565"
 role="img" aria-labelledby="title desc">
<title id="title">Signet quadrature decoder running on simulated Baochip-1x BIO Core 0</title>
<desc id="desc">GPIO A and B produce three FIFO0 writes: twice clockwise and once counterclockwise.
Four-sample debounce lets the first clockwise detent settle before writing +1.
With one sample the same input triggers +1 prematurely. The noise burst and two-bit jumps produce no writes.</desc>
<style>
  text { font: 14px system-ui,sans-serif; fill: #dfe9f5 }
  .title { font-size: 30px; font-weight: 700; fill: #f5f9ff }
  .meta { font-size: 13px; fill: #a9bdd3 }
  .section { font-size: 17px; font-weight: 650; fill: #f5f9ff }
  .phase { font-size: 13px; fill: #becce0 }
  .tick { font: 12px ui-monospace,monospace; fill: #a9bdd3 }
  .a { fill: #a6b8ff; color: #a6b8ff }
  .b { fill: #ffcf88; color: #ffcf88 }
  .good { fill: #7ae8c2; color: #7ae8c2 }
  .early { fill: #ffb2a5; color: #ffb2a5 }
  .wave,.marker { fill: none; stroke: currentColor; stroke-width: 2 }
  .grid { fill: none; stroke: #253a54 }
</style>
<rect width="1136" height="565" rx="16" fill="#0c1728"/>
<rect x="20" y="104" width="1096" height="222" rx="10" fill="#132239"/>
<rect x="20" y="339" width="1096" height="204" rx="10" fill="#132239"/>''']
    out += [
        label(32, 30, "BAOCHIP-1X BIO CORE 0  /  RTL SIMULATION", "meta"),
        label(32, 62, "Four valid edges become one detent", "title"),
        label(32, 86, "Checked-in Dabao firmware · 700 MHz fabric · 10 MHz sample quantum · 4 consecutive samples"),
    ]
    for start, stop, text in [
        (8, 19.8, "Clockwise with bounce"),
        (19.8, 23.4, "Noise"),
        (23.4, 33, "Clean clockwise"),
        (33, 43.8, "Counterclockwise"),
        (43.8, 58, "Two illegal 11 → 00 jumps"),
    ]:
        left, right = x(start * PS_PER_US), x(stop * PS_PER_US)
        out.append(f'<rect x="{left:.2f}" y="129" width="{right-left:.2f}" height="26" fill="#1c304a" stroke="#132239"/>')
        out.append(label((left + right) / 2, 147, text, "phase", "middle"))

    out += grid(x, range(8, 59, 5), 156, 276)
    out += [
        label(37, 187, "ENC A  ·  BIO26", "a"),
        label(37, 227, "ENC B  ·  BIO25", "b"),
        label(37, 268, "RX FIFO0 push", "good"),
        waveform(baseline.gpio, A, 8, 58, x, 170, 192, "a"),
        waveform(baseline.gpio, B, 8, 58, x, 210, 232, "b"),
        '<path d="M182 264H1086" class="grid"/>',
    ]
    for time, delta in baseline.pushes:
        out += push(time, delta, x, 264, "good")
    out += [
        label(37, 311, "The noise burst and the two illegal jumps produce zero FIFO0 writes.", "meta"),
        label(37, 367, "A closer look at the first clockwise detent", "section"),
        label(37, 390, "Only the debounce threshold changes between runs. Both host drains read +1, +1, −1.", "meta"),
    ]
    out += grid(zoom, [16.4, 16.7, 17.0, 17.3, 17.6, 17.9, 18.2], 412, 514)
    pulsed, recovered, settled = pulse
    out += [
        f'<rect x="{zoom(pulsed):.2f}" y="413" width="{zoom(recovered)-zoom(pulsed):.2f}" height="33" fill="#47384d"/>',
        label((zoom(pulsed) + zoom(recovered)) / 2, 409,
              f"{(recovered - pulsed) / 1000:.0f} ns pulse", "phase", "middle"),
        label(zoom(settled), 409, "Final edge", "phase", "middle"),
        f'<path d="M{zoom(settled):.2f} 413V508" class="grid" stroke-dasharray="3 3"/>',
        label(37, 438, "ENC A  ·  BIO26", "a"),
        label(37, 471, "4 samples", "good"),
        label(37, 500, "1 sample", "early"),
        waveform(baseline.gpio, A, 16.4, 18.2, zoom, 422, 442, "a"),
        '<path d="M182 467H1086M182 496H1086" class="grid"/>',
    ]
    out += push(*baseline.pushes[0], zoom, 467, "good")
    out += push(*control.pushes[0], zoom, 496, "early")
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline_vcd", "baseline_log", "control_vcd", "control_log", "svg"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    try:
        baseline = read_trace(args.baseline_vcd, args.baseline_log, debounce_samples=4)
        control = read_trace(args.control_vcd, args.control_log, debounce_samples=1)
        pulse = check_bounce(baseline, control)
    except ValueError as error:
        parser.exit(1, f"{error}\n")

    args.svg.write_text(render(baseline, control, pulse), encoding="utf-8")
    print(f"PASS: FIFO0 {DELTAS}, no Core 0 trap, premature write only in the one-sample run")
    print(f"Waveform summary: {args.svg}")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Read live serial output from CrossBar Dabao over USB-CDC (/dev/ttyACM0).

Pure Python stdlib (zero pip dependencies). Handles transient disconnects
while the Dabao re-enumerates after pressing PROG or RESET.
"""

import argparse
import os
import select
import sys
import termios
import time


def open_serial(port: str, baud: int) -> int:
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    attrs = termios.tcgetattr(fd)
    attrs[0] = 0
    attrs[1] = 0
    attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
    attrs[3] = 0
    speed = getattr(termios, f"B{baud}", termios.B115200)
    attrs[4] = speed
    attrs[5] = speed
    termios.tcsetattr(fd, termios.TCSANOW, attrs)
    return fd


def main() -> int:
    parser = argparse.ArgumentParser(description="Peek live Dabao USB-CDC logs")
    parser.add_argument("--port", default="/dev/ttyACM0", help="Serial device path")
    parser.add_argument("--seconds", type=float, default=5.0, help="Capture window in seconds")
    parser.add_argument("--baud", type=int, default=115200, help="Baud rate (default 115200)")
    parser.add_argument("--send", default=None, help="Optional line to send before reading")
    args = parser.parse_args()

    deadline = time.monotonic() + args.seconds
    fd = None
    sent = False
    received_any = False

    try:
        while time.monotonic() < deadline:
            if fd is None:
                if not os.path.exists(args.port):
                    time.sleep(0.15)
                    continue
                try:
                    fd = open_serial(args.port, args.baud)
                except OSError:
                    time.sleep(0.15)
                    continue

            if args.send is not None and not sent:
                os.write(fd, (args.send + "\r\n").encode("utf-8"))
                sent = True

            remaining = max(0.05, min(0.2, deadline - time.monotonic()))
            try:
                ready, _, _ = select.select([fd], [], [], remaining)
            except OSError:
                os.close(fd)
                fd = None
                continue

            if ready:
                try:
                    chunk = os.read(fd, 4096)
                except OSError:
                    os.close(fd)
                    fd = None
                    continue
                if not chunk:
                    os.close(fd)
                    fd = None
                    time.sleep(0.15)
                    continue
                received_any = True
                sys.stdout.write(chunk.decode("utf-8", errors="replace"))
                sys.stdout.flush()
    finally:
        if fd is not None:
            try:
                os.close(fd)
            except OSError:
                pass

    if not received_any:
        sys.stderr.write(f"[serial_peek] no bytes received on {args.port} within {args.seconds:.1f}s\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

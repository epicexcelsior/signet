"""Check the PID layout used by Signet's keystore ACL in a trusted xtask build.

The loader appends detached IniF tags to the system tags and assigns PIDs from
2 in order (loader/src/{args,phase1,phase2}.rs). The detached PNam table starts
its numbering at 1 again. This checks build drift, not firmware authenticity.
"""

import struct
import sys
from pathlib import Path

SERVICES = ("xous-ticktimer", "keystore", "xous-log", "xous-names", "usb-bao1x", "bao1x-hal-service")
APPS = ("signet-comms", "signet-vault")


def check_layout(directory, stem, names):
    # Compare the signed image to the actual 256-byte UF2 payloads, excluding
    # only padding in the final block. Dabao prepends a 768-byte signing block.
    image = (directory / f"{stem}.img").read_bytes()
    uf2 = (directory / f"{stem}.uf2").read_bytes()
    if len(uf2) != ((len(image) + 255) // 256) * 512:
        raise ValueError(f"{stem}: unexpected UF2 length")
    for pos in range(0, len(image), 256):
        block = pos * 2
        data = image[pos:pos + 256]
        address, size, index = struct.unpack_from("<III", uf2, block + 12)
        if pos == 0:
            base = address
        if (address, size, index) != (base + pos, 256, pos // 256) or (
            uf2[block + 32:block + 32 + len(data)] != data
        ):
            raise ValueError(f"{stem}: UF2 mismatch at offset {pos}")

    args = image[768:]
    end = struct.unpack_from("<I", args, 8)[0] * 4
    if args[:4] != b"XArg" or end > len(args):
        raise ValueError(f"{stem}: invalid Xous argument header")
    entries, tables = [], []
    offset = 0
    while offset < end:
        tag, _, words = struct.unpack_from("<4sHH", args, offset)
        offset += 8
        data = args[offset:offset + words * 4]
        offset += words * 4
        if offset > end or tag in (b"IniE", b"IniS"):
            raise ValueError(f"{stem}: unexpected boot layout")
        if tag == b"IniF":
            entries.append(struct.unpack_from("<II", data))
        elif tag == b"PNam":
            tables.append(data)

    # tools/src/tags/pnam.rs uses little-endian IDs and word-padded names.
    processes = ("kernel", *names) if stem == "xous" else names
    expected = b"".join(
        struct.pack("<II", pid, len(name)) + name.encode("ascii") + bytes(-len(name) % 4)
        for pid, name in enumerate(processes, 1)
    )
    if tables != [expected] or len(entries) != len(names) or entries != sorted(entries):
        raise ValueError(f"{stem}: unexpected PID order or process count")
    for name, (_, entry) in zip(names, entries):
        elf = (directory / name).read_bytes()
        if elf[:6] != b"\x7fELF\x01\x01" or struct.unpack_from("<I", elf, 24)[0] != entry:
            raise ValueError(f"{stem}: IniF entry differs from {name}")


if __name__ == "__main__":
    try:
        root = Path(sys.argv[1])
        check_layout(root, "xous", SERVICES)
        check_layout(root, "apps", APPS)
        if 2 + len(SERVICES) + APPS.index("signet-vault") != 9:
            raise ValueError("review the Signet keystore PID rule")
    except (OSError, ValueError, struct.error) as error:
        sys.exit(f"Refusing unverified Signet build: {error}")
    print("Verified Xous boot layout: signet-comms PID 8, signet-vault PID 9")

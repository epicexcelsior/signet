#!/usr/bin/env python3
"""Check both temporary Xous patches and run their host-testable ACL policy."""
from pathlib import Path
import subprocess
import tempfile

REPO_ROOT = Path(__file__).resolve().parents[2]
PATCH_DIR = Path(__file__).resolve().parent
XOUS = REPO_ROOT / "_refs/xous-core"
PATCHES = [PATCH_DIR / "dabao-usb-irq-mask.patch", PATCH_DIR / "dabao-keystore-acl.patch"]
subprocess.run(
    ["git", "-C", str(XOUS), "apply", "--check", *(str(p) for p in PATCHES)],
    check=True,
)

# Extract the exact new module from the patch, so tests cannot drift from the
# source that flash_dabao.sh will stage. Existing Xous sources remain untouched.
lines = PATCHES[1].read_text().splitlines(keepends=True)
start = lines.index("+++ b/services/keystore/src/signet_acl.rs\n") + 1
module = []
for line in lines[start:]:
    if line.startswith("--- "):
        break
    if line.startswith("+"):
        module.append(line[1:])
assert module, "ACL policy module missing from patch"
with tempfile.TemporaryDirectory(prefix="signet-acl-tests-") as temp:
    source = Path(temp) / "signet_acl.rs"
    binary = Path(temp) / "signet-acl-tests"
    source.write_text("".join(module))
    subprocess.run(["rustfmt", "--check", "--edition", "2021", str(source)], check=True)
    subprocess.run(["rustc", "--edition", "2021", "--test", str(source), "-o", str(binary)], check=True)
    subprocess.run([str(binary)], check=True)
print("Both Xous patches apply cleanly; ACL policy tests passed.")

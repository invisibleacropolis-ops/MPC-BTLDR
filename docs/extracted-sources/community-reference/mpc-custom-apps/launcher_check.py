#!/usr/bin/env python3
"""Check a launcher folder (<drive>/Launchers/<id>/) against spec/takeover-launchers.md.

    launcher_check.py FOLDER [FOLDER ...] [--strict] [--json]

Exit 0: no errors (and no warnings with --strict). Exit 1: errors. Exit 2: bad usage.
Rules marked [measured] come from the Live III on MPC 3.11 (spec/takeover-launchers.md section 2); the rest are ours.
"""
import argparse
import json
import os
import struct
import sys

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
ELF_MAGIC = b"\x7fELF"
KNOWN_KEYS = {"name", "file32", "file64"}
GUESSED_KEYS = {"file", "exec", "script", "command", "run", "main"}  # [measured] none of these gives a tile
ICON_SIZES = (70, 96)  # [measured] both show correctly; limits unknown


class Report:
    def __init__(self, folder):
        self.folder, self.errors, self.warnings = folder, [], []

    def error(self, code, text):
        self.errors.append({"code": code, "text": text})

    def warn(self, code, text):
        self.warnings.append({"code": code, "text": text})

    def as_dict(self):
        return {"folder": self.folder, "errors": self.errors, "warnings": self.warnings, "ok": not self.errors}


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    if len(head) < 24 or head[:8] != PNG_MAGIC or head[12:16] != b"IHDR":
        return None
    return struct.unpack(">II", head[16:24])


def inside(folder, name):
    """The file a key names, if it stays inside the folder (no absolute path, no ..)."""
    if not isinstance(name, str) or not name or os.path.isabs(name):
        return None
    full = os.path.normpath(os.path.join(folder, name))
    root = os.path.normpath(folder)
    return full if full == root or full.startswith(root + os.sep) else None


def check_program(rep, folder, key, name):
    full = inside(folder, name)
    if full is None:
        rep.error("program-path", f"{key}: {name!r} must be a file name inside the folder (no absolute path, no ..)")
        return
    if not os.path.isfile(full):
        rep.error("program-missing", f"{key}: {name!r} does not exist in the folder")
        return
    with open(full, "rb") as f:
        head = f.read(4096)
    if name.endswith(".sh"):  # [measured] a .sh is run as /bin/sh FILE
        text = head.decode("utf-8", "replace")
        if "\r\n" in text:
            rep.warn("crlf", f"{name}: has CRLF line endings; /bin/sh will choke on them")
        check_script(rep, name, full)
        return
    if head[:4] != ELF_MAGIC and not head.startswith(b"#!"):  # [measured] other files are executed directly
        rep.error("program-kind", f"{key}: {name!r} is not a script with a #! line or an ELF binary, so it cannot be executed")
    if not os.access(full, os.X_OK):
        rep.warn("program-exec", f"{name}: not executable here (fine on exFAT, where every file is; needed on ext4)")


def check_script(rep, name, path):
    text = open(path, "rb").read().decode("utf-8", "replace")
    lines = [l.strip() for l in text.splitlines() if l.strip() and not l.strip().startswith("#")]
    body = "\n".join(lines)
    hands_off = any(w in body for w in ("mpc-launch", "systemd-run"))  # an own unit: it outlives the tile and restores MPC
    if "systemctl stop acvs" in body and not hands_off:
        rep.warn("tile-unit",
                 f"{name}: stops MPC but does not hand the app to its own unit (mpc-launch or systemd-run); "
                 "children die when the tile's script exits, and MPC would not be restarted")
    for bad in ("kill -9", "kill -KILL", "killall", "pkill"):
        if bad in body:
            rep.warn("unclean-stop", f"{name}: {bad!r}: a crashed MPC makes recovery switch Launchers off; stop it with `systemctl stop acvs`")


def check(folder):
    rep = Report(folder)
    if not os.path.isdir(folder):
        rep.error("folder", "not a folder")
        return rep
    path = os.path.join(folder, "launcher.json")
    if not os.path.isfile(path):
        rep.error("json-missing", "launcher.json is missing")
        return rep
    try:
        data = json.load(open(path, encoding="utf-8"))
    except (ValueError, UnicodeDecodeError) as e:
        rep.error("json-invalid", f"launcher.json is not valid JSON: {e}")
        return rep
    if not isinstance(data, dict):
        rep.error("json-shape", "launcher.json must be an object")
        return rep

    name = data.get("name")  # [measured] required; the label comes from it, not from the folder name
    if not isinstance(name, str) or not name.strip():
        rep.error("name", "\"name\" is required (a non-empty string): without it no tile appears")

    keys = [k for k in ("file32", "file64") if k in data]
    if not keys:
        rep.error("arch-key", "needs \"file64\" (64-bit devices) and, for 32-bit ones, \"file32\"")
    elif "file64" not in data:  # [measured] file32 alone gives no tile on a 64-bit unit
        rep.error("arch-key", "\"file64\" is required for 64-bit devices such as the Live III: with only \"file32\" no tile appears")
    elif "file32" not in data:
        rep.warn("arch-32", "no \"file32\": the app will not show on 32-bit devices (Gen1, Force). The key is assumed, not measured")
    for k in keys:
        check_program(rep, folder, k, data[k])

    for k in sorted(set(data) - KNOWN_KEYS):
        if k in GUESSED_KEYS:
            rep.warn("key-ignored", f"{k!r} did not give a tile in our preview-build test (Akai's docs say `file` is valid); give file64 and file32")
        elif k.startswith(("macos-", "windows-", "linux-")):
            rep.warn("key-desktop", f"{k!r} is for the desktop build; ignored on the device")
        else:
            rep.warn("key-unknown", f"{k!r} is not a known key")

    icon = os.path.join(folder, "button.png")
    if not os.path.isfile(icon):
        rep.warn("icon-missing", "button.png is missing: the tile has no picture")
    else:
        size = png_size(icon)
        if size is None:
            rep.error("icon-png", "button.png is not a PNG file")
        elif size[0] != size[1] or size[0] not in ICON_SIZES:
            rep.warn("icon-size", f"button.png is {size[0]}x{size[1]}; 70x70 and 96x96 are known to show correctly, limits are unknown")
    return rep


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("folders", nargs="+")
    ap.add_argument("--strict", action="store_true", help="warnings count as failures")
    ap.add_argument("--json", action="store_true", help="print a JSON list instead of text")
    args = ap.parse_args(argv)
    reports = [check(f) for f in args.folders]
    failed = any(r.errors or (args.strict and r.warnings) for r in reports)
    if args.json:
        print(json.dumps([r.as_dict() for r in reports], indent=1))
    else:
        for r in reports:
            print(f"{r.folder}: {'FAIL' if r.errors else 'ok'}")
            for e in r.errors:
                print(f"  error   [{e['code']}] {e['text']}")
            for w in r.warnings:
                print(f"  warning [{w['code']}] {w['text']}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

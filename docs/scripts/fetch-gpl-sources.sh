#!/usr/bin/env bash
# Fetch official inMusic GPL source archives for Akai MPC One (Gen 2) (branch: mpc-g2/3.10)
# directly via GitHub's Git LFS Batch API (no git-lfs installation required).
#
# Usage:
#   ./docs/scripts/fetch-gpl-sources.sh            # Download core set (u-boot, linux, edisksd, libubootenv, alsa-state, base-files)
#   ./docs/scripts/fetch-gpl-sources.sh <pkg> ...  # Download specific package name substring(s), e.g. systemd busybox alsa-lib

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT_DIR="${OUT_DIR:-$(cd "$SCRIPT_DIR/.." && pwd)/downloads/gpl-archives}"
BRANCH="mpc-g2/3.10"
REPO="inmusic-software/az0x-open-source"

mkdir -p "$OUT_DIR"

python3 - "$REPO" "$BRANCH" "$OUT_DIR" "$@" <<'PY'
import sys, os, json, hashlib, urllib.request

repo, branch, out_dir = sys.argv[1], sys.argv[2], sys.argv[3]
filters = sys.argv[4:]

if not filters:
    filters = [
        "u-boot-imb-",
        "linux-imb-",
        "edisksd-",
        "libubootenv-",
        "alsa-state-",
        "base-files-",
    ]

headers = {"User-Agent": "MPC-BTLDR-GPL-Fetcher"}

def get_text(url):
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.read().decode("utf-8")

tree = json.loads(get_text(f"https://api.github.com/repos/{repo}/git/trees/{branch}?recursive=1"))
all_archives = [i["path"] for i in tree.get("tree", []) if i["type"] == "blob" and i["path"].endswith(".tar.xz")]

selected = [p for p in all_archives if any(f in p for f in filters)]
if not selected:
    print("No archives matched filters:", filters)
    sys.exit(1)

objects = []
meta = {}
for path in selected:
    ptr = get_text(f"https://raw.githubusercontent.com/{repo}/{branch}/{path}")
    oid = size = None
    for line in ptr.splitlines():
        if line.startswith("oid sha256:"):
            oid = line.split(":", 1)[1].strip()
        elif line.startswith("size "):
            size = int(line.split(" ", 1)[1].strip())
    if not oid or not size:
        print(f"Skipping non-LFS file: {path}")
        continue
    fname = os.path.basename(path)
    dest = os.path.join(out_dir, fname)
    if os.path.exists(dest) and os.path.getsize(dest) == size:
        print(f"[SKIP] Already present with matching size: {fname} ({size} bytes)")
        continue
    objects.append({"oid": oid, "size": size})
    meta[oid] = (fname, dest, size)

if not objects:
    print("All requested archives are already downloaded.")
    sys.exit(0)

batch_payload = json.dumps({
    "operation": "download",
    "transfers": ["basic"],
    "objects": objects,
}).encode("utf-8")

req = urllib.request.Request(
    f"https://github.com/{repo}.git/info/lfs/objects/batch",
    data=batch_payload,
    headers={
        "Accept": "application/vnd.git-lfs+json",
        "Content-Type": "application/vnd.git-lfs+json",
        "User-Agent": "MPC-BTLDR-GPL-Fetcher",
    },
)
with urllib.request.urlopen(req, timeout=30) as r:
    resp = json.loads(r.read().decode("utf-8"))

for obj in resp.get("objects", []):
    oid = obj["oid"]
    fname, dest, size = meta[oid]
    href = obj["actions"]["download"]["href"]
    print(f"[DOWN] {fname} ({size / 1048576:.2f} MiB)...")
    tmp = dest + ".part"
    urllib.request.urlretrieve(href, tmp)
    h = hashlib.sha256()
    with open(tmp, "rb") as f:
        while True:
            chunk = f.read(1048576)
            if not chunk:
                break
            h.update(chunk)
    digest = h.hexdigest()
    if digest != oid:
        os.remove(tmp)
        raise RuntimeError(f"SHA-256 mismatch for {fname}: got {digest}, expected {oid}")
    os.replace(tmp, dest)
    print(f"[ OK ] {fname} verified (sha256:{digest[:16]}...)")
PY

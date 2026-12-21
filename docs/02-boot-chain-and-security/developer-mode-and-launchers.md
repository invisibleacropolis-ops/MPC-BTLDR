# MPC 3.10.1 / 3.11 Developer Mode, `autorun.sh` & Mode Menu Launchers

Official Akai/inMusic documentation mirrored locally in:
- [`extracted-sources/sdk-reference/launchers/`](../extracted-sources/sdk-reference/launchers/)
- [`extracted-sources/community-reference/mpc-custom-apps/takeover-launchers.md`](../extracted-sources/community-reference/mpc-custom-apps/takeover-launchers.md)

---

## 1. Overview of Official Extension Entry Points (MPC OS 3.10.1 → 3.11+)

Starting with **MPC OS 3.10.1** and expanded in **MPC OS 3.11**, Akai/inMusic introduced official opt-in **Beta Enhancements** under **Menu → Preferences → Enhancements**. These provide three root-level entry points into the underlying embedded Linux OS on all Gen 2 devices (including **MPC One G2**):

| Entry Point | Introduced In | How It Triggers | Privileges & Context | Best Use Case |
| --- | --- | --- | --- | --- |
| **Developer Panel + SSH** | MPC 3.10.1 | `Preferences → Enhancements → Developer Panel` (or `SHIFT + MENU → Developer`) | Root shell on touchscreen + **SSH server on port 22** (`root`, blank password by default) | Live debugging, initial bring-up, inspecting `/dev`, `dmesg`, `aplay -l`, `amidi -l`, remote dev |
| **`autorun.sh` (Removable Media)** | MPC 3.10.1 (Developer Mode) | Place `autorun.sh` in the **root directory** of an SD card or USB drive | Prompts user on attach/boot to execute with root privileges | Boot-key workflow: insert SD/USB → tap Yes → launch custom Linux OS |
| **Mode Menu Launchers (`Launchers/`)** | MPC 3.11 | Place `<drive root>/Launchers/<folder>/launcher.json` on SD card, USB drive, or internal `/data/Launchers/` | Runs via `systemd-run --collect` as **`root`** in its **own transient systemd unit** (independent of `acvs`!) | Clean one-tap tile on the MPC touchscreen Mode Menu to boot into your Custom Linux OS |

---

## 2. Enabling Developer Mode & Launchers on Your MPC One (Gen 2)

1. Ensure your MPC One (Gen 2) is updated to **MPC OS 3.11 or newer** (3.10.1 minimum for Developer Panel + SSH + `autorun.sh`; 3.11+ adds Mode Menu Launchers, Enhancement Recovery, and SMB File Sharing).
2. Open **Menu → Preferences → Enhancements**.
3. Toggle **Enable Enhancements** → **ON** and accept the Beta Enhancements notice.
4. Enable:
   - **Developer Panel** (activates on-device terminal + root SSH server + `autorun.sh` support)
   - **Launchers** (ticked by default in MPC 3.11+; enables `Launchers/` scanning on SD/USB/internal drives)
   - *(Optional)* **Network SMB File Share** (convenient wireless file transfer to SD/USB/internal drives)
5. **Security Warning:** While **Developer Panel** is enabled, SSH runs as `root` with **no password** on your Wi-Fi/Ethernet LAN. Only enable it on a trusted private network (or configure SSH key auth / firewall in your custom OS).

---

## 3. Exact Mode Menu Launcher Specification (MPC 3.11+)

Verified from [`extracted-sources/sdk-reference/launchers/launcher-format.md`](../extracted-sources/sdk-reference/launchers/launcher-format.md) and [`launching.md`](../extracted-sources/sdk-reference/launchers/launching.md):

### Folder Structure on Removable Media (SD Card / USB Drive)
```text
<SD or USB Root>/
├── autorun.sh                     # Optional: MPC 3.10.1+ Developer Mode prompt on attach
└── Launchers/                     # Exact capitalization required!
    └── 01-CustomLinuxOS/          # Ordered alphabetically by folder name
        ├── launcher.json          # Required manifest (strict UTF-8 JSON)
        ├── button.png             # Optional 70x70 PNG icon (alpha supported)
        └── boot-custom-os.sh      # Entry script (POSIX sh, LF line endings!)
```

### `launcher.json` for MPC One (Gen 2) (`aarch64` / 64-bit)
```json
{
    "name": "Custom OS",
    "file64": "boot-custom-os.sh"
}
```
> **Important Community Measurement (`open-mpc/mpc-custom-apps`):**
> On 64-bit Gen 2 builds (`MPC One G2`, `MPC Key 37 G2`, `MPC Live III`, `MPC XL`), explicitly specify `"file64"` (rather than relying only on `"file"`). If `"file"` and `"file64"` are both present, `"file64"` wins on Gen 2 and `"file"` is ignored on 32-bit units. Never use symlinks or `..` paths inside `launcher.json` — MPC silently ignores the launcher if any path check fails.

### How MPC Executes Your Launcher
When tapped in the Mode Menu (last page), MPC spawns:
```sh
/usr/bin/systemd-run --collect \
    --property=WorkingDirectory=<launcher folder> \
    --setenv=AZ0X_SCRIPT_SRCDIR=<launcher folder> \
    /bin/sh <absolute path of .sh file>
```

### Critical Runtime Gotchas (Verified on Gen 2 Hardware)
1. **Shell is BusyBox `ash` (`/bin/sh`):** Write strict POSIX `sh` with Unix `LF` line endings. Do NOT assume `bash`, `python3`, `curl`, `pkill`, or `head -n` exist on the stock rootfs.
2. **Detached Unit Rule (`KillMode` Trap!):** Although MPC invokes `systemd-run --collect`, systemd's default `KillMode=control-group` kills all child processes when the launcher script exits. **NEVER background your custom OS and let the launcher script return.** Instead, spawn a **separate named transient unit** (`systemd-run --unit=custom-os ...`) OR keep the launcher script running as the supervisor (`exec` / wait) until your custom OS exits!
3. **Never `kill -9` the MPC Process (`acvs`):** Always stop Akai's app cleanly via:
   ```sh
   sync
   systemctl stop acvs
   ```
   Killing `acvs` triggers MPC 3.11's **Enhancement Recovery**, which assumes an enhancement crashed MPC and automatically **switches off Beta Enhancements** (hiding your Launcher tiles on next start)!
4. **Release Splash DRM Master:** After `systemctl stop acvs`, `az0x-splash` may hold `/dev/dri/card0`. Always run:
   ```sh
   command -v az0x-splashctl >/dev/null 2>&1 && az0x-splashctl drop-display
   ```
5. **Do Not Stop `acvs` Too Early After Boot:** Community tests noted that stopping `acvs` within its first ~10 seconds of uptime can look like an early crash on some 3.11 builds. Wait until `acvs` has settled (e.g., 10 s after `ActiveEnterTimestampMonotonic`) before stopping it if triggered automatically at boot.
6. **Always Have a Guaranteed Recovery Path:** If you run your custom OS inside a transient systemd unit with `ExecStopPost=+/bin/systemctl start acvs` (or a clean `poweroff` trigger), a crash or exit will never strand the hardware on a black screen. And because eMMC is untouched, **holding the power button to hard-reboot always restores stock MPC OS**.

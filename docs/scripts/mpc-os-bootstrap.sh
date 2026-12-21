#!/bin/sh
# mpc-os-bootstrap.sh — POSIX sh (BusyBox ash compatible) Custom Linux OS Bootstrapper
# Target: Akai Professional MPC One (Gen 2) (ACVA3 / RK3588S2, MPC OS 3.10.1 / 3.11+)
#
# Place inside: <SD or USB root>/Launchers/01-CustomOS/boot-custom-os.sh
# Also callable from: <SD or USB root>/autorun.sh or SSH as root.
#
# Design Guarantees:
#   1. Zero writes to internal eMMC.
#   2. Validates custom rootfs & entrypoint BEFORE stopping Akai's acvs service.
#   3. Runs inside its own detached systemd unit (custom-os.service) so it survives
#      both launcher exit and stopping acvs.
#   4. Cleanly stops acvs (never kill -9, avoiding Enhancement Recovery trips) and
#      releases az0x-splash DRM master before entering the custom Linux OS.
#   5. Always restores acvs (or cleanly powers off if requested) on exit, crash, or timeout.

set -u

SCRIPT_DIR="${AZ0X_SCRIPT_SRCDIR:-$(cd "$(dirname "$0")" && pwd)}"
CONF_FILE="$SCRIPT_DIR/custom-os.conf"
RUN_DIR="/run/custom-os"
MOUNT_DIR="$RUN_DIR/root"
LOG_DIR="$SCRIPT_DIR/../../logs"
LOG_FILE="$RUN_DIR/boot.log"
UNIT_NAME="custom-os"

# Defaults (override in custom-os.conf)
ROOTFS_LABEL="CUSTOM_ROOTFS"
ROOTFS_IMAGE=""
CUSTOM_INIT="/sbin/custom-os-init"
TIMEOUT_SECONDS=180
ON_EXIT="restore-mpc"
STOCK_SERVICE="acvs.service"
MIN_ACVS_UPTIME=10

[ -f "$CONF_FILE" ] && . "$CONF_FILE"

mkdir -p "$RUN_DIR" "$MOUNT_DIR" 2>/dev/null || true
if [ -d "$LOG_DIR" ] || mkdir -p "$LOG_DIR" 2>/dev/null; then
    LOG_FILE="$LOG_DIR/boot.log"
fi

log() {
    printf '[%s] %s\n' "$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo 'boot')" "$*" >> "$LOG_FILE" 2>/dev/null || true
    printf '[custom-os] %s\n' "$*"
}

find_rootfs_dev() {
    # 1. Explicit loop image in launcher/boot folder if configured
    if [ -n "$ROOTFS_IMAGE" ] && [ -f "$ROOTFS_IMAGE" ]; then
        printf '%s\n' "$ROOTFS_IMAGE"
        return 0
    fi
    # 2. Look up partition by filesystem label or GPT PARTLABEL
    if [ -e "/dev/disk/by-label/$ROOTFS_LABEL" ]; then
        readlink -f "/dev/disk/by-label/$ROOTFS_LABEL"
        return 0
    fi
    if [ -e "/dev/disk/by-partlabel/$ROOTFS_LABEL" ]; then
        readlink -f "/dev/disk/by-partlabel/$ROOTFS_LABEL"
        return 0
    fi
    # 3. BusyBox blkid fallback
    if command -v blkid >/dev/null 2>&1; then
        dev="$(blkid | grep "LABEL=\"$ROOTFS_LABEL\"" | head -n 1 | cut -d: -f1)"
        if [ -n "$dev" ] && [ -b "$dev" ]; then
            printf '%s\n' "$dev"
            return 0
        fi
    fi
    return 1
}

wait_for_acvs_settle() {
    systemctl is-active --quiet "$STOCK_SERVICE" || return 0
    # Avoid stopping acvs in its very first few seconds (prevents false crash detection on 3.11)
    up_sec="$(cut -d. -f1 /proc/uptime 2>/dev/null || echo 60)"
    if [ "$up_sec" -lt "$MIN_ACVS_UPTIME" ]; then
        wait_s=$((MIN_ACVS_UPTIME - up_sec))
        log "Waiting ${wait_s}s for stock MPC service to settle..."
        sleep "$wait_s"
    fi
}

cleanup_mounts() {
    log "Unmounting custom OS filesystems..."
    for sub in run/udev dev/pts dev proc sys lib/modules lib/firmware; do
        if mountpoint -q "$MOUNT_DIR/$sub" 2>/dev/null; then
            umount "$MOUNT_DIR/$sub" 2>/dev/null || umount -l "$MOUNT_DIR/$sub" 2>/dev/null || true
        fi
    done
    if mountpoint -q "$MOUNT_DIR" 2>/dev/null; then
        sync
        umount "$MOUNT_DIR" 2>/dev/null || umount -l "$MOUNT_DIR" 2>/dev/null || true
    fi
}

restore_or_poweroff() {
    cleanup_mounts
    if [ -f "$RUN_DIR/poweroff" ] || [ "$ON_EXIT" = "poweroff" ]; then
        log "Poweroff requested by custom OS. Syncing and shutting down..."
        sync
        exec poweroff
    fi
    log "Restoring stock MPC service ($STOCK_SERVICE)..."
    command -v az0x-splashctl >/dev/null 2>&1 && az0x-splashctl drop-display 2>/dev/null || true
    systemctl reset-failed "$STOCK_SERVICE" 2>/dev/null || true
    systemctl start "$STOCK_SERVICE" 2>/dev/null || true
    log "Stock MPC service restored."
}

run_supervisor() {
    log "=== Custom Linux OS Supervisor Starting ==="
    trap 'restore_or_poweroff' EXIT INT TERM

    ROOTFS_SRC="$(find_rootfs_dev || true)"
    if [ -z "$ROOTFS_SRC" ]; then
        log "ERROR: Could not find rootfs partition LABEL=$ROOTFS_LABEL. Aborting safely (MPC untouched)."
        trap - EXIT INT TERM
        exit 1
    fi
    log "Found custom rootfs source: $ROOTFS_SRC"

    # Pre-flight mount check BEFORE touching acvs!
    if [ -f "$ROOTFS_SRC" ]; then
        mount -o loop "$ROOTFS_SRC" "$MOUNT_DIR" || { log "ERROR: Loop mount failed."; trap - EXIT INT TERM; exit 1; }
    else
        mount "$ROOTFS_SRC" "$MOUNT_DIR" || { log "ERROR: Mount of $ROOTFS_SRC failed."; trap - EXIT INT TERM; exit 1; }
    fi

    if [ ! -x "$MOUNT_DIR$CUSTOM_INIT" ]; then
        log "ERROR: Entrypoint $CUSTOM_INIT missing or not executable inside $ROOTFS_SRC. Aborting safely."
        cleanup_mounts
        trap - EXIT INT TERM
        exit 1
    fi
    log "Pre-flight check PASSED: $CUSTOM_INIT is ready."

    # Cleanly stop Akai MPC application & drop splash DRM master
    wait_for_acvs_settle
    log "Stopping $STOCK_SERVICE cleanly..."
    sync
    systemctl stop "$STOCK_SERVICE"
    if command -v az0x-splashctl >/dev/null 2>&1; then
        az0x-splashctl drop-display 2>/dev/null || true
    fi
    sleep 1

    # Bind-mount kernel virtual filesystems & verified hardware modules/firmware
    mkdir -p "$MOUNT_DIR/dev" "$MOUNT_DIR/dev/pts" "$MOUNT_DIR/proc" "$MOUNT_DIR/sys" \
             "$MOUNT_DIR/run/udev" "$MOUNT_DIR/lib/modules" "$MOUNT_DIR/lib/firmware"
    mount --bind /dev "$MOUNT_DIR/dev"
    mount --bind /dev/pts "$MOUNT_DIR/dev/pts" 2>/dev/null || true
    mount -t proc proc "$MOUNT_DIR/proc"
    mount -t sysfs sysfs "$MOUNT_DIR/sys"
    [ -d /run/udev ] && mount --bind /run/udev "$MOUNT_DIR/run/udev" 2>/dev/null || true
    [ -d /lib/modules ] && mount --bind -o ro /lib/modules "$MOUNT_DIR/lib/modules" 2>/dev/null || true
    [ -d /lib/firmware ] && mount --bind -o ro /lib/firmware "$MOUNT_DIR/lib/firmware" 2>/dev/null || true

    # Copy active DNS configuration so networking works immediately inside chroot
    [ -f /etc/resolv.conf ] && cp -L /etc/resolv.conf "$MOUNT_DIR/etc/resolv.conf" 2>/dev/null || true

    rm -f "$RUN_DIR/poweroff"

    log "Entering Custom Linux OS ($CUSTOM_INIT)..."
    if command -v unshare >/dev/null 2>&1; then
        # Isolated PID namespace so all custom OS processes exit cleanly together
        unshare --pid --fork chroot "$MOUNT_DIR" "$CUSTOM_INIT" >> "$LOG_FILE" 2>&1 || true
    else
        chroot "$MOUNT_DIR" "$CUSTOM_INIT" >> "$LOG_FILE" 2>&1 || true
    fi
    log "Custom Linux OS exited."
}

# Entrypoint dispatch:
# When triggered from MPC Mode Menu Launcher or autorun.sh, spawn a detached
# named systemd unit so the custom OS is NOT killed when the launcher returns.
if [ "${1:-}" = "--run-supervisor" ]; then
    run_supervisor
    exit 0
fi

# Guard against double-launch
if systemctl is-active --quiet "${UNIT_NAME}.service" 2>/dev/null; then
    log "Custom OS unit (${UNIT_NAME}.service) is already active; ignoring duplicate trigger."
    exit 0
fi

log "Spawning detached supervisor unit ${UNIT_NAME}.service (timeout=${TIMEOUT_SECONDS}s)..."

TIMEOUT_PROP=""
if [ "$TIMEOUT_SECONDS" -gt 0 ] 2>/dev/null; then
    TIMEOUT_PROP="--property=RuntimeMaxSec=${TIMEOUT_SECONDS}"
fi

# Note: intentionally omit --wait so MPC's Mode Menu closes smoothly while
# systemd supervises custom-os.service independently.
# shellcheck disable=SC2086
exec /usr/bin/systemd-run \
    --unit="$UNIT_NAME" \
    --collect \
    --description="Custom Linux OS on Removable Media (MPC One G2)" \
    --property=WorkingDirectory="$SCRIPT_DIR" \
    --setenv=AZ0X_SCRIPT_SRCDIR="$SCRIPT_DIR" \
    $TIMEOUT_PROP \
    /bin/sh "$SCRIPT_DIR/$(basename "$0")" --run-supervisor

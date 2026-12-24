#!/bin/sh
# Starts PROTOSS from the Mode Menu, and gives the unit back to MPC OS afterwards. Runs in the unit's BusyBox shell, as root.
#
# 1. Nothing is written to the internal storage. The kernel sees to that: the unit PROTOSS runs in may read disks, not write
#    them (DeviceAllow below). The card's own file system is already mounted then, and stays writable.
# 2. MPC OS is stopped only after PROTOSS has been found, mounted and tried out.
# 3. MPC OS comes back however PROTOSS ends (ExecStopPost), and after TRIAL_SECONDS in any case.
#
#   start.sh [workbench]     from a tile
#   start.sh --run|--after   from systemd

set -u
RUN="${PROTOSS_TEST_RUN:-/run/protoss}"
HERE="${AZ0X_SCRIPT_SRCDIR:-$(cd "$(dirname "$0")" && pwd)}"
CARD="$RUN/card"
STOCK=acvs.service
GADGET=/sys/kernel/config/usb_gadget/protoss

log() { echo "$(date '+%F %T') $*" >> "$RUN/start.log"; echo "protoss: $*"; }
drop_display() { command -v az0x-splashctl >/dev/null 2>&1 && az0x-splashctl drop-display >/dev/null 2>&1; true; }

unmount() {
    sync
    if grep -q " $CARD " /proc/mounts; then umount "$CARD" || umount -l "$CARD"; fi
    sync
}

# --- after the end, however it came -------------------------------------------------------------------------------------
if [ "${1:-}" = --after ]; then
    log "ended: ${SERVICE_RESULT:-?} ${EXIT_STATUS:-?}"
    # the USB port goes back to how it was
    if [ -d "$GADGET" ]; then
        echo "" > "$GADGET/UDC" 2>/dev/null
        rm -f "$GADGET"/configs/c.1/*.usb0 "$GADGET"/os_desc/c.1
        rmdir "$GADGET"/configs/c.1/strings/0x409 "$GADGET"/configs/c.1 "$GADGET"/functions/*.usb0 "$GADGET"/strings/0x409 "$GADGET" 2>/dev/null
    fi
    [ -f "$RUN/home" ] && cp "$RUN/start.log" "$RUN/device.log" "$(cat "$RUN/home")/" 2>/dev/null
    unmount
    drop_display
    if [ "${EXIT_STATUS:-}" = 10 ]; then
        poweroff
    else
        systemctl reset-failed "$STOCK" 2>/dev/null
        systemctl start "$STOCK"
    fi
    exit 0
fi

# --- the unit itself ----------------------------------------------------------------------------------------------------
if [ "${1:-}" = --run ]; then
    # Is the guard of the internal storage really there? Opening it for writing has to be refused. Nothing is written either way.
    if [ -n "${PROTOSS_INTERNAL_DISK:-}" ]; then
        if (exec 3<>"$PROTOSS_INTERNAL_DISK") 2>/dev/null; then
            log "the kernel would let this unit write to $PROTOSS_INTERNAL_DISK. Not started; MPC OS was not touched."
            exit 1
        fi
        log "internal storage $PROTOSS_INTERNAL_DISK: writing is refused, as it should be"
    fi
    # MPC OS counts an end in its first seconds as a crash
    up=$(cut -d. -f1 /proc/uptime 2>/dev/null)
    [ "${up:-60}" -lt 20 ] && sleep $((20 - up))
    log "stopping MPC OS"
    systemctl stop "$STOCK"
    drop_display
    if [ -n "${PROTOSS_WORKBENCH:-}" ] && [ ! -d /sys/kernel/config/usb_gadget ]; then
        mount -t configfs none /sys/kernel/config || log "no configfs: the workbench will not get its USB port"
    fi
    cd /
    exec "$CARD/pylon" run "$CARD/root" "$RUN/mem" >> "$RUN/device.log" 2>&1
fi

# --- the tile -----------------------------------------------------------------------------------------------------------
mkdir -p "$RUN" "$CARD"
if systemctl is-active --quiet protoss.service; then
    log "is running already"
    exit 0
fi
: > "$RUN/start.log"
: > "$RUN/device.log"
echo "$HERE" > "$RUN/home"
fail() { log "$*. MPC OS was not touched."; unmount; cp "$RUN/start.log" "$HERE/" 2>/dev/null; exit 1; }

TRIAL_SECONDS=600
[ -f "$HERE/protoss.conf" ] && . "$HERE/protoss.conf"
[ -f "$HERE/protoss.ext4" ] || fail "protoss.ext4 is not beside start.sh"
grep -q " $CARD " /proc/mounts || mount -o loop,noatime "$HERE/protoss.ext4" "$CARD" || fail "protoss.ext4 cannot be mounted"
touch "$CARD/.try" && rm "$CARD/.try" || fail "the card is write-protected"
# does a program of ours run here at all? ('check' looks at everything on the card, and changes nothing)
"$CARD/pylon" check "$CARD/root" >> "$RUN/start.log" 2>&1 || fail "pylon finds nothing it could start"

# the internal storage is an MMC, the card an SD
INTERNAL=
for t in /sys/block/mmcblk*/device/type; do
    [ -f "$t" ] && [ "$(cat "$t")" = MMC ] && INTERNAL="/dev/$(echo "$t" | cut -d/ -f4)"
done
[ -n "$INTERNAL" ] || [ "${UNGUARDED:-0}" = 1 ] || fail "the internal storage was not found, so it cannot be guarded (UNGUARDED=1 in protoss.conf starts anyway)"
[ "${1:-}" = workbench ] && MODE=usb || MODE=
LIMIT=infinity
[ "$TRIAL_SECONDS" -gt 0 ] 2>/dev/null && LIMIT="$TRIAL_SECONDS"

# from memory, so that nothing hangs on the card or on a folder name with a space in it
cp "$HERE/start.sh" "$RUN/start.sh"
log "starting (workbench: ${MODE:-off}, internal storage: ${INTERNAL:-none found}, back to MPC OS after: $LIMIT s)"
exec systemd-run --unit=protoss --collect --description=PROTOSS \
    --property=WorkingDirectory=/ \
    --property=KillMode=mixed --property=TimeoutStopSec=15 --property=RuntimeMaxSec="$LIMIT" \
    --property=LimitRTPRIO=99 --property=LimitMEMLOCK=infinity --property=LimitCORE=0 \
    --property=DevicePolicy=strict --property="DeviceAllow=char-* rwm" --property="DeviceAllow=block-* r" \
    --property=ExecStopPost="/bin/sh $RUN/start.sh --after" \
    --setenv=PROTOSS_WORKBENCH="$MODE" --setenv=PROTOSS_INTERNAL_DISK="$INTERNAL" \
    /bin/sh "$RUN/start.sh" --run

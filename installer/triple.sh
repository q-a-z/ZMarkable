#!/bin/bash
# This replaces only the input monitor entrypoint. No privileged call
# accepts an argument supplied by evtest.
set -eu
export LC_ALL=C PATH=/usr/sbin:/usr/bin:/sbin:/bin
base=/home/root/xovi-tripletap
umask 077

monitor() {
    local line stamp value down=-1 last=-1 count=0
    local pattern='time ([0-9]+)\.([0-9]{6}), type 1 \(EV_KEY\), code 116 \(KEY_POWER\), value ([012])'
    while IFS= read -r line; do
        if [[ $line == *SYN_DROPPED* ]]; then down=-1; count=0; continue; fi
        [[ $line =~ $pattern ]] || continue
        stamp=$((10#${BASH_REMATCH[1]}*1000 + 10#${BASH_REMATCH[2]}/1000))
        value=${BASH_REMATCH[3]}
        if ((value==1)); then
            if (( stamp-last>550 || stamp<last )); then count=0; fi
            down=$stamp
        elif ((value==0 && down>=0)); then
            if (( stamp-down>=35 && stamp-down<=550 && (count==0 || down-last>=40) )); then
                last=$stamp
                count=$((count+1))
                if ((count==3)); then
                    count=0
                    "$@" || echo "ZMarkable: switch refused" >&2
                fi
            elif ((stamp-down>550)); then count=0; fi
            down=-1
        fi
    done
}

# One process per attempt. Verify the pinned image and original kernel link
# before touching boot state. Only the explicit power gesture calls reboot.
switch_slot() (
    exec 9>/run/zmarkable-switch.lock
    flock -n 9 || exit 1
    want=0x08; applied=0
    if [[ $1 == armed ]]; then want=0x10; applied=1; fi
    # INSTALLER_CHECK
    # INSTALLER_MOUNT
    test "$kind" = 'PINNED_IMAGE' || refuse "Install matching Launcher"
    test -f zmarkable.settings && test ! -L zmarkable.settings
    test "$(stat -c %s zmarkable.settings)" = 8192
    if [[ $1 == resume ]]; then
        ticket=$(dd if=zmarkable.settings bs=1 skip=3584 count=37 2>/dev/null | tr -d '\000')
        [[ $ticket =~ ^ZMB1-[0-9a-f]{32}$ ]] || exit 0
        if [[ -f $base/.last-return && $(cat "$base/.last-return") == "$ticket" ]]; then exit 0; fi
    fi
    cd /
    umount "$m"
    trap - EXIT
    rmdir "$m"
    [[ $1 != check ]] || exit 0
    if [[ $1 == armed ]]; then
        test "$(boot)" = 0x10 && test "$(cat "$L/swu_applied")" = 1 || exit 1
        systemctl reboot
        exit
    fi
    if [[ $1 == resume ]]; then
        # Consume BEFORE arming. A fallback or restart must not arm twice.
        tmp=$(mktemp "$base/.return.XXXXXXXX")
        printf '%s\n' "$ticket" > "$tmp"
        mv "$tmp" "$base/.last-return"
        sync
    fi
    test "$(cat "$L/root_part")" = a && test "$(cat "$L/roota_errcnt")" = 0 || exit 1
    test "$(cat "$L/swu_recovery")" = 0 && test ! -e /tmp/rm-emergency || exit 1
    test "$(boot)" = 0x08 && test "$(cat "$L/swu_applied")" = 0 || exit 1
    old=$(cat "$L/rootb_errcnt")
    [[ $old == 3 || $old == 0 ]] || exit 1
    echo 0 > "$L/rootb_errcnt"
    echo 1 > "$L/swu_applied"
    mmc extcsd write 179 16 /dev/mmcblk0 || :
    case "$(boot)" in
        0x10) sync ;;
        0x08) echo 0 > "$L/swu_applied"; echo "$old" > "$L/rootb_errcnt"; exit 1 ;;
        *) refuse "Unknown boot selector" ;;
    esac
    if [[ $1 == press ]]; then systemctl reboot; else touch /run/zmarkable-return-armed; fi
)
pressed() {
    # If the return to default B is already armed by this A session,
    # check the pinned image again before requesting an earlier reboot.
    if [[ -e /run/zmarkable-return-armed ]]; then
        switch_slot armed
    else
        switch_slot press
    fi
}
if [[ ${1:-} == --test-events ]]; then monitor echo switch; exit; fi
if [[ ${1:-} == --press ]]; then pressed; exit; fi
if [[ ${1:-} == --check ]]; then switch_slot check; exit; fi
[[ $(cat /sys/class/input/event0/device/name) == *snvs-powerkey ]] || exit 1
# Wait for stock's boot acknowledgement without blocking input monitoring.
(
    for ((i=0;i<100;i++)); do
        if [[ $(cat /sys/devices/platform/lpgpr/roota_errcnt) == 0 ]]; then
            switch_slot resume
            exit
        fi
        sleep 1
    done
) &
"$base/evtest" /dev/input/event0 | monitor "$base/main.sh" --press

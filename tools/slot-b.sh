#!/usr/bin/env bash
# Put the image into the second slot of the tablet, start from it, or undo
# that.  The active system is left alone: the other slot has its own root
# partition and its own boot loader.
#
# Usage: tools/slot-b.sh <status|install|start|cycle|restore>
#
#   status    show what is set up now; reads only
#   install   put the image into the second slot; nothing changes before start
#   start     make the tablet start from the second slot and reboot it
#   cycle     start, wait until the tablet is back on its own system, and
#             report how long that took and what the slot counters say
#   restore   put the stock kernel link of the second slot back, and clear the
#             slot for a new attempt
#
# In the second slot, /boot/fitImage is a symlink to the stock kernel.  The
# image replaces the link, and the name of the stock kernel is kept in
# /boot/fitImage.stock-link for restore.
#
# Environment (all optional):
#   TABLET      ssh destination of the tablet  (default: root@10.11.99.1)
#   FIT_IMAGE   fitImage to install            (default: <repo>/build/fitImage)

set -euo pipefail

TOOLS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$TOOLS_DIR")"

TABLET="${TABLET:-root@10.11.99.1}"
FIT_IMAGE="${FIT_IMAGE:-$REPO/build/fitImage}"

SSH=(ssh -o BatchMode=yes -o ConnectTimeout=15 "$TABLET")

# EXT_CSD PARTITION_CONFIG on the tablet has the boot partition in bits 3-5:
# 0x08 is the first one, 0x10 the second.  The tool on the tablet takes the
# value as a decimal number, and 0 would make the tablet unbootable, so each
# one is only written while the other one is set.
BOOT_A=8
BOOT_B=16
PARTITION_CONFIG=179

PROLOGUE='
set -eu
LPGPR=/sys/devices/platform/lpgpr
SLOT_B=/dev/mmcblk0p3
MNT=/tmp/slot-b

fail() {
	echo "$*" >&2
	exit 1
}

boot_partition() {
	mmc extcsd read /dev/mmcblk0 | sed -n "s/^Boot configuration bytes \[PARTITION_CONFIG: \(0x[0-9a-f]*\)\]\$/\\1/p"
}

mount_slot_b() {
	mkdir -p "$MNT"
	mount "$@" "$SLOT_B" "$MNT" || fail "could not mount the second slot"
	trap "umount \"$MNT\" 2> /dev/null; rmdir \"$MNT\" 2> /dev/null" EXIT
}

unmount_slot_b() {
	umount "$MNT" || fail "could not unmount the second slot"
	rmdir "$MNT"
	trap - EXIT
}

# Prints "link <stock kernel>" or "file <sha256>".
kernel_in_slot_b() {
	if [ -L "$MNT/boot/fitImage" ]; then
		echo "link $(readlink "$MNT/boot/fitImage")"
	elif [ -f "$MNT/boot/fitImage" ]; then
		echo "file $(sha256sum "$MNT/boot/fitImage" | cut -d " " -f1)"
	else
		fail "there is no kernel in the second slot"
	fi
}
'

fail() {
	echo "$*" >&2
	exit 1
}

sha256() {
	if command -v sha256sum > /dev/null; then
		sha256sum "$1" | cut -d' ' -f1
	else
		shasum -a 256 "$1" | cut -d' ' -f1
	fi
}

# Runs the script from standard input on the tablet.  The first argument, if
# any, is put in front of the shell as assignments.
run() {
	{ printf '%s\n' "$PROLOGUE"; cat; } | "${SSH[@]}" "${1:-} sh -s"
}

status() {
	run <<'SCRIPT'
echo "active partition:          $(cat $LPGPR/root_part)"
echo "unacknowledged boots A/B:  $(cat $LPGPR/roota_errcnt) / $(cat $LPGPR/rootb_errcnt)"
echo "partition configuration:   $(boot_partition)"
echo "new system applied:        $(cat $LPGPR/swu_applied)"
mount_slot_b -o ro,noload
echo "kernel in the second slot: $(kernel_in_slot_b)"
if [ -f "$MNT/boot/fitImage.stock-link" ]; then
	echo "stock kernel kept as:      $(cat "$MNT/boot/fitImage.stock-link")"
fi
unmount_slot_b
SCRIPT
}

install() {
	[ -f "$FIT_IMAGE" ] || fail "missing $FIT_IMAGE (set FIT_IMAGE)"
	dumpimage -l "$FIT_IMAGE" | grep -q -E "^ +Description:  ferrari-os( probe [a-z0-9]+)?$" \
		|| fail "$FIT_IMAGE is not a ferrari-os image"
	bash "$TOOLS_DIR/preflight.sh"

	# Memory only: the copy is gone after the reboot.
	"${SSH[@]}" "cat > /tmp/fitImage.ferrari-os" < "$FIT_IMAGE"

	local prior=none
 if [ -n "${PRIOR_FIT:-}" ]; then
   [ -f "$PRIOR_FIT" ] || fail "missing backup of prior B image"
   prior=$(sha256 "$PRIOR_FIT")
 fi
 run "EXPECTED=$(sha256 "$FIT_IMAGE") PRIOR=$prior" <<'SCRIPT'
[ "$(cat $LPGPR/root_part)" = a ] || fail "the active partition is not A"
actual=$(sha256sum /tmp/fitImage.ferrari-os | cut -d " " -f1)
[ "$actual" = "$EXPECTED" ] || fail "the copy on the tablet is damaged: $actual"

mount_slot_b -o rw
stock=$(cat "$MNT/boot/fitImage.stock-link" 2> /dev/null || true)
if [ -z "$stock" ]; then
	[ -L "$MNT/boot/fitImage" ] || fail "/boot/fitImage in slot B is neither the stock link nor an installed image"
	stock=$(readlink "$MNT/boot/fitImage")
	[ -f "$MNT/boot/$stock" ] || fail "the stock kernel $stock is missing in slot B"
	echo "$stock" > "$MNT/boot/fitImage.stock-link"
fi

# A reader build may no longer fit twice. Switch B atomically to the
# preserved kernel only after verifying the local backup of the installed FIT.
free=$(df -k "$MNT" | tail -1 | awk '{print $4}')
need=$(( $(stat -c %s /tmp/fitImage.ferrari-os) / 1024 + 128 ))
if [ "$free" -lt "$need" ]; then
 [ "$PRIOR" != none ] && [ "$(kernel_in_slot_b)" = "file $PRIOR" ] || fail "low space: set PRIOR_FIT to the verified local backup of installed B"
 case "$stock" in fitImage-*) ;; *) fail "unknown stock kernel" ;; esac
 case "$stock" in */*) fail "invalid stock link" ;; esac
 [ -f "$MNT/boot/$stock" ] && [ ! -L "$MNT/boot/$stock" ] || fail "missing stock kernel"
 [ $((free + $(stat -c %b "$MNT/boot/fitImage") / 2)) -ge "$need" ] || fail "insufficient space"
 ln -s "$stock" "$MNT/boot/fitImage.prior"
 mv -f "$MNT/boot/fitImage.prior" "$MNT/boot/fitImage"
 sync
fi
[ ! -L "$MNT/boot/fitImage.new" ] || fail "unexpected staging link"
cp /tmp/fitImage.ferrari-os "$MNT/boot/fitImage.new"
sync
actual=$(sha256sum "$MNT/boot/fitImage.new" | cut -d " " -f1)
[ "$actual" = "$EXPECTED" ] || fail "the image in slot B is damaged: $actual"
mv -f "$MNT/boot/fitImage.new" "$MNT/boot/fitImage"
sync
unmount_slot_b
echo "stock kernel kept in slot B: $stock"
SCRIPT

	echo "the image is in slot B: $FIT_IMAGE"
}

start() {
	[ -f "$FIT_IMAGE" ] || fail "missing $FIT_IMAGE (set FIT_IMAGE)"
	bash "$TOOLS_DIR/preflight.sh"

	run "EXPECTED=$(sha256 "$FIT_IMAGE") BOOT_B=$BOOT_B PARTITION_CONFIG=$PARTITION_CONFIG" <<'SCRIPT'
[ "$(cat $LPGPR/root_part)" = a ] || fail "the active partition is not A"
[ "$(boot_partition)" = 0x08 ] || fail "unexpected partition configuration, not touching it"
if [ "$(cat $LPGPR/rootb_errcnt)" != 0 ]; then
	# What an earlier attempt with the image left behind.
	echo 0 > "$LPGPR/rootb_errcnt"
fi

# The boot loader counts every start of this system until the system has
# confirmed its boot, and stops starting it once three are unconfirmed.  An
# attempt started before that would add one, so wait for the confirmation.
waited=0
while [ "$(cat $LPGPR/roota_errcnt)" != 0 ]; do
	if [ "$waited" -ge 90 ]; then
		fail "this system has not confirmed its boot for 90 s, slot A counter $(cat $LPGPR/roota_errcnt)"
	fi
	sleep 3
	waited=$((waited + 3))
done

mount_slot_b -o ro,noload
[ -f "$MNT/boot/fitImage.stock-link" ] || fail "the image is not installed in slot B"
kernel=$(kernel_in_slot_b)
[ "$kernel" = "file $EXPECTED" ] || fail "the image in slot B is not the expected one: $kernel"
unmount_slot_b

# From here on the tablet changes.  The flag makes a failed boot of the image
# start this system as usual, instead of in rescue mode.
echo 1 > "$LPGPR/swu_applied"
mmc extcsd write "$PARTITION_CONFIG" "$BOOT_B" /dev/mmcblk0 || fail "could not switch the boot partition"
[ "$(boot_partition)" = 0x10 ] || fail "the boot partition did not switch"
sync

echo "starting from the second slot"
(sleep 2; reboot) > /dev/null 2>&1 &
SCRIPT
}

cycle() {
	local began=$SECONDS back

	start
	echo "waiting for the tablet to come back on its own system"

	# First it has to go away: until then the old session still answers.
	while "${SSH[@]}" "true" 2> /dev/null; do
		if ((SECONDS - began > 60)); then
			fail "the tablet did not reboot"
		fi
		sleep 2
	done

	# The uptime shows that the session belongs to a new boot.
	while true; do
		back="$("${SSH[@]}" "cut -d. -f1 /proc/uptime" 2> /dev/null || true)"
		if [ -n "$back" ] && [ "$back" -lt 180 ] 2> /dev/null; then
			break
		fi
		if ((SECONDS - began > 480)); then
			fail "the tablet did not come back within 8 minutes"
		fi
		sleep 3
	done

	run "ELAPSED=$((SECONDS - began))" <<'SCRIPT'
stopped=$(journalctl -b -1 --no-pager -o short-unix 2> /dev/null | tail -n 1 | cut -d" " -f1)
started=$(journalctl -b 0 --no-pager -o short-unix 2> /dev/null | head -n 1 | cut -d" " -f1)
echo "the current system started $(awk -v a="$started" -v b="$stopped" 'BEGIN { printf "%.1f", a - b }') seconds after the reboot was given, came back after $ELAPSED"
dmesg | grep -m1 "lpgpr lpgpr" | sed "s/^\[[^]]*\] //"
echo "counters now: A $(cat $LPGPR/roota_errcnt), B $(cat $LPGPR/rootb_errcnt); partition configuration $(boot_partition)"
SCRIPT
}

restore() {
	run "BOOT_A=$BOOT_A PARTITION_CONFIG=$PARTITION_CONFIG" <<'SCRIPT'
mount_slot_b -o rw
if [ -f "$MNT/boot/fitImage.stock-link" ]; then
	stock=$(cat "$MNT/boot/fitImage.stock-link")
	[ -f "$MNT/boot/$stock" ] || fail "the stock kernel $stock is missing in slot B"
	rm -f "$MNT/boot/fitImage" "$MNT/boot/fitImage.new"
	ln -s "$stock" "$MNT/boot/fitImage"
	rm "$MNT/boot/fitImage.stock-link"
	sync
	echo "stock kernel link back in slot B: fitImage -> $stock"
else
	[ -L "$MNT/boot/fitImage" ] || fail "/boot/fitImage in slot B is neither the stock link nor an installed image"
	echo "slot B already points to the stock kernel: fitImage -> $(readlink "$MNT/boot/fitImage")"
fi
unmount_slot_b

echo 0 > "$LPGPR/rootb_errcnt"
echo 0 > "$LPGPR/swu_applied"
if [ "$(boot_partition)" = 0x10 ]; then
	mmc extcsd write "$PARTITION_CONFIG" "$BOOT_A" /dev/mmcblk0 || fail "could not switch the boot partition back"
	[ "$(boot_partition)" = 0x08 ] || fail "the boot partition did not switch back"
	sync
fi
echo "slot B is clear, partition configuration $(boot_partition)"
SCRIPT
}

case "${1:-}" in
status) status ;;
install) install ;;
start) start ;;
cycle) cycle ;;
restore) restore ;;
*)
	sed -n '2,14p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
	exit 1
	;;
esac

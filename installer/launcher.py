"""Install the stock-side switch. Identify owned files before replacing them."""
import hashlib
import re
from triple import render

ORIGINAL = '7b822cf41d9970513bfda28c53bcea5eb08860b253bb62bce167ffb510b94938'
UNIT = """[Unit]
Description=ZMarkable power button
After=home.mount
RequiresMountsFor=/home/root
[Service]
Type=simple
ExecStart=/home/root/.zmarkable-launcher/main.sh
Restart=on-failure
RestartSec=5
[Install]
WantedBy=multi-user.target
"""
def sha(b):
    return hashlib.sha256(b).hexdigest()

PROBE = r'''
for tool in bash flock systemctl mmc evtest; do command -v "$tool" >/dev/null || refuse "Missing $tool"; done
case "$(cat /sys/class/input/event0/device/name)" in *snvs-powerkey) ;; *) refuse "Unsupported power button";; esac
dir=/usr/local/lib/systemd/system
unit=zmarkable-launcher.service
link=$dir/multi-user.target.wants/$unit
base=/home/root/.zmarkable-launcher
style=clean
if test -e /etc/systemd/system/xovi-tripletap.service || test -e /home/root/xovi-tripletap; then
 test ! -e "$dir/$unit" && test ! -L "$link" || refuse "Two button services detected"
 style=xovi
 base=/home/root/xovi-tripletap
 unit=xovi-tripletap.service
 test -x "$base/evtest" && test -f "$base/main.sh" && test -x "$base/main.sh" || refuse "Incomplete XOVI installation"
 systemctl is-enabled --quiet "$unit" || refuse "XOVI monitor disabled"
 systemctl show "$unit" -p ExecStart --value | grep -Fq "path=$base/main.sh " || refuse "Custom XOVI service"
else
 for entry in /usr/local/lib /usr/local/lib/systemd "$dir" "$dir/multi-user.target.wants"; do
  test ! -L "$entry" || refuse "Unexpected systemd path"
 done
 test ! -e "/etc/systemd/system/$unit" && test ! -e "/usr/lib/systemd/system/$unit" || refuse "Conflicting power service"
 test -x /usr/bin/evtest || refuse "Stock evtest unavailable"
 test ! -L "$dir/$unit" || refuse "Unexpected unit link"
 if test -e "$dir/$unit"; then
  test "$(hash "$dir/$unit")" = UNIT_HASH || refuse "Unknown launcher unit"
 fi
 if test -L "$link"; then
  test "$(readlink "$link")" = "$dir/$unit" || refuse "Foreign launcher link"
 else
  test ! -e "$link" || refuse "Foreign launcher file"
 fi
fi
test ! -L "$base" && test ! -L "$base/main.sh" && test ! -L "$base/main.sh.pre-zmarkable" || refuse "Unsafe handler path"
if test -e "$base"; then test "$(stat -c %u "$base")" = 0 && test -d "$base" || refuse "Unexpected monitor directory"; fi
path=$base/main.sh
backup=$path.pre-zmarkable
current=none
pin=none
if test -e "$path"; then
 test -f "$path" && test "$(stat -c %s "$path")" -lt 32768 || refuse "Unexpected handler"
 current=$(hash "$path")
 pin=$(sed -n "s/^    test .*kind.* = '\([0-9a-f]\{64\}\)' || refuse .*/\1/p" "$path")
 pin=${pin:-none}
fi
if test -e "$backup"; then
 test "$style" = xovi && test -f "$backup" && test "$(hash "$backup")" = ORIGINAL || refuse "Unexpected gesture backup"
elif test "$style" = xovi && test "$current" != ORIGINAL; then refuse "Missing original XOVI handler"; fi
enabled(){
 if test "$style" = xovi; then systemctl is-enabled --quiet "$unit"
 else test -L "$link" && test "$(readlink "$link")" = "$dir/$unit" && test -f "$dir/$unit" && test "$(systemctl show -p FragmentPath --value "$unit")" = "$dir/$unit"
 fi
}
active=off
if systemctl is-active --quiet "$unit" && enabled; then active=on; fi
'''.replace('UNIT_HASH',sha(UNIT.encode())).replace('ORIGINAL',ORIGINAL)

def script(stock, digest, style):
    s=render(stock,digest)
    if style=='clean':
        s=s.replace('/home/root/xovi-tripletap','/home/root/.zmarkable-launcher').replace('"$base/evtest"','/usr/bin/evtest')
    return s.encode()

def probe(remote,stock):
    report=remote(PROBE+'echo "$style $current $pin $active"').decode().split()
    if len(report)!=4 or report[0] not in ('clean','xovi'):
        raise ValueError('Cannot identify the power button service.')
    style,current,pin,active=report
    known=[ORIGINAL] if style=='xovi' else ['none']
    if re.fullmatch('[a-f0-9]{64}',pin):
        known.append(sha(script(stock,pin,style)))
    if current not in known:
        raise ValueError('Unknown power button handler. No replacement allowed.')
    return style,current,active

def matches(state,stock,digest):
    style,current,active=state
    return current==sha(script(stock,digest,style)) and active=='on'

# /etc is a volatile overlay. Only the standalone unit and its enable link
# belong on the stock root. Close the write window even on error.
ROOT = r'''
ro=0
case "$(awk '$2=="/"{print $4}' /proc/mounts)" in
 ro,*) mount -o remount,rw /; ro=1;;
 rw,*) ;;
 *) refuse "Unexpected root mount";;
esac
close_root(){ sync; if test "$ro" = 1; then mount -o remount,ro /; fi; }
trap close_root EXIT
'''
CLOSE = '''
close_root
trap - EXIT
systemctl daemon-reload
'''
PUT = r'''
umask 077
mkdir -p "$base"
tmp=$(mktemp "$base/.launcher.XXXXXX")
cat > "$tmp"
test "$(hash "$tmp")" = NEW_HASH || refuse "Handler upload failed"
bash -n "$tmp"
chmod 755 "$tmp"
if test "$style" = xovi && test ! -e "$backup"; then
 cp -p "$path" "$backup"
 test "$(hash "$backup")" = ORIGINAL || refuse "Backup verification failed"
fi
mv "$tmp" "$path"
sync
if test "$style" = clean && { test ! -f "$dir/$unit" || test ! -L "$link"; }; then
''' + ROOT + '''
mkdir -p "$dir/multi-user.target.wants"
stage=$(mktemp "$dir/.launcher.XXXXXX")
cat > "$stage" <<'UNIT_END'
''' + UNIT + '''UNIT_END
chmod 644 "$stage"
test "$(hash "$stage")" = UNIT_HASH
mv "$stage" "$dir/$unit"
if test ! -L "$link"; then ln -s "$dir/$unit" "$link"; fi
''' + CLOSE + '''
fi
systemctl restart "$unit"
sleep 2
systemctl is-active --quiet "$unit"
enabled
test "$(hash "$path")" = NEW_HASH
'''
PUT=PUT.replace('UNIT_HASH',sha(UNIT.encode())).replace('ORIGINAL',ORIGINAL)
REMOVE = '''
if test "$style" = xovi; then
 test "$(hash "$backup")" = ORIGINAL
 tmp=$(mktemp "$base/.restore.XXXXXX")
 cp -p "$backup" "$tmp"
 mv "$tmp" "$path"
 sync
 systemctl restart "$unit"
 systemctl is-active --quiet "$unit"
else
 if systemctl is-active --quiet "$unit"; then systemctl stop "$unit"; fi
''' + ROOT + '''
 if test -L "$link"; then unlink "$link"; fi
 if test -f "$dir/$unit"; then unlink "$dir/$unit"; fi
''' + CLOSE + '''
 unlink "$path"
fi
'''
REMOVE=REMOVE.replace('ORIGINAL',ORIGINAL)

def apply(remote,stock,state,digest=None):
    style,current,_=state
    guard=PROBE+f'test "$style" = {style} && test "$current" = {current} || refuse "Handler changed"\n'
    if digest is None:
        if current not in (ORIGINAL,'none'):
            remote(guard+REMOVE)
        if probe(remote,stock)[1] != (ORIGINAL if style=='xovi' else 'none'):
            raise ValueError('Could not verify previous gesture.')
    else:
        body=script(stock,digest,style)
        remote(guard+PUT.replace('NEW_HASH',sha(body)),body)
        if not matches(probe(remote,stock),stock,digest):
            raise ValueError('Leave A running. Check tablet to repair switching.')

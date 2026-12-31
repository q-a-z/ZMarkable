"""Verify the assembled Settings build locally. No connection to the device."""
import hashlib
import re
import subprocess
import sys
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
out = Path(sys.argv[1]) if len(sys.argv) > 1 else root / 'build/desk/settings'
app = out / 'app'
zephyr = app / 'zephyr'


def require(condition, name):
    if not condition:
        raise SystemExit(f'Check failed for {name}')


with tempfile.TemporaryDirectory() as tmp:
    dst = Path(tmp) / 'payload.bin'
    subprocess.run(['dumpimage', '-T', 'flat_dt', '-p', '0', '-o', dst, out / 'fitImage'],
                   stdout=subprocess.DEVNULL, check=True)
    payload = dst.read_bytes()

require(payload == (zephyr / 'zephyr.bin').read_bytes(), 'FIT payload')
require(payload[56:60] == b'ARMd' and int.from_bytes(payload[24:32], 'little') == 10
        and not any(payload[8:16]), 'ARM64 header')
description = (out / 'fit/fitImage.txt').read_text()
require(hashlib.sha256(payload).hexdigest() in description and '0x40600000' in description,
        'FIT hash and address')
for filename in ('sd_w61x.bin.se', 'uartspi_n61x.bin.se'):
    blob = root.parent / 'zephyrproject/modules/hal/nxp/zephyr/blobs/nw61x' / filename
    require(payload.count(blob.read_bytes()) == 1, filename)
for term in ('Library', 'Reading', 'Today', 'ZMarkable', 'radio queued=', 'wifi_ip=%s',
             'Remote access', 'Writing tool', 'Auto-connect', 'Forget network',
             'Mechanical pencil', 'Quick switch', 'Power saving'):
    require(term.encode() in payload, term)
symbols = (zephyr / 'zephyr.map').read_text()
for symbol in ('radio_iuart.c.obj', 'rust_pen_run', 'ferrari_pen_submit', 'radio_request',
               'radio_snapshot', 'radio_clock.c.obj', 'rust_prefs_load', 'rust_idle_change',
               'profile_store', 'network_info', 'settings_disk.c.obj', 'ssh_control',
               'ssh_server_start', 'sshd.c.obj'):
    require(symbol in symbols, symbol)
pem = subprocess.check_output(['ssh-keygen', '-e', '-m', 'PKCS8', '-f', root / 'app/zmarkable.pub'])
require(pem.strip() in payload, 'authorized key')
cfg = (zephyr / '.config').read_text().splitlines()
for name in ('SSH_SERVER', 'USBD_CDC_ECM_CLASS', 'HARDWARE_DEVICE_CS_GENERATOR',
             'SHELL_BACKEND_SSH', 'NET_DHCPV4', 'MBEDTLS_HMAC_DRBG_C'):
    require(f'CONFIG_{name}=y' in cfg, name)
require('CONFIG_TEST_RANDOM_GENERATOR=y' not in cfg, 'entropy source')
require('CONFIG_NET_IF_MAX_IPV4_COUNT=2' in cfg, 'interface count')
require('auths_allowed_mask = BIT(SSH_AUTH_PUBKEY)' in
        (app / 'zssh/ssh_transport.c').read_text(), 'SSH authentication methods')
cache = (app / 'CMakeCache.txt').read_text()
for flag in ('FERRARI_SCAN_ONLY', 'FERRARI_WIFI_ONCE'):
    require(re.search(rf'^{flag}:\w+=OFF$', cache, re.M), flag)
if (app / 'cloud_config.h').is_file():
    for item in ('HTTP_CLIENT','NET_SOCKETS_SOCKOPT_TLS','MBEDTLS_HAVE_TIME_DATE',
                 'MBEDTLS_SSL_SERVER_NAME_INDICATION','PSA_WANT_ECC_SECP_R1_384'):
        require('CONFIG_'+item+'=y' in cfg, item)
    for symbol in ('cloud_start','cloud_info','cloud_token','http_client_req','tls_credential_add'):
        require(symbol in symbols, symbol)
    require((root / 'build/desk/rmf-root.der').read_bytes() in payload,'cloud CA')
    require(b'/token/json/2/device/new' in payload and b'/sync/v3/root' in payload,'cloud routes')
print('Verified Settings FIT', hashlib.sha256((out / 'fitImage').read_bytes()).hexdigest())

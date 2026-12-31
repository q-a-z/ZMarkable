"""Generate a stock-side monitor pinned to an installed, personalized FIT."""
import re
import sys
import json
from pathlib import Path
from engine import CHECK, MOUNT

def render(stock, fit):
    if not all(re.fullmatch('[a-f0-9]{64}', h) for h in (stock,fit)):
        raise ValueError('Missing pinned kernel')
    check=CHECK.replace('STOCK',stock).replace('test "$(boot)" = 0x08','test "$(boot)" = "$want"').replace('test "$(cat $L/swu_applied)" = 0','test "$(cat $L/swu_applied)" = "$applied"')
    assert '"$want"' in check and '"$applied"' in check
    return (Path(__file__).with_suffix('.sh').read_text()
            .replace('# INSTALLER_CHECK',check)
            .replace('# INSTALLER_MOUNT',MOUNT.replace('MODE','ro,noload'))
            .replace('PINNED_IMAGE',fit))

if __name__ == '__main__':
    print(render(json.loads(Path(sys.argv[1]).read_text())['stock'],sys.argv[2]),end='')

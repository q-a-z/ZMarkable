import hashlib, json, pathlib, sys
from engine import MAGIC, sha, owner
root = pathlib.Path('build/desk/installer')
out = pathlib.Path(sys.argv[1])
fit = (root/'fitImage').read_bytes()
payload = (root/'app/zephyr/zephyr.bin').read_bytes()
digest = hashlib.sha256(payload).digest()
if (fit.count(payload), fit.count(digest), payload.count(MAGIC), payload.count(MAGIC+bytes(644))) != (1,1,1,1):
    raise SystemExit('Ambiguous FIT layout')
if payload.count(owner.EMPTY) != 1 or payload.count(owner.TAG) != 1:
    raise SystemExit('Missing empty owner record')
meta = dict(offset=fit.index(payload), size=len(payload), digest=fit.index(digest),
            template=sha(fit), stock=sha(pathlib.Path('../stock/boot/fitImage').read_bytes()),
            package=sha((out/'default.zmp').read_bytes()))
stock = pathlib.Path('../stock/boot')
source = (stock/'fitImage').read_bytes()
blank = bytearray(fit)
parts = []
for name in ['cumulus_bridge.bit', 'waveform.eink', *['ferrari-rev-'+r+'.dtb' for r in 'cdef']]:
    tree = name.endswith('.dtb')
    data = ((stock if tree else pathlib.Path('firmware'))/name).read_bytes()
    # Two revisions can share identical trees. Consume one destination per revision.
    dest = blank.index(data)
    start = source.index(data) if tree else None
    if not data or data == bytes(len(data)):
        raise ValueError('Empty stock component')
    parts.append([dest, len(data), sha(data), start])
    blank[dest:dest+len(data)] = bytes(len(data))
    if not tree and data in blank:
        raise ValueError('Duplicate display component')
for rev in 'cdef':
    if (stock/f'ferrari-rev-{rev}.dtb').read_bytes() in blank:
        raise ValueError('Residual device tree')
meta.update(parts=parts, stripped=sha(blank))
(out/'manifest.json').write_text(json.dumps(meta))
(out/'template.fit').write_bytes(blank)

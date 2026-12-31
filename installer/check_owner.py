"""Regression check for migrating the private v0.1 artifact on this Mac."""
from engine import owner, Path, ROOT, sha, image, json, MAGIC
base = ROOT.parent/"build/desk/installer"
app = base/"ZMarkable Installer.app/Contents/Resources"
legacy = (base/"res/template.fit").read_bytes()
profile = owner.extract(legacy)
_,host,binding,n,allow,key,ca = owner.FORMAT.unpack(profile)
assert not allow and host[0] and n and key[0]
assert owner.public_key(ROOT.parent/'app/zmarkable.pub') == key.rstrip(b'\0')
for path in app.parent.rglob('*'):
    if path.is_file():
        blob = path.read_bytes()
        for value in (host.rstrip(b'\0'),binding,key.rstrip(b'\0'),ca[:n]):
            assert value not in blob, path
print('No legacy owner key, origin, catalog binding or CA in application')
tpl=(app/'template.fit').read_bytes()
meta=json.loads((app/'manifest.json').read_text())
from stock_fixture import restore
tpl=restore(tpl,meta)
assert owner.extract(image(tpl,meta,MAGIC+bytes(644),profile))==profile
print('v0.1 public profile migration OK')
import tempfile
with tempfile.TemporaryDirectory() as d:
    root = Path(d)/'root.der'
    root.write_bytes(ca[:n])
    fresh = owner.setup(ROOT.parent/'app/zmarkable.pub', 'https://reader.example.org',root)
    assert owner.FORMAT.unpack(fresh)[4] == 1
    assert owner.extract(image(tpl,meta,MAGIC+bytes(644),fresh)) == fresh
    try:
        owner.setup('', 'https://reader.example.org/account',root)
    except ValueError:
        pass
    else:
        raise AssertionError("URL path accepted")
print('First install with explicit RSA and alternate hostname, DER root and pairing flag OK')

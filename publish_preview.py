"""Offline signing utility for IslandMotion preview. No network operations."""
import hashlib, json, os, pathlib, sys, win32crypt
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
P=pathlib.Path
base=P(os.environ["LOCALAPPDATA"])/"IslandRust"
secret=base/"Signing"/"preview.dpapi"
pub=P("catalog/preview.pub")
if not secret.exists():
    if pub.exists(): raise SystemExit("This PC does not hold the preview key")
    secret.parent.mkdir(parents=True,exist_ok=True)
    with secret.open("xb") as f:
        f.write(win32crypt.CryptProtectData(Ed25519PrivateKey.generate().private_bytes_raw(),"IslandMotion Preview",None,None,None,1))
key=Ed25519PrivateKey.from_private_bytes(win32crypt.CryptUnprotectData(secret.read_bytes(),None,None,None,1)[1])
public=key.public_key().public_bytes_raw()
if pub.exists() and pub.read_bytes()!=public: raise SystemExit("Signing identity mismatch")
pub.write_bytes(public)
addons=sys.argv[1]=="addons"
dest=P("catalog") if addons else base/"PreviewFeed"
dest.mkdir(parents=True,exist_ok=True)
binary=P("target/release/island-addons.exe" if addons else sys.argv[1]).read_bytes()
version="1.0.0" if addons else sys.argv[2]
manifest=dict(id="IslandMotion.addons" if addons else "IslandMotion.preview",target="windows-x86_64",version=version,sha256=hashlib.sha256(binary).hexdigest(),size=len(binary),protocol=1)
if addons: manifest.update(plugins=["clock","year","uptime","week"],permissions=["system-time","uptime"],config=1)
data=json.dumps(manifest,separators=(",",":")).encode()
for name,b in [("package.exe",binary),("manifest.sig",key.sign(data)),("manifest.json",data)]:
    path=dest/name
    path.with_suffix(".tmp").write_bytes(b)
    path.with_suffix(".tmp").replace(path)
print(ascii(str(dest)),version,len(binary))

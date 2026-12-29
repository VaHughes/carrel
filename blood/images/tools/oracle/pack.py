"""Packs files: pack.py OUT ROOT..., every picture under each folder, or a file
named itself. Writes OUT and OUT.names, one path to a line."""
import struct
import sys
from pathlib import Path
KINDS = {'.png', '.apng', '.jpg', '.jpeg', '.gif', '.webp'}
out, *roots = sys.argv[1:]
files = []
for r in map(Path, roots):
    files += [r] if r.is_file() else sorted(p for p in r.rglob('*') if p.is_file() and p.suffix.lower() in KINDS)
with open(out, 'wb') as f:
    for p in files:
        b = p.read_bytes()
        f.write(struct.pack('<I', len(b)) + b)
Path(out + '.names').write_text(''.join(f'{p}\n' for p in files))
print(len(files), 'files')

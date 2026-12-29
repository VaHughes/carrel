"""Writes src/srgb_table.blood from the tables of the `palette` crate 0.7.7."""
import re
import struct
from pathlib import Path
src = next(Path.home().glob('.cargo/registry/src/*/palette-0.7.7/src/encoding/lut/codegen.rs')).read_text()
a = src[src.index('static SRGB_U8_TO_F32'):src.index('pub static SRGB_F32_TO_U8')]
b = src[src.index('pub static SRGB_F32_TO_U8'):]
b = b[b.index('3294.6f32'):b.index('],', b.index('3294.6f32'))]
light = [struct.unpack('<I', struct.pack('<f', float(x)))[0] for x in re.findall(r'([-\d.]+(?:e-?\d+)?)f32', a)]
back = re.findall(r'(\d+)u32', b)
assert len(light) == 256 and len(back) == 104


def rows(v, n):
    return '\n'.join('    ' + ' '.join(f'{x},' for x in v[i:i + n]) for i in range(0, len(v), n))


out = Path(__file__).parent.parent / 'src/srgb_table.blood'
out.write_text(f'''/// Written by tools/gen_srgb.py. Do not edit.
namespace images

/// The light of each 8-bit sRGB value, as the bits of an `f32`.
const SRGB_LIGHT: [u32; 256] = [
{rows([f'0x{x:08X}' for x in light], 8)}
]

/// The way back: a line for each eighth of an octave of light, its start above
/// and its slope in the low 16 bits.
const LIGHT_SRGB: [u32; 104] = [
{rows(back, 8)}
]
''')

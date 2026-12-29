"""Takes the private functions the dumper needs out of the Rust sources:
extract.py REPO, in the dumper's folder. Points Cargo.toml at REPO too."""
import re
import sys
from pathlib import Path
repo=Path(sys.argv[1])
root=repo/'crates/carrel/src'
manifest=Path('Cargo.toml')
manifest.write_text(manifest.read_text().replace('@REPO@',str(repo)))
def fn(text,name):
    at=re.search(r'^fn '+name+r'\(',text,re.M).start()
    return text[at:text.index('\n}\n',at)+3]
m=(root/'main.rs').read_text(); r=(root/'render.rs').read_text()
out="use carrel::render::OscLink;\nuse ratatui::buffer::Buffer;\n"
for n in ('write_osc8','sgr','colour','b64'): out+='pub '+fn(m,n)
out+='pub '+fn(r,'read_back')
Path('src/extracted.rs').write_text(out)
reg=next(Path.home().glob('.cargo/registry/src/*/crossterm-0.29.0'))
Path('src/ct_parse.rs').write_text((reg/'src/event/sys/unix/parse.rs').read_text().split('#[cfg(test)]')[0])

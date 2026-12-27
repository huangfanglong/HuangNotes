"""Writes src/icons/shapes.rs from Phosphor's drawings: python crates/base/scripts/icons.py <folder with the .svg files> <names>"""
import pathlib, re, sys

folder, names = pathlib.Path(sys.argv[1]), sorted(set(pathlib.Path(sys.argv[2]).read_text().split()))
out = ['//! Phosphor icons, only those in use. Written by scripts/icons.py.', '', 'use rune::Icon;', '',
       '/// In the order of their names, to be found by halving.', '#[rustfmt::skip]', 'pub(super) static SHAPES: &[Icon] = &[']
for name in names:
    svg = (folder / f'{name}.svg').read_text(encoding='utf-8')
    body = re.sub(r'^<svg[^>]*>|</svg>\s*$', '', svg.strip())
    out.append(f'    Icon {{ name: "{name}", view: 256.0, body: r#"{body}"# }},')
out.append('];')
target = pathlib.Path(__file__).parent.parent / 'src/icons/shapes.rs'
target.parent.mkdir(parents=True, exist_ok=True)
target.write_text('\n'.join(out) + '\n', encoding='utf-8', newline='\n')
print(len(names), 'icons')

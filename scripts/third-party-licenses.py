#!/usr/bin/env python3
"""Write THIRD_PARTY_LICENSES.txt: the licence texts of everything compiled into the plug-ins.

Run it after changing dependencies, like generate-params.py:

    /usr/bin/python3 scripts/third-party-licenses.py

It covers the library as shipped (--no-default-features, both macOS CPUs), without build tools
and procedural macros. Crates that allow a choice are used under MIT where they offer it.
"""
import json, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
targets = ['aarch64-apple-darwin', 'x86_64-apple-darwin']
MIT = '''Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.'''


def run(*args):
    return subprocess.run(['cargo', *args], cwd=root, check=True, capture_output=True, text=True).stdout


packages = {(p['name'], p['version']): p
            for p in json.loads(run('metadata', '--locked', '--format-version', '1'))['packages']}
shipped = set()
for target in targets:
    tree = run('tree', '--locked', '--no-default-features', '-e', 'normal,no-proc-macro',
               '--target', target, '--prefix', 'none', '-f', '{p}')
    for line in filter(None, tree.splitlines()):
        name, version = line.split()[:2]
        if name != 'bird':
            shipped.add((name, version[1:]))


def license_files(package):
    folder = pathlib.Path(package['manifest_path']).parent
    files = sorted(f for f in folder.iterdir() if f.is_file()
                   and re.match(r'(licen[sc]e|copying|notice|copyright|unlicense)', f.name, re.I))
    expression = package['license'] or ''
    mit = [f for f in files if re.search(r'mit', f.name, re.I)]
    if mit and re.search(r'\bOR\b|/', expression):
        # Keep notices and third-party texts beside the chosen licence.
        return mit + [f for f in files if re.match(r'(notice|copyright)|.*third', f.name, re.I)]
    return files


texts, index = {}, []
def add(label, text):
    body = '\n'.join(line.rstrip() for line in text.replace('\r\n', '\n').split('\n')).strip('\n')
    texts.setdefault(body, [])
    if label not in texts[body]:
        texts[body].append(label)


for key in sorted(shipped):
    package = packages[key]
    label = f'{key[0]} {key[1]}'
    expression = package['license'] or 'see below'
    index.append(f'  {label}: {expression}. {package.get("repository") or ""}'.rstrip())
    files = license_files(package)
    if key[0] == 'nih_plug_egui':  # same repository as nih_plug, which holds the licence
        files = license_files(next(p for k, p in packages.items() if k[0] == 'nih_plug'))
    for f in files:
        add(label, f.read_text(encoding='utf-8', errors='replace'))
    if key[0] == 'vst3-sys':
        add(label, (root / 'LICENSE').read_text(encoding='utf-8'))
    if not files:
        if 'MIT' not in expression:
            raise SystemExit(f'{label} has no licence file and is not MIT: {expression}')
        # The crate is published without a licence file: the standard text and its declared authors.
        holders = ', '.join(re.sub(r'\s*<[^>]*>', '', a) for a in package['authors'])
        add(label, f'Copyright (c) {holders or "the " + key[0] + " authors"}\n\n{MIT}')
    if key[0] == 'epaint_default_fonts':
        fonts = pathlib.Path(package['manifest_path']).parent / 'fonts'
        for font, f in (('Hack font', 'Hack-Regular.txt'), ('Noto Emoji font', 'OFL.txt'),
                        ('Ubuntu Light font', 'UFL.txt'), ('emoji-icon-font', 'emoji-icon-font-mit-license.txt')):
            add(font, (fonts / f).read_text(encoding='utf-8', errors='replace'))
add('MTS-ESP client SDK', (root / 'vendor/mts-esp/LICENSE').read_text(encoding='utf-8'))
index.append('  MTS-ESP client SDK: ODDSound licence. https://github.com/ODDSound/MTS-ESP')
# C++ that the clap-wrapper crate compiles into the AU (macOS)
wrapper = pathlib.Path(next(p for k, p in packages.items() if k[0] == 'clap-wrapper')['manifest_path']).parent / 'external'
for label, f, url in (('free-audio clap-wrapper', 'clap-wrapper/LICENSE', 'https://github.com/free-audio/clap-wrapper'),
                      ('CLAP headers', 'clap/LICENSE', 'https://github.com/free-audio/clap'),
                      ('Apple AudioUnitSDK', 'AudioUnitSDK/LICENSE.txt', 'https://github.com/apple/AudioUnitSDK'),
                      ('ghc::filesystem', 'filesystem/LICENSE', 'https://github.com/gulrak/filesystem')):
    add(label, (wrapper / f).read_text(encoding='utf-8', errors='replace'))
    index.append(f'  {label} (in the AU, via clap-wrapper). {url}')

rule = '=' * 78
out = ['Third-party software in the BIRD plug-ins',
       '',
       'Made by scripts/third-party-licenses.py. BIRD itself is GPL-3.0-or-later (see LICENSE).',
       '', *index, '']
for body, labels in texts.items():
    out += [rule, ', '.join(labels), rule, '', body, '']
(root / 'THIRD_PARTY_LICENSES.txt').write_text('\n'.join(out), encoding='utf-8')
print(f'{len(shipped)} crates, {len(texts)} licence texts')

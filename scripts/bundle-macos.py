#!/usr/bin/env python3
"""Bundle locally built Apple Silicon or Intel artifacts. Does not install plugins."""
import pathlib, plistlib, shutil, subprocess
root = pathlib.Path(__file__).resolve().parent.parent
out = root / 'dist'
out.mkdir(exist_ok=True)
for suffix, binary, package in [('vst3','libbird.dylib','BNDL'),('clap','libbird.dylib','BNDL'),('app','bird','APPL')]:
    bundle = out / f'BIRD.{suffix}'
    contents = bundle / 'Contents'
    macos = contents / 'MacOS'
    macos.mkdir(parents=True, exist_ok=True)
    executable = 'bird' if suffix == 'app' else 'BIRD'
    shutil.copy2(root/'target'/'release'/binary, macos/executable)
    (macos/executable).chmod(0o755)
    info = dict(CFBundleName='BIRD',CFBundleDisplayName='BIRD',CFBundleIdentifier=f'audio.bird.waveguide.{suffix}',CFBundleExecutable=executable,CFBundlePackageType=package,CFBundleShortVersionString='0.2.0',CFBundleVersion='1',NSHighResolutionCapable=True,LSMinimumSystemVersion='11.0',NSPrincipalClass='NSApplication')
    with (contents/'Info.plist').open('wb') as f: plistlib.dump(info, f)
    subprocess.run(['codesign','--force','--sign','-',str(bundle)],check=True)
    print(bundle.relative_to(root))

#!/usr/bin/env python3
"""Bundle BIRD for macOS into dist/. Does not install plugins.

    scripts/bundle-macos.py              VST3, CLAP, AU and the standalone app for this Mac's CPU,
                                         from an existing `cargo build --release`
    scripts/bundle-macos.py --universal  VST3, CLAP and AU only, built for Apple Silicon and Intel
                                         and joined with lipo (used by scripts/make-pkg.sh)
"""
import pathlib, plistlib, re, shutil, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
out = root / 'dist'
universal = '--universal' in sys.argv[1:]
version = re.search(r'^version = "(.+)"', (root / 'Cargo.toml').read_text(), re.M).group(1)
targets = ['aarch64-apple-darwin', 'x86_64-apple-darwin']


def build_universal_lib():
    """Build the plugin library for both CPUs (without the standalone app's dependencies) and lipo it."""
    slices = []
    for target in targets:
        subprocess.run(['cargo', 'build', '--release', '--lib', '--no-default-features', '--target', target],
                       cwd=root, check=True)
        slices.append(str(root / 'target' / target / 'release' / 'libbird.dylib'))
    joined = root / 'target' / 'universal' / 'libbird.dylib'
    joined.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(['lipo', '-create', *slices, '-output', str(joined)], check=True)
    return joined


if universal:
    lib = build_universal_lib()
    bundles = [('vst3', lib, 'BNDL'), ('clap', lib, 'BNDL'), ('component', lib, 'BNDL')]
else:
    release = root / 'target' / 'release'
    bundles = [('vst3', release / 'libbird.dylib', 'BNDL'), ('clap', release / 'libbird.dylib', 'BNDL'),
               ('component', release / 'libbird.dylib', 'BNDL'),
               ('app', release / 'bird', 'APPL')]

out.mkdir(exist_ok=True)
for suffix, binary, package in bundles:
    bundle = out / f'BIRD.{suffix}'
    shutil.rmtree(bundle, ignore_errors=True)
    contents = bundle / 'Contents'
    macos = contents / 'MacOS'
    macos.mkdir(parents=True)
    executable = 'bird' if suffix == 'app' else 'BIRD'
    shutil.copy2(binary, macos / executable)
    if suffix == 'component':
        # The VST3 and CLAP are this same library, so they carry the AU's window class too. macOS keeps one class
        # of each name per app: with the VST3 loaded first, the host found that one, not ours, and the AU had no
        # window. So the AU's copy gets a name of its own, of the same length.
        code = binary.read_bytes()
        shared, own = b'wrapAsAUV2_cocoaUI_', b'wrapInAUV2_cocoaUI_'
        assert len(shared) == len(own) and code.count(shared), 'the AU window class is not where it was: see clap-wrapper/build.rs'
        (macos / executable).write_bytes(code.replace(shared, own))
    (macos / executable).chmod(0o755)
    info = dict(CFBundleName='BIRD', CFBundleDisplayName='BIRD', CFBundleIdentifier=f'audio.bird.waveguide.{suffix}',
                CFBundleExecutable=executable, CFBundlePackageType=package, CFBundleShortVersionString=version,
                CFBundleVersion=version, NSHighResolutionCapable=True, LSMinimumSystemVersion='11.0',
                NSPrincipalClass='NSApplication')
    if suffix == 'component':
        # The AU: the same library exports GetPluginFactoryAUV2 (clap-wrapper, see src/plugin.rs).
        major, minor, patch = (int(n) for n in version.split('.'))
        info['AudioComponents'] = [dict(
            name='SpaceKidLabs: BIRD', description='A semi-modular waveguide instrument',
            factoryFunction='GetPluginFactoryAUV2', type='aumu', subtype='Bird', manufacturer='SpKL',
            version=major * 65536 + minor * 256 + patch, sandboxSafe=True)]
        del info['NSPrincipalClass']
    with (contents / 'Info.plist').open('wb') as f:
        plistlib.dump(info, f)
    # The licences travel with the binary (before signing, so the signature covers them).
    resources = contents / 'Resources'
    resources.mkdir()
    for text in ('LICENSE', 'THIRD_PARTY_LICENSES.txt'):
        shutil.copy2(root / text, resources / text)
    subprocess.run(['codesign', '--force', '--sign', '-', str(bundle)], check=True)
    print(bundle.relative_to(root))

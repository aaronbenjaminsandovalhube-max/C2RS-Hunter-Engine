#!/usr/bin/env python3
"""Package only named host tools, tracked recipe/documentation files and license notices."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import zipfile

TOOLS = ('c2-launcher', 'c2-pc', 'c2-vr', 'c2-3ds-builder', 'c2-wiiu-builder')
DOCS = ('LICENSE', 'README.md', 'docs/BUNDLE.md', 'docs/PLAYING.md', 'docs/WINDOWS.md',
        'docs/3DS.md', 'docs/WIIU.md', 'docs/MODDING.md',
        'docs/RECIPES.md')
NOTICES = 'THIRD-PARTY-NOTICES.txt'


def release_notes(root):
    """The notes of the workspace version being packaged."""
    manifest = (root / 'pc-ver/Cargo.toml').read_text(encoding='utf-8')
    version = re.search(r'^\[workspace\.package\]\n(?:(?!\[).*\n)*?version = "([^"]+)"',
                        manifest, re.MULTILINE)
    if not version:
        raise ValueError('No workspace version in pc-ver/Cargo.toml')
    return f'docs/releases/v{version.group(1)}.md'


def collect(root, pc, cooker, platform):
    suffix = '.exe' if platform == 'windows' else ''
    files = {name + suffix: pc / (name + suffix) for name in TOOLS}
    files['c2-cook' + suffix] = cooker / ('c2-cook' + suffix)
    files.update({name: root / name for name in (*DOCS, release_notes(root))})
    # Never glob a working recipe directory: it can contain personal instances.
    tracked = subprocess.check_output(
        ['git', '-C', str(root), 'ls-files', '-z', '--', 'recipes'],
    ).decode().split('\0')
    files.update({name: root / name for name in tracked if name.endswith('.toml')})
    if 'recipes/bases/c2-vanilla.toml' not in files:
        raise ValueError('Missing tracked base-game hash list')
    for name, path in files.items():
        if path.is_symlink() or not path.is_file():
            raise ValueError(f'Missing or symlinked input: {name}')
        if not path.stat().st_size:
            raise ValueError(f'Empty input: {name}')
    return files


def package(root, pc, cooker, platform, output, notices):
    files = collect(root, pc, cooker, platform)
    payload = {name: path.read_bytes() for name, path in files.items()}
    payload[NOTICES] = notices
    payload['manifest.json'] = (json.dumps({
        'revision': subprocess.check_output(
            ['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip(),
        'platform': platform,
        'tracked_changes': bool(subprocess.check_output(
            ['git', '-C', str(root), 'diff', 'HEAD', '--name-only'])),
        'sha256': {name: hashlib.sha256(data).hexdigest()
                   for name, data in sorted(payload.items())},
    }, indent=2) + '\n').encode()
    output.mkdir(parents=True, exist_ok=True)
    archive = output / ('windows.zip' if platform == 'windows' else 'linux.tar')
    if platform == 'windows':
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as bundle:
            for name, data in sorted(payload.items()):
                bundle.writestr(name, data)
        with zipfile.ZipFile(archive) as bundle:
            assert bundle.testzip() is None
            assert set(bundle.namelist()) == set(payload)
    else:
        with tarfile.open(archive, 'w') as bundle:
            for name, data in sorted(payload.items()):
                info = tarfile.TarInfo(name)
                info.size = len(data)
                info.mode = 0o755 if '/' not in name and name.startswith('c2-') else 0o644
                bundle.addfile(info, io.BytesIO(data))
        with tarfile.open(archive) as bundle:
            assert set(bundle.getnames()) == set(payload)
            for member in bundle:
                assert bundle.extractfile(member).read() == payload[member.name]
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument('--pc', required=True, type=Path)
    parser.add_argument('--cooker', required=True, type=Path)
    parser.add_argument('--platform', required=True, choices=('windows', 'linux'))
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    # Imported here: reading the lockfiles needs cargo, packaging does not.
    import third_party_notices
    notices = third_party_notices.collect(args.root.resolve(), args.platform)
    print(package(args.root, args.pc, args.cooker, args.platform, args.output, notices))


if __name__ == '__main__':
    main()

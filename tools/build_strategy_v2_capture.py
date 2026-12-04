"""Build a pinned, capture-enabled v2 Strategy native binary under E:/ach."""
import os
from pathlib import Path
import shutil
import subprocess

from tools import ach_hierarchical_campaign as campaign
from tools import ach_multiwave_census as census


def main():
    root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
    out = root / 'v2-build-b'
    target = Path('E:/ach/cache/cargo/ach/strategy-v2-capture-b-20261204')
    if target.exists() or out.exists():
        raise ValueError('v2 Cargo target already exists')
    out.mkdir()
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=campaign.ROOT, text=True).strip()
    minibar_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=campaign.ROOT.parent / 'minibar', text=True).strip()
    source = campaign.launch_capture_sources(out)
    source_root = source.parent
    def source_hashes():
        return {str(path.relative_to(source_root)): census.sha256(path)
                for path in sorted(source_root.rglob('*')) if path.is_file()}
    hashes = source_hashes()
    census.persist(out / 'source-hashes.json', hashes)
    temp = out / 'tmp'; temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp))
    if 'CARGO_ENCODED_RUSTFLAGS' in env:
        env['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join(filter(None, [env['CARGO_ENCODED_RUSTFLAGS'], '--cfg',
                                                                    'ach_minibar_weapon_launch_capture']))
    else:
        env['RUSTFLAGS'] = (env.get('RUSTFLAGS', '') + ' --cfg ach_minibar_weapon_launch_capture').strip()
    with (out / 'build.log').open('wb') as log:
        subprocess.run(['cargo', 'build', '--release', '--locked', '--offline', '-j', '1', '--target-dir', str(target),
                        '-p', 'ach-runner', '--bin', 'ach-opening'], cwd=source, env=env,
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=3600)
    if source_hashes() != hashes:
        raise ValueError('isolated build sources changed during compilation')
    binary = out / 'ach-opening-v2.exe'; shutil.copy2(target / 'release/ach-opening.exe', binary)
    receipt = {'binary': str(binary), 'binary_sha256': census.sha256(binary), 'commit': commit,
               'minibar_commit': minibar_commit, 'source_hashes_sha256': census.sha256(out / 'source-hashes.json'),
               'capture_patch_sha256': census.sha256(source / 'patches/minibar-weapon-launch-capture.patch'),
               'source': str(source), 'cargo_target': str(target), 'sealed_calls': 0}
    census.persist(out / 'build-receipt.json', receipt)
    print('Built capture-enabled v2 binary:', binary, receipt['binary_sha256'], flush=True)


if __name__ == '__main__':
    main()

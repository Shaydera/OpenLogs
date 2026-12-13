#!/usr/bin/env python3
"""Uploads the exported game data to the `game-data` release, or unpacks it from there.

    game-data-package.py upload ui/public/game-data
    game-data-package.py download ui/public/game-data [--uploaded-today]

Needs the GitHub CLI, signed in or given GH_TOKEN, and GH_REPO outside a checkout of the repo.
In a workflow, `download` writes `found=true|false` to GITHUB_OUTPUT.
"""

import argparse
import datetime
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

RELEASE = 'game-data'
ASSET = 'openlogs-game-data.tar.gz'
NOTES = (
    'The game data the release ships when it cannot export it from wago.tools. '
    'Each successful release export replaces it; '
    'upload one yourself with `.github/scripts/game-data-package.py upload`.'
)


def gh(*args):
    return subprocess.run(['gh', *args], check=True, text=True, capture_output=True).stdout


def uploaded_at():
    try:
        assets = json.loads(gh('release', 'view', RELEASE, '--json', 'assets'))['assets']
    except subprocess.CalledProcessError:
        return None
    for asset in assets:
        if asset['name'] == ASSET:
            return datetime.datetime.fromisoformat(asset['updatedAt'].replace('Z', '+00:00'))
    return None


def fetched_on(game_data):
    manifest = json.loads((game_data / 'manifest.json').read_text(encoding='utf-8'))
    fetched = datetime.datetime.fromtimestamp(manifest['fetchedUnixMs'] / 1000, datetime.UTC)
    return fetched.date().isoformat()


def set_output(name, value):
    if path := os.environ.get('GITHUB_OUTPUT'):
        with open(path, 'a', encoding='utf-8') as output:
            output.write(f'{name}={value}\n')


def upload(game_data):
    fetched = fetched_on(game_data)
    with tempfile.TemporaryDirectory() as scratch:
        package = Path(scratch) / ASSET
        with tarfile.open(package, 'w:gz') as tar:
            for entry in sorted(game_data.iterdir()):
                tar.add(entry, arcname=entry.name)
        try:
            gh('release', 'view', RELEASE, '--json', 'tagName')
        except subprocess.CalledProcessError:
            gh('release', 'create', RELEASE, '--prerelease', '--latest=false',
               '--title', 'Game data', '--notes', NOTES)
        gh('release', 'upload', RELEASE, str(package), '--clobber')
    print(f'Uploaded the game data exported on {fetched} to the {RELEASE} release.')


def download(game_data, uploaded_today):
    uploaded = uploaded_at()
    today = datetime.datetime.now(datetime.UTC).date()
    if uploaded is None or uploaded_today and uploaded.date() != today:
        set_output('found', 'false')
        if uploaded_today:
            print('No game data package was uploaded today (UTC).')
            return 0
        print(f'::error::The {RELEASE} release holds no game data package.')
        return 1
    with tempfile.TemporaryDirectory() as scratch:
        gh('release', 'download', RELEASE, '--pattern', ASSET, '--dir', scratch)
        shutil.rmtree(game_data, ignore_errors=True)
        game_data.mkdir(parents=True)
        with tarfile.open(Path(scratch) / ASSET) as tar:
            tar.extractall(game_data, filter='data')
    fetched = fetched_on(game_data)
    set_output('found', 'true')
    if uploaded_today:
        print(f'Using the game data package uploaded today, exported on {fetched}.')
    else:
        print(f'::warning::The export failed, so the release ships the game data package '
              f'uploaded on {uploaded.date().isoformat()}, exported on {fetched}.')
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('upload').add_argument('game_data', type=Path)
    fetch = commands.add_parser('download')
    fetch.add_argument('game_data', type=Path)
    fetch.add_argument('--uploaded-today', action='store_true')
    args = parser.parse_args()
    if args.command == 'upload':
        upload(args.game_data)
        return 0
    return download(args.game_data, args.uploaded_today)


if __name__ == '__main__':
    sys.exit(main())

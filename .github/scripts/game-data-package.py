#!/usr/bin/env python3
"""Uploads exported game data, raid maps or raid rooms to the `game-data` release, or unpacks them from there.

    game-data-package.py upload ui/public/game-data
    game-data-package.py download ui/public/game-data [--uploaded-today]
    game-data-package.py upload ui/public/raid-maps --package raid-maps
    game-data-package.py download ui/public/raid-maps --package raid-maps
    game-data-package.py upload ui/public/raid-rooms --package raid-rooms
    game-data-package.py download ui/public/raid-rooms --package raid-rooms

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
from typing import NamedTuple

RELEASE = 'game-data'


class Package(NamedTuple):
    asset: str
    # The export writes it last, so a folder without it is incomplete.
    index: str


GAME_DATA = 'game-data'
RAID_MAPS = 'raid-maps'
RAID_ROOMS = 'raid-rooms'
PACKAGES = {
    GAME_DATA: Package('openlogs-game-data.tar.gz', 'manifest.json'),
    RAID_MAPS: Package('openlogs-raid-maps.tar.gz', 'maps.json'),
    RAID_ROOMS: Package('openlogs-raid-rooms.tar.gz', 'rooms.json'),
}
NOTES = 'The game data the release ships when it cannot export it from wago.tools, and its raid maps and rooms.'


def gh(*args):
    return subprocess.run(['gh', *args], check=True, text=True, capture_output=True).stdout


def uploaded_at(package):
    try:
        assets = json.loads(gh('release', 'view', RELEASE, '--json', 'assets'))['assets']
    except subprocess.CalledProcessError:
        return None
    for asset in assets:
        if asset['name'] == package.asset:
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


def upload(name, folder):
    package = PACKAGES[name]
    if not (folder / package.index).is_file():
        print(f'::error::{folder} holds no complete export: {package.index} is missing.')
        return 1
    exported = f' exported on {fetched_on(folder)}' if name == GAME_DATA else ''
    with tempfile.TemporaryDirectory() as scratch:
        archive = Path(scratch) / package.asset
        with tarfile.open(archive, 'w:gz') as tar:
            for entry in sorted(folder.iterdir()):
                tar.add(entry, arcname=entry.name)
        try:
            gh('release', 'view', RELEASE, '--json', 'tagName')
        except subprocess.CalledProcessError:
            gh('release', 'create', RELEASE, '--prerelease', '--latest=false',
               '--title', 'Game data', '--notes', NOTES)
        gh('release', 'upload', RELEASE, str(archive), '--clobber')
    print(f'Uploaded the {name} package{exported} to the {RELEASE} release.')
    return 0


def download(name, folder, uploaded_today):
    package = PACKAGES[name]
    uploaded = uploaded_at(package)
    today = datetime.datetime.now(datetime.UTC).date()
    if uploaded is None or uploaded_today and uploaded.date() != today:
        set_output('found', 'false')
        if uploaded_today:
            print(f'No {name} package was uploaded today (UTC).')
            return 0
        print(f'::error::The {RELEASE} release holds no {name} package.')
        return 1
    with tempfile.TemporaryDirectory() as scratch:
        gh('release', 'download', RELEASE, '--pattern', package.asset, '--dir', scratch)
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        with tarfile.open(Path(scratch) / package.asset) as tar:
            tar.extractall(folder, filter='data')
    if name != GAME_DATA:
        set_output('found', 'true')
        print(f'Using the {name} package uploaded on {uploaded.date().isoformat()}.')
        return 0
    fetched = fetched_on(folder)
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
    put = commands.add_parser('upload')
    fetch = commands.add_parser('download')
    for command in (put, fetch):
        command.add_argument('folder', type=Path)
        command.add_argument('--package', choices=PACKAGES, default=GAME_DATA)
    fetch.add_argument('--uploaded-today', action='store_true')
    args = parser.parse_args()
    if args.command == 'upload':
        return upload(args.package, args.folder)
    return download(args.package, args.folder, args.uploaded_today)


if __name__ == '__main__':
    sys.exit(main())

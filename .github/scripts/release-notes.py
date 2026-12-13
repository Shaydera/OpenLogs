#!/usr/bin/env python3
"""Print a release's section of CHANGELOG.md as its notes, or nothing when the changelog has none."""
import pathlib
import re
import sys


def section(changelog, version):
    heading = re.compile(rf'^## {re.escape(version)}(?: |$)')
    lines = changelog.splitlines()
    start = next((i + 1 for i, line in enumerate(lines) if heading.match(line)), None)
    if start is None:
        return ''
    end = next((i for i in range(start, len(lines)) if lines[i].startswith('## ')), len(lines))
    return '\n'.join(lines[start:end]).strip()


def main():
    tag = sys.argv[1]
    changelog = pathlib.Path('CHANGELOG.md')
    notes = section(changelog.read_text('utf-8'), tag.removeprefix('v')) if changelog.is_file() else ''
    if notes:
        print(notes)
    else:
        print(f'::warning::CHANGELOG.md has no notes for {tag}, so GitHub generates the release notes.', file=sys.stderr)


if __name__ == '__main__':
    main()

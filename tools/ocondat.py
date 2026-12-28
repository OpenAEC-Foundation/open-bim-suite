#!/usr/bin/env python3
"""Takes over from a checkout of Project Ocondat all that `bim-library` has of it.

    python3 tools/ocondat.py PATH/TO/project-ocondat [--check]

runs the extractors of `tools/ocondat-*` one after another, from the root of this repository,
with the commit the checkout is at. What they write in `crates/bim-library/data` is the library's;
`git diff` shows what Ocondat changed. With `--check` the files are put back as they were, and the
ones that would change are named: the exit code is 1 if there are any.

A checkout with changes of its own under what is read is refused: the commit would not say what
was taken.
"""
import subprocess
import sys
from pathlib import Path

DATA = Path("crates/bim-library/data")
# what is run, what it reads of the checkout, and how many digits of the commit it writes
STEPS = [
    ("tools/ocondat-materials/extract.py", "BlenderBIM/Library.xlsx", 40),
    ("tools/ocondat-steel/extract.py", "steelprofile.json", 40),
    ("tools/ocondat-grades/extract.py", "Libraries/Netherlands/data/hout.py", 40),
    ("tools/ocondat-components/extract.py", "", 9),
    ("tools/ocondat-components/drawings.py", "", 9),
]
READ = ["BlenderBIM/Library.xlsx", "steelprofile.json", "Libraries/Netherlands/data/hout.py", "DXF Library/component-library", "DXF Library/components/Generic"]


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip()


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    check = len(args) + 1 < len(sys.argv)
    if len(args) != 1 or not DATA.is_dir():
        sys.exit(__doc__)
    root = Path(args[0])
    if changed := git(root, "status", "--porcelain", "--", *READ):
        sys.exit(f"the checkout has changes of its own:\n{changed}")
    commit = git(root, "rev-parse", "HEAD")
    before = {path: path.read_bytes() for path in sorted(DATA.glob("ocondat-*.json"))}
    changed = []
    try:
        for script, source, digits in STEPS:
            print(f"== {script}", flush=True)
            subprocess.run([sys.executable, "-X", "utf8", script, str(root / source), commit[:digits]], check=True)
        for path in sorted(DATA.glob("ocondat-*.json")):
            if path.read_bytes().replace(b"\r\n", b"\n") != before.get(path, b"").replace(b"\r\n", b"\n"):
                changed.append(path)
    finally:
        if check:
            for path in DATA.glob("ocondat-*.json"):
                if path in before:
                    path.write_bytes(before[path])
                else:
                    path.unlink()
    print(f"commit {commit}: " + (", ".join(p.name for p in changed) + " changed" if changed else "nothing changed"))
    sys.exit(1 if check and changed else 0)


if __name__ == "__main__":
    main()

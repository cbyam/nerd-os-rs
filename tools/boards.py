#!/usr/bin/env python3
"""The released boards, read from their board files (components/rust_core/src/board/defs/).

Prints the GitHub Actions build matrix as JSON, one entry per board with a
non-empty RELEASE_LABEL:

    {"include": [{"board": "NERDAXE", "label": "NerdAxe", "upload_www": false}, ...]}

`upload_www` is true for one board only: www.bin is the same for every board,
so one build uploads it.

    python3 tools/boards.py            # the matrix
    python3 tools/boards.py --list     # BOARD and label, one per line
"""

import json
import re
import sys
from pathlib import Path

DEFS = Path(__file__).resolve().parent.parent / "components/rust_core/src/board/defs"
# the build that uploads www.bin (as before the board files)
WWW_BOARD = "NERDQAXEPLUS"
CONST = re.compile(r'^pub\(super\) const (BUILD_NAME|RELEASE_LABEL): &str = "([^"]*)";$', re.M)


def boards():
    out = []
    for f in sorted(DEFS.glob("*.rs")):
        if f.name == "mod.rs":
            continue
        c = dict(CONST.findall(f.read_text()))
        if "BUILD_NAME" not in c or "RELEASE_LABEL" not in c:
            sys.exit(f"{f}: BUILD_NAME or RELEASE_LABEL missing")
        out.append((c["BUILD_NAME"], c["RELEASE_LABEL"]))
    return out


def main():
    released = [(b, l) for b, l in boards() if l]
    if WWW_BOARD not in [b for b, _ in released]:
        sys.exit(f"{WWW_BOARD} (uploads www.bin) is not a released board")
    if "--list" in sys.argv[1:]:
        for b, l in released:
            print(b, l)
        return
    print(json.dumps({"include": [
        {"board": b, "label": l, "upload_www": b == WWW_BOARD} for b, l in released
    ]}))


if __name__ == "__main__":
    main()

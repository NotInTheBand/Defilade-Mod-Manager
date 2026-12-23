"""Stops a build for players that contains mods in agreed lobbies, which is only for development.

no-lobby-mods.py <program>...          fails if one of them contains it
no-lobby-mods.py --there <program>...  fails if one of them doesn't: shows that the search works

Everything that belongs to it carries MARK. Look at the program itself, because installers are
packed and the text can't be seen in them.
"""
import mmap
import sys

MARK = b"dmm-lobby-mods-not-for-release"
# In case someone takes the mark out: what the program can't do without.
OTHERS = [b"set_multiplayer_mods", b"dmm_lobby"]

args = sys.argv[1:]
wanted = args[:1] == ["--there"]
files = args[wanted:]
if not files:
    sys.exit("No program to look at.")
bad = False
for path in files:
    with open(path, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        found = [m.decode() for m in [MARK, *OTHERS] if data.find(m) >= 0]
    if wanted and MARK.decode() not in found:
        print(f"::error::{path} should contain {MARK.decode()}, but the search didn't find it.")
        bad = True
    elif not wanted and found:
        print(f"::error::{path} contains {', '.join(found)}. Build it without the feature lobby-mods.")
        bad = True
    else:
        print(f"{path}: {'found' if found else 'nothing found'}")
sys.exit(bad)

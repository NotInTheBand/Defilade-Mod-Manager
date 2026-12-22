"""Packs a build for Nexus Mods, which only takes archives.

nexus-zip.py <windows|mac|linux> <program> <output folder>
"""
import os
import re
import sys
import zipfile

system, program, out = sys.argv[1:]
version = re.search(r'^version = "(.*)"', open("Cargo.toml", encoding="utf-8").read(), re.M)[1]
app = "Defilade Mod Management"


def text(path):
    body = open(path, encoding="utf-8").read().replace("{{version}}", version)
    return body.replace("\n", "\r\n") if system == "windows" else body


os.makedirs(out, exist_ok=True)
path = os.path.join(out, f"Defilade-Mod-Management-{version}-{system}.zip")
with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    # Keeps the mark that lets Linux run it.
    z.write(program, f"{app}/{app}{os.path.splitext(program)[1]}")
    z.writestr(f"{app}/LICENSE.txt", text("LICENSE"))
    z.writestr(f"{app}/THIRD-PARTY-LICENSES.txt", text("THIRD-PARTY-LICENSES.txt"))
    z.writestr(f"{app}/README.txt", text(".github/nexus-readme.txt"))
print(path)

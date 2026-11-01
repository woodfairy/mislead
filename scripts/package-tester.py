#!/usr/bin/env python3
"""Package and smoke-test one native mislead-test release executable."""
import argparse
import pathlib
import subprocess
import tarfile
import tempfile
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument("--target", required=True)
parser.add_argument("--platform", required=True)
args = parser.parse_args()
root = pathlib.Path(__file__).resolve().parent.parent
windows = args.platform.startswith("windows-")
name = "mislead-test.exe" if windows else "mislead-test"
binary = root / "target" / args.target / "release" / name
files = [(binary, name), (root / "README.md", "README.md"), (root / "LICENSE", "LICENSE")]
dist = root / "dist"
dist.mkdir(exist_ok=True)
archive = dist / ("mislead-test-" + args.platform + (".zip" if windows else ".tar.gz"))
if windows:
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as result:
        for source, dest in files:
            result.write(source, dest)
else:
    with tarfile.open(archive, "w:gz") as result:
        for source, dest in files:
            result.add(source, arcname=dest)

with tempfile.TemporaryDirectory() as temp:
    if windows:
        with zipfile.ZipFile(archive) as result:
            result.extractall(temp)
    else:
        with tarfile.open(archive) as result:
            result.extractall(temp, filter="data")
    subprocess.run([str(pathlib.Path(temp) / name), "--version"], check=True)
print(archive)

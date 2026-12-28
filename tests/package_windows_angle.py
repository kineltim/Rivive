#!/usr/bin/env python3
"""Stage x64 ANGLE in the executable directory's angle/ subdirectory.

Usage: python tests/package_windows_angle.py dist

Electron 42.11.18 uses Chromium 148.0.7778.280 and Electron's patches/angle.
The DLL reports ANGLE 2.1.27626 (02124661c8f0). When updating, compare
SHASUMS256.txt with electron's npm checksums.json and recheck both PE import
tables (including delay imports), EGL/GLES exports and D3D11 support.
Windows 10/11 provides d3dcompiler_47.dll. Do not copy Microsoft's DLLs.
"""

import argparse
import hashlib
import html
from pathlib import Path
import shutil
import tempfile
import urllib.request
import zipfile


VERSION = "42.11.18"
URL = (
    f"https://github.com/electron/electron/releases/download/v{VERSION}/"
    f"electron-v{VERSION}-win32-x64.zip"
)
ARCHIVE_SHA256 = "95db2e9cdbe61d292f28ba42e863518b605115a79e6aebb3c21d5a99b28f35ba"
DLL_SHA256 = {
    "libEGL.dll": "fa8cf715db0e2a7a0f20a2b583221e439c484390b400ec70ff5956ea70d55aae",
    "libGLESv2.dll": "b6548524109b605155fcccccac8836c3d29dde3f1f6337f67a2bfb7931b9e0a0",
}
# Chromium DEPS: google/angle@1ba8ec3afdee39c6b8d5c7268598b4beca530d07/LICENSE
LICENSE_SHA256 = "bf4da21bd20bcfb5b60b7ecc67fa864a79be049e21d6178076887f178dd6c71a"


def verify(name, actual, expected):
    if actual != expected:
        raise SystemExit(f"{name}: SHA-256 mismatch: got {actual}, expected {expected}")


def package(archive, destination):
    with archive.open("rb") as source:
        digest = hashlib.sha256()
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    verify(archive, digest.hexdigest(), ARCHIVE_SHA256)

    with zipfile.ZipFile(archive) as release:
        files = {}
        for name, expected in DLL_SHA256.items():
            data = release.read(name)
            verify(name, hashlib.sha256(data).hexdigest(), expected)
            files[name] = data

        # Preserve the complete third-party notices and expose ANGLE's BSD
        # terms separately so recipients need not search Chromium's credits.
        files["LICENSE.electron.txt"] = release.read("LICENSE")
        notices = release.read("LICENSES.chromium.html")
        files["LICENSES.chromium.html"] = notices
        start = notices.index(b"<pre>// Copyright 2018 The ANGLE Project Authors.") + 5
        end = notices.index(b"</pre>", start)
        license_text = html.unescape(notices[start:end].decode()).replace("\r\n", "\n")
        files["LICENSE.angle.txt"] = license_text.encode()
        verify("ANGLE license", hashlib.sha256(files["LICENSE.angle.txt"]).hexdigest(), LICENSE_SHA256)

    destination.mkdir(parents=True, exist_ok=True)
    for name, data in files.items():
        (destination / name).write_bytes(data)
    print(f"Packaged ANGLE from Electron {VERSION} (win32-x64) in {destination}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="directory containing the executable")
    parser.add_argument("--archive", type=Path, help="use a cached Electron ZIP with the same SHA-256")
    args = parser.parse_args()
    destination = args.directory / "angle"
    if args.archive:
        package(args.archive, destination)
        return
    with tempfile.TemporaryDirectory() as temp:
        archive = Path(temp) / "electron.zip"
        with urllib.request.urlopen(URL, timeout=120) as response, archive.open("wb") as target:
            shutil.copyfileobj(response, target)
        package(archive, destination)


if __name__ == "__main__":
    main()

"""Archive layout and license-notice regression tests; no native binaries are executed."""

import hashlib
import json
import os
from pathlib import Path
import plistlib
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from package import package

EXECUTABLES = {
    "x86_64-unknown-linux-gnu": "cadence",
    "x86_64-pc-windows-msvc": "cadence.exe",
    "x86_64-apple-darwin": "Cadence.app/Contents/MacOS/cadence",
    "aarch64-apple-darwin": "Cadence.app/Contents/MacOS/cadence",
}


def create_dependency(root):
    """Create a crate with an embedded font and return its Cargo metadata."""
    crate = root / "dependency"
    (crate / "fonts").mkdir(parents=True)
    (crate / "fonts/OFL.txt").write_text("Embedded font license", encoding="utf-8")
    (crate / "LICENSE-MIT").write_text("Dependency license", encoding="utf-8")
    return {
        "resolve": {"root": "application"},
        "packages": [{
            "id": "dependency",
            "name": "fixture",
            "version": "1.0.0",
            "license": "MIT AND OFL-1.1",
            "manifest_path": str(crate / "Cargo.toml"),
        }],
    }


def read_archive(archive):
    """Return the contents and permissions of each file, without the top folder."""
    files = {}
    modes = {}
    if archive.name.endswith(".tar.gz"):
        with tarfile.open(archive) as stream:
            for member in stream.getmembers():
                if member.isfile():
                    name = member.name.split("/", 1)[1]
                    files[name] = stream.extractfile(member).read()
                    modes[name] = member.mode
        return files, modes

    with zipfile.ZipFile(archive) as stream:
        for info in stream.infolist():
            name = info.filename.split("/", 1)[1]
            # Reading a member also checks its CRC.
            files[name] = stream.read(info)
            modes[name] = info.external_attr >> 16
    return files, modes


class PackageTests(unittest.TestCase):
    def test_platform_layouts_checksums_and_font_notices(self):
        for target, executable in EXECUTABLES.items():
            with self.subTest(target=target), tempfile.TemporaryDirectory() as temporary:
                self.check_package(target, executable, Path(temporary))

    def check_package(self, target, executable, root):
        binary = root / "fixture-binary"
        binary.write_bytes(b"Packaging fixture; not an executable")
        metadata = json.dumps(create_dependency(root))
        with patch("package.subprocess.check_output", return_value=metadata):
            archive = package(target, binary, root / "output")

        checksum = Path(f"{archive}.sha256").read_text(encoding="utf-8").split()[0]
        self.assertEqual(checksum, hashlib.sha256(archive.read_bytes()).hexdigest())

        files, modes = read_archive(archive)
        self.assertIn(executable, files)
        self.assertIn("LICENSE", files)
        self.assertIn("docs/USER_GUIDE.md", files)
        self.assertIn(b"Embedded font license", files["THIRD_PARTY_LICENSES.txt"])
        # Windows hosts cannot store Unix executable bits; releases are packaged natively.
        if os.name != "nt" and "windows" not in target:
            self.assertTrue(modes[executable] & 0o111)
        if "apple" in target:
            plist = plistlib.loads(files["Cadence.app/Contents/Info.plist"])
            self.assertEqual(plist["CFBundleExecutable"], "cadence")
            self.assertEqual(plist["CFBundlePackageType"], "APPL")


if __name__ == "__main__":
    unittest.main()

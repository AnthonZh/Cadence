"""Package a compiled desktop application with documentation and dependency notices."""

import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "x86_64-pc-windows-msvc": "windows-x86_64",
    "x86_64-unknown-linux-gnu": "linux-x86_64",
    "x86_64-apple-darwin": "macos-x86_64",
    "aarch64-apple-darwin": "macos-aarch64",
}
DOCUMENTS = ("README.md", "LICENSE", "NOTICE", "CHANGELOG.md")
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "copyright")
INVENTORY_FIELDS = ("name", "version", "license", "repository", "source")


def locked_dependencies(target):
    """Return every dependency that Cargo resolves for the target."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    metadata = json.loads(subprocess.check_output(command, cwd=ROOT, text=True, encoding="utf-8"))
    application = metadata["resolve"]["root"]
    dependencies = [crate for crate in metadata["packages"] if crate["id"] != application]
    return sorted(dependencies, key=lambda crate: (crate["name"], crate["version"]))


def license_files(crate):
    """Find the license texts that ship inside a dependency."""
    directory = Path(crate["manifest_path"]).parent
    paths = set()
    if crate.get("license_file"):
        paths.add(directory / crate["license_file"])

    for path in directory.iterdir():
        if not path.name.lower().startswith(LICENSE_PREFIXES):
            continue
        if path.is_dir():
            paths.update(file for file in path.rglob("*") if file.is_file())
        elif path.is_file():
            paths.add(path)

    # Embedded fonts and other assets can carry separate license terms.
    for folder in ("fonts", "assets"):
        asset_directory = directory / folder
        if asset_directory.is_dir():
            paths.update(file for file in asset_directory.rglob("*.txt") if file.is_file())
    return sorted(paths)


def dependency_notices(target, destination):
    """Write the license texts and a machine-readable inventory of the dependencies."""
    notices = ["Third-party dependency notices", "Inventory includes build dependencies."]
    inventory = []
    for crate in locked_dependencies(target):
        inventory.append({field: crate.get(field) for field in INVENTORY_FIELDS})
        license_name = crate.get("license") or "See license text"
        source = crate.get("repository") or crate.get("source") or "Local dependency"
        notices.extend([
            "",
            "=" * 72,
            f'{crate["name"]} {crate["version"]}',
            f"License: {license_name}",
            f"Source: {source}",
        ])
        directory = Path(crate["manifest_path"]).parent
        for path in license_files(crate):
            text = path.read_text(encoding="utf-8", errors="replace")
            notices.extend(["", f"--- {path.relative_to(directory)} ---", text])

    notices_path = destination / "THIRD_PARTY_LICENSES.txt"
    notices_path.write_text("\n".join(notices) + "\n", encoding="utf-8")
    inventory_path = destination / "dependency-licenses.json"
    inventory_path.write_text(json.dumps(inventory, indent=2) + "\n", encoding="utf-8")


def create_macos_bundle(stage, version):
    """Create the app bundle and return where its executable belongs."""
    contents = stage / "Cadence.app" / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    shutil.copy2(ROOT / "assets/cadence-icon.svg", resources)

    # macOS accepts only the numeric part of the version.
    bundle_version = version.split("-")[0].split("+")[0]
    with (contents / "Info.plist").open("wb") as stream:
        plistlib.dump({
            "CFBundleName": "Cadence",
            "CFBundleDisplayName": "Cadence",
            "CFBundleIdentifier": "org.marchingdrill.editor",
            "CFBundleExecutable": "cadence",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": bundle_version,
            "CFBundleVersion": bundle_version,
            "NSHighResolutionCapable": True,
            "LSMinimumSystemVersion": "11.0",
        }, stream)
    return contents / "MacOS" / "cadence"


def stage_files(target, binary, version, stage):
    """Copy everything that belongs in the archive into the stage directory."""
    if "apple" in target:
        executable = create_macos_bundle(stage, version)
    elif "windows" in target:
        executable = stage / "cadence.exe"
    else:
        executable = stage / "cadence"
    executable.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(binary, executable)
    executable.chmod(executable.stat().st_mode | 0o111)

    for document in DOCUMENTS:
        shutil.copy2(ROOT / document, stage)
    shutil.copytree(ROOT / "docs", stage / "docs")
    shutil.copytree(ROOT / "assets", stage / "assets")
    if "linux" in target:
        shutil.copy2(ROOT / "assets/cadence-icon.svg", stage)
        shutil.copy2(ROOT / "packaging/cadence.desktop", stage)
    dependency_notices(target, stage)


def create_archive(target, stage, output):
    """Compress the stage directory in the usual format for the target."""
    if "linux" in target:
        archive = output / f"{stage.name}.tar.gz"
        with tarfile.open(archive, "w:gz") as stream:
            stream.add(stage, arcname=stage.name)
        return archive

    archive = output / f"{stage.name}.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as stream:
        for file in sorted(stage.rglob("*")):
            if file.is_file():
                stream.write(file, file.relative_to(stage.parent))
    return archive


def package(target, binary, output):
    """Build the release archive and its checksum, and return the archive path."""
    if not binary.is_file():
        raise FileNotFoundError(binary)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cadence-package-") as temporary:
        stage = Path(temporary) / f"cadence-{version}-{TARGETS[target]}"
        stage.mkdir()
        stage_files(target, binary, version, stage)
        archive = create_archive(target, stage, output)

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    checksum_path = archive.with_name(archive.name + ".sha256")
    # The Linux release job verifies this file, so Windows must not write CRLF.
    checksum_path.write_text(f"{digest}  {archive.name}\n", encoding="utf-8", newline="\n")
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, choices=TARGETS)
    parser.add_argument("--binary", type=Path, help="Override the compiled binary path")
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    arguments = parser.parse_args()

    suffix = ".exe" if "windows" in arguments.target else ""
    compiled = ROOT / "target" / arguments.target / "release" / f"cadence{suffix}"
    print(package(arguments.target, arguments.binary or compiled, arguments.output))


if __name__ == "__main__":
    main()

"""Validate the shipped contents and run Studio's headless check after extraction."""

from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import zipfile


def check(archive, folder):
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as source:
            source.extractall(folder)
        program = folder / "contextwiz.exe"
    else:
        with tarfile.open(archive, "r:gz") as source:
            source.extractall(folder, filter="data")
        program = folder / "contextwiz"
    if "-macos-" in archive.name:
        app = folder / "ContextWiz.app"
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        program = app / "Contents/MacOS/contextwiz"
        folder = app / "Contents/Resources"
    for name in ("LICENSE", "NOTICE", "README.md", "RUST-COPYRIGHT.html", "THIRD-PARTY-NOTICES.txt"):
        if not (folder / name).stat().st_size:
            raise ValueError(f"Empty document in {archive.name}: {name}")
    subprocess.run([program, "--verify"], cwd=folder, check=True, timeout=60)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        check(Path(sys.argv[1]), Path(work))

"""BuildWiz entry point for the desktop member of the ContextWiz workspace."""

import contextlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
BUILDWIZ = Path(os.environ["BUILDWIZ"])
VERSION = os.environ["APP_VERSION"]


def documents(target, folder):
    # Resolve from the desktop manifest so the inventory includes the GUI.
    # The only local dependency is our own engine, covered by LICENSE and NOTICE.
    sys.path.insert(0, str(BUILDWIZ))
    with contextlib.chdir(ROOT / "desktop"):
        import notices

        packages = notices.release_packages(target, "", False)
        third_party = [p for p in packages if Path(p["manifest_path"]) != ROOT / "Cargo.toml"]
        text = notices.render(target, third_party)
    (folder / "THIRD-PARTY-NOTICES.txt").write_text(text, encoding="utf-8", newline="\n")
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    shutil.copyfile(Path(sysroot) / "share/doc/rust/COPYRIGHT-library.html", folder / "RUST-COPYRIGHT.html")
    for name in ("LICENSE", "NOTICE", "README.md"):
        shutil.copyfile(ROOT / name, folder / name)


def macos(kind, *paths):
    # Assemble, sign locally and check the app with the same tools as the other Wiz apps.
    subprocess.run(
        ["bash", BUILDWIZ / "macos/package.sh", VERSION, kind, *paths, "dist"],
        env=dict(os.environ, APP_ROOT=str(ROOT / "desktop"), MACOSX_DEPLOYMENT_TARGET="12.0"),
        check=True,
    )


def build(system, target):
    with (ROOT / "desktop/Cargo.toml").open("rb") as file:
        if tomllib.load(file)["package"]["version"] != VERSION:
            raise ValueError("The engine and Studio versions must match")
    if system.startswith("macos-"):
        os.environ["MACOSX_DEPLOYMENT_TARGET"] = "12.0"
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", target, "-p", "contextwiz-studio"],
        check=True,
    )
    programs = ROOT / "target" / target / "release"
    with tempfile.TemporaryDirectory() as work:
        stage = Path(work)
        documents(target, stage)
        if system.startswith("macos-"):
            macos(system.removeprefix("macos-"), programs, stage)
            return
        windows = system.startswith("windows-")
        shutil.copy2(programs / ("contextwiz.exe" if windows else "contextwiz"), stage)
        shutil.make_archive(f"dist/contextwiz-{system}", "zip" if windows else "gztar", stage)


if __name__ == "__main__":
    if sys.argv[1:] == ["universal"]:
        macos("universal")
    else:
        build(*sys.argv[1:])

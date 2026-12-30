"""Build a local ZIP for the current OS and CPU with the Winc CLI."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "plugins/code-runner"
SYSTEM = {"darwin": "macos", "linux": "linux", "win32": "windows"}[sys.platform]
CPU = {"aarch64": "arm64", "x86_64": "x64", "amd64": "x64"}.get(
    platform.machine().lower(), platform.machine().lower())
NAME = "code-runner.exe" if SYSTEM == "windows" else "code-runner"


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def package():
    run("cargo", "build", "--locked", "--release")
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    executable = target / "release" / NAME
    local = SOURCE / ".winc-bin" / NAME
    local.parent.mkdir(exist_ok=True)
    staged = local.with_name(NAME + ".new")
    shutil.copy2(executable, staged)
    os.replace(staged, local)
    if SYSTEM == "macos":
        run("codesign", "--force", "--sign", "-", "--timestamp=none", local)
        run("codesign", "--verify", "--strict", local)
    manifest = json.loads((SOURCE / "plugin.json").read_bytes())
    manifest["platforms"] = [SYSTEM]
    bindings = manifest["contributes"]["keybindings"]
    manifest["contributes"]["keybindings"] = [
        {k: v for k, v in binding.items() if k != "platforms"}
        for binding in bindings if SYSTEM in binding.get("platforms", [SYSTEM])
    ]
    manifest["main"].pop("binaries", None)
    manifest["main"]["command"] = "${plugin:dir}/bin/" + NAME
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    output = dist / f"{manifest['id']}-{manifest['version']}-{SYSTEM}-{CPU}.zip"
    with tempfile.TemporaryDirectory(dir=dist) as tmp:
        folder = Path(tmp) / "code-runner"
        shutil.copytree(SOURCE, folder, ignore=shutil.ignore_patterns("bin", ".winc-bin", ".DS_Store"))
        (folder / "bin").mkdir()
        shutil.copy2(local, folder / "bin" / NAME)
        (folder / "plugin.json").write_text(
            json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        run("winc", "plugin", "check", folder)
        staged_zip = Path(tmp) / output.name
        run("winc", "plugin", "pack", folder, "-o", staged_zip)
        with ZipFile(staged_zip) as package:
            if package.testzip() or package.read("bin/" + NAME) != local.read_bytes():
                raise RuntimeError("Invalid packed program")
            if SYSTEM != "windows" and not (package.getinfo("bin/" + NAME).external_attr >> 16) & 0o111:
                raise RuntimeError("Executable mode lost")
        os.replace(staged_zip, output)
    print(output)
    print("SHA-256", hashlib.sha256(output.read_bytes()).hexdigest())


if __name__ == "__main__":
    package()

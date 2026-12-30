"""Update the Winc manifest using a single downloaded Actions run."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZipFile

from build_release import ROOT, TARGETS

MANIFEST = ROOT / "plugins/code-runner/plugin.json"
RELEASES = "https://github.com/sorosunrain/winc-code-runner/releases/download"


def package_info(folder, platform, version):
    name = f"code-runner-{platform}.zip"
    files = list(folder.rglob(name))
    if len(files) != 1:
        raise ValueError(f"Expected one {name}, found {len(files)}")
    archive = files[0]
    executable = "code-runner.exe" if platform.startswith("windows-") else "code-runner"
    with ZipFile(archive) as package:
        if package.namelist() != [executable] or package.testzip():
            raise ValueError(f"Invalid archive: {archive}")
        entry = package.getinfo(executable)
        if entry.file_size == 0 or not (entry.external_attr >> 16) & 0o111:
            raise ValueError(f"Missing executable: {archive}")
    data = archive.read_bytes()
    return {"url": f"{RELEASES}/{version}/{name}",
            "sha256": sha256(data).hexdigest(), "size": len(data)}


def pin(folder):
    manifest = json.loads(MANIFEST.read_bytes())
    manifest["main"]["binaries"] = {
        platform: package_info(folder, platform, manifest["version"])
        for platform in TARGETS
    }
    MANIFEST.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
                        encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="output of gh run download --dir")
    pin(parser.parse_args().folder)

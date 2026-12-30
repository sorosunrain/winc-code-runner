"""Build the per-architecture programs distributed through Winc's main.binaries."""
import argparse
from pathlib import Path
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "macos-arm64": "aarch64-apple-darwin",
    "macos-x64": "x86_64-apple-darwin",
    "linux-arm64": "aarch64-unknown-linux-gnu",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "windows-arm64": "aarch64-pc-windows-msvc",
    "windows-x64": "x86_64-pc-windows-msvc",
}


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def build(platform):
    target = TARGETS[platform]
    run("rustup", "target", "add", "--toolchain", "stable", target)
    run("rustup", "run", "stable", "cargo", "build", "--locked", "--release",
        "--target", target, "--target-dir", "target")
    name = "code-runner.exe" if platform.startswith("windows-") else "code-runner"
    program = ROOT / "target" / target / "release" / name
    if platform.startswith("macos-"):
        run("codesign", "--force", "--sign", "-", "--timestamp=none", program)
        run("codesign", "--verify", "--strict", program)
    output = ROOT / "dist" / f"code-runner-{platform}.zip"
    output.parent.mkdir(exist_ok=True)
    member = ZipInfo(name)
    member.create_system = 3
    member.external_attr = 0o100755 << 16
    with ZipFile(output, "w") as archive:
        archive.writestr(member, program.read_bytes(), compress_type=ZIP_DEFLATED)
    print(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platforms", nargs="+", choices=TARGETS)
    for platform in parser.parse_args().platforms:
        build(platform)

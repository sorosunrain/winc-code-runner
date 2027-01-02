"""Exercise real npm shims with the Windows runner and Node, without a shell in Winc."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from smoke import DEFAULT, Host


def check(root, package, entry, extension):
    prefix = root / package
    prefix.mkdir()
    subprocess.run(
        ["npm.cmd", "install", "--prefix", ".", "--ignore-scripts", "--no-audit",
         "--no-fund", package, "typescript@5.9.3"], cwd=prefix, check=True,
    )
    modules = prefix / "node_modules"
    script = modules / entry
    node = Path(shutil.which("node.exe"))
    source = prefix / ("sample & spaces." + extension)
    source.write_text("const value: string = 'runner-ok'; console.log(value)")
    # Limit discovery to this npm installation and Node. The runner must not
    # depend on any other TypeScript tools preinstalled on the CI machine.
    old_path = os.environ["PATH"]
    os.environ["PATH"] = os.pathsep.join(map(str, [modules / ".bin", node.parent]))
    try:
        host = Host(root, prefix)
    finally:
        os.environ["PATH"] = old_path
    try:
        host.file(source)
        plan = host.open()
        assert list(map(Path, plan["argv"])) == [node, script, source], plan
        result = subprocess.run(plan["argv"], cwd=prefix, capture_output=True, text=True, timeout=30,
                                env={**os.environ, "TS_NODE_COMPILER_OPTIONS": '{"module":"CommonJS","moduleResolution":"node"}'})
        assert result.returncode == 0 and result.stdout.strip() == "runner-ok", result
        host.done()
        print("PASS", package, "via node.exe")
    finally:
        host.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / ".winc-bin").mkdir()
        shutil.copy(DEFAULT / "plugin.json", root)
        shutil.copy(sys.argv[1], root / ".winc-bin/code-runner.exe")
        check(root, "tsx@4.20.6", "tsx/dist/cli.mjs", "tsx")
        check(root, "ts-node@10.9.2", "ts-node/dist/bin.js", "ts")

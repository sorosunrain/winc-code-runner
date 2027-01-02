"""Real Winc JSON-RPC frames, native programs, and throwaway source files."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DEFAULT = ROOT / "plugins/code-runner"


class Host:
    def __init__(self, plugin, root):
        self.root = root
        self.id = 0
        manifest = json.loads((plugin / "plugin.json").read_bytes())
        assert manifest["id"] == "sorosunrain.code-runner"
        for group in ("buttons", "menus", "keybindings"):
            for item in manifest["contributes"][group]:
                assert item["command"].startswith("main:" + manifest["id"] + ".")
        command = manifest["main"]["command"]
        if isinstance(command, dict):
            command = command[{"darwin": "macos", "linux": "linux", "win32": "windows"}[sys.platform]]
        command = command.replace("${plugin:dir}", str(plugin))
        self.runner = subprocess.Popen([command], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.event("initialize", protocol=1, locale="zh-CN", settings={}, workspace={"path": str(root)})

    def send(self, **obj):
        data = json.dumps({"jsonrpc": "2.0", **obj}, ensure_ascii=False).encode()
        self.runner.stdin.write(b"Content-Length: %d\r\n\r\n" % len(data) + data)
        self.runner.stdin.flush()

    def event(self, method, **params):
        self.send(method="winc/" + method, params=params)

    def read(self, method):
        head = self.runner.stdout.readline()
        assert head.startswith(b"Content-Length: "), head
        assert self.runner.stdout.readline() == b"\r\n"
        data = json.loads(self.runner.stdout.read(int(head.split(b":")[1])))
        assert data.get("method") == "winc/" + method, data
        return data

    def reply(self, method, result):
        m = self.read(method)
        self.send(id=m["id"], result=result)
        return m["params"]

    def file(self, path, action="run"):
        self.event("action", action=action, context={"source": "menu", "target": "file", "path": str(path)})

    def editor(self, path, text, selection=None, action="run", dirty=False, language="python"):
        doc = dict(text=text, path=str(path) if path else None, remote=None, language=language,
                   document=1, revision=3, modified=dirty, selections=[])
        if selection:
            line, col, end_line, end_col = selection
            doc["selections"] = [dict(start=dict(line=line, column=col),
                                      end=dict(line=end_line, column=end_col), reversed=False)]
        self.event("action", action=action, context={"source": "key", "target": "editor", "path": doc["path"]})
        assert self.reply("getEditor", doc)["text"] is True
        return doc

    def open(self, private=False):
        previous = self.id
        self.id += 1
        params = self.reply("openTerminal", {"id": self.id})
        assert params["show"]
        cwd = Path(params["cwd"]["path"])
        if private:
            assert cwd == Path(params["argv"][-1]).parent
            assert cwd.parent == Path(tempfile.gettempdir()) and cwd.name.startswith("winc_runner_")
            if os.name == "posix":
                assert cwd.stat().st_mode & 0o777 == 0o700
                assert Path(params["argv"][-1]).stat().st_mode & 0o777 == 0o600
        else:
            assert cwd == self.root
        assert self.read("setStatus")["params"]["id"] == "stop"
        if previous:
            assert self.reply("closeTerminal", {}) == {"id": previous}
        return params

    def done(self, code=0):
        self.event("terminalExited", id=self.id, code=code, signal=None)
        assert self.read("setStatus")["params"]["text"] is None

    def execute(self, expected="runner-ok", stdin="", status=0):
        params = self.open()
        result = subprocess.run(params["argv"], cwd=params["cwd"]["path"], input=stdin,
                                capture_output=True, text=True, timeout=60)
        assert result.returncode == status, (params["argv"], result.stderr)
        assert result.stdout.strip() == expected, (params["argv"], result.stdout)
        self.done(status)
        return params

    def close(self):
        self.event("exit")
        self.runner.wait(timeout=4)
        assert self.runner.returncode == 0


SAMPLES = {
    "js": ("node", "console.log('runner-ok')"),
    "ts": (("tsx", "bun", "ts-node", "node"), "const s: string='runner-ok'; console.log(s)"),
    "py": ("python" if os.name == "nt" else "python3", "print('runner-ok')"),
    "sh": ("sh", "echo runner-ok"),
    "go": ("go", 'package main\nimport "fmt"\nfunc main() { fmt.Println("runner-ok") }'),
    "java": ("java", 'class Test { public static void main(String[] a){System.out.println("runner-ok");} }'),
    "c": ("cc", '#include <stdio.h>\nint main(void){puts("runner-ok");return 0;}'),
    "cpp": ("c++", '#include <iostream>\nint main(){std::cout << "runner-ok";}'),
    "rs": ("rustc", 'fn main(){println!("runner-ok");}'),
    "swift": ("swift", 'print("runner-ok")'),
    "lua": ("lua", "print('runner-ok')"),
    "rb": ("ruby", "puts 'runner-ok'"),
    "php": ("php", '<?php echo "runner-ok";'),
    "pl": ("perl", 'print "runner-ok";'),
    "dart": ("dart", 'void main(){print("runner-ok");}'),
    "kts": ("kotlinc", 'println("runner-ok")'),
    "tsx": (("tsx", "bun"), "const x: string='runner-ok'; console.log(x)"),
}


def programs(h):
    for ext, (tools, body) in SAMPLES.items():
        if isinstance(tools, str):
            tools = (tools,)
        path = h.root / ("sample." + ext)
        path.write_text(body)
        h.file(path)
        if any(shutil.which(t) for t in tools):
            params = h.execute()
            if ext in ("c", "cpp", "rs"):
                assert not Path(params["argv"][-1]).parent.exists()
            print("PASS", ext)
        elif ext == "tsx":
            assert h.read("notify")["params"]["level"] == "error"
            print("PASS missing JSX runtime")
        else:
            params = h.open()
            assert str(path) in params["argv"]
            assert params["argv"][0] in tools
            h.done()
            print("PLAN ONLY", ext, "(tool not installed)")


def controls(h):
    path = h.root / "脚本 $dir; spaces.py"
    path.write_text("print('disk')\n")
    fragment = "print('runner-ok')"
    h.editor(path, "你😀" + fragment + "\nother", (1, 3, 1, 3 + len(fragment)), dirty=True)
    temp = Path(h.execute()["argv"][-1])
    assert not temp.exists() and path.read_text() == "print('disk')\n"
    h.editor(path, "wrong\r你😀" + fragment + "\r\nwrong\nwrong", (2, 3, 2, 3 + len(fragment)), dirty=True)
    h.execute()
    h.editor(path, "print(input())", dirty=True)
    assert h.execute(stdin="runner-ok\n")["save"] == "none"
    assert path.read_text() == "print('disk')\n"
    h.editor(None, "print('runner-ok')", dirty=True)
    h.execute()
    h.event("workspaceChanged", workspace=None)
    for mode in ("file", "workspace"):
        h.event("settingsChanged", settings={"cwd": mode})
        h.editor(None, "import os, sys\nassert os.path.samefile(sys.path[0], os.getcwd())", dirty=True)
        plan = h.open(private=True)
        cwd = Path(plan["cwd"]["path"])
        subprocess.run(plan["argv"], cwd=cwd, check=True, timeout=10)
        h.done()
        assert not cwd.exists()
    h.event("workspaceChanged", workspace={"path": str(h.root)})
    print("PASS CR selection and private Python import path, cwd, permissions and cleanup")
    h.event("settingsChanged", settings={"ignoreSelection": True})
    h.editor(path, path.read_text(), (1, 1, 1, 3))
    assert h.execute("disk")["argv"][-1] == str(path)
    h.event("settingsChanged", settings={"saveFileBeforeRun": True})
    doc = h.editor(path, "print(123)", dirty=True)
    assert not h.reply("getEditor", doc)["text"]
    assert h.open()["save"] == "file"
    h.done()
    doc = h.editor(path, "print(123)", dirty=True)
    h.reply("getEditor", dict(doc, revision=4))
    assert h.read("notify")["params"]["level"] == "error"
    h.event("settingsChanged", settings={})
    h.file(path, "pick")
    pick = h.read("showPick")
    items = [i["label"] for i in pick["params"]["items"]]
    h.send(id=pick["id"], result={"index": items.index("Python")})
    h.execute("disk")
    h.file(path, "custom")
    h.reply("showInput", {"value": 'python3 -u "$fullFileName"' if os.name != "nt" else "python -u $fullFileName"})
    assert h.execute("disk")["argv"][-1] == str(path)
    h.event("settingsChanged", settings={"executorMap": '{".py":["python3","$fullFileName"]}'})
    h.file(path)
    assert "python3" in h.reply("showInput", {"value": None})["value"]
    h.event("settingsChanged", settings={})
    h.event("action", action="run", context={"target": "editor", "remote": {"host": "test"}})
    assert h.read("notify")["params"]["level"] == "error"
    script = h.root / "script"
    script.write_text("#!/usr/bin/env python3\nprint('runner-ok')\n")
    h.file(script)
    h.execute()
    print("PASS selection, unsaved buffers, stdin, save guard, picker, custom command, remote rejection")


def stop(h):
    h.editor(None, "import time; time.sleep(40)", dirty=True)
    plan = h.open()
    child = subprocess.Popen(plan["argv"], cwd=h.root)
    try:
        h.event("action", action="run", context={"target": "editor"})
        assert h.read("notify")["params"]["level"] == "error"
        h.event("statusClicked", id="stop")
        assert h.reply("killTerminal", {}) == {"id": h.id}
        child.terminate()
        child.wait(timeout=4)
        h.done(143)
    finally:
        if child.poll() is None:
            child.kill()
    assert not Path(plan["argv"][-1]).exists()
    h.editor(None, "print(42)", dirty=True)
    opening = h.read("openTerminal")
    temp = Path(opening["params"]["argv"][-1])
    h.send(id=opening["id"], error={"code": -32004, "message": "Denied"})
    assert h.read("notify")["params"]["level"] == "error"
    assert not temp.exists()
    print("PASS stop request, duplicate launch protection and cleanup on host denial")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("plugin", nargs="?", type=Path, default=DEFAULT)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="Code Runner 测试 ") as folder:
        host = Host(args.plugin.resolve(), Path(folder))
        try:
            programs(host)
            controls(host)
            stop(host)
            host.close()
        finally:
            if host.runner.poll() is None:
                host.runner.terminate()

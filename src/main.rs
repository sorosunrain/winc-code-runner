mod commands;
mod source;
mod wire;

use anyhow::{bail, ensure, Context, Result};
use commands::{Language, LANGUAGES};
use serde_json::{json, Value};
use source::Scratch;
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use wire::Wire;

struct Run {
    id: u64,
    _files: Scratch,
    stopping: bool,
}

struct Runner {
    wire: Wire,
    settings: Value,
    workspace: Option<PathBuf>,
    zh: bool,
    active: Option<Run>,
    finished: Option<u64>,
}

fn local_path(v: &Value) -> Result<Option<PathBuf>> {
    ensure!(v["remote"].is_null(), "Local files only / 仅支持本机文件");
    let Some(path) = v["path"].as_str() else {
        return Ok(None);
    };
    let path = PathBuf::from(path);
    ensure!(path.is_absolute(), "Expected absolute path");
    Ok(Some(path))
}

fn first_line(path: &Path) -> Result<String> {
    let mut data = Vec::new();
    File::open(path)?.take(512).read_to_end(&mut data)?;
    Ok(String::from_utf8_lossy(&data)
        .split(['\r', '\n'])
        .next()
        .unwrap_or("")
        .to_string())
}

impl Runner {
    fn new() -> Self {
        Self {
            wire: Wire::new(),
            settings: Value::Null,
            workspace: None,
            zh: false,
            active: None,
            finished: None,
        }
    }

    fn tr<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        if self.zh {
            zh
        } else {
            en
        }
    }

    fn pick(&mut self, selected: Option<&Language>) -> Result<Option<&'static Language>> {
        let items: Vec<_> = LANGUAGES.iter().map(|l| json!({
            "label":l.title, "detail":l.suffixes.iter().map(|s|format!(".{s}")).collect::<Vec<_>>().join(" ")
        })).collect();
        let selected = selected
            .and_then(|l| LANGUAGES.iter().position(|item| item.id == l.id))
            .unwrap_or(0);
        let result = self.wire.call(
            "winc/showPick",
            json!({
                "title":self.tr("选择运行语言","Run By Language"),
                "items":items,"selected":selected
            }),
        )?;
        Ok(result["index"]
            .as_u64()
            .and_then(|i| LANGUAGES.get(i as usize)))
    }

    fn custom_input(&mut self, value: &str) -> Result<Option<String>> {
        ensure!(
            !value.contains(['\r', '\n', '\0']),
            "Use a single-line command"
        );
        let result = self.wire.call(
            "winc/showInput",
            json!({
                "title":self.tr("确认运行命令，回车执行","Confirm command to run"),
                "value":value,"placeholder":"node --trace-warnings $fullFileName"
            }),
        )?;
        Ok(result["value"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned))
    }

    fn start(&mut self, action: &str, ctx: &Value) -> Result<()> {
        let target = ctx["target"].as_str().unwrap_or("editor");
        ensure!(
            ctx["page"].is_null() && matches!(target, "editor" | "file" | "tab"),
            "Open a source file / 请先打开代码文件"
        );
        let requested = local_path(ctx)?;
        let editor = if target == "editor" {
            let value = self.wire.call("winc/getEditor", json!({"text":true}))?;
            ensure!(
                value.is_object(),
                "No active text document / 请先打开代码文件"
            );
            value
        } else {
            Value::Null
        };
        let path = if target == "editor" {
            let actual = local_path(&editor)?;
            ensure!(
                requested.is_none() || requested == actual,
                "Active file changed / 当前文件已切换"
            );
            actual
        } else {
            let file = requested.context("Select a local file / 请选择本地文件")?;
            ensure!(file.is_file(), "Not a regular file / 请选择普通文件");
            Some(file)
        };
        let text = editor["text"].as_str().unwrap_or("");
        let selection =
            if action == "file" || self.settings["ignoreSelection"] == true || target != "editor" {
                None
            } else {
                source::selection(&editor, text)?
            };
        let save = selection.is_none()
            && path.is_some()
            && editor["modified"] == true
            && self.settings["saveFileBeforeRun"] == true
            && editor["readOnly"] != true;
        let content = if selection.is_some() {
            selection
        } else if target == "editor" && (path.is_none() || (editor["modified"] == true && !save)) {
            Some(editor["text"].as_str().context("Missing editor text")?)
        } else {
            None
        };

        let mut scratch = Scratch::default();
        // A loose untitled buffer needs a private import path and working directory.
        let parent = match path
            .as_deref()
            .and_then(Path::parent)
            .or(self.workspace.as_deref())
        {
            Some(dir) => dir.to_owned(),
            None => scratch.directory()?.to_owned(),
        };
        let workspace = self.workspace.clone().unwrap_or_else(|| parent.clone());
        let cwd = if self.settings["cwd"] == "workspace" {
            &workspace
        } else {
            &parent
        };
        ensure!(cwd.is_dir(), "Folder unavailable / 工作目录不可用");
        let name = path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let ext = path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let lang_id = editor["language"].as_str().unwrap_or("");
        let mut lang = commands::detect(&ext, lang_id);
        let mut override_name = None;
        if self.settings["respectShebang"] != false && action != "pick" && action != "custom" {
            let line = if target == "editor" {
                text.split(['\r', '\n']).next().unwrap_or("").to_owned()
            } else {
                first_line(path.as_deref().unwrap())?
            };
            if let Some((l, interpreter)) = commands::shebang(&line) {
                lang = Some(l);
                override_name = Some(interpreter);
            }
        }
        let mut custom = None;
        if action == "custom" {
            let initial = self.settings["customCommand"]
                .as_str()
                .unwrap_or("")
                .to_string();
            custom = self.custom_input(&initial)?;
            if custom.is_none() {
                return Ok(());
            }
        } else if action != "pick" {
            let map = self.settings["executorMap"].as_str().unwrap_or("{}");
            if let Some(rule) =
                commands::configured(map, name, &ext, lang.map_or(lang_id, |l| l.id))?
            {
                custom = self.custom_input(&rule)?;
                if custom.is_none() {
                    return Ok(());
                }
            }
        }
        if action == "pick" || (lang.is_none() && custom.is_none()) {
            lang = self.pick(lang)?;
            if lang.is_none() {
                return Ok(());
            }
        }
        // Saving is delegated to Winc. Never save a tab the user switched to
        // while a language or command prompt was open.
        if save {
            let now = self.wire.call("winc/getEditor", json!({"text":false}))?;
            ensure!(
                now["document"] == editor["document"]
                    && now["revision"] == editor["revision"]
                    && local_path(&now)? == path,
                "Document changed / 文件已变化，请重新运行"
            );
        }
        let suffix = match lang {
            Some(l) if !l.suffixes.contains(&ext.as_str()) && custom.is_none() => l.suffixes[0],
            _ if !ext.is_empty() => &ext,
            Some(l) => l.suffixes[0],
            None => "txt",
        };
        let file = match content {
            Some(s) => scratch.stage(&parent, suffix, s)?,
            None => path.clone().context("Missing file")?,
        };
        let argv = if let Some(command) = custom {
            commands::expand(&command, &file, &workspace)?
        } else {
            commands::command(
                lang.context("Unknown language")?,
                override_name,
                &file,
                &mut scratch,
            )?
        };
        let title = if name.is_empty() {
            lang.map_or("Code", |l| l.title)
        } else {
            name
        };
        let prefix = if selection.is_some() {
            self.tr("选区", "Selection")
        } else {
            self.tr("运行", "Run")
        };
        let result = self.wire.call(
            "winc/openTerminal",
            json!({
                "argv":argv, "title":format!("{prefix} · {title}"), "cwd":{"path":cwd},
                "show":true, "save":if save {"file"} else {"none"}
            }),
        )?;
        let id = result["id"].as_u64().context("Missing terminal ID")?;
        self.active = Some(Run {
            id,
            _files: scratch,
            stopping: false,
        });
        self.wire.notify(
            "winc/setStatus",
            json!({
                "id":"stop", "text":self.tr("■ 停止","■ Stop"),
                "tooltip":format!("{} · {title} (Ctrl+Alt+M)", self.tr("停止运行","Stop Code Run"))
            }),
        )?;
        if let Some(previous) = self.finished.take() {
            // Only close a terminal that we created and that already exited.
            let _ = self.wire.call("winc/closeTerminal", json!({"id":previous}));
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        if let Some(active) = &mut self.active {
            if !active.stopping {
                self.wire
                    .call("winc/killTerminal", json!({"id":active.id}))?;
                active.stopping = true;
            }
        } else {
            self.wire.notify(
                "winc/notify",
                json!({"message":self.tr("没有正在运行的代码","No code is running")}),
            )?;
        }
        Ok(())
    }

    fn exited(&mut self, p: &Value) -> Result<()> {
        let Some(id) = p["id"].as_u64() else {
            return Ok(());
        };
        if self.active.as_ref().map(|r| r.id) != Some(id) {
            return Ok(());
        }
        let stopped = self.active.take().unwrap().stopping;
        self.wire
            .notify("winc/setStatus", json!({"id":"stop","text":null}))?;
        if self.settings["reuseTerminal"] != false && p["code"].is_number() {
            self.finished = Some(id);
        } else {
            let _ = self.wire.call("winc/releaseTerminal", json!({"id":id}));
        }
        if !stopped {
            if let Some(code) = p["code"].as_i64().filter(|c| *c != 0) {
                self.wire.notify("winc/notify",json!({"message":
                    format!("Code Runner · {} {code}",self.tr("退出码","Exit code")),"level":"error"}))?;
            }
        }
        Ok(())
    }

    fn handle(&mut self, method: &str, p: &Value) -> Result<()> {
        match method {
            "winc/initialize" => {
                self.zh = p["locale"].as_str().is_some_and(|s| s.starts_with("zh"));
                self.settings = p["settings"].clone();
                self.workspace = local_path(&p["workspace"]).ok().flatten();
            }
            "winc/settingsChanged" => self.settings = p["settings"].clone(),
            "winc/workspaceChanged" => self.workspace = local_path(&p["workspace"]).ok().flatten(),
            "winc/action" => {
                let action = p["action"].as_str().unwrap_or("");
                match action {
                    "stop" => self.stop()?,
                    "toggle" if self.active.is_some() => self.stop()?,
                    "run" | "toggle" | "file" | "custom" | "pick" => {
                        ensure!(
                            self.active.is_none(),
                            "Already running. Stop first / 请先停止当前任务"
                        );
                        self.start(action, &p["context"])?;
                    }
                    _ => (),
                }
            }
            "winc/statusClicked" if p["id"] == "stop" => self.stop()?,
            "winc/terminalExited" => self.exited(p)?,
            _ => (),
        }
        Ok(())
    }

    fn serve(&mut self) -> Result<()> {
        while let Some(msg) = self.wire.next_message()? {
            if let Some(id) = msg.get("id") {
                self.wire.unsupported(id)?;
                continue;
            }
            let method = msg["method"].as_str().unwrap_or("");
            if method == "winc/exit" {
                break;
            }
            if let Err(e) = self.handle(method, &msg["params"]) {
                self.wire.notify(
                    "winc/notify",
                    json!({"level":"error","message":format!("Code Runner · {e:#}")}),
                )?;
            }
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() {
        return Runner::new().serve();
    }
    if args.len() == 4 && args[0] == "--compile-run" {
        let code = commands::compile_run(
            args[1].to_str().unwrap_or(""),
            PathBuf::from(&args[2]),
            PathBuf::from(&args[3]),
        )?;
        std::process::exit(code)
    }
    bail!("Invalid invocation")
}

//! Convert an explicit Run action into a literal argv. No shell expansion.
use crate::source::Scratch;
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Language {
    pub id: &'static str,
    pub title: &'static str,
    pub suffixes: &'static [&'static str],
    pub command: &'static [&'static str],
}
macro_rules! languages {
    ($($id:literal, $title:literal, $ext:expr, $cmd:expr;)+) => {
        pub static LANGUAGES: &[Language] = &[$(Language {
            id:$id, title:$title, suffixes:&$ext, command:&$cmd
        }),+];
    }
}
languages! {
    "javascript", "JavaScript", ["js","mjs","cjs"], ["node"];
    "typescript", "TypeScript", ["ts","mts","cts"], ["tsx"];
    "python", "Python", ["py","pyw"], ["python3","-u"];
    "shellscript", "Shell", ["sh","bash","zsh"], ["bash"];
    "go", "Go", ["go"], ["go","run"];
    "java", "Java", ["java"], ["java"];
    "c", "C", ["c"], ["cc"];
    "cpp", "C++", ["cpp","cc","cxx"], ["c++"];
    "rust", "Rust", ["rs"], ["rustc"];
    "swift", "Swift", ["swift"], ["swift"];
    "lua", "Lua", ["lua"], ["lua"];
    "ruby", "Ruby", ["rb"], ["ruby"];
    "php", "PHP", ["php"], ["php"];
    "perl", "Perl", ["pl"], ["perl"];
    "dart", "Dart", ["dart"], ["dart","run"];
    "kotlin", "Kotlin Script", ["kts"], ["kotlinc","-script"];
    "tsx", "TSX / JSX", ["tsx","jsx"], ["tsx"];
}

pub fn detect(ext: &str, language: &str) -> Option<&'static Language> {
    LANGUAGES
        .iter()
        .find(|l| l.suffixes.contains(&ext))
        .or_else(|| LANGUAGES.iter().find(|l| l.id == language))
}

pub fn shebang(line: &str) -> Option<(&'static Language, &'static str)> {
    let mut parts = line.strip_prefix("#!")?.split_whitespace();
    let program = Path::new(parts.next()?).file_name()?.to_str()?;
    let name = if program == "env" {
        parts.find(|part| !part.starts_with('-'))?
    } else {
        program
    };
    // A file cannot introduce a new executable or interpreter flags.
    let (ext, interpreter) = match name {
        "node" => ("js", "node"),
        "ruby" => ("rb", "ruby"),
        "perl" => ("pl", "perl"),
        "python" | "python3" => ("py", if cfg!(windows) { "python" } else { "python3" }),
        "sh" => ("sh", "sh"),
        "bash" => ("bash", "bash"),
        "zsh" => ("zsh", "zsh"),
        "lua" => ("lua", "lua"),
        "php" => ("php", "php"),
        "swift" => ("swift", "swift"),
        _ => return None,
    };
    Some((detect(ext, "")?, interpreter))
}

pub fn configured(map: &str, name: &str, ext: &str, language: &str) -> Result<Option<String>> {
    if map.trim().is_empty() {
        return Ok(None);
    }
    let config: Value = serde_json::from_str(map).context("executorMap JSON")?;
    let rules = config
        .as_object()
        .context("executorMap must be a JSON object")?;
    let exact = rules.get(name).filter(|_| !name.is_empty());
    let by_glob = rules
        .iter()
        .filter(|(k, _)| k.contains(['*', '?', '[']))
        .find(|(k, _)| glob::Pattern::new(k).is_ok_and(|pat| pat.matches(name)))
        .map(|(_, v)| v);
    let rule = exact
        .or(by_glob)
        .or_else(|| rules.get(&format!(".{ext}")))
        .or_else(|| rules.get(language));
    Ok(rule.map(|v| {
        v.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| v.to_string())
    }))
}

pub fn expand(line: &str, file: &Path, root: &Path) -> Result<Vec<String>> {
    let words: Vec<String> = if line.trim().starts_with('[') {
        serde_json::from_str(line).context("Expected JSON array of arguments")?
    } else {
        shlex::split(line).context("Unmatched quote / 引号未闭合")?
    };
    ensure!(
        !words.is_empty() && !words[0].trim().is_empty(),
        "Missing command / 缺少命令"
    );
    let dir = file.parent().context("Missing file directory")?;
    let name = file.file_name().context("Missing filename")?;
    let stem = file.file_stem().context("Missing filename")?;
    let vars = [
        ("$fullFileName", file.as_os_str()),
        ("$fileName", name),
        ("$fileNameWithoutExt", stem),
        ("$dir", dir.as_os_str()),
        ("$dirWithoutTrailingSlash", dir.as_os_str()),
        ("$workspaceRoot", root.as_os_str()),
    ];
    let mut has_file = false;
    let mut argv = Vec::new();
    for word in words {
        ensure!(!word.contains(['\0', '\r', '\n']), "Invalid argument");
        ensure!(
            !matches!(word.as_str(), "&&" | "||" | "|" | ";" | ">" | ">>" | "<"),
            "Use a single program and its arguments / 请使用单条命令和参数"
        );
        if let Some((key, value)) = vars.iter().find(|(key, _)| word == *key) {
            has_file |= matches!(*key, "$fullFileName" | "$fileName" | "$fileNameWithoutExt");
            argv.push(value.to_string_lossy().into_owned());
        } else {
            ensure!(
                !vars.iter().any(|(key, _)| word.contains(key)),
                "Use placeholders as separate arguments / 文件变量须独立作为参数"
            );
            argv.push(word);
        }
    }
    if !has_file {
        argv.push(file.to_string_lossy().into_owned());
    }
    Ok(argv)
}

fn typescript_command(dirs: &[PathBuf], jsx: bool, windows: bool) -> Result<Vec<String>> {
    let node = || {
        dirs.iter()
            .map(|d| d.join("node.exe"))
            .find(|p| p.is_file())
    };
    let arg = |p: &Path| p.to_str().map(str::to_owned).context("Invalid tool path");
    for (tool, cli) in [
        ("tsx", "tsx/dist/cli.mjs"),
        ("bun", ""),
        ("ts-node", "ts-node/dist/bin.js"),
    ] {
        if jsx && tool == "ts-node" {
            break;
        }
        for dir in dirs {
            let exe = dir.join(if windows {
                format!("{tool}.exe")
            } else {
                tool.to_owned()
            });
            if exe.is_file() {
                #[cfg(unix)]
                if !windows {
                    use std::os::unix::fs::PermissionsExt;
                    if !exe
                        .metadata()
                        .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
                    {
                        continue;
                    }
                }
                let mut argv = vec![if windows { arg(&exe)? } else { tool.to_owned() }];
                if tool == "bun" {
                    argv.push("run".into());
                }
                return Ok(argv);
            }
            // npm's extensionless file is a shell script. Never pass it or a
            // batch command to Winc. Resolve only the known npm entry points.
            if windows && !cli.is_empty() && dir.join(format!("{tool}.cmd")).is_file() {
                let modules = if dir.ends_with("node_modules/.bin") {
                    dir.parent().unwrap().to_owned()
                } else {
                    dir.join("node_modules")
                };
                let script = modules.join(cli);
                if script.is_file() {
                    if let Some(node) = node() {
                        return Ok(vec![arg(&node)?, arg(&script)?]);
                    }
                }
            }
        }
    }
    ensure!(
        !jsx,
        "TSX and JSX require tsx or Bun / TSX 和 JSX 需要 tsx 或 Bun"
    );
    Ok(vec!["node".into(), "--experimental-strip-types".into()])
}

pub fn command(
    lang: &Language,
    interpreter: Option<&str>,
    source: &Path,
    scratch: &mut Scratch,
) -> Result<Vec<String>> {
    let path = source.to_str().context("Invalid path")?.to_string();
    let mut cmd = lang.command.to_vec();
    if let Some(override_name) = interpreter {
        cmd[0] = override_name;
    } else {
        match lang.id {
            "typescript" | "tsx" => {
                let paths = env::var_os("PATH").unwrap_or_default();
                let dirs: Vec<_> = env::split_paths(&paths)
                    .filter(|d| d.is_absolute())
                    .collect();
                let mut argv = typescript_command(&dirs, lang.id == "tsx", cfg!(windows))?;
                argv.push(path);
                return Ok(argv);
            }
            "python" if cfg!(windows) => cmd[0] = "python",
            "shellscript" => match source.extension().and_then(|s| s.to_str()) {
                Some("zsh") => cmd[0] = "zsh",
                Some("sh") => cmd[0] = "sh",
                _ => (),
            },
            "c" | "cpp" | "rust" => {
                return Ok(vec![
                    env::current_exe()?.to_string_lossy().into_owned(),
                    "--compile-run".into(),
                    lang.id.into(),
                    path,
                    scratch.binary()?.to_string_lossy().into_owned(),
                ])
            }
            _ => (),
        }
    }
    let mut argv: Vec<String> = cmd.into_iter().map(str::to_owned).collect();
    argv.push(path);
    Ok(argv)
}

// This mode runs inside the user's Winc PTY, never on the JSON-RPC pipe.
pub fn compile_run(kind: &str, file: PathBuf, output: PathBuf) -> Result<i32> {
    let compiler = match kind {
        "c" => "cc",
        "cpp" => "c++",
        "rust" => "rustc",
        _ => bail!("Unsupported compiler"),
    };
    ensure!(
        file.is_absolute() && file.is_file() && output.is_absolute() && !output.exists(),
        "Invalid build paths"
    );
    let mut build = Command::new(compiler);
    if kind == "cpp" {
        build.arg("-std=c++17");
    }
    if kind == "rust" {
        build.args(["--edition=2021", "--crate-name", "winc_run"]);
    }
    let result = build
        .arg(&file)
        .arg("-o")
        .arg(&output)
        .status()
        .with_context(|| format!("Cannot start {compiler}"))?;
    if !result.success() {
        return Ok(result.code().unwrap_or(1));
    }
    ensure!(
        fs::metadata(&output)?.is_file(),
        "Compiler produced no program"
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(Command::new(output).exec().into())
    }
    #[cfg(not(unix))]
    {
        Ok(Command::new(output).status()?.code().unwrap_or(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_npm_tools_use_node_and_skip_unusable_shims() -> Result<()> {
        let mut scratch = Scratch::default();
        let root = scratch.directory()?.join("npm prefix & tools");
        let bin = root.join("node_modules/.bin");
        fs::create_dir_all(&bin)?;
        let dirs = [root.clone(), bin.clone()];
        let plan = |jsx| typescript_command(&dirs, jsx, true);
        for (dir, name) in [(&root, "tsx"), (&bin, "ts-node")] {
            fs::write(dir.join(name), "#!/bin/sh")?;
            fs::write(dir.join(format!("{name}.cmd")), "@echo off")?;
        }
        let node = root.join("node.exe");
        fs::write(&node, "")?;
        assert_eq!(plan(false)?, ["node", "--experimental-strip-types"]);
        assert!(plan(true).is_err());
        let ts_node = root.join("node_modules/ts-node/dist/bin.js");
        fs::create_dir_all(ts_node.parent().unwrap())?;
        fs::write(&ts_node, "")?;
        let paths = |jsx| -> Result<Vec<PathBuf>> {
            Ok(plan(jsx)?.into_iter().map(PathBuf::from).collect())
        };
        assert_eq!(paths(false)?, [node.clone(), ts_node]);
        assert!(plan(true).is_err());
        let bun = root.join("bun.exe");
        fs::write(&bun, "")?;
        assert_eq!(plan(false)?, [bun.to_str().unwrap(), "run"]);
        assert_eq!(plan(true)?, plan(false)?);
        let tsx = root.join("node_modules/tsx/dist/cli.mjs");
        fs::create_dir_all(tsx.parent().unwrap())?;
        fs::write(&tsx, "")?;
        assert_eq!(paths(true)?, [node.clone(), tsx]);
        assert_eq!(plan(true)?, plan(false)?);
        fs::remove_file(&node)?;
        assert_eq!(plan(false)?, [bun.to_str().unwrap(), "run"]);
        let native = bin.join("tsx.exe");
        fs::write(&native, "")?;
        assert_eq!(plan(false)?, [native.to_str().unwrap()]);
        Ok(())
    }
    #[test]
    fn supported_headers_only() {
        assert_eq!(
            shebang("#!/usr/bin/env -S python3 -u").unwrap().0.id,
            "python"
        );
        assert_eq!(shebang("#!/bin/zsh -e").unwrap().1, "zsh");
        assert!(shebang("#!/not/a/runner --eval").is_none());
        assert!(shebang("foo").is_none());
    }

    #[test]
    fn literal_arguments_and_custom_rules() {
        let f = Path::new("/work/dir with space/$dir; a.py");
        assert_eq!(
            expand("python3 -u $fullFileName", f, f.parent().unwrap()).unwrap(),
            vec!["python3", "-u", "/work/dir with space/$dir; a.py"]
        );
        assert_eq!(
            expand(r#"["go","run"]"#, f, Path::new("/")).unwrap().len(),
            3
        );
        assert!(expand("node && other", f, f).is_err());
        assert!(expand("bash -c 'echo $fullFileName'", f, f).is_err());
        let map = r#"{"python":"python3",".py":"python","*.test.py":"pytest"}"#;
        assert_eq!(
            configured(map, "ok.test.py", "py", "python")
                .unwrap()
                .unwrap(),
            "pytest"
        );
        assert_eq!(
            configured(map, "ok.py", "py", "python").unwrap().unwrap(),
            "python"
        );
    }
}

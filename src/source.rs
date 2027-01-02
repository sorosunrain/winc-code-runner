use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

fn offset(text: &str, point: &Value) -> Result<usize> {
    let index = |key: &str| {
        point[key]
            .as_u64()
            .and_then(|x| x.checked_sub(1))
            .map(|x| x as usize)
            .context("Invalid selection")
    };
    let line = index("line")?;
    let col = index("column")?;
    // Count CRLF as a single break while keeping the original byte offsets.
    let mut start = 0;
    for _ in 0..line {
        let rest = &text[start..];
        let end = rest.find(['\r', '\n']).context("Invalid line")?;
        start += end
            + if rest[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
    }
    let row = text[start..].split(['\r', '\n']).next().unwrap_or_default();
    // Winc positions are one-based Unicode character counts, not UTF-8 bytes.
    let byte = row
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(row.len()))
        .nth(col)
        .context("Invalid column")?;
    Ok(start + byte)
}

pub fn selection<'a>(doc: &'a Value, text: &'a str) -> Result<Option<&'a str>> {
    let s = &doc["selections"][0];
    if s.is_null() || s["start"] == s["end"] {
        return Ok(None);
    }
    let a = offset(text, &s["start"])?;
    let b = offset(text, &s["end"])?;
    let fragment = &text[a.min(b)..a.max(b)];
    ensure!(
        !fragment.trim().is_empty(),
        "Empty selection / 选区只有空白"
    );
    Ok(Some(fragment))
}

fn random_name() -> Result<String> {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|e| anyhow::anyhow!("Random ID: {e}"))?;
    Ok(format!("winc_runner_{:032x}", u128::from_be_bytes(id)))
}

#[derive(Default)]
pub struct Scratch {
    source: Option<PathBuf>,
    build: Option<PathBuf>,
}

impl Scratch {
    pub fn directory(&mut self) -> Result<&Path> {
        if self.build.is_none() {
            let dir = std::env::temp_dir().join(random_name()?);
            let builder = &mut fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&dir)?;
            self.build = Some(dir);
        }
        Ok(self.build.as_deref().unwrap())
    }

    pub fn binary(&mut self) -> Result<PathBuf> {
        Ok(self.directory()?.join(if cfg!(windows) {
            "program.exe"
        } else {
            "program"
        }))
    }

    // Keep local imports working. create_new also rejects existing symbolic links.
    pub fn stage(&mut self, parent: &Path, extension: &str, text: &str) -> Result<PathBuf> {
        if extension.len() > 24
            || !extension
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            bail!("Unsupported temporary file extension");
        }
        let name = format!("{}.{}", random_name()?, extension);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut path = parent.join(&name);
        let mut file = match options.open(&path) {
            Ok(file) => file,
            Err(_) => {
                path = self.directory()?.join(name);
                options.open(&path)?
            }
        };
        self.source = Some(path.clone());
        file.write_all(text.as_bytes())?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(path) = &self.source {
            let _ = fs::remove_file(path);
        }
        if let Some(path) = &self.build {
            let _ = fs::remove_dir_all(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn character_columns_and_crlf() {
        let doc = json!({"selections":[{"start":{"line":1,"column":3},"end":{"line":2,"column":2},"reversed":true}]});
        assert_eq!(selection(&doc, "你😊a\r\nb🐝").unwrap(), Some("a\r\nb"));
        assert!(selection(&doc, "a").is_err());
    }

    #[test]
    fn mixed_line_endings_preserve_the_exact_selection() {
        let text = "a\r你😊b\r\nc\nd\r\re\r";
        let doc =
            json!({"selections":[{"start":{"line":6,"column":2},"end":{"line":2,"column":3}}]});
        assert_eq!(selection(&doc, text).unwrap(), Some("b\r\nc\nd\r\re"));
        assert_eq!(
            offset(text, &json!({"line":7,"column":1})).unwrap(),
            text.len()
        );
        assert!(offset(text, &json!({"line":8,"column":1})).is_err());
        assert!(offset(text, &json!({"line":2,"column":5})).is_err());
    }

    #[test]
    fn scratch_files_are_unique_and_removed() {
        let mut files = Scratch::default();
        let path = files.stage(&std::env::temp_dir(), "js", "hello").unwrap();
        let binary = files.binary().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello");
        assert!(binary.parent().unwrap().exists());
        drop(files);
        assert!(!path.exists() && !binary.parent().unwrap().exists());
    }
}

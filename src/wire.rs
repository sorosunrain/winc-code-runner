//! Winc uses LSP-style Content-Length frames. Only this module writes stdout.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{self, BufRead, Read, Write};

pub struct Wire {
    next: u64,
    input: io::BufReader<io::Stdin>,
    queue: VecDeque<Value>,
}

impl Wire {
    pub fn new() -> Self {
        Self {
            next: 0,
            input: io::BufReader::new(io::stdin()),
            queue: VecDeque::new(),
        }
    }

    fn read(&mut self) -> Result<Option<Value>> {
        let mut length = None;
        let mut header = String::new();
        loop {
            header.clear();
            if self.input.read_line(&mut header)? == 0 {
                return Ok(None);
            }
            if header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.eq_ignore_ascii_case("Content-Length") {
                    length = Some(value.trim().parse::<usize>()?);
                }
            }
        }
        let n = length.context("Missing Content-Length")?;
        ensure!((1..=32 * 1024 * 1024).contains(&n), "Invalid frame size");
        let mut data = vec![0; n];
        self.input.read_exact(&mut data)?;
        Ok(Some(serde_json::from_slice(&data)?))
    }

    pub fn next_message(&mut self) -> Result<Option<Value>> {
        if let Some(msg) = self.queue.pop_front() {
            return Ok(Some(msg));
        }
        self.read()
    }

    fn write(msg: Value) -> Result<()> {
        let body = serde_json::to_vec(&msg)?;
        let mut out = io::stdout().lock();
        write!(out, "Content-Length: {}\r\n\r\n", body.len())?;
        out.write_all(&body)?;
        out.flush()?;
        Ok(())
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<()> {
        Self::write(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }

    pub fn unsupported(&self, id: &Value) -> Result<()> {
        Self::write(
            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
        )
    }

    // Calls are serialized. Keep notifications in their original order even when
    // a short-lived program exits before openTerminal's reply reaches the pipe.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next += 1;
        let id = self.next;
        Self::write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        while let Some(msg) = self.read()? {
            if msg.get("method").is_some() {
                if msg["method"] == "winc/exit" {
                    self.queue.clear();
                    self.queue.push_back(msg);
                    bail!("Winc exited");
                } else if let Some(token) = msg.get("id") {
                    self.unsupported(token)?;
                } else {
                    self.queue.push_back(msg);
                }
            } else if msg["id"] == id {
                if let Some(error) = msg.get("error") {
                    bail!(
                        "{}: {}",
                        method,
                        error["message"].as_str().unwrap_or("Request rejected")
                    );
                }
                return msg.get("result").cloned().context("Empty Winc response");
            }
        }
        bail!("Winc disconnected")
    }
}

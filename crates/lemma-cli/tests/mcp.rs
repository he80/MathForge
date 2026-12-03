//! `lemma mcp` as an MCP client sees it: a child process speaking newline-delimited JSON-RPC
//! over stdin/stdout (BLUEPRINT §1.6; the M0 check "an MCP client reads a notebook and evaluates
//! an expression with units").

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: std::process::Child,
    out: BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Client {
    fn start(args: &[&str]) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_lemma"))
            .arg("mcp")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start lemma mcp");
        let out = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            out,
            next: 0,
        }
    }

    fn send(&mut self, msg: &Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.send(
            &json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }),
        );
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], self.next, "{reply}");
        reply
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }));
        assert_eq!(r["result"]["isError"], false, "{r}");
        // Clients without structured output read the same JSON from the text content.
        let text: Value =
            serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, r["result"]["structuredContent"]);
        text
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn a_client_reads_a_notebook_and_evaluates_with_units() {
    let root = std::env::temp_dir().join(format!("lemma-mcp-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // A notebook saved by the browser playground.
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/playground-cantilever.lemma");
    std::fs::copy(&fixture, root.join("cantilever.lemma")).unwrap();

    let mut c = Client::start(&["--read-only", "--root", root.to_str().unwrap()]);
    let init = c.request(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let tools = c.request("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"notebook_read") && !names.contains(&"region_insert"),
        "read-only: {names:?}"
    );

    let list = c.tool("notebook_list", json!({}));
    assert_eq!(list["notebooks"][0]["path"], "cantilever.lemma");
    let nb = c.tool("notebook_read", json!({ "path": "cantilever.lemma" }));
    let results: Vec<String> = nb["pages"][0]["regions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["lines"].as_array().cloned().unwrap_or_default())
        .filter_map(|l| l["result"].as_str().map(str::to_string))
        .collect();
    assert!(results.iter().any(|r| r == "≈ 31.26 mm"), "{results:?}");
    // The model never does arithmetic: the engine evaluates in the notebook's scope, with units.
    let r = c.tool(
        "evaluate",
        json!({ "path": "cantilever.lemma", "expression": "δ/L == mm/m" }),
    );
    let shown = r["results"][0]["result"].as_str().unwrap();
    assert!(shown.ends_with("mm/m"), "{r}");
    let r = c.tool(
        "evaluate",
        json!({ "path": "cantilever.lemma", "expression": "L + P" }),
    );
    assert_eq!(r["results"][0]["diagnostics"][0], "E-DIM-ADD");
    // Read-only: a write is refused even if the client calls it anyway.
    let refused = c.request(
        "tools/call",
        json!({ "name": "region_delete", "arguments": { "path": "cantilever.lemma", "region_id": "x", "confirm": true } }),
    );
    assert_eq!(refused["result"]["isError"], true);
    drop(c);
    let _ = std::fs::remove_dir_all(&root);
}

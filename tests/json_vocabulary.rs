//! The CLI writes the same refusal words as the MCP server, and never Rust `Debug` text.
//! The server is a local, read-only fake that answers every read with a different entity.

use std::io::{Read, Write};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn run_json(root: &std::path::Path, args: &[&str]) -> (serde_json::Value, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .current_dir(root)
        .env_remove("TWACO_LOG")
        .env_remove("TWACO_LOG_FILE")
        .env("TWACO_NO_UPDATE_CHECK", "1")
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let value = serde_json::from_str(&text)
        .unwrap_or_else(|why| panic!("{args:?}: {why}: {text}\n{:?}", output.stderr));
    (value, text)
}

#[test]
fn cli_push_and_deploy_json_write_refusal_reasons_not_debug_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let server = std::thread::spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            let mut buffer = [0; 8192];
            let n = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..n]).to_string();
            let (kind, body) = if request.starts_with("GET /Thingworx/Things/Acme.T") {
                (
                    "text/xml",
                    "<Thing name=\"Acme.T\" projectName=\"Acme.Project\"><Description>server</Description></Thing>",
                )
            } else {
                ("application/json", "{\"rows\":[]}")
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname='Acme.Project'\n",
    )
    .unwrap();
    std::fs::create_dir(root.join("Things")).unwrap();
    std::fs::write(
        root.join("Things/Acme.T.xml"),
        "<Entities><Things><Thing name=\"Acme.T\" projectName=\"Acme.Project\"><Description>repository</Description></Thing></Things></Entities>",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/default.toml"),
        format!("url='http://{address}/Thingworx/'\nusername='Acme.User'\npassword='fixture'\n"),
    )
    .unwrap();

    let (push, push_text) = run_json(root, &["entity", "push", "Acme.T", "--json"]);
    let (deploy, deploy_text) = run_json(root, &["deploy", "--skip-checks", "--json"]);
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();

    assert_eq!(push["decision"], "refuse", "{push_text}");
    assert_eq!(push["reason"], "no-baseline", "{push_text}");
    assert_eq!(push["server"].as_str().map(str::is_empty), Some(false));
    assert_eq!(
        deploy["refused"][0]["reason"], "no-baseline",
        "{deploy_text}"
    );
    for text in [&push_text, &deploy_text] {
        assert!(!text.contains("Refuse("), "{text}");
        assert!(!text.contains("UnknownAncestor"), "{text}");
    }
}

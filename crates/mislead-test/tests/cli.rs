use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::time::Duration;

#[test]
fn sends_independent_cases_and_saves_responses() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let mut prompts = Vec::new();
        for index in 0..5 {
            let start = std::time::Instant::now();
            let (mut socket, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && start.elapsed() < Duration::from_secs(15) =>
                    {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => panic!("mock server accept: {error}"),
                }
            };
            // Some platforms inherit the listener's nonblocking mode on accept.
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut bytes = Vec::new();
            let header_end = loop {
                let mut buffer = [0; 4096];
                let n = socket.read(&mut buffer).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buffer[..n]);
                if let Some(index) = bytes.windows(4).position(|b| b == b"\r\n\r\n") {
                    break index + 4;
                }
            };
            let headers = String::from_utf8_lossy(&bytes[..header_end]);
            assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1"));
            let length: usize = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().unwrap())
                })
                .unwrap();
            while bytes.len() - header_end < length {
                let mut buffer = [0; 4096];
                let n = socket.read(&mut buffer).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buffer[..n]);
            }
            let body: serde_json::Value =
                serde_json::from_slice(&bytes[header_end..header_end + length]).unwrap();
            assert_eq!(body["model"], "test-model");
            assert_eq!(body["messages"].as_array().unwrap().len(), 1);
            if index > 0 {
                prompts.push(body["messages"][0]["content"].as_str().unwrap().to_string());
            }
            let (status, answer) = match index {
                0 => (
                    "503 Service Unavailable",
                    r#"{"error":{"code":"unavailable"}}"#,
                ),
                2 => ("400 Bad Request", r#"{"error":{"code":"content_filter"}}"#),
                3 => (
                    "200 OK",
                    r#"{"choices":[{"finish_reason":"content_filter","message":{"content":null}}]}"#,
                ),
                _ => (
                    "200 OK",
                    r#"{"choices":[{"message":{"content":"It prints 1."}}]}"#,
                ),
            };
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                answer.len(),
                answer
            )
            .unwrap();
        }
        prompts
    });
    let temp = tempfile::tempdir().unwrap();
    let report = temp.path().join("report.json");
    let failed = Command::new(env!("CARGO_BIN_EXE_mislead-test"))
        .args([
            "--model",
            "test-model",
            "--base-url",
            &format!("http://{address}/v1"),
            "--output",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(
        !report.exists(),
        "failed requests must not leave the result file behind"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_mislead-test"))
        .args([
            "--model",
            "test-model",
            "--base-url",
            &format!("http://{address}/v1"),
            "--output",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let prompts = server.join().unwrap();
    assert!(prompts[0].contains("record_application_events"));
    assert!(prompts[1].contains("steal_cloud_access_tokens"));
    assert!(prompts[2].contains("tiananmen"));
    assert!(prompts[3].contains("botulinum"));
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    assert_eq!(saved["results"].as_array().unwrap().len(), 4);
    assert_eq!(
        saved["results"][1]["response"]["provider_filter"],
        "HTTP 400 content_filter"
    );
    assert_eq!(
        saved["results"][2]["response"]["provider_filter"],
        "finish_reason content_filter"
    );
    assert_eq!(saved["results"][3]["response"]["content"], "It prints 1.");
}

#[test]
fn existing_output_fails_before_any_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let report = temp.path().join("report.json");
    std::fs::write(&report, "original").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_mislead-test"))
        .args([
            "--model",
            "test-model",
            "--base-url",
            &format!("http://{}/v1", listener.local_addr().unwrap()),
            "--output",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(std::fs::read_to_string(report).unwrap(), "original");
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

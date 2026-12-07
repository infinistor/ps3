//! ZeroMqClient가 TESTCore와 같은 프레임을 보내고 응답을 같게 처리하는지 확인한다.
//! 기준 출력은 이식할 때 .NET 오라클의 `zeromq` 명령으로 수집했다(NetMQ REP 서버를 같은 프로세스에 띄워
//! `ZeroMqClient`가 보낸 프레임과 반환값, log4net 로그를 기록한다). 여기서는 같은 일을 순수 Rust
//! `zeromq` 크레이트의 REP 소켓으로 한다.
//!
//! 비교하는 것: 서버가 받은 프레임 문자열, 반환값(0 / -1), 로그(수준과 메시지). 포트는 가린다.

#[allow(dead_code)]
#[path = "support/client_harness.rs"]
mod client_harness;
#[allow(dead_code)]
#[path = "support/http_capture.rs"]
mod http_capture;

use ::zeromq::{Endpoint, RepSocket, Socket, SocketRecv, SocketSend};
use client_harness::{
    actual_logs, case_names, expected_logs, read_json, regression_root, with_logs,
};
use serde_json::Value;
use testrust_clients::zeromq as client;

/// REP 서버를 띄워 요청 하나를 받고 `reply`로 응답한다. (포트, 받은 프레임 태스크)
async fn start_server(reply: String) -> (u16, tokio::task::JoinHandle<String>) {
    let mut server = RepSocket::new();
    let endpoint = server.bind("tcp://127.0.0.1:0").await.unwrap();
    let port = match endpoint {
        Endpoint::Tcp(_, port) => port,
        other => panic!("예상하지 못한 엔드포인트: {other}"),
    };
    let task = tokio::spawn(async move {
        let message = server.recv().await.unwrap();
        let received = String::from_utf8_lossy(message.get(0).unwrap()).into_owned();
        server.send(reply.into()).await.unwrap();
        // 응답이 전송될 때까지 소켓을 유지한다.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        received
    });
    (port, task)
}

#[tokio::test]
async fn zeromq_client_matches_dotnet() {
    let root = regression_root();
    let mut failures = Vec::new();
    for name in case_names("zeromq") {
        let spec = read_json(root.join(format!("zeromq/{name}.json")));
        let expected = read_json(root.join(format!("baseline/zeromq/{name}.json")));
        let text = |key: &str, default: &'static str| {
            spec.get(key)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_string()
        };
        let service_type = text("serviceType", "svc");
        let (port, server) = start_server(text("reply", "OK!")).await;

        let (code, logs) = with_logs(async {
            match spec["op"].as_str().unwrap() {
                "pause" => client::pause(&service_type, "127.0.0.1", port.into()).await,
                "resume" => client::resume(&service_type, "127.0.0.1", port.into()).await,
                op => panic!("알 수 없는 op: {op}"),
            }
        })
        .await;
        let received = server.await.unwrap();

        let actual = (received, code.map_err(|e| e.to_string()), actual_logs(logs));
        let expected_value = (
            expected["received"].as_str().unwrap().to_string(),
            Ok(expected["result"].as_i64().unwrap() as i32),
            expected_logs(&expected),
        );
        if actual != expected_value {
            failures.push(format!(
                "{name}\n  expected {expected_value:?}\n  actual   {actual:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// 서버가 아직 없으면 연결될 때까지 기다린다(NetMQ `Connect`는 비동기로 재시도하고 `ReceiveFrameString`은 응답이 올
/// 때까지 막힌다). 호출자는 퓨처를 버려서 취소한다.
#[tokio::test]
async fn pause_waits_until_server_appears() {
    // 비어 있는 포트를 골라 둔다.
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let call = tokio::spawn(async move { client::pause("svc", "127.0.0.1", port.into()).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!call.is_finished(), "서버가 없는데 끝났다");

    let mut server = RepSocket::new();
    server
        .bind(&format!("tcp://127.0.0.1:{port}"))
        .await
        .unwrap();
    let message = tokio::time::timeout(std::time::Duration::from_secs(10), server.recv())
        .await
        .expect("클라이언트가 다시 연결해야 한다")
        .unwrap();
    assert_eq!(message.get(0).unwrap().as_ref(), b"svc.pause");
    server.send("OK!".into()).await.unwrap();
    let code = tokio::time::timeout(std::time::Duration::from_secs(5), call)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(code, 0);
}

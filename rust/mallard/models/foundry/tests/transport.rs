use std::time::Duration;

use mallard_agent_loop::{
    CancellationToken, Secret,
    model::{Request, StopReason},
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
    time,
};

async fn wait<T>(operation: impl Future<Output = T>) -> T {
    time::timeout(Duration::from_secs(5), operation)
        .await
        .unwrap()
}

#[tokio::test]
async fn neon_can_pause_for_reasoning_and_still_cancel() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = mallard_model_foundry::connect(
        &format!("http://{}", server.local_addr().unwrap()),
        Secret::new("test"),
        "gemini-4-neon",
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let (send, mut text) = mpsc::unbounded_channel();
    let reply = tokio::spawn(async move {
        model
            .stream(
                Request {
                    system: "Test",
                    messages: &[],
                    tools: &[],
                },
                &mut |chunk| send.send(chunk.to_owned()).unwrap(),
                &stop,
            )
            .await
    });
    let (mut socket, _) = wait(server.accept()).await.unwrap();
    wait(socket.read_exact(&mut [0u8; 1])).await.unwrap();
    socket
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
    for token in ["First", "Second"] {
        let data = json!({"candidates":[{"content":{"parts":[{"text":token}]}}]});
        let frame = format!("data: {data}\n\n");
        socket.write_all(frame.as_bytes()).await.unwrap();
        assert_eq!(wait(text.recv()).await.as_deref(), Some(token));
        time::pause();
        time::advance(Duration::from_secs(151)).await;
        time::resume();
    }
    cancel.cancel();
    assert_eq!(wait(reply).await.unwrap().stop_reason, StopReason::Aborted);
}

async fn model_error(headers: &str, body: &[u8]) -> mallard_agent_loop::ModelError {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = mallard_model_foundry::connect(
        &format!("http://{}", server.local_addr().unwrap()),
        Secret::new("synthetic"),
        "gemini-4-neon",
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let mut show = |_: &str| panic!("a failed request should not emit text");
    let reply = model.stream(
        Request {
            system: "Test",
            messages: &[],
            tools: &[],
        },
        &mut show,
        &cancel,
    );
    let serve = async {
        let (mut stream, _) = server.accept().await.unwrap();
        stream.read_exact(&mut [0; 1]).await.unwrap();
        let header = format!("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n{headers}\r\n\r\n");
        stream.write_all(header.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        std::future::pending::<()>().await;
    };
    tokio::select! {
        response = wait(reply) => response.error.unwrap(),
        _ = serve => unreachable!(),
    }
}

#[tokio::test]
async fn an_empty_error_response_explains_the_status() {
    let error = model_error("Content-Length: 0", b"").await;
    assert_eq!(error.status, Some(401));
    assert!(error.message.contains("401"), "{error:?}");
}

#[tokio::test]
async fn oversized_error_bodies_stop_reading_and_keep_the_status() {
    let declared = model_error("Content-Length: 100000", b"").await;
    assert_eq!(declared.status, Some(401));
    let error = model_error("Content-Type: text/html", &vec![b'X'; 70 * 1024]).await;
    assert_eq!(error.status, Some(401));
    assert!(error.message.contains("401"), "{error:?}");
    assert!(!error.message.contains("XXX"));
}

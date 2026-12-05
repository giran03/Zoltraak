//! Throughput and concurrency verification tests for the download core.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use zoltraak_core::downloader::{Downloader, Options, Outcome, Request, client_builder, progress_channel};
use zoltraak_core::model::DownloadId;

#[derive(Clone)]
struct BenchState {
    data: Arc<Vec<u8>>,
}

async fn serve_file(State(state): State<BenchState>, headers: HeaderMap) -> Response {
    let total = state.data.len();
    if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some(spec) = range.strip_prefix("bytes=") {
            let mut parts = spec.split('-');
            if let (Some(s), Some(e)) = (
                parts.next().and_then(|v| v.parse::<usize>().ok()),
                parts.next().and_then(|v| v.parse::<usize>().ok()),
            ) {
                let end = e.min(total - 1);
                let slice = state.data[s..=end].to_vec();
                return Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_LENGTH, slice.len())
                    .header(header::CONTENT_RANGE, format!("bytes {s}-{end}/{total}"))
                    .header(header::ACCEPT_RANGES, "bytes")
                    .body(Body::from(slice))
                    .unwrap();
            }
        }
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, total)
        .header(header::ACCEPT_RANGES, "bytes")
        .body(Body::from(state.data.as_ref().clone()))
        .unwrap()
}

async fn start_bench_server(size: usize) -> (SocketAddr, Arc<Vec<u8>>) {
    let data = Arc::new((0..size).map(|i| (i % 251) as u8).collect::<Vec<u8>>());
    let app = Router::new()
        .route("/payload.bin", get(serve_file))
        .with_state(BenchState { data: Arc::clone(&data) });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, data)
}

#[tokio::test]
async fn segmented_loopback_transfer_completes_fast_and_intact() {
    let size = 16 * 1024 * 1024;
    let (addr, expected) = start_bench_server(size).await;
    let dir = tempfile::tempdir().unwrap();
    let dl = Downloader::new(
        client_builder().build().unwrap(),
        Options {
            connections: Some(8),
            ..Options::default()
        },
    );
    let req = Request::new(format!("http://{addr}/payload.bin"), dir.path());
    let (tx, _rx) = progress_channel(DownloadId::new());
    let started = Instant::now();
    let outcome = dl.download(&req, CancellationToken::new(), &tx).await.unwrap();
    let elapsed = started.elapsed();

    let Outcome::Completed { path, bytes } = outcome else {
        panic!("expected Completed, got {outcome:?}");
    };
    assert_eq!(bytes, size as u64);
    assert_eq!(std::fs::read(&path).unwrap(), *expected);
    assert!(
        elapsed < Duration::from_secs(5),
        "16 MiB loopback transfer took unexpectedly long: {elapsed:?}"
    );
}

#[tokio::test]
async fn throttled_multi_connection_download_respects_gcra_cap() {
    let size = 2 * 1024 * 1024;
    let (addr, expected) = start_bench_server(size).await;
    let dir = tempfile::tempdir().unwrap();
    let dl = Downloader::new(
        client_builder().build().unwrap(),
        Options {
            connections: Some(4),
            ..Options::default()
        },
    );
    // 1 MiB/s cap on a 2 MiB file with 1 MiB initial bucket => ~1.0s minimum.
    dl.set_bandwidth_limit(Some(1024 * 1024)).await;
    let req = Request::new(format!("http://{addr}/payload.bin"), dir.path());
    let (tx, _rx) = progress_channel(DownloadId::new());
    let started = Instant::now();
    let outcome = dl.download(&req, CancellationToken::new(), &tx).await.unwrap();
    let elapsed = started.elapsed();

    let Outcome::Completed { path, bytes } = outcome else {
        panic!("expected Completed, got {outcome:?}");
    };
    assert_eq!(bytes, size as u64);
    assert_eq!(std::fs::read(&path).unwrap(), *expected);
    assert!(
        elapsed >= Duration::from_millis(800),
        "throttled 4-connection download bypassed cap: {elapsed:?}"
    );
}

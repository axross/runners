#![allow(clippy::unwrap_used, clippy::panic)]

use std::time::Duration;

use reqwest::Url;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{advance, pause};

use super::{Client, Error, Resource, Selection, Source};

const PLATFORM: &str = "darwin-aarch64";
const KEY: &str = include_str!("../../../tests/fixtures/mac-update/key.pub");
const SIGNATURE: &str = include_str!("../../../tests/fixtures/mac-update/signed-1.4.0.sig");
const ARCHIVE: &[u8] =
    include_bytes!("../../../tests/fixtures/mac-update/marshal-1.4.0-macos-arm64.app.tar.gz");

fn allowed(url: &Url) -> Result<(), String> {
    if url.path().starts_with("/download/") {
        Ok(())
    } else {
        Err("outside the download prefix".into())
    }
}

async fn listener() -> (TcpListener, Url) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/latest.json", listener.local_addr().unwrap());
    (listener, Url::parse(&endpoint).unwrap())
}

async fn request(listener: &TcpListener, expected_path: &str) -> TcpStream {
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    assert_eq!(line.split_whitespace().nth(1), Some(expected_path));
    loop {
        line.clear();
        let read = reader.read_line(&mut line).await.unwrap();
        if line == "\r\n" || read == 0 {
            break;
        }
    }
    stream
}

async fn reply(listener: &TcpListener, path: &str, status: &str, headers: &str, body: &[u8]) {
    let mut stream = request(listener, path).await;
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
}

fn manifest(url: &Url, platform: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "version": "v1.4.0",
        "platforms": {platform: {"url": url.as_str(), "signature": SIGNATURE.trim()}}
    }))
    .unwrap()
}

#[tokio::test]
async fn follows_local_redirects_and_hands_over_the_verified_platform_entry() {
    let (listener, endpoint) = listener().await;
    let archive = endpoint.join("download/marshal.tar.gz").unwrap();
    let feed = manifest(&archive, PLATFORM);
    let server = tokio::spawn(async move {
        reply(
            &listener,
            "/latest.json",
            "302 Found",
            "Location: /release.json\r\n",
            &[],
        )
        .await;
        reply(&listener, "/release.json", "200 OK", "", &feed).await;
        reply(
            &listener,
            "/download/marshal.tar.gz",
            "302 Found",
            "Location: /download/asset\r\n",
            &[],
        )
        .await;
        reply(&listener, "/download/asset", "200 OK", "", ARCHIVE).await;
    });

    let client = Client::local(endpoint, KEY.to_string(), allowed).unwrap();
    let Selection::Available(offer) = client.check("1.0.0", PLATFORM).await.unwrap() else {
        panic!("missing offer");
    };
    let artifact = client.download(offer).await.unwrap();
    assert_eq!(artifact.version(), "1.4.0");
    assert_eq!(artifact.platform(), PLATFORM);
    assert_eq!(artifact.url(), &archive);
    assert_eq!(artifact.signature(), SIGNATURE.trim());
    assert_eq!(artifact.bytes(), ARCHIVE);
    server.await.unwrap();
}

#[test]
fn production_accepts_only_release_origins_and_githubs_delivery_redirects() {
    let client = Client::production().unwrap();
    let release = Url::parse(&marshal_feed::release_address("1.4.0", "Marshal.msi")).unwrap();
    let delivered = Url::parse("https://release-assets.githubusercontent.com/github-production-release-asset/123/asset?sig=example").unwrap();
    for artifact in [false, true] {
        for target in [&release, &delivered] {
            assert!(
                client
                    .source
                    .redirect_allowed(target, &client.endpoint, artifact)
            );
        }
        for refused in [
            "http://127.0.0.1:9000/download/asset",
            "http://release-assets.githubusercontent.com/asset",
            "https://release-assets.githubusercontent.com:444/asset",
            "https://release-assets.githubusercontent.com.example.org/asset",
            "https://someone@release-assets.githubusercontent.com/asset",
            "https://github.com/other/runners/releases/download/v1.4.0/asset",
        ] {
            let target = Url::parse(refused).unwrap();
            assert!(
                !client
                    .source
                    .redirect_allowed(&target, &client.endpoint, artifact),
                "{refused}"
            );
        }
    }
    assert!(
        client
            .select(&manifest(&delivered, PLATFORM), "1.0.0", PLATFORM)
            .is_err()
    );
}

#[test]
fn checks_the_version_before_reporting_a_missing_platform() {
    let client = Client::production().unwrap();
    let address = Url::parse(&marshal_feed::release_address("1.4.0", "Marshal.msi")).unwrap();
    let windows_only = manifest(&address, "windows-x86_64");
    assert!(matches!(
        client.select(&windows_only, "1.0.0", PLATFORM),
        Ok(Selection::NoEntry)
    ));
    assert!(matches!(
        client.select(&windows_only, "1.4.0", PLATFORM),
        Ok(Selection::UpToDate)
    ));
    assert!(
        client
            .select(&windows_only, "not-a-version", PLATFORM)
            .is_err()
    );
}

#[test]
fn the_packaged_installer_prefers_its_specific_platform_entry() {
    let client = Client::production().unwrap();
    let url = marshal_feed::release_address("1.4.0", "Marshal.msi");
    let feed = json!({
        "version":"1.4.0", "platforms":{
            "windows-x86_64-msi": {"url":url, "signature":"msi"},
            "windows-x86_64": {"url":url, "signature":"fallback"}
        }
    });
    let Selection::Available(offer) = client
        .select(
            &serde_json::to_vec(&feed).unwrap(),
            "1.0.0",
            "windows-x86_64",
        )
        .unwrap()
    else {
        panic!("missing MSI");
    };
    assert_eq!(offer.platform, "windows-x86_64-msi");
    assert_eq!(offer.signature, "msi");
}

#[tokio::test]
async fn missing_keys_and_development_builds_make_no_request() {
    let (listener, endpoint) = listener().await;
    for key in ["", "  \t\n"] {
        assert!(Client::local(endpoint.clone(), key.to_string(), allowed).is_err());
    }
    let client = Client::local(endpoint, KEY.into(), allowed).unwrap();
    assert!(matches!(
        client
            .check(marshal_feed::DEVELOPMENT_VERSION, PLATFORM)
            .await,
        Ok(Selection::UpToDate)
    ));
    assert_eq!(
        listener.into_std().unwrap().accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn the_rehearsal_artifact_cannot_redirect_outside_its_download_prefix() {
    let (listener, endpoint) = listener().await;
    let (other_listener, other) = self::listener().await;
    let archive = endpoint.join("download/file").unwrap();
    let source = Source::Local(allowed);
    assert!(!source.redirect_allowed(&endpoint.join("private").unwrap(), &archive, true));
    let client = Client::local(endpoint, KEY.into(), allowed).unwrap();
    let Selection::Available(offer) = client
        .select(&manifest(&archive, PLATFORM), "1.0.0", PLATFORM)
        .unwrap()
    else {
        panic!("missing offer");
    };
    let server = tokio::spawn(async move {
        let headers = format!("Location: {}\r\n", other.join("download/file").unwrap());
        reply(&listener, "/download/file", "302 Found", &headers, &[]).await;
    });
    assert!(client.download(offer).await.is_err());
    server.await.unwrap();
    assert_eq!(
        other_listener
            .into_std()
            .unwrap()
            .accept()
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn a_redirect_loop_has_a_bounded_request_count() {
    let (listener, endpoint) = listener().await;
    let server = tokio::spawn(async move {
        for _ in 0..=super::MAX_REDIRECTS {
            reply(
                &listener,
                "/latest.json",
                "302 Found",
                "Location: /latest.json\r\n",
                &[],
            )
            .await;
        }
        listener
    });
    let client = Client::local(endpoint, KEY.into(), allowed).unwrap();
    let error = client.check("1.0.0", PLATFORM).await.unwrap_err();
    assert!(
        matches!(error, Error::Other(ref why) if why.contains("redirect")),
        "{error}"
    );
    let listener = server.await.unwrap();
    assert_eq!(
        listener.into_std().unwrap().accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn the_feed_and_artifact_deadlines_continue_after_the_first_body_chunk() {
    for (resource, seconds) in [(Resource::Feed, 30), (Resource::Artifact("1.4.0"), 600)] {
        let (listener, endpoint) = listener().await;
        let server = tokio::spawn(async move {
            let mut stream = request(&listener, "/latest.json").await;
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\n\r\n{")
                .await
                .unwrap();
            std::future::pending::<()>().await;
        });
        let client = Client::local(endpoint.clone(), KEY.into(), allowed).unwrap();
        let mut response = client.request(&endpoint, resource).await.unwrap();
        assert_eq!(response.chunk().await.unwrap().unwrap().as_ref(), b"{");
        pause();
        advance(Duration::from_secs(seconds - 1)).await;
        tokio::select! {
            biased;
            result = response.chunk() => panic!("body finished before its deadline: {result:?}"),
            () = std::future::ready(()) => {}
        }
        advance(Duration::from_secs(1)).await;
        // The timer wheel may round the deadline up to its next millisecond.
        let result = tokio::time::timeout(Duration::from_millis(10), response.chunk())
            .await
            .unwrap();
        assert_eq!(
            resource.failure(result.unwrap_err()).to_string(),
            "the update request timed out"
        );
        tokio::time::resume();
        server.abort();
    }
}

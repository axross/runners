//! A secondary verifies the server before sending Show. The acknowledgement means
//! the foreground notification was queued, including during application startup.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{sleep, timeout};

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

const SHOW: u8 = 1;
const SHOW_QUEUED: u8 = 1;

pub(super) struct Primary(platform::Listener);

pub(super) async fn claim() -> io::Result<Option<Primary>> {
    claim_at(marshal_modes::Overrides::from_environment().root.as_deref()).await
}

async fn claim_at(test_root: Option<&Path>) -> io::Result<Option<Primary>> {
    let endpoint = platform::Endpoint::new(test_root)?;
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(listener) = endpoint.try_bind()? {
                return Ok(Some(Primary(listener)));
            }
            let reply = async {
                let mut stream = endpoint.connect().await?;
                stream.write_u8(SHOW).await?;
                stream.read_u8().await
            }
            .await;
            match reply {
                Ok(SHOW_QUEUED) => return Ok(None),
                Ok(_) => return Err(io::Error::other("unexpected GUI activation reply")),
                Err(error)
                    if platform::starting_or_closing(&error)
                        || matches!(
                            error.kind(),
                            io::ErrorKind::NotConnected
                                | io::ErrorKind::UnexpectedEof
                                | io::ErrorKind::BrokenPipe
                                | io::ErrorKind::ConnectionReset
                        ) =>
                {
                    sleep(Duration::from_millis(25)).await
                }
                Err(error) => return Err(error),
            }
        }
    })
    .await?
}

impl Primary {
    pub(super) async fn listen(self, show: impl Fn()) {
        loop {
            match self.0.accept().await {
                Ok(mut peer) => {
                    if !matches!(
                        timeout(Duration::from_secs(1), peer.read_u8()).await,
                        Ok(Ok(SHOW))
                    ) {
                        continue;
                    }
                    show();
                    let _ = timeout(Duration::from_secs(1), peer.write_u8(SHOW_QUEUED)).await;
                }
                Err(error) => {
                    eprintln!("warning: Marshal could not accept a GUI activation: {error}");
                    sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Barrier;

    fn directory(label: &str) -> PathBuf {
        // Keep the name within macOS sockaddr_un even on a long TMPDIR.
        let path = std::env::temp_dir().join(format!("mg-{}-{label}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn simultaneous_launches_elect_one_gui_and_deliver_show_once() {
        let root = directory("race");
        let shows = Arc::new(AtomicUsize::new(0));
        let ready = Arc::new(Barrier::new(2));
        let launch = || {
            let root = root.clone();
            let ready = ready.clone();
            let shows = shows.clone();
            tokio::spawn(async move {
                ready.wait().await;
                claim_at(Some(&root)).await.unwrap().map(|primary| {
                    tokio::spawn(primary.listen(move || {
                        shows.fetch_add(1, Ordering::SeqCst);
                    }))
                })
            })
        };
        let (first, second) = tokio::join!(launch(), launch());
        let servers: Vec<_> = [first.unwrap(), second.unwrap()]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(servers.len(), 1);
        assert_eq!(shows.load(Ordering::SeqCst), 1);
        for server in servers {
            server.abort();
            let _ = server.await;
        }
        assert!(claim_at(Some(&root)).await.unwrap().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn only_a_show_request_activates_the_primary() {
        let root = directory("request");
        let primary = claim_at(Some(&root)).await.unwrap().unwrap();
        let endpoint = platform::Endpoint::new(Some(&root)).unwrap();
        let shows = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&shows);
        let server = tokio::spawn(primary.listen(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        let mut peer = endpoint.connect().await.unwrap();
        peer.write_u8(0xff).await.unwrap();
        assert!(peer.read_u8().await.is_err());
        drop(peer);
        assert!(claim_at(Some(&root)).await.unwrap().is_none());
        assert_eq!(shows.load(Ordering::SeqCst), 1);
        server.abort();
        let _ = server.await;
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn replaces_a_stale_socket_but_preserves_an_unexpected_file() {
        let root = directory("stale");
        let primary = claim_at(Some(&root)).await.unwrap().unwrap();
        drop(primary);
        let socket = root.join("channel/gui.sock");
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        drop(claim_at(Some(&root)).await.unwrap().unwrap());
        fs::write(&socket, b"keep").unwrap();
        assert!(claim_at(Some(&root)).await.is_err());
        assert_eq!(fs::read(&socket).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }
}

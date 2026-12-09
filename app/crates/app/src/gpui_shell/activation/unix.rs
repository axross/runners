use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use marshal_cli::instance::roots::Roots;
use marshal_cli::private::{FILE_MODE, check_private_file, current_uid, ensure_private_directory};
use tokio::net::{UnixListener, UnixStream};

pub(super) struct Endpoint {
    socket: PathBuf,
    lock: File,
    uid: u32,
}

impl Endpoint {
    pub(super) fn new(test_root: Option<&Path>) -> io::Result<Self> {
        let roots = Roots::resolve(test_root).map_err(io::Error::other)?;
        let uid = current_uid()?;
        let directory = roots.channel_directory();
        ensure_private_directory(directory, uid).map_err(io::Error::other)?;
        let path = directory.join("gui.lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(FILE_MODE)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)?;
        check_private_file(&path, &lock.metadata()?, uid).map_err(io::Error::other)?;
        Ok(Self {
            lock,
            socket: directory.join("gui.sock"),
            uid,
        })
    }

    pub(super) fn try_bind(&self) -> io::Result<Option<Listener>> {
        match self.lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        match fs::symlink_metadata(&self.socket) {
            Ok(meta) if meta.file_type().is_socket() && meta.uid() == self.uid => {
                fs::remove_file(&self.socket)?;
            }
            Ok(_) => return Err(io::Error::other("unexpected file at GUI socket path")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = UnixListener::bind(&self.socket)?;
        fs::set_permissions(&self.socket, Permissions::from_mode(FILE_MODE))?;
        Ok(Some(Listener {
            listener,
            socket: self.socket.clone(),
            uid: self.uid,
            _lock: self.lock.try_clone()?,
        }))
    }

    pub(super) async fn connect(&self) -> io::Result<UnixStream> {
        let stream = UnixStream::connect(&self.socket).await?;
        verify_user(stream, self.uid)
    }
}

pub(super) struct Listener {
    listener: UnixListener,
    socket: PathBuf,
    uid: u32,
    _lock: File,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

impl Listener {
    pub(super) async fn accept(&self) -> io::Result<UnixStream> {
        let (stream, _) = self.listener.accept().await?;
        verify_user(stream, self.uid)
    }
}

fn verify_user(stream: UnixStream, uid: u32) -> io::Result<UnixStream> {
    if stream.peer_cred()?.uid() == uid {
        Ok(stream)
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "GUI peer belongs to another user",
        ))
    }
}

pub(super) fn starting_or_closing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[tokio::test]
    async fn rejects_a_peer_with_a_different_user_id() {
        let (peer, _other) = UnixStream::pair().unwrap();
        let different_uid = current_uid().unwrap().wrapping_add(1);
        assert_eq!(
            verify_user(peer, different_uid).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}

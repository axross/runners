use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::OwnedHandle;
use std::path::Path;

use interprocess::os::windows::named_pipe::tokio::{DuplexPipeStream, PipeListener};
use interprocess::os::windows::named_pipe::{PipeListenerOptions, PipeMode, pipe_mode};
use marshal_cli::instance::windows::{
    current_user_sid, name_is_taken, only_user_descriptor, process_user_sid,
};

type Client = DuplexPipeStream<pipe_mode::Bytes>;
pub(super) type Listener = PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>;

pub(super) struct Endpoint {
    name: OsString,
    sid: String,
}

impl Endpoint {
    pub(super) fn new(test_root: Option<&Path>) -> io::Result<Self> {
        let sid = current_user_sid()?;
        let name = format!(r"\\.\pipe\marshal-gui-{sid}");
        #[cfg(debug_assertions)]
        let name = if let Some(root) = test_root {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            root.hash(&mut hash);
            format!("{name}-test-{:016x}", hash.finish())
        } else {
            name
        };
        #[cfg(not(debug_assertions))]
        let _ = test_root;
        Ok(Self {
            name: OsString::from(name),
            sid,
        })
    }

    pub(super) fn try_bind(&self) -> io::Result<Option<Listener>> {
        let descriptor = only_user_descriptor(&self.sid)?;
        match PipeListenerOptions::new()
            .path(self.name.clone())
            .mode(PipeMode::Bytes)
            .accept_remote(false)
            .security_descriptor(Some(descriptor))
            .create_tokio_duplex::<pipe_mode::Bytes>()
        {
            Ok(listener) => Ok(Some(listener)),
            Err(error) if name_is_taken(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) async fn connect(&self) -> io::Result<Client> {
        // SECURITY_ANONYMOUS at open prevents a process squatting on the name
        // from impersonating the secondary, even before its SID is checked.
        let handle = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .security_qos_flags(0)
            .custom_flags(winsafe::co::FILE_FLAG::OVERLAPPED.raw())
            .open(&self.name)?;
        let stream = Client::try_from(OwnedHandle::from(handle))
            .map_err(|error| io::Error::other(error.to_string()))?;
        if process_user_sid(stream.server_process_id()?)? != self.sid {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "GUI server belongs to another user",
            ));
        }
        Ok(stream)
    }
}

pub(super) fn starting_or_closing(error: &io::Error) -> bool {
    // ERROR_PIPE_BUSY means all instances are currently dispatching clients.
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(231)
}

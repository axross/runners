use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
    fs::{MetadataExt, OpenOptionsExt},
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{thread, time::Duration};

use winsafe::{self as w, co};

use crate::update_client::Artifact;

#[cfg(feature = "rehearsal")]
pub(in crate::updates) fn install(artifact: &Artifact) -> Result<(), String> {
    install_in(staging_folder()?, artifact, std::env::args_os().skip(1))
}

fn install_in(
    folder: PathBuf,
    artifact: &Artifact,
    args: impl Iterator<Item = OsString>,
) -> Result<(), String> {
    match fs::create_dir(&folder) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(format!("creating the MSI staging directory: {e}")),
    }
    let directory =
        Directory::open(folder).map_err(|e| format!("opening the MSI staging directory: {e}"))?;
    let _ = directory.remove_stale();
    let staged = directory
        .stage(artifact)
        .map_err(|e| format!("staging the verified MSI: {e}"))?;
    staged.launch(args)
}

#[cfg(feature = "rehearsal")]
fn staging_folder() -> Result<PathBuf, String> {
    w::SHGetKnownFolderPath(&co::KNOWNFOLDERID::LocalAppData, co::KF::DEFAULT, None)
        .map(|local| Path::new(&local).join("Marshal MSI staging"))
        .map_err(|e| format!("locating this user's local app data: {e}"))
}

struct Directory {
    path: PathBuf,
    handle: File,
}

impl Directory {
    fn open(path: PathBuf) -> io::Result<Self> {
        let directory = File::options()
            .read(true)
            .share_mode(co::FILE_SHARE::READ.into())
            .custom_flags(
                (co::FILE_FLAG::BACKUP_SEMANTICS | co::FILE_FLAG::OPEN_REPARSE_POINT).into(),
            )
            .open(&path)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir()
            || metadata.file_attributes() & u32::from(co::FILE_ATTRIBUTE::REPARSE_POINT) != 0
        {
            return Err(io::Error::other(
                "the staging path must be a plain directory",
            ));
        }
        Ok(Self {
            path,
            handle: directory,
        })
    }

    fn stage(self, artifact: &Artifact) -> io::Result<Staged> {
        let id = w::CoCreateGuid().map_err(io::Error::other)?;
        let path = self.path.join(format!("{id}.msi"));
        let writer = File::options()
            .create_new(true)
            .write(true)
            .share_mode(co::FILE_SHARE::READ.into())
            .open(&path)?;
        let path = StagePath(path);
        let reader = locked_copy(writer, &path.0, artifact)?;
        Ok(Staged {
            reader,
            path,
            directory: self.handle,
        })
    }

    fn remove_stale(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(&self.path) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let id = name.to_str()?.strip_suffix(".msi")?;
                if !id.split('-').map(str::len).eq([8, 4, 4, 4, 12])
                    || !id.bytes().all(|c| c == b'-' || c.is_ascii_hexdigit())
                    || !entry.file_type().ok()?.is_file()
                {
                    return None;
                }
                let path = entry.path();
                still_in_use(&path).then_some(path)
            })
            .collect()
    }
}

struct StagePath(PathBuf);

impl Drop for StagePath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

struct Staged {
    reader: File,
    path: StagePath,
    directory: File,
}

fn locked_copy(mut writer: File, path: &Path, artifact: &Artifact) -> io::Result<File> {
    // Keep the name pinned as the write handle gives way to an installer-compatible
    // read handle. Recheck the bytes under the final sharing mode.
    writer.write_all(artifact.bytes())?;
    let _pin = File::options()
        .read(true)
        .share_mode((co::FILE_SHARE::READ | co::FILE_SHARE::WRITE).into())
        .open(path)?;
    drop(writer);
    let mut reader = File::options()
        .read(true)
        .custom_flags(co::FILE_FLAG::OPEN_REPARSE_POINT.into())
        .share_mode(co::FILE_SHARE::READ.into())
        .open(path)?;
    if reader.metadata()?.file_attributes() & u32::from(co::FILE_ATTRIBUTE::REPARSE_POINT) != 0 {
        return Err(io::Error::other("the staged MSI is a reparse point"));
    }
    verify_staged(&mut reader, artifact)?;
    Ok(reader)
}

impl Staged {
    fn launch(self, args: impl Iterator<Item = OsString>) -> Result<(), String> {
        let system = w::GetSystemDirectory()
            .map_err(|e| format!("locating the Windows system directory: {e}"))?;
        // Windows Installer opens its source by name. Inheriting both handles keeps
        // the file and its directory pinned even after the old GUI exits.
        let mut installer = Command::new(Path::new(&system).join("msiexec.exe"))
            .arg("/i")
            .arg(&self.path.0)
            .args(["/passive", "/promptrestart", "AUTOLAUNCHAPP=True"])
            .raw_arg(launch_property(args))
            .stdin(self.reader)
            .stderr(
                self.directory
                    .try_clone()
                    .map_err(|e| format!("sharing the staging directory: {e}"))?,
            )
            .spawn()
            .map_err(|e| format!("starting Windows Installer: {e}"))?;
        let _ = thread::Builder::new()
            .name("Windows Installer".into())
            .spawn(move || {
                let _ = installer.wait();
                drop(self.path);
                drop(self.directory);
            });
        Ok(())
    }
}

fn verify_staged(reader: &mut File, artifact: &Artifact) -> io::Result<()> {
    let mut remaining = artifact.bytes();
    let mut reader = BufReader::new(reader);
    loop {
        let block = reader.fill_buf()?;
        if block.is_empty() {
            break;
        }
        remaining = remaining
            .strip_prefix(block)
            .ok_or_else(|| io::Error::other("staged MSI contents changed"))?;
        let read = block.len();
        reader.consume(read);
    }
    if !remaining.is_empty() {
        return Err(io::Error::other("staged MSI was truncated"));
    }
    Ok(())
}

fn launch_property(args: impl Iterator<Item = OsString>) -> OsString {
    const QUOTE: u16 = b'"' as u16;
    const SLASH: u16 = b'\\' as u16;
    let mut property: Vec<u16> = OsStr::new("LAUNCHAPPARGS=\"").encode_wide().collect();
    for (index, arg) in args.enumerate() {
        if index != 0 {
            property.push(u16::from(b' '));
        }
        // Quote each argument for the relaunched app. MSI consumes one of every
        // pair of quotes inside its property before the app parses that command line.
        property.extend([QUOTE, QUOTE]);
        let mut slashes = 0;
        for unit in arg.encode_wide() {
            if unit == SLASH {
                slashes += 1;
            } else if unit == QUOTE {
                property.extend(std::iter::repeat_n(SLASH, 2 * slashes + 1));
                property.extend([QUOTE, QUOTE]);
                slashes = 0;
            } else {
                property.extend(std::iter::repeat_n(SLASH, slashes));
                property.push(unit);
                slashes = 0;
            }
        }
        property.extend(std::iter::repeat_n(SLASH, 2 * slashes));
        property.extend([QUOTE, QUOTE]);
    }
    property.push(QUOTE);
    OsString::from_wide(&property)
}

#[cfg(feature = "rehearsal")]
pub(in crate::updates) fn cleanup_staged() {
    let Ok(folder) = staging_folder() else { return };
    recover(folder);
}

fn recover(folder: PathBuf) {
    let Ok(directory) = Directory::open(folder) else {
        return;
    };
    let mut active = directory.remove_stale();
    if !active.is_empty() {
        // WiX can relaunch Marshal before msiexec exits and closes its handles.
        let _ = thread::Builder::new()
            .name("MSI cleanup".into())
            .spawn(move || {
                while !active.is_empty() {
                    thread::sleep(Duration::from_secs(5));
                    active.retain(|path| still_in_use(path));
                }
                drop(directory);
            });
    }
}

fn still_in_use(path: &Path) -> bool {
    fs::remove_file(path)
        .is_err_and(|e| e.raw_os_error() == Some(u32::from(co::ERROR::SHARING_VIOLATION) as i32))
}

#[cfg(test)]
#[path = "installer_tests.rs"]
mod tests;

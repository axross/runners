use std::time::Instant;

use super::*;
use crate::update_client::{Client, Selection};
use crate::updates::support::{anywhere, feed_text, listen, ok, respond};

const MSI: &[u8] = include_bytes!("../../../../feed/tests/fixtures/release-file.bin");
const KEY: &str = include_str!("../../../../feed/tests/fixtures/key.pub");
const SIGNATURE: &str = include_str!("../../../../feed/tests/fixtures/signed-1.4.0.sig");

async fn artifact() -> Artifact {
    let (listener, base) = listen().await;
    respond(listener, |_| ok(MSI));
    let client = Client::local(base.parse().unwrap(), KEY.to_owned(), anywhere).unwrap();
    let feed = feed_text(
        "1.4.0",
        "windows-x86_64",
        &format!("{base}/package.msi"),
        SIGNATURE,
    );
    let Selection::Available(offer) = client.select(&feed, "1.0.0", "windows-x86_64").unwrap()
    else {
        panic!("expected the signed Windows offer")
    };
    client.download(offer).await.unwrap()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("Marshal MSI test {}", w::CoCreateGuid().unwrap()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn directory(&self) -> Directory {
        Directory::open(self.0.clone()).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn msi_property_decodes_to_the_original_windows_arguments() {
    let args = [
        "",
        "plain",
        "two words",
        "a\tb",
        "a\"b",
        "末尾\\",
        "space at end \\\\",
        "\\\\\"",
        "x\" OTHERPROPERTY=1",
    ];
    let property = launch_property(args.into_iter().map(OsString::from))
        .into_string()
        .unwrap();
    let value = property
        .strip_prefix("LAUNCHAPPARGS=\"")
        .unwrap()
        .strip_suffix('"')
        .unwrap();
    let mut inner = String::from("marshal.exe ");
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            assert_eq!(chars.next(), Some('"'));
        }
        inner.push(ch);
    }
    let decoded = w::CommandLineToArgv(&inner).unwrap();
    assert_eq!(&decoded[1..], args.as_slice());
    assert_eq!(launch_property(std::iter::empty()), "LAUNCHAPPARGS=\"\"");
}

#[test]
fn quoting_keeps_unpaired_utf16_units() {
    let arg = OsString::from_wide(&[0xd800]);
    let property = launch_property(std::iter::once(arg));
    assert!(property.encode_wide().any(|unit| unit == 0xd800));
}

#[tokio::test]
async fn launch_failure_removes_only_its_own_msi_and_can_retry() {
    let folder = Scratch::new();
    let artifact = artifact().await;
    let active = folder.directory().stage(&artifact).unwrap();
    let unrelated = folder.0.join("other.msi");
    fs::write(&unrelated, b"other").unwrap();
    // CreateProcessW refuses this command before starting a process.
    for _ in 0..2 {
        let err = install_in(
            folder.0.clone(),
            &artifact,
            std::iter::once("x".repeat(32768).into()),
        )
        .unwrap_err();
        assert!(err.contains("starting Windows Installer"), "{err}");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
        assert_eq!(fs::read(&active.path.0).unwrap(), MSI);
    }
    drop(active);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    assert_eq!(fs::read(unrelated).unwrap(), b"other");
}

#[tokio::test]
async fn staging_refuses_a_regular_file_at_the_directory_path() {
    let folder = Scratch::new();
    let path = folder.0.join("occupied");
    fs::write(&path, b"keep").unwrap();
    let err = install_in(path.clone(), &artifact().await, std::iter::empty()).unwrap_err();
    assert!(err.contains("staging directory"), "{err}");
    assert_eq!(fs::read(path).unwrap(), b"keep");
}

#[tokio::test]
async fn changed_truncated_and_appended_bytes_fail_the_locked_readback() {
    let artifact = artifact().await;
    let folder = Scratch::new();
    let path = folder.0.join("readback");
    for bytes in [vec![0; MSI.len()], Vec::new(), [MSI, b"x"].concat()] {
        fs::write(&path, bytes).unwrap();
        assert!(verify_staged(&mut File::open(&path).unwrap(), &artifact).is_err());
    }
}

#[tokio::test]
async fn child_handles_protect_the_verified_msi_until_startup_cleanup_can_remove_it() {
    let folder = Scratch::new();
    let artifact = artifact().await;
    let Staged {
        reader,
        directory,
        path,
    } = folder.directory().stage(&artifact).unwrap();
    let name = path.0.clone();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "updates::windows::installer::tests::hold_inherited_msi",
            "--ignored",
        ])
        .env("MARSHAL_TEST_MSI", &name)
        .stdin(reader)
        .stderr(directory)
        .spawn()
        .unwrap();
    drop(path);
    // Only the subprocess owns the handles now.
    assert_eq!(fs::read(&name).unwrap(), MSI);
    assert!(fs::write(&name, b"other").is_err());
    assert!(fs::rename(&name, folder.0.join("renamed")).is_err());
    assert!(fs::rename(&folder.0, folder.0.with_extension("moved")).is_err());
    let stale = folder.0.join(format!("{}.msi", w::CoCreateGuid().unwrap()));
    fs::write(&stale, MSI).unwrap();
    recover(folder.0.clone());
    assert!(!stale.exists());
    assert!(name.exists());
    fs::write(folder.0.join("release"), []).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(folder.0.join("observed").exists());
    let start = Instant::now();
    while name.exists() && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(25));
    }
    assert!(!name.exists());
}

#[test]
#[ignore = "spawned by the inherited handle test"]
fn hold_inherited_msi() {
    let name = PathBuf::from(std::env::var_os("MARSHAL_TEST_MSI").unwrap());
    let folder = name.parent().unwrap();
    let start = Instant::now();
    while !folder.join("release").exists() {
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read(name.as_path()).unwrap(), MSI);
    fs::write(folder.join("observed"), []).unwrap();
}

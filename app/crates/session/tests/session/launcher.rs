//! starting the agent from the app's own executable: never from a missing or changed
//! file, with the agent's own argument, and started detached.

use std::fs;
use std::sync::Arc;

use marshal_cli::agent::Launch;
use marshal_session::{Launcher, OwnExecutable};

use crate::support::{MemoryLog, temp_dir};

fn launcher(path: &std::path::Path) -> (OwnExecutable, Arc<MemoryLog>) {
    let log = Arc::new(MemoryLog::default());
    (OwnExecutable::at(path.to_path_buf(), log.clone()), log)
}

#[test]
fn a_missing_executable_is_never_started() {
    let directory = temp_dir("launcher-missing");
    let (launcher, _) = launcher(&directory.join("marshal-app"));
    let error = launcher.start_agent(Launch::Running).unwrap_err();
    assert!(error.contains("is missing"), "{error}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_executable_that_could_not_be_read_when_the_app_started_is_never_started() {
    let directory = temp_dir("launcher-unread");
    let path = directory.join("marshal-app");
    let (launcher, _) = launcher(&path);
    // a file appears at the path only after the app started
    fs::write(&path, b"later").unwrap();
    let error = launcher.start_agent(Launch::Running).unwrap_err();
    assert!(
        error.contains("could not be read when the app started"),
        "{error}"
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_executable_deleted_after_the_app_started_is_never_started() {
    let directory = temp_dir("launcher-deleted");
    let path = directory.join("marshal-app");
    fs::write(&path, b"first").unwrap();
    let (launcher, _) = launcher(&path);
    fs::remove_file(&path).unwrap();
    let error = launcher.start_agent(Launch::Running).unwrap_err();
    assert!(error.contains("cannot be read"), "{error}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_executable_replaced_after_the_app_started_is_never_started() {
    let directory = temp_dir("launcher-replaced");
    let path = directory.join("marshal-app");
    fs::write(&path, b"first").unwrap();
    let (launcher, _) = launcher(&path);
    // another file at the same path, as an installer leaves it
    let other = directory.join("new");
    fs::write(&other, b"second, and longer").unwrap();
    fs::rename(&other, &path).unwrap();
    let error = launcher.start_agent(Launch::Stopped).unwrap_err();
    assert!(
        error.contains("has changed since the app started"),
        "{error}"
    );
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(unix)]
#[test]
fn the_unchanged_executable_is_started_in_agent_mode_with_the_launch_as_its_argument() {
    use std::os::unix::fs::PermissionsExt;
    let directory = temp_dir("launcher-starts");
    let path = directory.join("marshal-app");
    let out = directory.join("arguments");
    fs::write(
        &path,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", out.display()),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let (launcher, log) = launcher(&path);
    launcher.start_agent(Launch::Running).unwrap();
    launcher.start_agent(Launch::Stopped).unwrap();
    let mut waited = 0;
    let text = loop {
        let text = fs::read_to_string(&out).unwrap_or_default();
        if text.lines().count() >= 2 || waited > 500 {
            break text;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        waited += 1;
    };
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["agent running", "agent stopped"]);
    // the process is reaped and its end logged
    let mut waited = 0;
    while log.lines().len() < 2 && waited < 500 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        waited += 1;
    }
    assert!(
        log.lines()
            .iter()
            .all(|line| line.contains("The agent process ended")),
        "{:?}",
        log.lines()
    );
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn a_child_the_launcher_started_is_seen_to_exit_by_its_own_wait() {
    use marshal_session::Children;
    use std::os::unix::fs::PermissionsExt;

    let directory = temp_dir("launcher-children");
    let path = directory.join("marshal-app");
    let (pid_file, release) = (directory.join("pid"), directory.join("release"));
    // the agent writes its process ID, then waits for the file that lets it exit
    fs::write(
        &path,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nwhile [ ! -e '{}' ]; do /bin/sleep 0.05; done\n",
            pid_file.display(),
            release.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let children = Arc::new(Children::default());
    let (launcher, _) = launcher(&path);
    let launcher = launcher.with_children(Arc::clone(&children));
    launcher.start_agent(Launch::Running).unwrap();
    let pid = loop {
        if let Some(pid) = fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
        {
            break pid;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let child = children.get(pid).expect("the launcher noted its child");
    assert!(children.get(pid.wrapping_add(1)).is_none());
    assert!(!child.has_exited());
    assert!(
        !Arc::clone(&child)
            .wait(std::time::Duration::from_millis(300))
            .await,
        "the child exited while it was held"
    );
    fs::write(&release, b"").unwrap();
    assert!(child.wait(std::time::Duration::from_secs(10)).await);
    // an ID whose child has exited may be another process's by now
    assert!(children.get(pid).is_none());
    fs::remove_dir_all(directory).unwrap();
}

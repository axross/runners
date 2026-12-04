//! a marker kept as an empty file: it holds nothing, and being there is all it says.

use std::path::PathBuf;

/// a marker at `path`.
pub struct MarkerFile {
    path: PathBuf,
}

impl MarkerFile {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// whether the marker is there.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// leaves the marker.
    pub fn write(&self) -> Result<(), String> {
        std::fs::write(&self.path, b"").map_err(|error| format!("{}: {error}", self.path.display()))
    }

    /// removes the marker; removing one that is not there succeeds.
    pub fn remove(&self) -> Result<(), String> {
        match std::fs::remove_file(&self.path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {error}", self.path.display()))
            }
            _ => Ok(()),
        }
    }

    /// whether the marker was there and is now removed; one that could not be removed
    /// counts as not there.
    #[must_use]
    pub fn take(&self) -> bool {
        std::fs::remove_file(&self.path).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::MarkerFile;

    #[test]
    fn a_marker_is_there_once_written_and_a_take_removes_it() {
        let folder = std::env::temp_dir().join(format!("marshal-marker-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let marker = MarkerFile::new(folder.join("marker"));
        assert!(!marker.exists());
        assert!(!marker.take(), "no marker before one is written");
        marker.write().unwrap();
        assert!(marker.exists());
        assert!(marker.take());
        assert!(!marker.exists());
        assert!(!marker.take(), "a second take finds none");
        marker.remove().unwrap();
        marker.write().unwrap();
        marker.remove().unwrap();
        assert!(!marker.exists());
        marker.remove().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

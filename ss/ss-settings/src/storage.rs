//! Where the settings text lives. Native: a file in the user's config folder; web: `localStorage`; tests: memory.
//! The original's `Documents/Disney Interactive Studios/Split Second/_<hex>.sav` profiles are never a valid location.

pub trait Storage {
    /// `None` when nothing was stored yet.
    fn load(&self) -> Option<String>;
    fn store(&mut self, text: &str) -> Result<(), String>;
}

#[derive(Default)]
pub struct MemoryStorage(pub Option<String>);

impl Storage for MemoryStorage {
    fn load(&self) -> Option<String> {
        self.0.clone()
    }

    fn store(&mut self, text: &str) -> Result<(), String> {
        self.0 = Some(text.to_string());
        Ok(())
    }
}

pub const FILE_NAME: &str = "split-second-port.ini";

/// Config folder from the environment, without touching the filesystem: `$XDG_CONFIG_HOME` or `$HOME/.config` (Unix),
/// `%APPDATA%` (Windows), then `split-second-port/`.
pub fn config_dir(env: &dyn Fn(&str) -> Option<String>) -> Option<std::path::PathBuf> {
    let base = env("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| env("APPDATA").filter(|s| !s.is_empty()).map(std::path::PathBuf::from))
        .or_else(|| env("HOME").filter(|s| !s.is_empty()).map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("split-second-port"))
}

/// A file; the parent folder is created on the first store. Refuses a path inside a `Disney Interactive Studios` folder.
pub struct FileStorage(pub std::path::PathBuf);

impl FileStorage {
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<FileStorage> {
        config_dir(env).map(|d| FileStorage(d.join(FILE_NAME)))
    }
}

impl Storage for FileStorage {
    fn load(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }

    fn store(&mut self, text: &str) -> Result<(), String> {
        if self.0.to_string_lossy().to_ascii_lowercase().contains("disney interactive studios") {
            return Err("refusing to write inside the original game's save folder".into());
        }
        if let Some(d) = self.0.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&self.0, text).map_err(|e| format!("{}: {e}", self.0.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_follows_the_usual_variables() {
        let env = |k: &str| match k {
            "XDG_CONFIG_HOME" => Some("/x".to_string()),
            "HOME" => Some("/h".to_string()),
            _ => None,
        };
        assert_eq!(config_dir(&env), Some("/x/split-second-port".into()));
        let home = |k: &str| (k == "HOME").then(|| "/h".to_string());
        assert_eq!(config_dir(&home), Some("/h/.config/split-second-port".into()));
        assert_eq!(config_dir(&|_| None), None);
    }

    #[test]
    fn file_storage_round_trips_and_refuses_the_save_folder() {
        let dir = std::env::temp_dir().join(format!("ss-settings-test-{}", std::process::id()));
        let mut s = FileStorage(dir.join(FILE_NAME));
        assert_eq!(s.load(), None);
        s.store("a = 1").unwrap();
        assert_eq!(s.load().as_deref(), Some("a = 1"));
        let _ = std::fs::remove_dir_all(&dir);
        let mut bad = FileStorage("/Documents/Disney Interactive Studios/Split Second/x.ini".into());
        assert!(bad.store("x").is_err());
    }

    #[test]
    fn memory_storage_keeps_the_last_text() {
        let mut m = MemoryStorage::default();
        assert!(m.load().is_none());
        m.store("v").unwrap();
        assert_eq!(m.load().as_deref(), Some("v"));
    }
}

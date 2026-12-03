use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_OPEN_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub(super) struct Document {
    pub name: String,
    pub text: String,
    pub path: Option<PathBuf>,
    pub revision: u64,
    saved_text: String,
}

impl Document {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            name: name.into(),
            saved_text: text.clone(),
            text,
            path: None,
            revision: 0,
        }
    }

    pub fn from_saved(path: PathBuf, text: String) -> Self {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("algorithm.rs")
            .to_owned();
        Self {
            name,
            saved_text: text.clone(),
            text,
            path: Some(path),
            revision: 0,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved_text
    }

    pub fn set_revision(&mut self, revision: u64) {
        self.revision = revision;
    }

    pub fn mark_saved(&mut self, path: PathBuf) {
        self.name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("algorithm.rs")
            .to_owned();
        self.saved_text.clone_from(&self.text);
        self.path = Some(path);
    }
}

#[derive(Clone, Debug)]
pub(super) struct Storage {
    root: PathBuf,
}

impl Storage {
    pub fn new() -> std::io::Result<Self> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .unwrap_or_else(std::env::temp_dir);
        let root = base.join("RustArena").join("algorithms");
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list(&self) -> std::io::Result<Vec<PathBuf>> {
        let mut files = fs::read_dir(&self.root)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
            })
            .collect::<Vec<_>>();
        files.sort();
        Ok(files)
    }

    pub fn path_for_name(&self, name: &str) -> PathBuf {
        let mut file_name = name.trim().to_owned();
        if file_name.is_empty() {
            file_name = "my_algorithm".to_owned();
        }
        if !file_name.to_ascii_lowercase().ends_with(".rs") {
            file_name.push_str(".rs");
        }
        self.root.join(sanitize_file_name(&file_name))
    }

    pub fn save(&self, path: &Path, text: &str) -> std::io::Result<()> {
        fs::write(path, text)
    }

    pub fn read_user_file(path: &Path) -> std::io::Result<String> {
        let metadata = fs::metadata(path)?;
        if metadata.len() > MAX_OPEN_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Файл больше 64 КиБ",
            ));
        }
        let text = fs::read_to_string(path)?;
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Открывать можно только файлы .rs",
            ));
        }
        Ok(text)
    }
}

fn sanitize_file_name(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("algorithm");
    let safe_stem = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!(
        "{}.rs",
        if safe_stem.is_empty() {
            "algorithm"
        } else {
            &safe_stem
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn document_tracks_unsaved_changes_and_revision() {
        let mut document = Document::new("new.rs", "fn decide() {}\n");
        assert!(!document.is_dirty());
        document.text = "fn decide() { }\n".to_owned();
        document.set_revision(1);
        assert!(document.is_dirty());
        assert_eq!(document.revision, 1);
    }

    #[test]
    fn filenames_cannot_escape_the_storage_directory() {
        let value = sanitize_file_name("../../bots/unsafe.rs");
        assert_eq!(value, "unsafe.rs");
        assert!(!Path::new(&value)
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir)));
    }

    #[test]
    fn storage_saves_lists_and_reopens_a_user_algorithm() {
        let root = std::env::temp_dir().join(format!(
            "rust-arena-storage-test-{}-{}",
            std::process::id(),
            NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("test directory is unique");
        let storage = Storage { root: root.clone() };
        let file = storage.path_for_name("example");
        storage.save(&file, "fn decide() {}\n").unwrap();
        assert_eq!(storage.list().unwrap(), vec![file.clone()]);
        assert_eq!(Storage::read_user_file(&file).unwrap(), "fn decide() {}\n");
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
}

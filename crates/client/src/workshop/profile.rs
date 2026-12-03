use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use academy_core::ProgressSummary;
use egui_macroquad::egui::{self, RichText};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const VERSION: u16 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LocalProfile {
    version: u16,
    id: Uuid,
    display_name: String,
    created_at_unix_s: u64,
}

impl LocalProfile {
    fn valid_name(name: &str) -> bool {
        !name.trim().is_empty() && name.chars().count() <= 40 && !name.chars().any(char::is_control)
    }

    fn new() -> Self {
        Self {
            version: VERSION,
            id: Uuid::new_v4(),
            display_name: "Гость".into(),
            created_at_unix_s: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }

    fn load_or_create(path: &Path) -> Result<(Self, Option<String>), String> {
        if path.exists() {
            let bytes = fs::read(path).map_err(|error| error.to_string())?;
            if let Ok(profile) = serde_json::from_slice::<Self>(&bytes) {
                if profile.version == VERSION && Self::valid_name(&profile.display_name) {
                    return Ok((profile, None));
                }
            }
            let backup = path.with_extension(format!("corrupt-{}.json", Uuid::new_v4()));
            fs::copy(path, &backup).map_err(|error| error.to_string())?;
            let profile = Self::new();
            profile.save_atomic(path)?;
            return Ok((
                profile,
                Some(format!(
                    "Повреждённый профиль сохранён: {}",
                    backup.display()
                )),
            ));
        }
        let profile = Self::new();
        profile.save_atomic(path)?;
        Ok((profile, None))
    }

    fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let parent = path.parent().ok_or("У профиля нет каталога")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let temporary = parent.join(format!("profile-{}.tmp", Uuid::new_v4()));
        let mut file = fs::File::create(&temporary).map_err(|error| error.to_string())?;
        file.write_all(&serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        if let Err(error) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(error.to_string());
        }
        Ok(())
    }
}

pub(super) struct ProfileApp {
    profile: LocalProfile,
    path: PathBuf,
    dirty: bool,
    notice: Option<String>,
}

impl ProfileApp {
    pub(super) fn display_name(&self) -> &str {
        &self.profile.display_name
    }

    pub(super) fn new() -> Result<Self, String> {
        let root = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .or_else(|| {
                std::env::var_os("HOME").map(|value| PathBuf::from(value).join(".local/share"))
            })
            .unwrap_or_else(std::env::temp_dir)
            .join("RustArena");
        let path = root.join("profile.json");
        let (profile, notice) = LocalProfile::load_or_create(&path)?;
        Ok(Self {
            profile,
            path,
            dirty: false,
            notice,
        })
    }

    pub(super) fn save_if_dirty(&mut self) {
        if self.dirty {
            if !LocalProfile::valid_name(&self.profile.display_name) {
                self.notice = Some("Имя должно содержать от 1 до 40 видимых символов".into());
                return;
            }
            match self.profile.save_atomic(&self.path) {
                Ok(()) => {
                    self.dirty = false;
                    self.notice = Some("Профиль сохранён".into());
                }
                Err(error) => {
                    self.notice = Some(format!("Ошибка сохранения профиля: {error}"));
                    eprintln!("Ошибка сохранения профиля: {error}");
                }
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, academy: ProgressSummary, saved_files: usize) {
        ui.heading("Локальный профиль");
        ui.label("Данные этого профиля хранятся на вашем компьютере и не подтверждают личность на сервере.");
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label("Имя:");
            if ui
                .text_edit_singleline(&mut self.profile.display_name)
                .changed()
            {
                self.dirty = true;
            }
            if ui.button("Сохранить").clicked() {
                let name = self.profile.display_name.trim();
                if name.is_empty()
                    || name.chars().count() > 40
                    || name.chars().any(char::is_control)
                {
                    self.notice = Some("Имя должно содержать от 1 до 40 видимых символов".into());
                } else {
                    self.save_if_dirty();
                }
            }
        });
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
        ui.label(RichText::new(format!("Локальный ID: {}", self.profile.id)).weak());
        ui.label(format!(
            "Создан: {} (Unix UTC)",
            self.profile.created_at_unix_s
        ));
        ui.separator();
        ui.heading("Фактический прогресс");
        ui.label(format!(
            "Уроков завершено: {} из {} ({}%)",
            academy.completed_lessons, academy.total_lessons, academy.percent
        ));
        ui.label(format!("Сохранённых файлов алгоритмов: {saved_files}"));
        ui.add_space(8.0);
        ui.label(
            RichText::new("Серверная история матчей, рейтинг и достижения пока не сохраняются.")
                .weak(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_identity_persists_and_corrupt_file_is_backed_up() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profile.json");
        let (mut original, _) = LocalProfile::load_or_create(&path).unwrap();
        original.display_name = "Студент".into();
        original.save_atomic(&path).unwrap();
        let (restored, warning) = LocalProfile::load_or_create(&path).unwrap();
        assert_eq!(restored.id, original.id);
        assert_eq!(restored.display_name, "Студент");
        assert!(warning.is_none());
        fs::write(&path, "broken-json").unwrap();
        let (recovered, warning) = LocalProfile::load_or_create(&path).unwrap();
        assert_ne!(recovered.id, original.id);
        assert!(warning.is_some());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
    }
}

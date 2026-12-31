//! Fork preferences live outside the stock settings file. The original keys
//! are accepted for migration and as a fallback if the sidecar is unwritable.
use super::{read_kv, write_kv};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForkSettings {
    pub taskbar_quick_action: String,
    pub taskbar_badge_actions: Vec<String>,
    pub taskbar_music_capsule: bool,
    pub taskbar_controls_only: bool,
    pub fullscreen_fallback: bool,
}

impl ForkSettings {
    pub fn detached_controls(&self) -> bool {
        cfg!(feature = "sdk-js")
            && (self.taskbar_music_capsule
                || !self.taskbar_quick_action.is_empty()
                || !self.taskbar_badge_actions.is_empty())
    }

    // Stock builds rewrite settings.txt and discard keys they do not know.
    pub(super) fn apply(&mut self, key: &str, value: String) -> bool {
        match key {
            "taskbar_badge_actions" => {
                self.taskbar_badge_actions = value
                    .split(',')
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "taskbar_quick_action" => self.taskbar_quick_action = value,
            "taskbar_music_capsule" => self.taskbar_music_capsule = value == "1",
            "taskbar_controls_only" => self.taskbar_controls_only = value == "1",
            "fullscreen_fallback" => self.fullscreen_fallback = value == "1",
            _ => return false,
        }
        true
    }

    fn pairs(&self) -> Vec<(String, String)> {
        vec![
            ("taskbar_badge_actions".into(), self.taskbar_badge_actions.join(",")),
            ("taskbar_quick_action".into(), self.taskbar_quick_action.clone()),
            (
                "taskbar_music_capsule".into(),
                u8::from(self.taskbar_music_capsule).to_string(),
            ),
            (
                "taskbar_controls_only".into(),
                u8::from(self.taskbar_controls_only).to_string(),
            ),
            (
                "fullscreen_fallback".into(),
                u8::from(self.fullscreen_fallback).to_string(),
            ),
        ]
    }

    pub(super) fn load_sidecar(&mut self, dir: &Path, legacy_fork: bool) {
        let path = dir.join("fork-settings.txt");
        if legacy_fork && !path.exists() {
            // Migrate on the first read, before a stock build can rewrite the shared file.
            let _ = write_kv(&path, &self.pairs());
        } else {
            for (key, value) in read_kv(&path) {
                self.apply(&key, value);
            }
        }
    }

    pub(super) fn save_sidecar(&self, dir: &Path, shared: &mut Vec<(String, String)>) {
        let path = dir.join("fork-settings.txt");
        if path.exists()
            || !self.taskbar_quick_action.is_empty()
            || !self.taskbar_badge_actions.is_empty()
            || self.taskbar_music_capsule
            || self.taskbar_controls_only
            || self.fullscreen_fallback
        {
            let fork = self.pairs();
            // Keep legacy values recoverable if the separate file cannot be created.
            if read_kv(&path) != fork && write_kv(&path, &fork).is_err() {
                shared.extend(fork);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Language, Settings};
    use std::fs;

    #[test]
    fn stock_and_fullscreen_only_settings_keep_stock_scanning() {
        let mut settings = Settings::default();
        assert!(!settings.fork.detached_controls());
        settings.fork.fullscreen_fallback = true;
        settings.fork.taskbar_controls_only = true;
        assert!(!settings.fork.detached_controls());
        settings.fork.taskbar_badge_actions.push("test.badge".into());
        assert_eq!(settings.fork.detached_controls(), cfg!(feature = "sdk-js"));
        settings.fork.taskbar_badge_actions.clear();
        settings.fork.taskbar_music_capsule = true;
        assert_eq!(settings.fork.detached_controls(), cfg!(feature = "sdk-js"));
        settings.fork.taskbar_music_capsule = false;
        settings.fork.taskbar_quick_action = "test".into();
        assert_eq!(settings.fork.detached_controls(), cfg!(feature = "sdk-js"));
    }

    #[test]
    fn fork_settings_survive_stock_rewrites_and_can_be_disabled() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-fork-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let shared = dir.join("settings.txt");
        let fork = dir.join("fork-settings.txt");
        fs::write(&shared, "language=en\ntaskbar_quick_action=test.power\ntaskbar_badge_actions=test.one, test.two\ntaskbar_music_capsule=1\ntaskbar_controls_only=1\nfullscreen_fallback=1\n").unwrap();
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let original = Settings::load();
        assert_eq!(original.fork.taskbar_badge_actions, ["test.one", "test.two"]);
        assert_eq!(original.fork.taskbar_quick_action, "test.power");
        assert!(
            original.fork.taskbar_music_capsule
                && original.fork.taskbar_controls_only
                && original.fork.fullscreen_fallback
        );
        assert!(fork.is_file());
        fs::write(&shared, "language=zh-CN\ntaskbar=1\n").unwrap();
        let mut settings = Settings::load();
        assert_eq!(settings.fork, original.fork);
        assert_eq!(settings.language, Language::Chinese);
        settings.fork.taskbar_badge_actions.clear();
        settings.fork.taskbar_quick_action.clear();
        settings.fork.taskbar_music_capsule = false;
        settings.fork.taskbar_controls_only = false;
        settings.fork.fullscreen_fallback = false;
        settings.save();
        assert_eq!(Settings::load().fork, Settings::default().fork);
        assert!(!fs::read_to_string(&shared).unwrap().contains("taskbar_music_capsule"));
        match previous {
            Some(path) => std::env::set_var("DAOZAI_DATA_DIR", path),
            None => std::env::remove_var("DAOZAI_DATA_DIR"),
        }
        fs::remove_file(shared).unwrap();
        fs::remove_file(fork).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

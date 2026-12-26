//! What Ourania remembers between two starts, in a file that people can edit.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

/// Every setting with the value it has until somebody changes it.
fn defaults() -> Map<String, Value> {
    let all = json!({
        "theme": "Ourania Light",
        "theme.system": false,
        "theme.light": "Ourania Light",
        "theme.dark": "Ourania Dark",
        "editor.font_family": if cfg!(windows) { "Consolas" } else if cfg!(target_os = "macos") { "Menlo" } else { "monospace" },
        "editor.font_size": 14,
        "editor.line_height": "comfortable",
        "editor.word_wrap": false,
        "editor.line_numbers": true,
        "editor.indent_guides": true,
        "editor.folding": true,
        "editor.whitespace": false,
        "editor.path": true,
        "editor.tab_size": 2,
        "editor.suggest_placeholders": true,
        "editor.problems": true,
        "files.auto_save": false,
        "files.trim_spaces": false,
        "files.final_newline": false,
        "files.reopen_folder": true,
        "files.reopen_tabs": true,
        "layout.files_width": 270,
        "layout.panel_width": 438,
        "layout.chat_height": 0.32,
        "layout.terminal_height": 0.35,
        "minecraft.folder": "",
        "model": "",
        "claude.panel": false,
        "claude.connected": false,
        "diff.split": false,
        "discord.show": false,
        "discord.file_name": false,
        "discord.folder_name": false,
        "discord.time": true,
        "discord.hide_idle": true,
        "placeholders": {},
        "symbols": {},
    });
    let Value::Object(all) = all else { unreachable!() };
    all
}

pub struct Settings {
    /// The file as it is, with entries that this version does not know.
    map: Map<String, Value>,
    /// The file is not valid JSON, so it must not be replaced.
    broken: bool,
    defaults: Map<String, Value>,
}

/// The folder for the settings and themes.
pub fn dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("OURANIA_HOME") {
        return Some(dir.into());
    }
    match std::env::var_os("APPDATA") {
        Some(dir) => Some(PathBuf::from(dir).join("Ourania")),
        None => Some(PathBuf::from(std::env::var_os("HOME")?).join(".config/ourania")),
    }
}

pub fn file() -> Option<PathBuf> {
    Some(dir()?.join("settings.json"))
}

/// The files that were open, and which of them was in front. They have a file
/// of their own, because the user may be editing the settings.
pub fn last_open() -> (usize, Vec<PathBuf>) {
    let text = dir().and_then(|d| std::fs::read_to_string(d.join("open.json")).ok()).unwrap_or_default();
    let (front, files): (usize, Vec<String>) = serde_json::from_str(&text).unwrap_or_default();
    (front, files.into_iter().map(PathBuf::from).collect())
}

pub fn set_last_open<'a>(front: usize, files: impl Iterator<Item = &'a PathBuf>) {
    let files: Vec<_> = files.map(|f| f.to_string_lossy()).collect();
    // Not worth a message, the next start only opens fewer files.
    if let (Some(dir), Ok(text)) = (dir(), serde_json::to_string(&(front, files))) {
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("open.json"), text)).ok();
    }
}

/// The folders that were open, the last one first.
pub fn recent() -> Vec<PathBuf> {
    let text = dir().and_then(|d| std::fs::read_to_string(d.join("recent.json")).ok()).unwrap_or_default();
    let all: Vec<PathBuf> = serde_json::from_str(&text).unwrap_or_default();
    all.into_iter().filter(|dir| dir.is_dir()).collect()
}

pub fn add_recent(folder: &std::path::Path) {
    let mut all = recent();
    all.retain(|dir| dir != folder);
    all.insert(0, folder.into());
    all.truncate(12);
    // Not worth a message, the list only stays as it was.
    if let (Some(dir), Ok(text)) = (dir(), serde_json::to_string(&all)) {
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("recent.json"), text)).ok();
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::read(&file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    pub fn read(text: &str) -> Self {
        let text = text.trim_start_matches('\u{feff}').trim();
        let (map, broken) = match serde_json::from_str(text) {
            Ok(Value::Object(map)) => (map, false),
            _ => (Map::new(), !text.is_empty()),
        };
        Self { map, broken, defaults: defaults() }
    }

    pub fn broken(&self) -> bool {
        self.broken
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(file) = file() else { return Ok(()) };
        if self.broken {
            return Err(std::io::Error::other("settings.json has an error. Correct it first, so that nothing in it gets lost."));
        }
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, self.text())
    }

    /// The file with every setting in it, so that a reader sees what there is.
    pub fn text(&self) -> String {
        let mut all = self.defaults.clone();
        all.extend(self.map.clone());
        format!("{:#}\n", Value::Object(all))
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.map.insert(key.into(), value.into());
    }

    pub fn reset(&mut self, key: &str) {
        self.map.remove(key);
    }

    pub fn flag(&self, key: &str) -> bool {
        self.map.get(key).and_then(Value::as_bool).or_else(|| self.defaults[key].as_bool()).unwrap_or_default()
    }

    pub fn text_of(&self, key: &str) -> &str {
        let used = |v: &'_ Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
        self.map.get(key).filter(|v| used(v)).or(self.defaults.get(key)).and_then(Value::as_str).unwrap_or_default()
    }

    /// A number, kept between two limits because the file may say anything.
    pub fn number(&self, key: &str) -> f32 {
        let (low, high) = match key {
            "editor.font_size" => (8., 32.),
            "editor.tab_size" => (1., 8.),
            "layout.files_width" => (180., 520.),
            "layout.panel_width" => (340., 860.),
            "layout.chat_height" => (0.15, 0.75),
            "layout.terminal_height" => (0.15, 0.8),
            _ => unreachable!("{key} is no number"),
        };
        let value = self.map.get(key).and_then(Value::as_f64).or_else(|| self.defaults[key].as_f64());
        (value.unwrap_or_default() as f32).clamp(low, high)
    }

    pub fn pairs(&self, key: &str) -> BTreeMap<String, String> {
        let all = self.map.get(key).and_then(Value::as_object).into_iter().flatten();
        all.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
    }

    /// Adds, changes or removes one entry of a setting that holds many.
    pub fn set_pair(&mut self, key: &str, name: &str, value: Option<&str>) {
        let all = self.map.entry(key).or_insert_with(|| json!({}));
        if !all.is_object() {
            *all = json!({});
        }
        let all = all.as_object_mut().unwrap();
        match value {
            Some(value) => drop(all.insert(name.into(), value.into())),
            None => drop(all.remove(name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_entries_survive_and_wrong_ones_are_ignored() {
        let mut s = Settings::read(r#"{"model":"x","later":[1],"editor.font_size":900,"editor.word_wrap":"yes","theme":" ","symbols":{"a":"b","c":1}}"#);
        assert_eq!((s.number("editor.font_size"), s.flag("editor.word_wrap"), s.text_of("theme"), s.text_of("model")), (32., false, "Ourania Light", "x"));
        assert_eq!(s.pairs("symbols"), BTreeMap::from([("a".into(), "b".into())]));
        s.set("editor.word_wrap", true);
        s.set_pair("placeholders", "%a_b%", Some("1"));
        let again = Settings::read(&s.text());
        assert!(again.flag("editor.word_wrap") && again.map["later"] == json!([1]) && again.map.contains_key("files.auto_save"));
        assert_eq!(again.pairs("placeholders")["%a_b%"], "1");
        s.set_pair("placeholders", "%a_b%", None);
        assert!(s.pairs("placeholders").is_empty());
    }

    #[test]
    fn a_file_with_an_error_is_never_replaced() {
        let s = Settings::read("{ \"theme\": ");
        assert!(s.broken() && s.save().is_err());
        assert!(!Settings::read("").broken());
        assert_eq!(s.number("layout.panel_width"), 438.);
    }
}

//! Shows what Claude Code does elsewhere on this computer. The user installs a
//! small plugin for that. It starts Ourania itself for a moment at every step,
//! which writes one line into a file next to the settings, and only while a
//! window of Ourania is open. Nothing leaves the computer.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{claude, files, settings};

/// The word that makes Ourania write down a step instead of opening a window.
pub const HOOK: &str = "--claude-step";
/// The word that makes Ourania take its plugin out of Claude Code.
pub const FORGET: &str = "--forget-claude";
const EDITS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// A window that did not say for so long that it is there was closed.
const GONE: Duration = Duration::from_secs(20);

fn dir() -> Option<PathBuf> {
    Some(settings::dir()?.join("live"))
}

fn beat() -> Option<PathBuf> {
    Some(dir()?.join(format!("window-{}", std::process::id())))
}

/// Says that a window is open.
pub fn here() {
    if let (Some(dir), Some(file)) = (dir(), beat()) {
        std::fs::create_dir_all(dir).and_then(|()| touch(&file)).ok();
    }
}

/// Something has to be written: Windows keeps the old time of a file that stays empty.
fn touch(file: &Path) -> std::io::Result<()> {
    std::fs::write(file, "1")
}

/// Whether a window is open. Forgets the steps when there is none.
fn watched() -> bool {
    let files = dir().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
    let mut any = false;
    for file in files.filter(|f| f.file_name().to_string_lossy().starts_with("window-")) {
        let age = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default();
        if age < GONE { any = true } else { drop(std::fs::remove_file(file.path())) }
    }
    any
}

/// Forgets the steps when the last window closes.
pub fn leave() {
    beat().map(std::fs::remove_file);
    if !watched() {
        steps().map(std::fs::remove_file);
    }
}

fn steps() -> Option<PathBuf> {
    Some(dir()?.join("steps.jsonl"))
}

/// Runs in place of a window when Claude Code reports a step. It never stops
/// Claude, whatever happens here.
pub fn hook() {
    if !watched() {
        return;
    }
    let mut text = String::new();
    if std::io::stdin().take(32 << 20).read_to_string(&mut text).is_err() {
        return;
    }
    let Some(step) = serde_json::from_str(&text).ok().and_then(|v| shorten(&v)) else { return };
    if let Some(mut file) = steps().and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()) {
        file.write_all(format!("{step}\n").as_bytes()).ok();
    }
}

/// Only what the window shows is kept of a step.
fn shorten(all: &Value) -> Option<Value> {
    let event = all["hook_event_name"].as_str()?;
    let (tool, input) = (all["tool_name"].as_str().unwrap_or_default(), &all["tool_input"]);
    let file = input["file_path"].as_str().or(input["notebook_path"].as_str());
    let mut out = json!({ "event": event, "session": all["session_id"], "cwd": all["cwd"], "tool": tool, "file": file, "id": all["tool_use_id"] });
    match (event, file) {
        ("PreToolUse", Some(path)) if EDITS.contains(&tool) => {
            // The file as it is before the change, to compare and to go back.
            match files::load(Path::new(path)) {
                Ok((text, _)) => out["before"] = text.into(),
                Err(_) if Path::new(path).exists() => return None,
                Err(_) => out["new"] = true.into(),
            }
        }
        ("PreToolUse", Some(_)) => out["line"] = input["offset"].clone(),
        ("PreToolUse", None) => out["about"] = input["description"].as_str().or(input["pattern"].as_str()).unwrap_or_default().chars().take(120).collect::<String>().into(),
        _ => {}
    }
    Some(out)
}

/// Reads the steps that were added since the last look.
pub struct Reader {
    at: u64,
}

impl Reader {
    /// Begins after the steps from before.
    pub fn new() -> Self {
        if !watched() {
            steps().map(std::fs::remove_file);
        }
        let at = steps().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
        Self { at }
    }

    pub fn read(&mut self) -> Vec<Value> {
        let Some(mut file) = steps().and_then(|p| std::fs::File::open(p).ok()) else {
            self.at = 0;
            return Vec::new();
        };
        let size = file.metadata().map_or(0, |m| m.len());
        if size < self.at {
            self.at = 0;
        }
        let mut new = Vec::new();
        if size == self.at || file.seek(SeekFrom::Start(self.at)).is_err() || file.read_to_end(&mut new).is_err() {
            return Vec::new();
        }
        // The last line may still be on its way.
        let end = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.at += end as u64;
        new[..end].split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()
    }
}

/// One run of Claude Code.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub cwd: PathBuf,
    /// What it does now, `None` while it waits for the user.
    pub doing: Option<String>,
}

/// A file that Claude opened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    /// The text before Claude's first change, `Some(None)` for a new file.
    pub before: Option<Option<String>>,
    pub reads: usize,
    /// Claude works on it at this moment.
    pub now: bool,
}

/// Where Claude is.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub path: PathBuf,
    pub line: usize,
    pub wrote: bool,
}

#[derive(Default)]
pub struct Live {
    pub sessions: BTreeMap<String, Session>,
    pub files: BTreeMap<PathBuf, Touched>,
    /// Changes that did not happen yet, by the id of the step.
    waiting: BTreeMap<String, (PathBuf, Option<String>)>,
}

impl Live {
    /// Takes over a step and says which file it is about.
    pub fn take(&mut self, step: &Value) -> Option<Spot> {
        let text = |key: &str| step[key].as_str().unwrap_or_default().to_string();
        let (event, tool, id) = (text("event"), text("tool"), text("id"));
        if event == "SessionEnd" {
            self.sessions.remove(&text("session"));
            return None;
        }
        let path: Option<PathBuf> = step["file"].as_str().map(|p| Path::new(p).components().collect());
        let edits = EDITS.contains(&tool.as_str());
        let name = path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let doing = match (event.as_str(), name) {
            ("Stop" | "SessionStart" | "Notification", _) => None,
            ("PreToolUse", Some(name)) if edits => Some(format!("Writes {name}")),
            ("PreToolUse", Some(name)) => Some(format!("Reads {name}")),
            ("PreToolUse", None) => Some(match (tool.as_str(), text("about")) {
                ("Bash" | "PowerShell", about) if about.is_empty() => "Runs a command".into(),
                ("Grep" | "Glob", about) => format!("Looks for {about}"),
                (tool, about) if about.is_empty() => format!("Uses {tool}"),
                (_, about) => about,
            }),
            _ => Some("Thinks".into()),
        };
        self.sessions.insert(text("session"), Session { cwd: text("cwd").into(), doing });
        if matches!(event.as_str(), "Stop" | "PostToolUse" | "PostToolUseFailure" | "PreToolUse") {
            self.files.values_mut().for_each(|f| f.now = false);
        }
        let path = path?;
        match event.as_str() {
            "PreToolUse" => {
                if edits {
                    self.waiting.insert(id, (path.clone(), step["before"].as_str().map(String::from)));
                }
                let file = self.files.entry(path.clone()).or_default();
                file.now = true;
                file.reads += usize::from(!edits);
                (!edits).then(|| Spot { path, line: step["line"].as_u64().unwrap_or(1).saturating_sub(1) as usize, wrote: false })
            }
            "PostToolUse" if edits => {
                let (path, before) = self.waiting.remove(&id)?;
                let file = self.files.entry(path.clone()).or_default();
                file.before.get_or_insert(before);
                file.now = true;
                Some(Spot { path, line: 0, wrote: true })
            }
            _ => {
                self.waiting.remove(&id);
                None
            }
        }
    }

    /// Files that Claude changed and the user did not look at yet.
    pub fn changed(&self) -> impl Iterator<Item = (&PathBuf, Option<&String>)> {
        self.files.iter().filter_map(|(path, file)| Some((path, file.before.as_ref()?.as_ref())))
    }

    /// The user agrees with a file as it is now.
    pub fn keep(&mut self, path: &Path) {
        if let Some(file) = self.files.get_mut(path) {
            file.before = None;
        }
    }
}

/// The hooks that report every step, for a settings file or a plugin.
pub fn hooks() -> Value {
    // A test that looks at the hooks runs from another file than the window.
    let own = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    let run = |matcher: &str| json!([{ "matcher": matcher, "hooks": [{ "type": "command", "command": own, "args": [HOOK], "timeout": 10 }] }]);
    json!({
        "PreToolUse": run("*"), "PostToolUse": run("Edit|Write|MultiEdit|NotebookEdit"), "PostToolUseFailure": run("Edit|Write|MultiEdit|NotebookEdit"),
        "UserPromptSubmit": run(""), "Stop": run(""), "SessionStart": run(""), "SessionEnd": run(""), "Notification": run("")
    })
}

/// Writes the plugin, in the form that `claude plugin marketplace add` takes.
pub fn write_plugin() -> Result<PathBuf, String> {
    let dir = settings::dir().ok_or("There is no folder for the settings.")?.join("claude-plugin");
    let about = "Shows in Ourania what Claude Code reads and changes. Nothing leaves this computer.";
    let shop = json!({ "name": "ourania", "owner": { "name": "Ourania" }, "plugins": [{ "name": "ourania", "source": "./ourania", "description": about }] });
    let plugin = json!({ "name": "ourania", "version": env!("CARGO_PKG_VERSION"), "description": about });
    for (path, value) in [
        (".claude-plugin/marketplace.json", shop),
        ("ourania/.claude-plugin/plugin.json", plugin),
        ("ourania/hooks/hooks.json", json!({ "description": about, "hooks": hooks() })),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).and_then(|()| std::fs::write(path, format!("{value:#}\n"))).map_err(|e| e.to_string())?;
    }
    Ok(dir)
}

/// Whether the plugin was written by another version, or starts a program that
/// is gone.
fn stale(plugin: &Value, hooks: &Value) -> bool {
    let program = hooks["hooks"]["Stop"][0]["hooks"][0]["command"].as_str();
    plugin["version"] != env!("CARGO_PKG_VERSION") || !program.is_some_and(|p| Path::new(p).exists())
}

/// Claude Code works with a copy of the plugin, so it has to install the plugin
/// again after Ourania moved or changed.
pub fn reconnect() {
    let Some(dir) = settings::dir().map(|d| d.join("claude-plugin/ourania")) else { return };
    let read = |path: &str| std::fs::read_to_string(dir.join(path)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    if !stale(&read(".claude-plugin/plugin.json"), &read("hooks/hooks.json")) {
        return;
    }
    claude::remove_plugin().ok();
    if write_plugin().and_then(|dir| claude::add_plugin(&dir)).is_err() {
        // The next start tries again.
        std::fs::remove_file(dir.join("hooks/hooks.json")).ok();
    }
}

/// Takes the plugin out of Claude Code before Ourania is removed, because every
/// step of Claude would look for it.
pub fn forget() {
    let mut settings = settings::Settings::load();
    if settings.flag("claude.connected") && claude::remove_plugin().is_ok() {
        settings.set("claude.connected", false);
        settings.save().ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_that_starts_a_missing_program_is_installed_again() {
        let plugin = json!({ "version": env!("CARGO_PKG_VERSION") });
        assert!(!stale(&plugin, &json!({ "hooks": hooks() })));
        assert!(stale(&json!({ "version": "0.0.1" }), &json!({ "hooks": hooks() })));
        assert!(stale(&plugin, &json!({ "hooks": { "Stop": [{ "hooks": [{ "command": "/gone/ourania" }] }] } })));
        assert!(stale(&Value::Null, &Value::Null));
    }

    #[test]
    fn a_window_that_stays_open_is_not_taken_for_a_closed_one() {
        let file = std::env::temp_dir().join(format!("ourania-beat-{}", std::process::id()));
        touch(&file).unwrap();
        let old = std::time::SystemTime::now() - GONE * 2;
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        touch(&file).unwrap();
        let age = std::fs::metadata(&file).unwrap().modified().unwrap().elapsed().unwrap_or_default();
        std::fs::remove_file(&file).ok();
        assert!(age < GONE, "looks {age:?} old");
    }

    fn step(event: &str, tool: &str, id: &str, before: Option<&str>) -> Value {
        json!({ "event": event, "session": "s", "cwd": "/r", "tool": tool, "file": "/r/a.rs", "id": id, "before": before, "line": 12 })
    }

    #[test]
    fn a_change_counts_once_it_happened_and_the_first_text_stays() {
        let (mut live, path) = (Live::default(), PathBuf::from("/r/a.rs"));
        assert_eq!(live.take(&step("PreToolUse", "Read", "0", None)), Some(Spot { path: path.clone(), line: 11, wrote: false }));
        assert_eq!(live.sessions["s"].doing.as_deref(), Some("Reads a.rs"));
        live.take(&step("PreToolUse", "Edit", "1", Some("one")));
        assert_eq!(live.changed().count(), 0);
        live.take(&step("PostToolUseFailure", "Edit", "1", None));
        assert_eq!(live.changed().count(), 0);
        for (id, before) in [("2", "one"), ("3", "two")] {
            live.take(&step("PreToolUse", "Edit", id, Some(before)));
            assert!(live.take(&step("PostToolUse", "Edit", id, None)).unwrap().wrote);
        }
        assert_eq!(live.changed().next(), Some((&path, Some(&"one".to_string()))));
        live.take(&step("Stop", "", "", None));
        assert!(live.sessions["s"].doing.is_none() && !live.files[&path].now);
        live.keep(&path);
        assert_eq!(live.changed().count(), 0);
    }

    #[test]
    fn a_step_keeps_no_command_and_no_answer() {
        let all = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "s", "tool_input": { "command": "export KEY=secret", "description": "Set up" } });
        let short = shorten(&all).unwrap();
        assert!(short["about"] == "Set up" && !short.to_string().contains("secret"));
        let new = json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": "/no/such/file", "content": "text" } });
        let short = shorten(&new).unwrap();
        assert!(short["new"] == true && !short.to_string().contains("text"));
    }
}

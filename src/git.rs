//! Asks the installed Git what changed in a folder, and makes commits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files;

/// More files than this are nothing that anybody looks through.
pub const MOST: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    New,
    Changed,
    Gone,
    Conflict,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: PathBuf,
    pub kind: Kind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The folder that the repository begins in.
    pub top: PathBuf,
    pub branch: String,
    /// The last commit, empty before the first one.
    pub commit: String,
    pub changes: Vec<Change>,
    /// How the files were at the last commit. `None` is a file that was not there.
    pub heads: HashMap<PathBuf, Option<String>>,
}

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    // A repository can name a program here, and only looking at one must not run it.
    command.args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"]).args(args).current_dir(dir);
    command.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0").stdin(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let out = command.output().map_err(|e| format!("Git did not start: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = [out.stderr, out.stdout].map(|t| String::from_utf8_lossy(&t).trim().to_string());
    Err(said.into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| "Git gave no reason.".into()))
}

/// Reads `git status --porcelain=v2 -z`.
fn read(top: &Path, text: &str) -> State {
    let mut out = State { top: top.to_path_buf(), ..State::default() };
    let mut parts = text.split('\0');
    while let Some(part) = parts.next() {
        let path = |fields: usize| part.splitn(fields, ' ').nth(fields - 1).map(|p| top.join(p));
        let (kind, path) = match part.as_bytes().first() {
            Some(b'#') => {
                if let Some(name) = part.strip_prefix("# branch.head ") {
                    out.branch = name.into();
                } else if let Some(id) = part.strip_prefix("# branch.oid ").filter(|id| *id != "(initial)") {
                    out.commit = id.into();
                }
                continue;
            }
            Some(b'1') => {
                let state = part.get(2..4).unwrap_or_default();
                let kind = if state.ends_with('D') || state == "D." { Kind::Gone } else if state.starts_with('A') { Kind::New } else { Kind::Changed };
                (kind, path(9))
            }
            Some(b'u') => (Kind::Conflict, path(11)),
            Some(b'?') => (Kind::New, path(2)),
            _ => continue,
        };
        out.changes.extend(path.map(|path| Change { path, kind }));
    }
    out.changes.sort_by(|a, b| a.path.cmp(&b.path));
    out.changes.dedup_by(|a, b| a.path == b.path);
    out
}

/// The changes below `dir`, `None` when it is in no repository. `open` are
/// files whose last version is wanted too, and `old` is the last answer.
pub fn state(dir: &Path, open: &[PathBuf], old: Option<&State>) -> Option<State> {
    let top = String::from_utf8(git(dir, &["rev-parse", "--show-toplevel"]).ok()?).ok()?;
    // Git writes the path with other slashes, the file list has those of the system.
    let top: PathBuf = Path::new(top.trim_end()).components().collect();
    let args = ["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--no-renames", "--", "."];
    let text = git(dir, &args).ok()?;
    let mut out = read(&top, &String::from_utf8_lossy(&text));
    if let Some(old) = old.filter(|old| old.commit == out.commit && old.top == out.top) {
        out.heads = old.heads.clone();
    }
    for path in out.changes.iter().take(MOST).map(|c| &c.path).chain(open) {
        if !out.heads.contains_key(path)
            && let Ok(name) = path.strip_prefix(&top)
        {
            let name = format!("HEAD:{}", name.to_string_lossy().replace('\\', "/"));
            let text = git(&top, &["cat-file", "blob", &name]).ok().and_then(|bytes| Some(files::decode(bytes).ok()?.0));
            out.heads.insert(path.clone(), text);
        }
    }
    Some(out)
}

/// Commits these files as they are on the disk and leaves all others alone.
pub fn commit(top: &Path, message: &str, paths: &[PathBuf]) -> Result<(), String> {
    let names: Vec<_> = paths.iter().map(|p| p.strip_prefix(top).unwrap_or(p).to_string_lossy().replace('\\', "/")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    // The names are names, not patterns.
    git(top, &[&["--literal-pathspecs", "add", "-A", "--"], &names[..]].concat())?;
    git(top, &[&["--literal-pathspecs", "commit", "-q", "-m", message, "--only", "--"], &names[..]].concat()).map(drop)
}

/// The branches of a repository, the one with the newest commit first.
pub fn branches(top: &Path) -> Vec<String> {
    let text = git(top, &["branch", "--format=%(refname:short)", "--sort=-committerdate"]).unwrap_or_default();
    String::from_utf8_lossy(&text).lines().filter(|l| !l.starts_with('(')).map(String::from).collect()
}

/// Changes the branch. Git refuses when that would lose something.
pub fn switch(top: &Path, name: &str) -> Result<(), String> {
    git(top, &["switch", "-q", "--no-guess", name]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_git_is_read() {
        let text = "# branch.oid abc\0# branch.head main\0# branch.upstream o/main\0\
                    1 .M N... 100644 100644 100644 a b src/my file.rs\01 A. N... 0 1 1 a b new.rs\01 .D N... 1 1 0 a b gone.rs\0\
                    u UU N... 1 1 1 1 a b c both.rs\0? notes.txt\0";
        let state = read(Path::new("/r"), text);
        assert_eq!((state.branch.as_str(), state.commit.as_str()), ("main", "abc"));
        let all: Vec<_> = state.changes.iter().map(|c| (c.path.file_name().unwrap().to_str().unwrap(), c.kind)).collect();
        assert_eq!(all, [("both.rs", Kind::Conflict), ("gone.rs", Kind::Gone), ("new.rs", Kind::New), ("notes.txt", Kind::New), ("my file.rs", Kind::Changed)]);
    }

    #[test]
    fn only_the_picked_files_are_committed() {
        let dir = std::env::temp_dir().join(format!("ourania-git-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir: PathBuf = std::fs::canonicalize(&dir).unwrap().to_string_lossy().trim_start_matches(r"\\?\").into();
        let run = |args: &[&str]| git(&dir, args).unwrap();
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false")] {
            run(&["config", key, value]);
        }
        let file = |name: &str, text: &str| {
            std::fs::write(dir.join(name), text).unwrap();
            dir.join(name)
        };
        let (a, b) = (file("a.txt", "1\n"), file("[b].txt", "1\n"));
        let first = state(&dir, &[], None).unwrap();
        assert_eq!((first.changes.len(), first.commit.as_str(), first.heads[&a].is_none()), (2, "", true));
        commit(&dir, "First", &[a.clone(), b.clone()]).unwrap();
        file("a.txt", "2\n");
        std::fs::remove_file(&b).unwrap();
        let next = state(&dir, &[], Some(&first)).unwrap();
        assert_eq!((next.changes.len(), next.heads[&a].as_deref()), (2, Some("1\n")));
        commit(&dir, "Remove one", std::slice::from_ref(&b)).unwrap();
        let last = state(&dir, &[], Some(&next)).unwrap();
        assert_eq!(last.changes, [Change { path: a.clone(), kind: Kind::Changed }]);
        assert!(commit(&dir, "", &[a]).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}

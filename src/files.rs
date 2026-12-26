//! Everything that touches the disk or the text of a file. No UI in here.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_INDEXED: usize = 20_000;
const SKIP: [&str; 3] = [".git", "node_modules", "target"];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    /// `None` for a file, otherwise whether the folder is open.
    pub folder: Option<bool>,
}

/// How the bytes on disk differ from the text the editor holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Format {
    pub bom: bool,
    pub crlf: bool,
}

#[derive(Debug, PartialEq)]
pub enum SaveError {
    /// Somebody else wrote the file since we read it.
    Changed,
    Io(String),
}

fn children(dir: &Path) -> Vec<(bool, String, PathBuf)> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.path().is_dir(), e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(dir, name, _)| !(*dir && SKIP.contains(&name.as_str())))
        .collect();
    out.sort_by_key(|(dir, name, _)| (!dir, name.to_lowercase()));
    out
}

/// The visible rows of the file list, folders first.
pub fn rows(root: &Path, open: &HashSet<PathBuf>) -> Vec<Row> {
    fn walk(dir: &Path, depth: usize, open: &HashSet<PathBuf>, out: &mut Vec<Row>) {
        for (is_dir, name, path) in children(dir) {
            let is_open = is_dir && open.contains(&path);
            out.push(Row { path: path.clone(), name, depth, folder: is_dir.then_some(is_open) });
            if is_open {
                walk(&path, depth + 1, open, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, open, &mut out);
    out
}

/// Every file under `root`, for the search field. Links are not followed.
pub fn index(root: &Path) -> Vec<PathBuf> {
    let (mut dirs, mut out) = (vec![root.to_path_buf()], Vec::new());
    while let Some(dir) = dirs.pop() {
        for (is_dir, _, path) in children(&dir) {
            if !is_dir {
                out.push(path);
            } else if !path.is_symlink() {
                dirs.push(path);
            }
            // ponytail: a flat cap, stream results if anyone opens a bigger tree
            if out.len() >= MAX_INDEXED {
                return out;
            }
        }
    }
    out
}

/// Files whose relative path contains the query. Name matches come first.
pub fn find<'a>(root: &Path, files: &'a [PathBuf], query: &str, limit: usize) -> Vec<&'a PathBuf> {
    let query = query.trim().to_lowercase().replace('\\', "/");
    let mut hits: Vec<_> = files
        .iter()
        .filter_map(|path| {
            let rel = relative(root, path).to_lowercase();
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            let rank = match (name.starts_with(&query), name.contains(&query), rel.contains(&query)) {
                (true, ..) => 0,
                (_, true, _) => 1,
                (.., true) => 2,
                _ => return None,
            };
            Some((rank, rel.len(), path))
        })
        .collect();
    hits.sort();
    hits.into_iter().take(limit).map(|(.., path)| path).collect()
}

pub fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// The name of the language that a file is written in.
pub fn language(path: &Path) -> &'static str {
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match end.as_str() {
        "yml" | "yaml" => "yaml",
        "json" | "jsonc" | "json5" | "mcmeta" | "webmanifest" => "json",
        "toml" => "toml",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "py" | "pyw" | "pyi" => "python",
        "java" => "java",
        "rs" => "rust",
        "html" | "htm" | "xhtml" | "vue" | "svelte" => "html",
        "css" | "scss" => "css",
        "md" | "markdown" | "mdx" => "markdown",
        "sh" | "bash" | "zsh" => "bash",
        "lua" | "luau" => "lua",
        "kt" | "kts" => "kotlin",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "php" => "php",
        "sql" => "sql",
        _ => "text",
    }
}

/// The functions, types and headings of a text, with their lines. It goes by
/// the first words of a line, which is enough to find a place.
pub fn outline(text: &str, language: &str) -> Vec<(String, usize)> {
    const BEFORE: [&str; 20] = [
        "pub", "export", "default", "async", "public", "private", "protected", "internal", "static", "final", "abstract", "override", "unsafe", "const",
        "declare", "local", "open", "data", "sealed", "extern",
    ];
    const NAMES: [&str; 17] = [
        "fn", "def", "class", "function", "function*", "interface", "struct", "enum", "trait", "impl", "impl<T>", "type", "mod", "fun", "func", "record", "namespace",
    ];
    // Words in front of brackets that call nothing new.
    const NO: [&str; 14] = ["if", "for", "while", "switch", "catch", "return", "else", "match", "new", "throw", "await", "do", "try", "synchronized"];
    let mut out = Vec::new();
    let mut code = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if language == "markdown" {
            code ^= line.starts_with("```");
            if !code && raw.starts_with('#') && line.trim_start_matches('#').starts_with(' ') {
                out.push((line.trim_start_matches('#').trim().into(), i));
            }
            continue;
        }
        if language == "css" {
            if let Some(name) = line.strip_suffix('{') {
                out.push((name.trim().into(), i));
            }
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = words.iter().position(|w| !BEFORE.contains(w) && !w.starts_with("pub(")).unwrap_or(words.len());
        let Some(first) = words.get(at) else { continue };
        let brace = line.ends_with('{') && line.contains('(') && matches!(language, "java" | "javascript" | "typescript" | "tsx" | "csharp" | "php" | "c" | "cpp" | "go");
        let assigned = line.contains("=> {") && line.contains('=') && matches!(*first, "let" | "var") || (at > 0 && words[at - 1] == "const" && line.contains("=>"));
        let word = first.split(['(', '<', '.', ')', '}']).next().unwrap_or_default();
        let method = brace && !word.is_empty() && !NO.contains(&word) && !line.contains("=>") && !line.contains(" = ");
        if NAMES.contains(first) && words.len() > at + 1 || assigned || method {
            let name = words[at..].join(" ");
            out.push((name.trim_end_matches(['{', ':', ' ']).chars().take(90).collect(), i));
        }
    }
    out
}

pub fn load(path: &Path) -> Result<(String, Format), String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err("This file is larger than 5 MB.".into());
    }
    decode(fs::read(path).map_err(|e| e.to_string())?)
}

pub fn decode(bytes: Vec<u8>) -> Result<(String, Format), String> {
    let not_text = || "This file is not UTF-8 text.".to_string();
    let text = String::from_utf8(bytes).map_err(|_| not_text())?;
    if text.contains('\0') {
        return Err(not_text());
    }
    let (bom, text) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (true, rest.to_string()),
        None => (false, text),
    };
    // Only a file that uses CRLF on every line is converted. A mixed file is
    // edited as it is, so that saving never rewrites lines nobody touched.
    let pairs = text.matches("\r\n").count();
    let crlf = pairs > 0 && pairs == text.matches('\n').count() && pairs == text.matches('\r').count();
    Ok((if crlf { text.replace("\r\n", "\n") } else { text }, Format { bom, crlf }))
}

fn encode(text: &str, format: Format) -> Vec<u8> {
    let mut out = if format.bom { "\u{feff}".to_string() } else { String::new() };
    if format.crlf {
        out.push_str(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    } else {
        out.push_str(text);
    }
    out.into_bytes()
}

/// Writes next to the file first and then swaps it in, so a full disk or a
/// crash leaves the old file whole.
pub fn save(path: &Path, text: &str, last: &str, format: Format, force: bool) -> Result<(), SaveError> {
    let io = |e: io::Error| SaveError::Io(e.to_string());
    if !force && fs::read(path).ok() != Some(encode(last, format)) {
        return Err(SaveError::Changed);
    }
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".ourania-tmp");
    let temp = target.with_file_name(name);
    let write = || -> io::Result<()> {
        if let Ok(meta) = fs::metadata(&target)
            && meta.permissions().readonly()
        {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "The file is read-only."));
        }
        let mut file = fs::File::create(&temp)?;
        file.write_all(&encode(text, format))?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&temp);
        io(e)
    })
}

/// The path for a new name in `dir`, unless the name cannot be used.
fn place(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a name.".into());
    }
    if name.contains(|c: char| r#"\/:*?"<>|"#.contains(c) || c.is_control()) || name.ends_with('.') {
        return Err("This name cannot be used.".into());
    }
    Ok(dir.join(name))
}

const TAKEN: &str = "This name is taken.";

/// Makes a file or a folder and never touches one that is there already.
pub fn create(dir: &Path, name: &str, folder: bool, text: &str) -> Result<PathBuf, String> {
    let path = place(dir, name)?;
    let made = if folder {
        fs::create_dir(&path)
    } else {
        fs::File::create_new(&path).and_then(|mut file| file.write_all(text.as_bytes()))
    };
    match made {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(TAKEN.into()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn rename(path: &Path, name: &str) -> Result<PathBuf, String> {
    let to = place(path.parent().unwrap_or(path), name)?;
    // Only the case may differ, then the old file itself is what is found.
    let same = to.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if to.symlink_metadata().is_ok() && !same {
        return Err(TAKEN.into());
    }
    fs::rename(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Copies a file next to itself, `kits.yml` becomes `kits copy.yml`.
pub fn duplicate(path: &Path) -> Result<PathBuf, String> {
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, end) = (part(path.file_stem()), path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    let names = (1..).map(|n| if n == 1 { format!("{stem} copy{end}") } else { format!("{stem} copy {n}{end}") });
    let to = names.map(|n| path.with_file_name(n)).find(|p| p.symlink_metadata().is_err()).unwrap();
    fs::copy(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Moves a file or a folder to the recycle bin of the system.
pub fn recycle(path: &Path) -> Result<(), String> {
    use std::process::Command;
    let mut command = if cfg!(windows) {
        let kind = if path.is_dir() { "Directory" } else { "File" };
        let script = format!(
            "$ErrorActionPreference='Stop'; Add-Type -AssemblyName Microsoft.VisualBasic; \
             [Microsoft.VisualBasic.FileIO.FileSystem]::Delete{kind}($env:OURANIA_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')"
        );
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]).env("OURANIA_PATH", path);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("osascript");
        c.args(["-e", "on run a", "-e", "tell app \"Finder\" to delete (POSIX file (item 1 of a))", "-e", "end run"]).arg(path);
        c
    } else {
        let mut c = Command::new("gio");
        c.args(["trash", "--"]).arg(path);
        c
    };
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let out = command.output().map_err(|e| e.to_string())?;
    if path.symlink_metadata().is_ok() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(why.lines().next().filter(|l| !l.is_empty()).unwrap_or("It is still there.").into());
    }
    Ok(())
}

/// One place in a file where the words of a search are.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Bytes in the whole text.
    pub at: Range<usize>,
    pub line: usize,
    /// The line around it, shortened, and where the words are in it.
    pub shown: String,
    pub mark: Range<usize>,
}

/// Finds words in a text, a line at a time.
pub fn grep(text: &str, query: &str, case: bool, limit: usize) -> Vec<Hit> {
    let same = |a: char, b: char| a == b || (!case && a.to_lowercase().eq(b.to_lowercase()));
    let query: Vec<char> = query.chars().collect();
    let (mut out, mut start) = (Vec::new(), 0);
    if query.is_empty() {
        return out;
    }
    for (number, row) in text.split('\n').enumerate() {
        let mut free = 0;
        for (from, _) in row.char_indices() {
            let mut rest = row[from..].chars();
            if from < free || !query.iter().all(|q| rest.next().is_some_and(|c| same(c, *q))) {
                continue;
            }
            if out.len() == limit {
                return out;
            }
            let to = row.len() - rest.as_str().len();
            free = to;
            // A long line begins a little before the words.
            let first = row.len() - row.trim_start().len();
            let near = row[..from].char_indices().rev().nth(23).map_or(0, |(i, _)| i);
            let cut = if near > first { near } else { first.min(from) };
            let dots = if cut > first { "…" } else { "" };
            let end = row[to..].char_indices().nth(120).map_or(row.len(), |(i, _)| to + i);
            let mark = from - cut + dots.len()..to - cut + dots.len();
            out.push(Hit { at: start + from..start + to, line: number, shown: format!("{dots}{}", &row[cut..end]), mark });
        }
        start += row.len() + 1;
    }
    out
}

/// Tidies a text up before it is saved.
pub fn clean(text: &str, trim: bool, end: bool) -> String {
    let mut out = if trim {
        text.split('\n').map(|line| line.trim_end_matches([' ', '\t'])).collect::<Vec<_>>().join("\n")
    } else {
        text.to_string()
    };
    if end && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn key(line: &str) -> Option<&str> {
    let end = match line.as_bytes().first()? {
        q @ (b'"' | b'\'') => line[1..].find(*q as char)? + 2,
        _ => line.find(": ").or_else(|| line.trim_end().strip_suffix(':').map(str::len))?,
    };
    line[end..].starts_with(':').then(|| line[..end].trim_matches(['"', '\'']))
}

/// The keys that lead to a line of YAML, outermost first.
// ponytail: reads indentation only, so text inside a block scalar that looks
// like `key: value` counts as a key. Use the syntax tree if that ever matters.
pub fn yaml_path(text: &str, row: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().take(row + 1).collect();
    let (mut limit, mut out) = (usize::MAX, Vec::new());
    for line in lines.iter().rev() {
        let mut body = line.trim_start();
        if body.is_empty() || body.starts_with('#') {
            // A comment or an empty line belongs to whatever encloses it.
            if limit == usize::MAX {
                limit = line.len() - body.len();
            }
            continue;
        }
        let mut indent = line.len() - body.len();
        let dash = indent;
        let mut item = false;
        while let Some(rest) = body.strip_prefix("- ").or_else(|| (body == "-").then_some("")) {
            item = true;
            indent += body.len() - rest.trim_start().len();
            body = rest.trim_start();
        }
        if indent < limit {
            if let Some(key) = key(body) {
                out.push(key.to_string());
                limit = indent;
            } else if limit == usize::MAX {
                limit = indent;
            }
        }
        // A list may sit at the same indent as the key that owns it.
        if item && dash < limit {
            limit = dash + 1;
        }
        if limit == 0 {
            break;
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_code_are_found() {
        let names = |text: &str, language: &str| outline(text, language).into_iter().map(|(n, l)| format!("{l} {n}")).collect::<Vec<_>>();
        assert_eq!(names("pub(crate) fn a(x: u8) {\n    if (x) {\n}\npub struct B;", "rust"), ["0 fn a(x: u8)", "3 struct B;"]);
        assert_eq!(names("export class C {\n  async add(x) {\n    if (x) {\n    items.map((y) => {\n", "javascript"), ["0 class C", "1 add(x)"]);
        assert_eq!(names("export const go = async () => {\nconst a = 1;", "typescript"), ["0 go = async () =>"]);
        assert_eq!(names("public void run() {\n for (int i;;) {", "java"), ["0 void run()"]);
        assert_eq!(names("# A\n```\n# no\n```\n## B", "markdown"), ["0 A", "4 B"]);
        assert_eq!(names("def a(b):\n    return 1", "python"), ["0 def a(b)"]);
    }

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("ourania-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn put(&self, rel: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn folders_come_first_and_only_open_ones_expand() {
        let d = Dir::new("rows");
        d.put("b.yml", b"");
        d.put("Menus/kits.yml", b"");
        d.put("other/x.yml", b"");
        d.put(".git/config", b"");
        let open = HashSet::from([d.0.join("Menus")]);
        let got: Vec<_> = rows(&d.0, &open).into_iter().map(|r| (r.name, r.depth, r.folder)).collect();
        assert_eq!(
            got,
            [
                ("Menus".into(), 0, Some(true)),
                ("kits.yml".into(), 1, None),
                ("other".into(), 0, Some(false)),
                ("b.yml".into(), 0, None)
            ]
        );
    }

    #[test]
    fn search_puts_name_matches_before_folder_matches() {
        let d = Dir::new("find");
        for f in ["kits/a.yml", "menus/kits.yml", "menus/old-kits.yml", "shop.yml"] {
            d.put(f, b"");
        }
        let files = index(&d.0);
        let got: Vec<_> = find(&d.0, &files, "KITS", 10).iter().map(|p| relative(&d.0, p)).collect();
        assert_eq!(got, ["menus/kits.yml", "menus/old-kits.yml", "kits/a.yml"]);
        assert_eq!(find(&d.0, &files, "kits", 1).len(), 1);
    }

    #[test]
    fn saving_an_untouched_file_keeps_every_byte() {
        let d = Dir::new("bytes");
        for bytes in [&b"a: 1\r\nb: 2\r\n"[..], b"a: 1\nb: 2", b"a: 1\r\nb: 2\n", b"\xef\xbb\xbfa: 1\r\n", b""] {
            let path = d.put("f.yml", bytes);
            let (text, format) = load(&path).unwrap();
            save(&path, &text, &text, format, false).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn an_edit_keeps_the_line_endings_and_comments() {
        let d = Dir::new("edit");
        let path = d.put("f.yml", b"# note\r\na: 1\r\n");
        let (text, format) = load(&path).unwrap();
        save(&path, &text.replace("a: 1", "a: 1\nb: 2"), &text, format, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"# note\r\na: 1\r\nb: 2\r\n");
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1, "no temp file stays behind");
    }

    #[test]
    fn a_change_made_elsewhere_is_not_overwritten_unasked() {
        let d = Dir::new("changed");
        let path = d.put("f.yml", b"a: 1\n");
        let (text, format) = load(&path).unwrap();
        fs::write(&path, "a: 9\n").unwrap();
        assert_eq!(save(&path, "a: 2\n", &text, format, false), Err(SaveError::Changed));
        assert_eq!(fs::read(&path).unwrap(), b"a: 9\n");
        save(&path, "a: 2\n", &text, format, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a: 2\n");
    }

    #[test]
    fn new_names_never_replace_a_file() {
        let d = Dir::new("names");
        let a = create(&d.0, " a.yml ", false, "x: 1\n").unwrap();
        assert_eq!((fs::read(&a).unwrap(), a.clone()), (b"x: 1\n".to_vec(), d.0.join("a.yml")));
        assert_eq!(create(&d.0, "a.yml", false, ""), Err(TAKEN.into()));
        for bad in ["", "..", "a/b", "a\\b", "a:b", "x."] {
            assert!(create(&d.0, bad, false, "").is_err() && rename(&a, bad).is_err(), "{bad}");
        }
        create(&d.0, "menus", true, "").unwrap();
        assert_eq!(rename(&a, "menus"), Err(TAKEN.into()));
        let a = rename(&a, "A.yml").unwrap();
        let b = rename(&a, "b.yml").unwrap();
        assert!(!a.exists() && b.exists());
        let names = [duplicate(&b).unwrap(), duplicate(&b).unwrap()].map(|p| relative(&d.0, &p));
        assert_eq!(names, ["b copy.yml", "b copy 2.yml"]);
        assert_eq!(fs::read(&b).unwrap(), b"x: 1\n");
    }

    /// Puts a file into the real recycle bin, so it only runs when asked for.
    #[test]
    #[ignore]
    fn the_recycle_bin_takes_files_and_folders() {
        let d = Dir::new("bin");
        let file = d.put("it's ç.yml", b"x");
        d.put("dir/a.yml", b"x");
        for path in [file, d.0.join("dir")] {
            assert_eq!(recycle(&path), Ok(()));
            assert!(!path.exists());
        }
    }

    #[test]
    fn words_are_found_with_the_line_around_them() {
        let text = "ada: 1\n  İcon: GRASS_BLOCK grass_block\n";
        let hits = grep(text, "grass", false, 9);
        assert_eq!(hits.len(), 2);
        assert_eq!((&text[hits[1].at.clone()], hits[1].line), ("grass", 1));
        assert!(hits.iter().all(|h| h.shown[h.mark.clone()].eq_ignore_ascii_case("grass") && h.shown.starts_with('İ')));
        assert_eq!((grep(text, "grass", true, 9).len(), grep(text, "grass", false, 1).len(), grep(text, "", false, 9).len()), (1, 1, 0));
        let long = format!("{}needle{}", "ş".repeat(300), "x".repeat(300));
        let hit = &grep(&long, "needle", true, 9)[0];
        assert!(hit.shown.starts_with('…') && hit.shown.chars().count() < 160 && &hit.shown[hit.mark.clone()] == "needle");
        assert_eq!(grep("aaaa", "aa", true, 9).len(), 2);
    }

    #[test]
    fn a_text_is_only_tidied_as_far_as_wanted() {
        assert_eq!(clean("a: 1  \n\t\nb: 2", true, true), "a: 1\n\nb: 2\n");
        assert_eq!(clean("a: 1  \nb", false, true), "a: 1  \nb\n");
        assert_eq!((clean("a ", false, false), clean("", true, true)), ("a ".into(), String::new()));
    }

    #[test]
    fn binary_files_are_refused() {
        assert!(decode(vec![0xff, 0xfe, 0x00]).is_err());
        assert!(decode(b"a\0b".to_vec()).is_err());
    }

    #[test]
    fn yaml_path_follows_indentation_and_lists() {
        let text = "size: 27\n# top\nitems:\n  starter:\n    slot: 11\n    lore:\n    - '&7Cooldown: 3'\n  # inside\n\n  'my key':\n    x: http://a.b\njobs:\n- name: build\n  run: go\n";
        let at = |row| yaml_path(text, row).join(">");
        assert_eq!(at(0), "size");
        assert_eq!(at(1), "");
        assert_eq!(at(4), "items>starter>slot");
        assert_eq!(at(6), "items>starter>lore");
        assert_eq!(at(7), "items");
        assert_eq!(at(10), "items>my key>x");
        assert_eq!(at(12), "jobs>name");
        assert_eq!(at(13), "jobs>run");
    }
}

mod changes;
mod complete;
mod find;
mod form;
mod options;
mod palette;
mod panel;
mod presence;
mod review;
mod term;
mod tip;
mod tree;
mod watching;
mod welcome;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::input::{Editor, EditorState, GutterStyle, Input, InputEvent, InputState, TabSize};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::text::TextView;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Theme, ThemeConfig};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::files::{self, Format, Row, SaveError};
use crate::menu::{Menu, Problem};
use crate::settings::{self, Settings};
use crate::themes::{self, ui};
use changes::{Part, Repo};
use complete::Completer;
use find::Find;
use options::Options;
use palette::Palette;
use panel::{Panel, Talk};
use presence::Presence;
use review::{Marks, Review, Whose};
use tree::{Make, Naming};
use watching::Watch;

const TOP: f32 = 54.;
const STATUS: f32 = 42.;

actions!(ourania, [OpenFolder, Save, CloseTab, FindFile, NextTab, TogglePanel, NewFile, ReopenTab, OpenSettings, Bigger, Smaller, NormalSize,
    FindCommand, FindText, GoToPlace, NextProblem, Rename, ShowChanges, SplitView, AskClaude, ShowTerminal, GoToLine]);

pub struct Assets;

macro_rules! icons {
    ($path:expr, $($name:literal),*) => {
        match $path {
            $(concat!("ourania/", $name, ".svg") =>
                Some(&include_bytes!(concat!("../assets/icons/", $name, ".svg"))[..]),)*
            _ => None,
        }
    };
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let own = icons!(
            path, "folder", "folder-open", "file", "search", "chevron-down", "chevron-right", "close", "win-min",
            "win-max", "win-close", "panel", "bed", "flag", "shield", "head", "box", "trash", "claude", "send", "stop",
            "settings", "file-add", "folder-add", "menu-add", "minus", "plus", "percent",
            "git", "undo", "check", "eye", "split", "terminal", "history", "refresh", "bar", "gone", "chevron-up"
        );
        match own {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => match path.strip_prefix("symbol/").and_then(crate::signs::svg) {
                Some(svg) => Ok(Some(Cow::Owned(svg.into_bytes()))),
                None => gpui_kit::assets::Assets.load(path),
            },
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

pub fn init(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(&include_bytes!("../assets/fonts/Inter-Regular.ttf")[..]),
            Cow::Borrowed(&include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..]),
        ])
        .expect("the bundled fonts load");
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenFolder, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-p", FindFile, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-b", TogglePanel, None),
        KeyBinding::new("ctrl-n", NewFile, None),
        KeyBinding::new("ctrl-shift-t", ReopenTab, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-=", Bigger, None),
        KeyBinding::new("ctrl-+", Bigger, None),
        KeyBinding::new("ctrl--", Smaller, None),
        KeyBinding::new("ctrl-0", NormalSize, None),
        KeyBinding::new("ctrl-shift-p", FindCommand, None),
        KeyBinding::new("ctrl-shift-f", FindText, None),
        KeyBinding::new("ctrl-shift-o", GoToPlace, None),
        KeyBinding::new("f8", NextProblem, None),
        KeyBinding::new("f2", Rename, None),
        KeyBinding::new("ctrl-shift-d", ShowChanges, None),
        KeyBinding::new("ctrl-\\", SplitView, None),
        KeyBinding::new("ctrl-shift-a", AskClaude, None),
        KeyBinding::new("ctrl-j", ShowTerminal, None),
        KeyBinding::new("ctrl-g", GoToLine, None),
        KeyBinding::new("ctrl-`", ShowTerminal, None),
    ]);
    // These mean something to the programs in a terminal.
    let theirs = ["tab", "shift-tab", "escape", "ctrl-w", "ctrl-p", "ctrl-n", "ctrl-o", "ctrl-s", "ctrl-b", "ctrl-\\", "f2", "f8"];
    cx.bind_keys(theirs.map(|keys| KeyBinding::new(keys, NoAction {}, Some("Terminal"))));
}

struct Tab {
    path: PathBuf,
    name: SharedString,
    editor: Entity<EditorState>,
    /// The text as it was last read from or written to the disk.
    saved: String,
    format: Format,
    dirty: bool,
    crumbs: Vec<SharedString>,
    cursor: (u32, u32),
    /// Set when the file is a DeluxeMenus menu.
    menu: Option<Menu>,
    /// The text no longer parses, `menu` is from before that.
    broken: bool,
    problems: Vec<Problem>,
    /// When it was opened, in seconds since 1970.
    since: u64,
    /// The symbols of its custom items and glyphs.
    signs: Rc<HashMap<String, &'static str>>,
    talk: Talk,
    marks: Rc<Marks>,
    /// The view of the changes, shown in place of the text.
    review: Option<Review>,
    /// A Markdown file is shown as it will look.
    preview: bool,
    _watch: [Subscription; 2],
}

pub struct Ourania {
    root: Option<PathBuf>,
    open: HashSet<PathBuf>,
    rows: Vec<Row>,
    files: Vec<PathBuf>,
    hits: Vec<PathBuf>,
    search: Entity<InputState>,
    tabs: Vec<Tab>,
    active: usize,
    split: Option<Split>,
    part: Part,
    repo: Repo,
    watch: Watch,
    terminals: term::Terminals,
    /// What was said about the whole folder.
    talk: Talk,
    focus: FocusHandle,
    panel: Panel,
    settings: Settings,
    themes: Vec<themes::Theme>,
    completer: Completer,
    options: Options,
    palette: Option<Palette>,
    find: Find,
    presence: Presence,
    naming: Option<Naming>,
    /// Files whose tabs were closed, the last one at the end.
    closed: Vec<PathBuf>,
    /// The widths in use, which a small window may limit.
    side: f32,
    wide: f32,
    _watch: [Subscription; 3],
}

/// Two files next to each other. One side is empty until a file is picked.
struct Split {
    editors: [Option<Entity<EditorState>>; 2],
    /// The side that is in use.
    at: usize,
}

/// An edge between two parts of the window that the mouse can move.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Files,
    Panel,
    Chat,
    Terminal,
}

impl Edge {
    fn key(self) -> &'static str {
        match self {
            Edge::Files => "layout.files_width",
            Edge::Panel => "layout.panel_width",
            Edge::Chat => "layout.chat_height",
            Edge::Terminal => "layout.terminal_height",
        }
    }
}

struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(SharedString::from(format!("ourania/{name}.svg"))).size(px(size)).flex_none().text_color(rgb(color))
}

fn symbol(name: &str, size: f32, color: u32) -> Svg {
    svg().path(SharedString::from(format!("symbol/{name}"))).size(px(size)).flex_none().text_color(rgb(color))
}

/// The mark: a ring of eight slots, the corner one picked.
fn mark(size: f32) -> impl IntoElement {
    mark_in(size, ui().accent, ui().ink)
}

fn mark_in(size: f32, color: u32, picked: u32) -> impl IntoElement {
    let cell = size * 0.28;
    div().relative().size(px(size)).flex_none().children((0..9).filter(|i| *i != 4).map(move |i| {
        div()
            .absolute()
            .left(px((i % 3) as f32 * size * 0.36))
            .top(px((i / 3) as f32 * size * 0.36))
            .size(px(cell))
            .rounded(px(cell * 0.29))
            .bg(rgb(if i == 2 { picked } else { color }))
    }))
}

impl Ourania {
    pub fn new(start: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a file").clean_on_escape());
        let _search = cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                this.search(cx);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                if let Some(path) = this.hits.first().cloned() {
                    this.open_file(path, window, cx);
                }
            }
            _ => {}
        });
        // Files may have changed while another program was in front.
        let front = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh(window, cx);
            }
        });
        let look = cx.observe_window_appearance(window, |this, window, cx| {
            if this.settings.flag("theme.system") {
                this.apply_settings(window, cx);
            }
        });
        let mut this = Self {
            root: None,
            open: HashSet::new(),
            rows: Vec::new(),
            files: Vec::new(),
            hits: Vec::new(),
            search,
            tabs: Vec::new(),
            active: 0,
            split: None,
            part: Part::Files,
            repo: Repo::new(window, cx),
            watch: Watch::new(window, cx),
            terminals: term::Terminals::default(),
            talk: Talk::default(),
            focus: cx.focus_handle(),
            panel: Panel::new(window, cx),
            settings: Settings::load(),
            themes: Vec::new(),
            completer: Completer::default(),
            options: Options::new(window, cx),
            palette: None,
            find: Find::new(window, cx),
            presence: Presence::new(cx),
            naming: None,
            closed: Vec::new(),
            side: 0.,
            wide: 0.,
            _watch: [_search, front, look],
        };
        this.apply_settings(window, cx);
        if this.settings.flag("claude.connected") {
            // This program may be in another place than the last time.
            crate::live::write_plugin().ok();
        }
        this.focus.focus(window, cx);
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| this.may_quit(window, cx)).unwrap_or(true)
        });
        let (mut start, mut front) = (start, None);
        if start.is_empty() && this.settings.flag("files.reopen_folder") {
            start.extend(Some(PathBuf::from(this.settings.text_of("files.last_folder"))).filter(|dir| dir.is_dir()));
            if this.settings.flag("files.reopen_tabs") {
                let (at, files) = settings::last_open();
                front = files.get(at).cloned();
                start.extend(files);
            }
        }
        for path in start {
            if path.is_dir() {
                this.set_root(path, cx);
            } else if path.is_file() {
                if let (None, Some(dir)) = (&this.root, path.parent()) {
                    this.set_root(dir.to_path_buf(), cx);
                }
                this.open_file(path, window, cx);
            }
        }
        if let Some(i) = this.tabs.iter().position(|t| Some(&t.path) == front.as_ref()) {
            this.select(i, window, cx);
        }
        this
    }

    fn set_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.open.clear();
        self.files.clear();
        self.hits.clear();
        self.naming = None;
        self.settings.set("files.last_folder", root.to_string_lossy());
        // Not worth a message, the next start then asks for a folder again.
        self.settings.save().ok();
        settings::add_recent(&root);
        self.root = Some(root);
        self.repo.state = None;
        self.talk = Talk::default();
        self.reread(cx);
        self.look_at_git(cx);
    }

    /// Puts the settings to use everywhere.
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.themes = themes::all(settings::dir().map(|d| d.join("themes")).as_deref());
        let dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let name = self.settings.text_of(match (self.settings.flag("theme.system"), dark) {
            (false, _) => "theme",
            (_, false) => "theme.light",
            (_, true) => "theme.dark",
        });
        let theme = self.themes.iter().find(|t| t.name == name).unwrap_or(&self.themes[0]);
        themes::set(theme.colors);
        let config = themes::config(theme, self.settings.number("editor.font_size"));
        let config: ThemeConfig = serde_json::from_value(config).expect("the theme has the right form");
        let mono = SharedString::from(self.settings.text_of("editor.font_family").to_string());
        Theme::update(cx, |t| {
            t.apply_config(&Rc::new(config));
            t.font_family = "Inter".into();
            t.mono_font_family = mono;
        });
        self.completer.own.replace(self.settings.pairs("placeholders"));
        self.completer.off.set(!self.settings.flag("editor.suggest_placeholders"));
        for tab in &mut self.tabs {
            if let Some(menu) = &tab.menu {
                tab.signs = Rc::new(crate::signs::assign(menu, &self.settings.pairs("symbols")));
            }
        }
        for tab in &self.tabs {
            self.settings_for(&tab.editor, window, cx);
        }
        self.check_all(cx);
        cx.refresh_windows();
        cx.notify();
    }

    fn settings_for(&self, editor: &Entity<EditorState>, window: &mut Window, cx: &mut Context<Self>) {
        let flag = |key| self.settings.flag(key);
        let (wrap, lines, guides) = (flag("editor.word_wrap"), flag("editor.line_numbers"), flag("editor.indent_guides"));
        let (folding, spaces) = (flag("editor.folding"), flag("editor.whitespace"));
        let tab_size = TabSize { tab_size: self.settings.number("editor.tab_size") as usize, hard_tabs: false };
        editor.update(cx, |editor, cx| {
            editor.set_soft_wrap(wrap, window, cx);
            editor.set_line_number(lines, window, cx);
            editor.set_indent_guides(guides, window, cx);
            editor.set_folding(folding, window, cx);
            editor.set_show_whitespaces(spaces, window, cx);
            editor.set_tab_size(tab_size, cx);
        });
    }

    /// Changes one setting, uses it and writes it down.
    fn change(&mut self, key: &str, value: impl Into<serde_json::Value>, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.set(key, value);
        self.apply_settings(window, cx);
        self.remember(window, cx);
    }

    fn remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.settings.save() {
            Ok(()) => self.refresh(window, cx),
            Err(why) => self.warn("Could not save the settings", &why.to_string(), window, cx),
        }
    }

    /// Shows what other programs did to the files. Tabs with changes stay as they are.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let clean: Vec<_> = self.tabs.iter().filter(|t| !t.dirty).map(|t| (t.editor.clone(), t.path.clone())).collect();
        for (editor, path) in clean {
            let Ok((text, format)) = files::load(&path) else { continue };
            let Some(tab) = self.tabs.iter_mut().find(|t| t.editor == editor) else { continue };
            tab.format = format;
            if tab.saved != text {
                tab.saved = text.clone();
                self.put(&editor, &text, window, cx);
            }
        }
        if self.naming.is_none() {
            self.reread(cx);
        }
        self.look_at_git(cx);
    }

    /// Opens the settings as text, with every entry in it.
    fn settings_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = settings::file() else { return };
        if !self.settings.broken() {
            self.settings = Settings::read(&self.settings.text());
            self.remember(window, cx);
        }
        self.options.open = false;
        self.open_file(file, window, cx);
    }

    fn zoom(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.settings.number("editor.font_size") + by;
        self.change("editor.font_size", size.clamp(8., 32.), window, cx);
    }

    fn search(&mut self, cx: &App) {
        let query = self.search.read(cx).value();
        self.hits = match &self.root {
            Some(root) if !query.trim().is_empty() => {
                files::find(root, &self.files, &query, 50).into_iter().cloned().collect()
            }
            _ => Vec::new(),
        };
    }

    fn toggle(&mut self, dir: &Path, cx: &mut Context<Self>) {
        if !self.open.remove(dir) {
            self.open.insert(dir.to_path_buf());
        }
        if let Some(root) = &self.root {
            self.rows = files::rows(root, &self.open);
        }
        cx.notify();
    }

    /// Opens the folders that a file is in.
    fn unfold(&mut self, path: &Path) {
        if let Some(root) = &self.root {
            let inside = path.ancestors().skip(1).take_while(|dir| *dir != root && dir.starts_with(root));
            self.open.extend(inside.map(Path::to_path_buf));
            self.rows = files::rows(root, &self.open);
        }
    }

    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            return self.select(i, window, cx);
        }
        self.unfold(&path);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (text, format) = match files::load(&path) {
            Ok(loaded) => loaded,
            Err(why) => return self.warn(&format!("Could not open {name}"), &why, window, cx),
        };
        let language = files::language(&path);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .folding(true)
                .cursor_surrounding_lines(Some(6))
                .default_value(text.clone())
        });
        self.settings_for(&editor, window, cx);
        if language == "yaml" {
            let completer = Rc::new(self.completer.clone());
            editor.update(cx, |e, _| e.lsp_mut().completion_provider = Some(completer));
        }
        let changed = cx.subscribe_in(&editor, window, |this, editor, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                if let Some(tab) = this.tabs.iter_mut().find(|t| &t.editor == editor) {
                    tab.dirty = editor.read(cx).value() != tab.saved.as_str();
                    tab.cursor = (u32::MAX, 0);
                }
                this.read_menu(editor, cx);
                this.compare(editor, cx);
                this.track(editor, cx);
                this.fill_form(window, cx);
                this.save_later(editor, window, cx);
                cx.notify();
            }
        });
        let moved = cx.observe(&editor, |this, editor, cx| {
            this.track(&editor, cx);
            // Claude's name moves with the text.
            if this.tabs.iter().any(|t| t.editor == editor && t.marks.at.get().is_some()) {
                cx.notify();
            }
        });
        let marks = Rc::<Marks>::default();
        editor.update(cx, |editor, cx| editor.create_line_decorations_collection(marks.clone(), cx));
        self.tabs.push(Tab {
            path,
            name: name.into(),
            editor: editor.clone(),
            saved: text,
            format,
            dirty: false,
            crumbs: Vec::new(),
            cursor: (u32::MAX, 0),
            menu: None,
            broken: false,
            problems: Vec::new(),
            since: presence::now(),
            signs: Rc::default(),
            talk: Talk::default(),
            marks,
            review: None,
            preview: false,
            _watch: [changed, moved],
        });
        self.read_menu(&editor, cx);
        self.compare(&editor, cx);
        self.look_at_git(cx);
        self.track(&editor, cx);
        self.select(self.tabs.len() - 1, window, cx);
    }

    /// Follows the cursor for the path line and the status line.
    fn track(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let root = self.root.clone().unwrap_or_default();
        let Some(tab) = self.tabs.iter_mut().find(|t| &t.editor == editor) else { return };
        let state = editor.read(cx);
        let at = state.cursor_position();
        if tab.cursor == (at.line, at.character) {
            return;
        }
        if tab.cursor.0 != at.line {
            let mut crumbs = Vec::new();
            if state.language_name() == "yaml" {
                crumbs = files::yaml_path(&state.value(), at.line as usize);
            }
            if crumbs.is_empty() {
                crumbs = files::relative(&root, &tab.path).split('/').map(String::from).collect();
            }
            tab.crumbs = crumbs.into_iter().map(Into::into).collect();
        }
        tab.cursor = (at.line, at.character);
        cx.notify();
    }

    fn select(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.active != i {
            self.panel.slot = None;
            self.panel.choosing = None;
        }
        self.active = i;
        let editor = &self.tabs[i].editor;
        if let Some(split) = &mut self.split {
            match split.editors.iter().position(|e| e.as_ref() == Some(editor)) {
                Some(side) => split.at = side,
                None => split.editors[split.at] = Some(editor.clone()),
            }
        }
        if !self.hits.is_empty() {
            self.hits.clear();
            self.search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        self.tabs[i].editor.update(cx, |editor, cx| editor.focus(window, cx));
        self.keep_open();
        cx.notify();
    }

    /// Writes down which files are open, for the next start.
    fn keep_open(&self) {
        let ours = settings::file();
        let files = || self.tabs.iter().map(|t| &t.path).filter(|p| Some(*p) != ours.as_ref());
        let now = self.tabs.get(self.active).map(|t| &t.path);
        settings::set_last_open(files().position(|p| Some(p) == now).unwrap_or(0), files());
    }

    /// Puts the cursor back into the text.
    fn focus_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tabs.get(self.active) {
            Some(tab) => tab.editor.clone().update(cx, |editor, cx| editor.focus(window, cx)),
            None => self.focus.focus(window, cx),
        }
    }

    fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        tab.editor.clone().update(cx, |editor, cx| {
            let column = editor.value().lines().nth(line).map_or(0, |l| l.len() - l.trim_start().len());
            let place = gpui_kit::component::input::Position::new(line as u32, column as u32);
            editor.unfold_at(place, cx);
            editor.set_cursor_position(place, window, cx);
            editor.focus(window, cx);
        });
    }

    /// Goes to the first problem below the cursor, or to the first of all.
    fn next_problem(&mut self, _: &NextProblem, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let next = tab.problems.iter().find(|p| p.line > tab.cursor.0 as usize).or(tab.problems.first());
        if let Some(line) = next.map(|p| p.line) {
            self.go_to_line(line, window, cx);
        }
    }

    fn fold(&mut self, shut: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        tab.editor.clone().update(cx, |editor, cx| {
            if !shut {
                return editor.unfold_all(cx);
            }
            editor.fold_all(cx);
            // The whole file counts as a section too, which begins at its first name.
            let first = editor.value().lines().position(|l| !l.trim().is_empty() && !l.starts_with(['#', '-', '%']));
            if let Some(line) = first {
                editor.set_folded(line, false, cx);
            }
        });
    }

    fn flip(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.change(key, !self.settings.flag(key), window, cx);
    }

    fn find_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = false;
        self.search.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs.is_empty() {
            self.select((self.active + 1) % self.tabs.len(), window, cx);
        }
    }

    fn normal_size(&mut self, _: &NormalSize, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.reset("editor.font_size");
        self.apply_settings(window, cx);
        self.remember(window, cx);
    }

    fn save_active(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.tabs.get(self.active).map(|t| t.editor.clone()) else { return };
        self.tidy(&editor, window, cx);
        self.save_tab(&editor, false, window, cx);
    }

    /// Cleans the text up as the settings say. Saving on its own leaves this
    /// out, or it would take away the space that was typed last.
    fn tidy(&mut self, editor: &Entity<EditorState>, window: &mut Window, cx: &mut Context<Self>) {
        let (text, place) = (editor.read(cx).value(), editor.read(cx).cursor_position());
        let new = files::clean(&text, self.settings.flag("files.trim_spaces"), self.settings.flag("files.final_newline"));
        if new != *text {
            self.put(editor, &new, window, cx);
            editor.update(cx, |editor, cx| editor.set_cursor_position(place, window, cx));
        }
    }

    /// Saves after a second without another change, if the user wants that.
    fn save_later(&mut self, editor: &Entity<EditorState>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.flag("files.auto_save") {
            return;
        }
        let (editor, text) = (editor.clone(), editor.read(cx).value());
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            this.update_in(cx, |this, window, cx| {
                // Settings that are half typed must not be used.
                let ours = settings::file();
                let wanted = this.tabs.iter().any(|t| t.editor == editor && t.dirty && Some(&t.path) != ours.as_ref());
                if wanted && editor.read(cx).value() == text {
                    this.save_tab(&editor, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn warn(&self, title: &str, detail: &str, window: &mut Window, cx: &mut Context<Self>) {
        drop(window.prompt(PromptLevel::Warning, title, Some(detail), &["OK"], cx));
    }

    /// Returns whether the file is on disk now. Asks before it replaces a
    /// version that something else wrote.
    fn save_tab(&mut self, editor: &Entity<EditorState>, force: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|t| &t.editor == editor) else { return true };
        let text = editor.read(cx).value().to_string();
        match files::save(&tab.path, &text, &tab.saved, tab.format, force) {
            Ok(()) => {
                tab.saved = text;
                tab.dirty = false;
                if Some(&tab.path) == settings::file().as_ref() {
                    let new = Settings::read(&tab.saved);
                    if new.broken() {
                        self.warn("settings.json has an error", "Ourania keeps the settings from before until it is corrected.", window, cx);
                    } else {
                        self.settings = new;
                        self.apply_settings(window, cx);
                    }
                }
                self.look_at_git(cx);
                cx.notify();
                true
            }
            Err(SaveError::Io(why)) => {
                let title = format!("Could not save {}", tab.name);
                self.warn(&title, &why, window, cx);
                false
            }
            Err(SaveError::Changed) => {
                let title = format!("{} changed on disk", tab.name);
                let detail = "Another program changed or removed this file after you opened it.";
                let answer = window.prompt(PromptLevel::Warning, &title, Some(detail), &["Replace it", "Cancel"], cx);
                let editor = editor.clone();
                cx.spawn_in(window, async move |this, cx| {
                    if answer.await == Ok(0) {
                        this.update_in(cx, |this, window, cx| this.save_tab(&editor, true, window, cx)).ok();
                    }
                })
                .detach();
                false
            }
        }
    }

    fn close(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.tabs.get(i).map(|t| t.path.clone()) {
            self.close_where(|t| t.path == path, window, cx);
        }
    }

    /// Closes some tabs. Those with changes stay open until the user decides.
    fn close_where(&mut self, which: impl Fn(&Tab) -> bool, window: &mut Window, cx: &mut Context<Self>) {
        let (unsaved, clean): (Vec<_>, Vec<_>) = self.tabs.iter().filter(|t| which(t)).partition(|t| t.dirty);
        let title = match &unsaved[..] {
            [one] => format!("Save changes to {}?", one.name),
            many => format!("Save {} files before closing them?", many.len()),
        };
        let unsaved: Vec<_> = unsaved.into_iter().map(|t| t.editor.clone()).collect();
        let clean: Vec<_> = clean.into_iter().map(|t| t.editor.clone()).collect();
        clean.iter().for_each(|editor| self.remove(editor, window, cx));
        if unsaved.is_empty() {
            return;
        }
        let answer = window.prompt(PromptLevel::Warning, &title, None, &["Save", "Don't save", "Cancel"], cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| {
                for editor in unsaved {
                    if answer == Ok(1) || (answer == Ok(0) && this.save_tab(&editor, false, window, cx)) {
                        this.remove(&editor, window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn reopen(&mut self, _: &ReopenTab, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(path) = self.closed.pop() {
            if path.is_file() {
                return self.open_file(path, window, cx);
            }
        }
    }

    fn remove(&mut self, editor: &Entity<EditorState>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tabs.iter().position(|t| &t.editor == editor) else { return };
        let path = self.tabs.remove(i).path;
        // The other side then has the window for itself.
        let left = self.split.take_if(|s| s.editors.iter().flatten().any(|e| e == editor));
        let other = left.and_then(|s| s.editors.into_iter().flatten().find(|e| e != editor));
        self.closed.retain(|p| *p != path);
        self.closed.push(path);
        if let Some(at) = other.and_then(|e| self.tabs.iter().position(|t| t.editor == e)) {
            self.active = at;
        } else if i < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.keep_open();
            self.focus.focus(window, cx);
        } else {
            self.select(self.active, window, cx);
        }
        cx.notify();
    }

    fn may_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let unsaved = self.unsaved();
        if unsaved == 0 {
            return true;
        }
        let title = if unsaved == 1 { "Save 1 file before closing?".into() } else { format!("Save {unsaved} files before closing?") };
        let answer = window.prompt(PromptLevel::Warning, &title, None, &["Save", "Don't save", "Cancel"], cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| {
                let editors: Vec<_> = this.tabs.iter().filter(|t| t.dirty).map(|t| t.editor.clone()).collect();
                if answer == Ok(1) || (answer == Ok(0) && editors.iter().all(|e| this.save_tab(e, false, window, cx))) {
                    window.remove_window();
                }
            })
            .ok();
        })
        .detach();
        false
    }

    fn unsaved(&self) -> usize {
        self.tabs.iter().filter(|t| t.dirty).count()
    }

    fn pick_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.set_root(path, cx)).ok();
            }
        })
        .detach();
    }

    fn toggle_panel<E>(&mut self, _: &E, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_menu() {
            self.panel.open = !self.panel.open;
        } else {
            self.flip("claude.panel", window, cx);
        }
        cx.notify();
    }

    fn row(&self, i: usize, row: &Row, detail: Option<String>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picked = self.tabs.get(self.active).is_some_and(|t| t.path == row.path);
        let glyph = match row.folder {
            Some(true) => icon("folder-open", 17., ui().folder),
            Some(false) => icon("folder", 17., ui().folder),
            None => icon("file", 17., if picked { ui().accent } else { ui().muted }),
        };
        let (path, folder) = (row.path.clone(), row.folder.is_some());
        let (view, target) = (cx.entity(), row.path.clone());
        let open = self.tabs.iter().any(|t| t.path == row.path);
        div()
            .id(("row", i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .h(px(32.))
            .mx(px(10.))
            .pl(px(10. + row.depth as f32 * 18.))
            .pr(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(rgb(if picked { ui().accent } else { self.repo.kind(&row.path).map_or(ui().ink, changes::color) }))
            .when(picked, |d| d.bg(rgb(ui().paper)).font_weight(FontWeight::SEMIBOLD))
            .when(!picked, |d| d.hover(|s| s.bg(rgb(ui().field))))
            .child(glyph)
            .child(div().min_w_0().when(detail.is_some(), |d| d.flex_none().max_w_full()).truncate().child(row.name.clone()))
            .children(detail.map(|d| div().min_w_0().truncate().text_size(px(12.)).text_color(rgb(ui().muted)).child(d)))
            .on_click(cx.listener(move |this, _, window, cx| {
                if folder { this.toggle(&path, cx) } else { this.open_file(path.clone(), window, cx) }
            }))
            .context_menu(move |menu, window, _| tree::row_menu(menu, &view, &target, folder, open, window))
    }

    fn side(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let searching = !self.search.read(cx).value().trim().is_empty();
        let list: Vec<AnyElement> = if let (true, Some(root)) = (searching, &self.root) {
            let hits = self.hits.iter().enumerate();
            hits.map(|(i, path)| {
                let rel = files::relative(root, path);
                let (dir, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
                let row = Row { path: path.clone(), name: name.into(), depth: 0, folder: None };
                self.row(i, &row, Some(dir.into()), cx).into_any_element()
            })
            .collect()
        } else {
            self.tree(cx)
        };
        let nothing = searching && list.is_empty();
        let side = div().flex().flex_col().flex_none().relative().w(px(self.side)).pt(px(4.));
        let edge = div().absolute().top_0().bottom_0().right(px(-6.)).flex().child(self.edge(Edge::Files, cx));
        if self.find.open {
            return side.child(self.found(cx)).child(edge);
        }
        side
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(36.))
                    .mx(px(10.))
                    .mb(px(14.))
                    .pl(px(12.))
                    .pr(px(12.))
                    .rounded(px(10.))
                    .bg(rgb(ui().field))
                    .child(icon("search", 17., ui().muted))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false)))
                    .child(div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child("Ctrl P")),
            )
            .children((!searching).then(|| self.parts(cx)))
            .map(|d| match self.part {
                Part::Git if !searching => d.child(self.changes(cx)),
                Part::Claude if !searching => d.child(self.claude_side(cx)),
                _ => d.child(
                    div()
                        .id("files")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .children(list)
                        .when(nothing, |d| d.child(div().px(px(20.)).text_color(rgb(ui().muted)).child("No file has that name.")))
                        .children(self.root.clone().map(|root| {
                            let view = cx.entity();
                            let rest = div().id("rest").flex_1().min_h(px(40.));
                            rest.context_menu(move |menu, window, _| tree::root_menu(menu, &view, &root, window))
                        })),
                ),
            })
            .child(edge)
    }

    /// The names of the lists on the left, with the buttons of the file list.
    fn parts(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.repo.state.as_ref().map_or(0, |s| s.changes.len());
        let busy = self.watch.live.sessions.values().any(|s| s.doing.is_some());
        let name = |id: &'static str, label: SharedString, part: Part| {
            let on = self.part == part;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(26.))
                .px(px(8.))
                .rounded(px(7.))
                .cursor_pointer()
                .whitespace_nowrap()
                .text_color(rgb(if on { ui().ink } else { ui().muted }))
                .when(on, |d| d.bg(rgb(ui().field)).font_weight(FontWeight::SEMIBOLD))
                .hover(|s| s.bg(rgb(ui().field)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)))
        };
        let button = |id: &'static str, glyph, tip: &'static str, make: Make| {
            small_button(id, icon(glyph, 17., ui().muted), tip).on_click(cx.listener(move |this, _, window, cx| this.make(make.clone(), window, cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(28.))
            .mt(px(-8.))
            .mb(px(6.))
            .pl(px(12.))
            .pr(px(10.))
            .text_size(px(12.))
            .child(name("part-files", "Files".into(), Part::Files))
            .child(name("part-git", if count > 0 { format!("Git {count}").into() } else { "Git".into() }, Part::Git))
            .child(name("part-claude", "Claude".into(), Part::Claude).children(busy.then(|| div().size(px(6.)).rounded_full().bg(rgb(review::CLAUDE)))))
            .child(div().flex_1())
            .when(self.part == Part::Files && self.root.is_some(), |d| {
                d.child(button("new-menu", "menu-add", "New DeluxeMenus menu", Make::Menu))
                    .child(button("new-folder", "folder-add", "New folder", Make::Folder))
                    .child(button("new-file", "file-add", "New file (Ctrl N)", Make::File))
            })
    }

    fn tab(&self, i: usize, tab: &Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = i == self.active;
        let (view, path) = (cx.entity(), tab.path.clone());
        div()
            .id(("tab", i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .pl(px(18.))
            .pr(px(12.))
            .cursor_pointer()
            .text_color(rgb(if on { ui().ink } else { ui().muted }))
            .map(|d| {
                if on {
                    d.h(px(42.)).rounded_t(px(14.)).bg(rgb(ui().paper)).font_weight(FontWeight::SEMIBOLD)
                } else {
                    d.h(px(34.)).mb(px(4.)).rounded(px(9.)).hover(|s| s.bg(rgb(ui().field)))
                }
            })
            .child(tab.name.clone())
            .child(
                div()
                    .id(("close", i))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.))
                    .rounded(px(5.))
                    .hover(|s| s.bg(rgb(ui().field)))
                    .child(if tab.dirty {
                        div().size(px(8.)).rounded_full().bg(rgb(ui().accent)).into_any_element()
                    } else {
                        icon("close", 16., if on { ui().ink } else { ui().faint }).into_any_element()
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close(i, window, cx);
                    })),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.select(i, window, cx)))
            // The middle button closes, as in a browser.
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close(i, window, cx)))
            .context_menu(move |menu, window, _| tree::tab_menu(menu, &view, &path, window))
    }

    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = match &self.root {
            Some(root) => root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().into_owned(),
            None => "Ourania".into(),
        };
        let control = |id: &'static str, glyph, area| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(46.))
                .h_full()
                .window_control_area(area)
                .hover(|s| s.bg(rgb(ui().field)))
                .child(icon(glyph, 15., ui().ink))
        };
        div()
            .flex()
            .flex_none()
            .h(px(TOP))
            .child(
                div().flex().flex_none().items_center().w(px(self.side)).pl(px(10.)).child(
                    div()
                        .id("folder")
                        .flex()
                        .items_center()
                        .min_w_0()
                        .gap(px(12.))
                        .h(px(36.))
                        .px(px(10.))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(ui().field)))
                        .child(mark(24.))
                        .child(div().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(icon("chevron-down", 14., ui().muted))
                        .on_click(cx.listener(|this, _, window, cx| this.switch_folder(window, cx))),
                ),
            )
            .child(
                div()
                    .id("tabs")
                    .flex()
                    .items_end()
                    .gap(px(4.))
                    .pl(px(16.))
                    .min_w_0()
                    .overflow_x_scroll()
                    .children(self.tabs.iter().enumerate().map(|(i, tab)| self.tab(i, tab, cx).into_any_element()).collect::<Vec<_>>()),
            )
            .child(div().flex_1().min_w(px(40.)).h_full().window_control_area(WindowControlArea::Drag))
            .children((self.root.is_some() || self.in_menu()).then(|| {
                let (glyph, tip) = if self.in_menu() { ("panel", "Menu panel (Ctrl B)") } else { ("claude", "Ask Claude (Ctrl B)") };
                div().flex().flex_none().items_center().pr(px(8.)).child(
                    small_button("panel", icon(glyph, 18., if self.shows_panel() { ui().accent } else { ui().muted }), tip)
                        .size(px(34.))
                        .rounded(px(9.))
                        .on_click(cx.listener(Self::toggle_panel)),
                )
            }))
            .child(control("min", "win-min", WindowControlArea::Min))
            .child(control("max", "win-max", WindowControlArea::Max))
            .child(control("quit", "win-close", WindowControlArea::Close))
    }

    /// Shows two files next to each other, or only the one in use again.
    fn toggle_split(&mut self, _: &SplitView, _: &mut Window, cx: &mut Context<Self>) {
        self.split = match self.split.take() {
            Some(_) => None,
            None => self.tabs.get(self.active).map(|tab| Split { editors: [Some(tab.editor.clone()), None], at: 1 }),
        };
        cx.notify();
    }

    fn open_beside(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.split {
            None => self.toggle_split(&SplitView, window, cx),
            Some(split) => split.at = 1 - split.at,
        }
        self.open_file(path, window, cx);
    }

    fn sheets(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let all = div().flex().flex_1().min_h_0().gap(px(10.));
        let Some(split) = &self.split else { return all.child(self.sheet(self.tabs.get(self.active), cx)) };
        all.children([0, 1].map(|side| {
            let tab = split.editors[side].as_ref().and_then(|e| self.tabs.iter().find(|t| t.editor == *e));
            let on = split.at == side;
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .rounded(px(14.))
                .border_2()
                .border_color(rgb(if on { ui().tint } else { ui().paper }))
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                    let Some(split) = this.split.as_mut().filter(|s| s.at != side) else { return };
                    split.at = side;
                    let editor = split.editors[side].clone();
                    if let Some(i) = this.tabs.iter().position(|t| Some(&t.editor) == editor.as_ref()) {
                        this.active = i;
                        this.panel.slot = None;
                    }
                    cx.notify();
                }))
                .child(self.sheet(tab, cx))
        }))
    }

    fn sheet(&self, tab: Option<&Tab>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sheet = div().flex().flex_col().flex_1().min_w_0().bg(rgb(ui().paper)).rounded(px(14.)).overflow_hidden();
        let Some(tab) = tab else {
            // The empty side of two only waits for a file.
            return if self.split.is_some() {
                sheet.items_center().justify_center().gap(px(20.)).child(mark(56.)).child(div().text_color(rgb(ui().muted)).child("Pick a file on the left."))
            } else {
                sheet.child(self.welcome(cx))
            };
        };
        let font = self.settings.number("editor.font_size");
        let last = tab.crumbs.len().saturating_sub(1);
        let room = match self.settings.text_of("editor.line_height") {
            "compact" => 1.5,
            "wide" => 2.2,
            _ => 1.85,
        };
        let path = self.settings.flag("editor.path").then(|| {
                div().flex().flex_none().items_center().gap(px(8.)).h(px(48.)).px(px(24.)).text_size(px(13.)).font_family(SharedString::from(self.settings.text_of("editor.font_family").to_string())).children(
                    tab.crumbs.iter().enumerate().flat_map(|(i, crumb)| {
                        [
                            (i > 0).then(|| icon("chevron-right", 12., ui().faint).into_any_element()),
                            Some(div().text_color(rgb(if i == last { ui().ink } else { ui().muted })).child(crumb.clone()).into_any_element()),
                        ]
                        .into_iter()
                        .flatten()
                    }),
                )
        });
        if let Some(review) = &tab.review {
            return sheet.child(self.review_head(review, cx)).child(self.review_body(tab, review, cx));
        }
        let path = path.map(|path| {
            let any = tab.marks.any(Whose::Git) || tab.marks.any(Whose::Claude);
            let color = if tab.marks.any(Whose::Claude) { review::CLAUDE } else { ui().muted };
            let editor = tab.editor.clone();
            let button = any.then(|| {
                small_button("show-changes", icon("git", 16., color), "Show the changes (Ctrl Shift D)").on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(i) = this.tabs.iter().position(|t| t.editor == editor) {
                        this.select(i, window, cx);
                        this.toggle_review(&ShowChanges, window, cx);
                    }
                }))
            });
            let shown = (files::language(&tab.path) == "markdown").then(|| {
                let editor = tab.editor.clone();
                small_button("preview", icon("eye", 17., if tab.preview { ui().accent } else { ui().muted }), "Show how it will look").on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(tab) = this.tabs.iter_mut().find(|t| t.editor == editor) {
                            tab.preview = !tab.preview;
                            cx.notify();
                        }
                    },
                ))
            });
            div().flex().flex_none().items_center().gap(px(4.)).pr(px(12.)).child(path.flex_1().min_w_0().overflow_hidden()).children(shown).children(button)
        });
        if tab.preview {
            let text = tab.editor.read(cx).value();
            let page = TextView::markdown(("page", tab.editor.entity_id()), text).selectable(true);
            let page = div().id("page").flex_1().min_h_0().px(px(24.)).pb(px(24.)).overflow_y_scroll().child(div().max_w(px(760.)).text_size(px(15.)).child(page));
            return sheet.children(path).child(page);
        }
        let top = if path.is_some() { 0. } else { 12. };
        sheet
            .children(path)
            .children(self.flag(tab, cx))
            .child(
                div().flex_1().min_h_0().pl(px(8.)).pt(px(top)).pb(px(10.)).child(
                    Editor::new(&tab.editor)
                        .gutter_style(
                            GutterStyle::default()
                                .with_gap(px(24.))
                                .with_line_number_color(rgb(ui().faint).into())
                                .with_active_line_number_color(rgb(ui().accent).into()),
                        )
                        .h(relative(1.))
                        .appearance(false)
                        .text_size(px(font))
                        .line_height(px((font * room).round())),
                ),
            )
    }

    fn status(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let left = match self.unsaved() {
            0 => String::new(),
            1 => "1 unsaved file".into(),
            n => format!("{n} unsaved files"),
        };
        let mut right = Vec::new();
        if let Some(tab) = self.tabs.get(self.active) {
            right.push(format!("Line {}, column {}", tab.cursor.0.wrapping_add(1), tab.cursor.1 + 1));
            right.push(if tab.format.crlf { "CRLF".into() } else { "LF".into() });
            right.push(if tab.format.bom { "UTF-8 with BOM".into() } else { "UTF-8".into() });
            let kind = tab.path.extension().map(|e| e.to_string_lossy().to_uppercase());
            right.push(match kind.as_deref() {
                Some("YML") => "YAML".into(),
                Some(kind) => kind.into(),
                None => "Text".into(),
            });
        }
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(26.))
            .h(px(STATUS))
            .pl(px(10.))
            .pr(px(20.))
            .text_size(px(13.))
            .text_color(rgb(ui().muted))
            .child(
                small_button("settings", icon("settings", 18., ui().muted), "Settings (Ctrl ,)")
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_options(&OpenSettings, window, cx))),
            )
            .children(self.repo.state.as_ref().filter(|s| !s.branch.is_empty()).map(|state| {
                div()
                    .id("branch")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .ml(px(-14.))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(ui().ink)))
                    .child(icon("git", 15., ui().muted))
                    .child(state.branch.clone())
                    .tooltip(|window, cx| Tooltip::new("Change the branch").build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.pick_branch(window, cx)))
            }))
            .child(
                small_button("terminals", icon("terminal", 17., if self.terminals.open { ui().accent } else { ui().muted }), "Terminal (Ctrl J)")
                    .mx(px(-10.))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_terminal(&ShowTerminal, window, cx))),
            )
            .children((!left.is_empty()).then_some(left))
            .children(self.tabs.get(self.active).filter(|t| !t.problems.is_empty()).map(|tab| {
                let label = if tab.problems.len() == 1 { "1 problem".into() } else { format!("{} problems", tab.problems.len()) };
                div()
                    .id("problems")
                    .cursor_pointer()
                    .text_color(rgb(ui().red))
                    .child(label)
                    .tooltip(|window, cx| Tooltip::new("Go to the next one (F8)").build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.next_problem(&NextProblem, window, cx)))
            }))
            .child(div().flex_1())
            .children(right)
    }
}

/// A button that is only an icon.
fn small_button(id: impl Into<ElementId>, glyph: Svg, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ui().field)))
        .child(glyph)
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

impl Ourania {
    fn shows_panel(&self) -> bool {
        if self.in_menu() { self.panel.open } else { self.root.is_some() && self.settings.flag("claude.panel") }
    }

    fn in_menu(&self) -> bool {
        self.tabs.get(self.active).is_some_and(|t| t.menu.is_some())
    }

    /// The strip between two parts. Dragging it moves the edge, a double click puts it back.
    fn edge(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = div().rounded_full().bg(rgb(ui().accent)).opacity(0.).group_hover("edge", |s| s.opacity(1.));
        div()
            .id(edge.key())
            .group("edge")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .map(|d| match edge {
                Edge::Chat | Edge::Terminal => d.h(px(12.)).w_full().cursor_row_resize().child(line.h(px(3.)).w(px(48.))),
                _ => d.w(px(12.)).h_full().cursor_col_resize().child(line.w(px(3.)).h(px(48.))),
            })
            .on_drag(edge, |_, _, _, cx| cx.new(|_| Nothing))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.settings.reset(edge.key());
                    this.edge_moved(window, cx);
                }
            }))
    }

    fn move_edge(&mut self, event: &DragMoveEvent<Edge>, window: &mut Window, cx: &mut Context<Self>) {
        let (edge, at, size) = (*event.drag(cx), event.event.position, window.viewport_size());
        let (x, y): (f32, f32) = (at.x.into(), at.y.into());
        let (width, height): (f32, f32) = (size.width.into(), size.height.into());
        let value = match edge {
            Edge::Files => x,
            Edge::Panel => width - 12. - x - 6.,
            Edge::Chat | Edge::Terminal => (height - STATUS - y - 6.) / (height - TOP - STATUS),
        };
        self.settings.set(edge.key(), value);
        // Reading it back applies the limits.
        let steps = if matches!(edge, Edge::Chat | Edge::Terminal) { 1000. } else { 1. };
        self.settings.set(edge.key(), (self.settings.number(edge.key()) as f64 * steps).round() / steps);
        cx.notify();
    }

    fn edge_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fit(window);
        self.remember(window, cx);
        cx.notify();
    }

    /// Keeps room for the text, however small the window is.
    fn fit(&mut self, window: &Window) {
        let width: f32 = window.viewport_size().width.into();
        self.side = self.settings.number("layout.files_width").min(width * 0.35);
        self.wide = self.settings.number("layout.panel_width").min(width - self.side - 324.).max(340.);
    }
}

impl Render for Ourania {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(window);
        self.panel.scale = window.scale_factor();
        // Only now the size of a slot is known, and a stretched icon is a blurry one.
        self.read_icons(cx);
        self.tell_discord();
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::pick_folder))
            .on_action(cx.listener(Self::save_active))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close(this.active, window, cx)))
            .on_action(cx.listener(|this, _: &FindFile, window, cx| this.find_file(window, cx)))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::pick_command))
            .on_action(cx.listener(Self::pick_place))
            .on_action(cx.listener(Self::find_text))
            .on_action(cx.listener(Self::next_problem))
            .on_action(cx.listener(Self::rename_active))
            .on_action(cx.listener(Self::normal_size))
            .on_action(cx.listener(Self::toggle_panel::<TogglePanel>))
            .on_action(cx.listener(Self::reopen))
            .on_action(cx.listener(Self::toggle_review))
            .on_action(cx.listener(Self::toggle_split))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(Self::pick_line))
            .on_action(cx.listener(|this, _: &AskClaude, window, cx| this.start_prompt(window, cx)))
            .on_action(cx.listener(Self::toggle_options))
            .on_action(cx.listener(|this, _: &NewFile, window, cx| this.make(Make::File, window, cx)))
            .on_action(cx.listener(|this, _: &Bigger, window, cx| this.zoom(1., window, cx)))
            .on_action(cx.listener(|this, _: &Smaller, window, cx| this.zoom(-1., window, cx)))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.presence.seen()))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.presence.seen();
                if event.keystroke.key != "escape" {
                    return;
                }
                let finding = this.find.open && this.find.focused(window, cx);
                if this.palette.is_some() {
                    this.close_palette(window, cx);
                } else if this.options.open {
                    this.toggle_options(&OpenSettings, window, cx);
                } else if finding {
                    this.close_find(window, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
            }))
            .on_drag_move::<Edge>(cx.listener(Self::move_edge))
            .on_drop::<Edge>(cx.listener(|this, _, window, cx| this.edge_moved(window, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(ui().desk))
            .font_family("Inter")
            .text_size(px(14.))
            .text_color(rgb(ui().ink))
            .child(self.top(cx))
            .child(div().relative().flex().flex_1().min_h_0().child(self.side(cx)).child(
                div().flex().flex_col().flex_1().min_w_0().when(!self.shows_panel(), |d| d.mr(px(12.))).child(self.sheets(cx)).children(self.terminal(cx)),
            ).children(self.panel(cx)).children(self.form(cx)))
            .child(self.status(cx))
            .children(self.options(cx))
            .children(self.palette(cx))
    }
}

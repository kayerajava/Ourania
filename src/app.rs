mod complete;
mod form;
mod options;
mod panel;
mod tip;
mod tree;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::input::{Editor, EditorState, GutterStyle, Input, InputEvent, InputState, TabSize};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Theme, ThemeConfig};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::files::{self, Format, Row, SaveError};
use crate::menu::Menu;
use crate::settings::{self, Settings};
use crate::themes::{self, ui};
use complete::Completer;
use options::Options;
use panel::{Panel, Talk};
use tree::{Make, Naming};

const TOP: f32 = 54.;
const STATUS: f32 = 42.;

actions!(ourania, [OpenFolder, Save, CloseTab, FindFile, NextTab, TogglePanel, NewFile, ReopenTab, OpenSettings, Bigger, Smaller, NormalSize]);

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
            "settings", "file-add", "folder-add", "menu-add", "minus", "plus", "percent"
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
    ]);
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
    /// The symbols of its custom items and glyphs.
    signs: Rc<HashMap<String, &'static str>>,
    talk: Talk,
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
    focus: FocusHandle,
    panel: Panel,
    settings: Settings,
    themes: Vec<themes::Theme>,
    completer: Completer,
    options: Options,
    naming: Option<Naming>,
    /// Files whose tabs were closed, the last one at the end.
    closed: Vec<PathBuf>,
    /// The widths in use, which a small window may limit.
    side: f32,
    wide: f32,
    _watch: [Subscription; 2],
}

/// An edge between two parts of the window that the mouse can move.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Files,
    Panel,
    Chat,
}

impl Edge {
    fn key(self) -> &'static str {
        match self {
            Edge::Files => "layout.files_width",
            Edge::Panel => "layout.panel_width",
            Edge::Chat => "layout.chat_height",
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
    let cell = size * 0.28;
    div().relative().size(px(size)).flex_none().children((0..9).filter(|i| *i != 4).map(move |i| {
        div()
            .absolute()
            .left(px((i % 3) as f32 * size * 0.36))
            .top(px((i / 3) as f32 * size * 0.36))
            .size(px(cell))
            .rounded(px(cell * 0.29))
            .bg(rgb(if i == 2 { ui().ink } else { ui().accent }))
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
        let mut this = Self {
            root: None,
            open: HashSet::new(),
            rows: Vec::new(),
            files: Vec::new(),
            hits: Vec::new(),
            search,
            tabs: Vec::new(),
            active: 0,
            focus: cx.focus_handle(),
            panel: Panel::new(window, cx),
            settings: Settings::load(),
            themes: Vec::new(),
            completer: Completer::default(),
            options: Options::new(window, cx),
            naming: None,
            closed: Vec::new(),
            side: 0.,
            wide: 0.,
            _watch: [_search, front],
        };
        this.apply_settings(window, cx);
        this.focus.focus(window, cx);
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| this.may_quit(window, cx)).unwrap_or(true)
        });
        let mut start = start;
        if start.is_empty() && this.settings.flag("files.reopen_folder") {
            start.extend(Some(PathBuf::from(this.settings.text_of("files.last_folder"))).filter(|dir| dir.is_dir()));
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
        self.root = Some(root);
        self.reread(cx);
    }

    /// Puts the settings to use everywhere.
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.themes = themes::all(settings::dir().map(|d| d.join("themes")).as_deref());
        let name = self.settings.text_of("theme");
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
        for tab in &mut self.tabs {
            if let Some(menu) = &tab.menu {
                tab.signs = Rc::new(crate::signs::assign(menu, &self.settings.pairs("symbols")));
            }
        }
        for tab in &self.tabs {
            self.settings_for(&tab.editor, window, cx);
        }
        cx.refresh_windows();
        cx.notify();
    }

    fn settings_for(&self, editor: &Entity<EditorState>, window: &mut Window, cx: &mut Context<Self>) {
        let (wrap, lines) = (self.settings.flag("editor.word_wrap"), self.settings.flag("editor.line_numbers"));
        let tab_size = TabSize { tab_size: self.settings.number("editor.tab_size") as usize, hard_tabs: false };
        editor.update(cx, |editor, cx| {
            editor.set_soft_wrap(wrap, window, cx);
            editor.set_line_number(lines, window, cx);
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
        let language = match path.extension().and_then(|e| e.to_str()).unwrap_or_default() {
            "yml" | "yaml" => "yaml",
            "json" => "json",
            "toml" => "toml",
            _ => "text",
        };
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .folding(false)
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
                this.track(editor, cx);
                this.fill_form(window, cx);
                this.save_later(editor, window, cx);
                cx.notify();
            }
        });
        let moved = cx.observe(&editor, |this, editor, cx| this.track(&editor, cx));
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
            signs: Rc::default(),
            talk: Talk::default(),
            _watch: [changed, moved],
        });
        self.read_menu(&editor, cx);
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
        if !self.hits.is_empty() {
            self.hits.clear();
            self.search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        self.tabs[i].editor.update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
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
        self.closed.retain(|p| *p != path);
        self.closed.push(path);
        if i < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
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

    fn toggle_panel<E>(&mut self, _: &E, _: &mut Window, cx: &mut Context<Self>) {
        self.panel.open = !self.panel.open;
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
            .text_color(rgb(if picked { ui().accent } else { ui().ink }))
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
        div()
            .flex()
            .flex_col()
            .flex_none()
            .relative()
            .w(px(self.side))
            .pt(px(4.))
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
            .children(self.root.clone().filter(|_| !searching).map(|root| {
                let button = |id: &'static str, glyph, tip: &'static str, make: Make| {
                    let root = root.clone();
                    small_button(id, icon(glyph, 17., ui().muted), tip).on_click(cx.listener(move |this, _, window, cx| {
                        // Next to the open file, if it is in this folder.
                        let near = this.tabs.get(this.active).and_then(|t| t.path.parent()).filter(|dir| dir.starts_with(&root));
                        this.name(near.unwrap_or(&root).to_path_buf(), make.clone(), window, cx)
                    }))
                };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.))
                    .h(px(28.))
                    .mt(px(-8.))
                    .mb(px(4.))
                    .pl(px(20.))
                    .pr(px(10.))
                    .child(div().flex_1().text_size(px(12.)).text_color(rgb(ui().muted)).child("Files"))
                    .child(button("new-menu", "menu-add", "New DeluxeMenus menu", Make::Menu))
                    .child(button("new-folder", "folder-add", "New folder", Make::Folder))
                    .child(button("new-file", "file-add", "New file (Ctrl N)", Make::File))
            }))
            .child(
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
            )
            .child(div().absolute().top_0().bottom_0().right(px(-6.)).flex().child(self.edge(Edge::Files, cx)))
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
                        .on_click(cx.listener(|this, _, window, cx| this.pick_folder(&OpenFolder, window, cx))),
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
            .children(self.tabs.get(self.active).is_some_and(|t| t.menu.is_some()).then(|| {
                div().flex().flex_none().items_center().pr(px(8.)).child(
                    div()
                        .id("panel")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(ui().field)))
                        .child(icon("panel", 18., if self.panel.open { ui().accent } else { ui().muted }))
                        .tooltip(|window, cx| Tooltip::new("Menu panel (Ctrl B)").build(window, cx))
                        .on_click(cx.listener(Self::toggle_panel)),
                )
            }))
            .child(control("min", "win-min", WindowControlArea::Min))
            .child(control("max", "win-max", WindowControlArea::Max))
            .child(control("quit", "win-close", WindowControlArea::Close))
    }

    fn sheet(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sheet = div().flex().flex_col().flex_1().min_w_0().when(!self.shows_panel(), |d| d.mr(px(12.))).bg(rgb(ui().paper)).rounded(px(14.)).overflow_hidden();
        let Some(tab) = self.tabs.get(self.active) else {
            let (line, button) = match self.root {
                Some(_) => ("Pick a file on the left.", None),
                None => ("Open a folder to see its files.", Some("Open folder")),
            };
            return sheet.items_center().justify_center().gap(px(20.)).child(mark(56.)).child(div().text_color(rgb(ui().muted)).child(line)).children(
                button.map(|label| {
                    div()
                        .id("open")
                        .px(px(20.))
                        .py(px(10.))
                        .rounded(px(10.))
                        .bg(rgb(ui().accent))
                        .hover(|s| s.opacity(0.9))
                        .text_color(rgb(ui().paper))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .child(label)
                        .on_click(cx.listener(|this, _, window, cx| this.pick_folder(&OpenFolder, window, cx)))
                }),
            );
        };
        let font = self.settings.number("editor.font_size");
        let last = tab.crumbs.len().saturating_sub(1);
        sheet
            .child(
                div().flex().flex_none().items_center().gap(px(8.)).h(px(48.)).px(px(24.)).text_size(px(13.)).font_family(SharedString::from(self.settings.text_of("editor.font_family").to_string())).children(
                    tab.crumbs.iter().enumerate().flat_map(|(i, crumb)| {
                        [
                            (i > 0).then(|| icon("chevron-right", 12., ui().faint).into_any_element()),
                            Some(div().text_color(rgb(if i == last { ui().ink } else { ui().muted })).child(crumb.clone()).into_any_element()),
                        ]
                        .into_iter()
                        .flatten()
                    }),
                ),
            )
            .child(
                div().flex_1().min_h_0().pl(px(8.)).pb(px(10.)).child(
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
                        .line_height(px((font * 1.85).round())),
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
            .child(left)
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
        self.panel.open && self.tabs.get(self.active).is_some_and(|t| t.menu.is_some())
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
                Edge::Chat => d.h(px(12.)).w_full().cursor_row_resize().child(line.h(px(3.)).w(px(48.))),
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
            Edge::Chat => (height - STATUS - y - 6.) / (height - TOP - STATUS),
        };
        self.settings.set(edge.key(), value);
        // Reading it back applies the limits.
        let steps = if edge == Edge::Chat { 1000. } else { 1. };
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
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::pick_folder))
            .on_action(cx.listener(|this, _: &Save, window, cx| {
                if let Some(editor) = this.tabs.get(this.active).map(|t| t.editor.clone()) {
                    this.save_tab(&editor, false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close(this.active, window, cx)))
            .on_action(cx.listener(|this, _: &FindFile, window, cx| this.search.update(cx, |s, cx| s.focus(window, cx))))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                if !this.tabs.is_empty() {
                    this.select((this.active + 1) % this.tabs.len(), window, cx);
                }
            }))
            .on_action(cx.listener(Self::toggle_panel::<TogglePanel>))
            .on_action(cx.listener(Self::reopen))
            .on_action(cx.listener(Self::toggle_options))
            .on_action(cx.listener(|this, _: &NewFile, window, cx| {
                let near = this.tabs.get(this.active).and_then(|t| t.path.parent());
                let near = near.filter(|dir| this.root.as_ref().is_some_and(|root| dir.starts_with(root))).map(Path::to_path_buf);
                let dir = near.or_else(|| this.root.clone()).unwrap_or_default();
                this.name(dir, Make::File, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Bigger, window, cx| this.zoom(1., window, cx)))
            .on_action(cx.listener(|this, _: &Smaller, window, cx| this.zoom(-1., window, cx)))
            .on_action(cx.listener(|this, _: &NormalSize, window, cx| {
                this.settings.reset("editor.font_size");
                this.apply_settings(window, cx);
                this.remember(window, cx);
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.options.open && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.toggle_options(&OpenSettings, window, cx);
                }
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
            .child(div().relative().flex().flex_1().min_h_0().child(self.side(cx)).child(self.sheet(cx)).children(self.panel(cx)).children(self.form(cx)))
            .child(self.status(cx))
            .children(self.options(cx))
    }
}

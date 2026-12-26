//! The list in the middle of the window that finds things by their name:
//! commands, places in a file, fonts and themes.

use std::rc::Rc;

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::menu;

type Run = Rc<dyn Fn(&mut Ourania, &mut Window, &mut Context<Ourania>)>;

/// One entry: its name, a remark at the right side, and what it does.
pub struct Entry {
    pub name: SharedString,
    pub about: SharedString,
    pub run: Run,
}

impl Entry {
    pub fn new(name: impl Into<SharedString>, about: impl Into<SharedString>, run: impl Fn(&mut Ourania, &mut Window, &mut Context<Ourania>) + 'static) -> Self {
        Self { name: name.into(), about: about.into(), run: Rc::new(run) }
    }
}

pub struct Palette {
    state: Entity<CommandState>,
    hint: &'static str,
    entries: Vec<Entry>,
    /// The text is a number of a line, not a name.
    line: bool,
}

/// What has to be open for a command.
#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Nothing,
    Folder,
    File,
    Menu,
}

type Do = fn(&mut Ourania, &mut Window, &mut Context<Ourania>);

/// Everything that a command can do, with its keys.
const COMMANDS: [(&str, &str, Needs, Do); 36] = [
    ("Open a folder", "Ctrl O", Needs::Nothing, |this, window, cx| this.pick_folder(&OpenFolder, window, cx)),
    ("Find a file", "Ctrl P", Needs::Folder, |this, window, cx| this.find_file(window, cx)),
    ("Search in all files", "Ctrl Shift F", Needs::Folder, |this, window, cx| this.find_text(&FindText, window, cx)),
    ("Go to a place in this file", "Ctrl Shift O", Needs::File, |this, window, cx| this.pick_place(&GoToPlace, window, cx)),
    ("Go to a line", "Ctrl G", Needs::File, |this, window, cx| this.pick_line(&GoToLine, window, cx)),
    ("Go to the next problem", "F8", Needs::File, |this, window, cx| this.next_problem(&NextProblem, window, cx)),
    ("New file", "Ctrl N", Needs::Folder, |this, window, cx| this.make(Make::File, window, cx)),
    ("New folder", "", Needs::Folder, |this, window, cx| this.make(Make::Folder, window, cx)),
    ("New DeluxeMenus menu", "", Needs::Folder, |this, window, cx| this.make(Make::Menu, window, cx)),
    ("Rename this file", "F2", Needs::File, |this, window, cx| this.rename_active(&Rename, window, cx)),
    ("Save", "Ctrl S", Needs::File, |this, window, cx| this.save_active(&Save, window, cx)),
    ("Close this tab", "Ctrl W", Needs::File, |this, window, cx| this.close(this.active, window, cx)),
    ("Close all tabs", "", Needs::File, |this, window, cx| this.close_where(|_| true, window, cx)),
    ("Open the closed tab again", "Ctrl Shift T", Needs::Nothing, |this, window, cx| this.reopen(&ReopenTab, window, cx)),
    ("Next tab", "Ctrl Tab", Needs::File, |this, window, cx| this.next_tab(&NextTab, window, cx)),
    ("Show or hide the right panel", "Ctrl B", Needs::Folder, |this, window, cx| this.toggle_panel(&TogglePanel, window, cx)),
    ("Ask Claude to change this menu", "", Needs::Menu, |this, window, cx| this.start_prompt(window, cx)),
    ("Ask Claude", "Ctrl Shift A", Needs::Folder, |this, window, cx| this.start_prompt(window, cx)),
    ("Follow Claude Code", "", Needs::Nothing, |this, window, cx| {
        this.show_part(Part::Claude, cx);
        this.toggle_follow(window, cx)
    }),
    ("Show the changes in this file", "Ctrl Shift D", Needs::File, |this, window, cx| this.toggle_review(&ShowChanges, window, cx)),
    ("List all changes since the last commit", "", Needs::Folder, |this, _, cx| this.show_part(Part::Git, cx)),
    ("Change the branch", "", Needs::Folder, |this, window, cx| this.pick_branch(window, cx)),
    ("Two files side by side", "Ctrl \\", Needs::File, |this, window, cx| this.toggle_split(&SplitView, window, cx)),
    ("Show or hide the terminal", "Ctrl J", Needs::Nothing, |this, window, cx| this.toggle_terminal(&ShowTerminal, window, cx)),
    ("New terminal", "", Needs::Nothing, |this, window, cx| this.new_terminal(window, cx)),
    ("Fold all sections", "", Needs::File, |this, _, cx| this.fold(true, cx)),
    ("Unfold all sections", "", Needs::File, |this, _, cx| this.fold(false, cx)),
    ("Change the theme", "", Needs::Nothing, |this, window, cx| this.pick_theme(window, cx)),
    ("Change the font of the text", "", Needs::Nothing, |this, window, cx| this.pick_font(window, cx)),
    ("Larger text", "Ctrl +", Needs::Nothing, |this, window, cx| this.zoom(1., window, cx)),
    ("Smaller text", "Ctrl -", Needs::Nothing, |this, window, cx| this.zoom(-1., window, cx)),
    ("Normal text size", "Ctrl 0", Needs::Nothing, |this, window, cx| this.normal_size(&NormalSize, window, cx)),
    ("Wrap long lines", "", Needs::Nothing, |this, window, cx| this.flip("editor.word_wrap", window, cx)),
    ("Show or hide Ourania on Discord", "", Needs::Nothing, |this, window, cx| this.flip("discord.show", window, cx)),
    ("Settings", "Ctrl ,", Needs::Nothing, |this, window, cx| this.toggle_options(&OpenSettings, window, cx)),
    ("Open settings.json", "", Needs::Nothing, |this, window, cx| this.settings_file(window, cx)),
];

/// The keys that the text field itself knows, which are no commands here.
const EDITOR_KEYS: [(&str, &str); 6] = [
    ("Find in this file", "Ctrl F"),
    ("Replace in this file", "Ctrl H"),
    ("Undo", "Ctrl Z"),
    ("Redo", "Ctrl Y"),
    ("Another cursor above", if cfg!(windows) { "Ctrl Alt Up" } else { "Shift Alt Up" }),
    ("Another cursor below", if cfg!(windows) { "Ctrl Alt Down" } else { "Shift Alt Down" }),
];

/// Every shortcut with what it does.
pub fn shortcuts() -> impl Iterator<Item = (&'static str, &'static str)> {
    let all = std::iter::once(("Find a command", "Ctrl Shift P"));
    all.chain(COMMANDS.iter().map(|(name, keys, ..)| (*name, *keys)).filter(|(_, keys)| !keys.is_empty())).chain(EDITOR_KEYS)
}

/// A name with the part that was typed in another color.
fn marked(name: &SharedString, query: &str) -> impl IntoElement + use<> {
    let typed: Vec<char> = query.trim().to_lowercase().chars().collect();
    let same = |from: usize| {
        let mut rest = name[from..].chars();
        let hit = typed.iter().all(|t| rest.next().is_some_and(|c| c.to_lowercase().eq([*t])));
        hit.then(|| from..name.len() - rest.as_str().len())
    };
    let hit = name.char_indices().find_map(|(i, _)| same(i)).filter(|_| !typed.is_empty());
    let look = HighlightStyle { color: Some(rgb(ui().accent).into()), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    StyledText::new(name.clone()).with_highlights(hit.map(|range| (range, look)))
}

impl Ourania {
    pub fn show_palette(&mut self, hint: &'static str, entries: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        self.palette = Some(Palette { state, hint, entries, line: false });
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            self.focus_text(window, cx);
            cx.notify();
        }
    }

    pub fn pick_command(&mut self, _: &FindCommand, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.get(self.active);
        let (folder, file, menu) = (self.root.is_some(), tab.is_some(), tab.is_some_and(|t| t.menu.is_some()));
        let fits = |needs| match needs {
            Needs::Nothing => true,
            Needs::Folder => folder,
            Needs::File => file,
            Needs::Menu => menu,
        };
        let entries = COMMANDS.iter().filter(|(_, _, needs, _)| fits(*needs)).map(|(name, keys, _, run)| Entry::new(*name, *keys, *run));
        self.show_palette("Type a command", entries.collect(), window, cx);
    }

    /// Lists the items of a menu or the names in another YAML file.
    pub fn pick_place(&mut self, _: &GoToPlace, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let language = files::language(&tab.path);
        if language != "yaml" {
            let entries = files::outline(&tab.editor.read(cx).value(), language).into_iter().map(|(name, line)| {
                Entry::new(name, format!("Line {}", line + 1), move |this, window, cx| this.go_to_line(line, window, cx))
            });
            let entries = entries.collect();
            return self.show_palette("Go to a name in this file", entries, window, cx);
        }
        let places = menu::places(&tab.editor.read(cx).value());
        let entries = places.into_iter().map(|place| {
            let line = place.line;
            let about = if place.above.is_empty() { format!("Line {}", line + 1) } else { format!("{}, line {}", place.above.join(" > "), line + 1) };
            Entry::new(place.name, about, move |this, window, cx| this.go_to_line(line, window, cx))
        });
        self.show_palette("Go to a name in this file", entries.collect(), window, cx);
    }

    pub fn pick_line(&mut self, _: &GoToLine, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.get(self.active).is_some() {
            self.show_palette("Number of the line", Vec::new(), window, cx);
            if let Some(palette) = &mut self.palette {
                palette.line = true;
            }
        }
    }

    pub fn pick_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.themes.iter().map(|theme| {
            let name = theme.name.clone();
            let about = if theme.colors.dark { "Dark" } else { "Light" };
            Entry::new(name.clone(), about, move |this, window, cx| {
                this.settings.set("theme.system", false);
                this.change("theme", name.clone(), window, cx)
            })
        });
        self.show_palette("Pick a theme", entries.collect(), window, cx);
    }

    pub fn pick_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut names = cx.text_system().all_font_names();
        // Windows lists fonts for vertical text with an @.
        names.retain(|name| !name.starts_with(['.', '@']));
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        let now = self.settings.text_of("editor.font_family").to_string();
        let entries = names.into_iter().map(|name| {
            let about = if name == now { "In use" } else { "" };
            Entry::new(name.clone(), about, move |this, window, cx| this.change("editor.font_family", name.clone(), window, cx))
        });
        self.show_palette("Pick a font", entries.collect(), window, cx);
    }

    pub fn palette(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let palette = self.palette.as_ref()?;
        let query = palette.state.read(cx).query(cx);
        let line = palette.line.then(|| query.trim().parse::<usize>().ok()).flatten();
        // The name has what was typed in it, or the list would leave it out.
        let line = line.map(|n| Entry::new(format!("Line {n}"), "", move |this, window, cx| this.go_to_line(n.saturating_sub(1), window, cx)));
        let run_line = line.as_ref().map(|e| e.run.clone());
        let items = line.iter().chain(&palette.entries).map(|entry| {
            let (name, about, query) = (entry.name.clone(), entry.about.clone(), query.clone());
            CommandItem::new().label(entry.name.clone()).child(move |_, _| {
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .h(px(28.))
                    .gap(px(16.))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).child(marked(&name, &query)))
                    .child(div().flex_none().max_w(px(280.)).truncate().text_size(px(12.)).text_color(rgb(ui().muted)).child(about.clone()))
            })
        });
        let nothing = if palette.line { "Type a number." } else { "Nothing has that name." };
        let view = cx.entity();
        let list = Command::new(&palette.state)
            .items(items)
            .placeholder(palette.hint)
            .bordered(false)
            .max_h(px(400.))
            .empty(move |_, _, _| div().p(px(16.)).text_color(rgb(ui().muted)).child(nothing))
            .on_confirm(move |at, window, cx| {
                view.update(cx, |this, cx| {
                    let run = run_line.clone().or_else(|| this.palette.as_ref().and_then(|p| p.entries.get(at.row)).map(|e| e.run.clone()));
                    this.close_palette(window, cx);
                    if let Some(run) = run {
                        run(this, window, cx);
                    }
                })
            });
        let card = div()
            .id("palette")
            .w(px(640.))
            .mt(px(84.))
            .p(px(4.))
            .rounded(px(14.))
            .bg(rgb(ui().paper))
            .border_1()
            .border_color(rgb(ui().field))
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .child(list)
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_palette(window, cx)));
        Some(div().absolute().inset_0().flex().justify_center().items_start().child(card))
    }
}

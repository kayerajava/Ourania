//! The settings, drawn over the window. The same ones are in settings.json.

use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::claude::{self, Running};
use crate::placeholders;
use palette::Entry;

/// The pages on the left side.
const PAGES: [&str; 8] = ["General", "Appearance", "Editor", "Files", "Shortcuts", "Minecraft", "Claude", "Discord"];

/// How a setting is changed.
#[derive(Clone, Copy, PartialEq)]
enum Control {
    Switch(&'static str),
    Step(&'static str),
    Font,
    LineHeight,
    Themes,
    Shortcuts,
    Game,
    Placeholders,
    Learn,
    Models,
    Preview,
    Sizes,
}
use Control::*;

/// A setting: its page, the part of the page, its name, what it is for and
/// how to change it.
type Setting = (&'static str, &'static str, &'static str, &'static str, Control);

const SETTINGS: [Setting; 33] = [
    ("General", "At the start", "Open the last folder", "When Ourania starts without a file.", Switch("files.reopen_folder")),
    ("General", "At the start", "Open the last files", "The tabs that were open in that folder.", Switch("files.reopen_tabs")),
    ("General", "Panels", "Normal sizes", "Puts the edges between the panels back.", Sizes),
    ("Appearance", "Theme", "Follow the system", "One theme while the system is light, another while it is dark.", Switch("theme.system")),
    ("Appearance", "Theme", "Themes", "Light and dark colors for the window and the text.", Themes),
    ("Appearance", "Window", "Path above the text", "Shows which part of the file the cursor is in.", Switch("editor.path")),
    ("Editor", "Text", "Font", "Any font installed on this computer.", Font),
    ("Editor", "Text", "Text size", "Ctrl + and Ctrl - change it too.", Step("editor.font_size")),
    ("Editor", "Text", "Line height", "Room between two lines.", LineHeight),
    ("Editor", "Lines", "Line numbers", "To the left of the text.", Switch("editor.line_numbers")),
    ("Editor", "Lines", "Wrap long lines", "Shows them below each other, the file stays the same.", Switch("editor.word_wrap")),
    ("Editor", "Lines", "Indent guides", "Thin lines that show which part a line belongs to.", Switch("editor.indent_guides")),
    ("Editor", "Lines", "Fold sections", "Arrows next to the line numbers.", Switch("editor.folding")),
    ("Editor", "Lines", "Show spaces", "A dot for every space.", Switch("editor.whitespace")),
    ("Editor", "Typing", "Tab size", "Spaces for one step to the right.", Step("editor.tab_size")),
    ("Editor", "Typing", "Suggest placeholders", "A list opens after you type %.", Switch("editor.suggest_placeholders")),
    ("Editor", "Problems", "Mark problems", "Broken YAML, names used twice, and items that Minecraft does not have.", Switch("editor.problems")),
    ("Editor", "Changes", "Before and after side by side", "When you look at the changes in a file.", Switch("diff.split")),
    ("Files", "Saving", "Save automatically", "One second after the last change.", Switch("files.auto_save")),
    ("Files", "With Ctrl S", "Remove spaces at the end of lines", "Not when Ourania saves automatically.", Switch("files.trim_spaces")),
    ("Files", "With Ctrl S", "End files with an empty line", "Many tools expect one.", Switch("files.final_newline")),
    ("Shortcuts", "Keys", "Shortcuts", "", Shortcuts),
    ("Minecraft", "Item pictures", "Minecraft folder", "", Game),
    ("Minecraft", "Your placeholders", "Your placeholders", "PlaceholderAPI's list is built in. Add those of your own plugins here, the value is what the preview shows.", Placeholders),
    ("Minecraft", "Your placeholders", "Look up a plugin", "Claude finds the placeholders of a plugin and adds them.", Learn),
    ("Claude", "Model", "Model", "The one that works on your files and looks up plugins.", Models),
    ("Claude", "Panel", "Claude next to every file", "Ctrl B shows and hides it too.", Switch("claude.panel")),
    ("Discord", "Activity", "Show Ourania on your profile", "Needs the Discord app on this computer.", Switch("discord.show")),
    ("Discord", "Activity", "Preview", "What other people see.", Preview),
    ("Discord", "What it shows", "File name", "For example \"Editing ada.yml\". File names can give away what you work on.", Switch("discord.file_name")),
    ("Discord", "What it shows", "Folder name", "The folder that is open in Ourania.", Switch("discord.folder_name")),
    ("Discord", "What it shows", "Time", "How long this file has been open.", Switch("discord.time")),
    ("Discord", "What it shows", "Hide when idle", "After 10 minutes without a key or a click.", Switch("discord.hide_idle")),
];

pub struct Options {
    pub open: bool,
    page: &'static str,
    /// The part of the page that was picked or scrolled to.
    part: usize,
    scroll: ScrollHandle,
    query: Entity<InputState>,
    token: Entity<InputState>,
    value: Entity<InputState>,
    plugin: Entity<InputState>,
    /// What came of the last question to Claude, or why something failed.
    note: Option<SharedString>,
    job: Option<Running>,
    _watch: [Subscription; 4],
}

impl Options {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        let token = cx.new(|cx| InputState::new(window, cx).placeholder("%my_placeholder%"));
        let value = cx.new(|cx| InputState::new(window, cx).placeholder("Value in the preview"));
        let plugin = cx.new(|cx| InputState::new(window, cx).placeholder("Name of a plugin"));
        let add = |this: &mut Ourania, _: &Entity<InputState>, event: &InputEvent, window: &mut Window, cx: &mut Context<Ourania>| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.add_own(window, cx);
            }
        };
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search settings"));
        let _watch = [
            cx.subscribe(&query, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.options.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            cx.subscribe_in(&token, window, add),
            cx.subscribe_in(&value, window, add),
            cx.subscribe_in(&plugin, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask_plugin(window, cx);
                }
            }),
        ];
        Self { open: false, page: PAGES[0], part: 0, scroll: ScrollHandle::new(), query, token, value, plugin, note: None, job: None, _watch }
    }

    pub fn stop(&self) {
        if let Some(job) = &self.job {
            claude::stop(job);
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn note(&self) -> Option<SharedString> {
        self.note.clone()
    }
}

/// A line with what a setting is for on the left and how to change it on the right.
fn line(name: &'static str, about: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().child(name))
                .child(div().text_size(px(12.)).text_color(rgb(ui().muted)).child(about.into())),
        )
        .child(control)
}

fn small(text: impl Into<SharedString>) -> Div {
    div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child(text.into())
}

/// A field that opens a list of what can be picked.
fn choice(id: &'static str, now: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .w(px(180.))
        .h(px(32.))
        .px(px(12.))
        .rounded(px(8.))
        .bg(rgb(ui().slot))
        .hover(|s| s.bg(rgb(ui().field)))
        .cursor_pointer()
        .text_size(px(13.))
        .child(div().flex_1().min_w_0().truncate().child(now.into()))
        .child(icon("chevron-down", 13., ui().muted))
}

fn field(input: &Entity<InputState>) -> Div {
    div().flex().items_center().flex_1().min_w_0().h(px(30.)).rounded(px(8.)).bg(rgb(ui().slot)).child(Input::new(input).appearance(false).small())
}

fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.))
        .px(px(12.))
        .rounded(px(8.))
        .bg(rgb(ui().field))
        .hover(|s| s.bg(rgb(ui().tint)))
        .cursor_pointer()
        .text_size(px(13.))
        .child(label)
}

impl Ourania {
    pub fn toggle_options(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.options.open = !self.options.open;
        self.options.note = None;
        if self.options.open {
            // Theme files may be new.
            self.themes = themes::all(settings::dir().map(|d| d.join("themes")).as_deref());
            self.options.query.update(cx, |query, cx| {
                query.set_value("", window, cx);
                query.focus(window, cx);
            });
        } else {
            self.focus_text(window, cx);
        }
        cx.notify();
    }

    fn add_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (token, value) = (self.options.token.read(cx).value(), self.options.value.read(cx).value());
        let Some(token) = placeholders::clean(&token) else {
            self.options.note = Some("A placeholder looks like %plugin_name%, without spaces.".into());
            return cx.notify();
        };
        self.keep_own([(token, value.trim().to_string())], window, cx);
        self.options.note = None;
        self.options.token.update(cx, |f, cx| {
            f.set_value("", window, cx);
            f.focus(window, cx);
        });
        self.options.value.update(cx, |f, cx| f.set_value("", window, cx));
    }

    /// Adds placeholders to those of the user.
    pub fn keep_own(&mut self, new: impl IntoIterator<Item = (String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        for (token, value) in new {
            self.settings.set_pair("placeholders", &token, Some(&value));
        }
        self.apply_settings(window, cx);
        self.remember(window, cx);
    }

    fn ask_plugin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let plugin = self.options.plugin.read(cx).value().trim().to_string();
        self.learn(plugin, window, cx);
    }

    /// Lets Claude look up the placeholders of a plugin that the list does not have.
    pub fn learn(&mut self, plugin: String, window: &mut Window, cx: &mut Context<Self>) {
        if plugin.is_empty() || self.options.job.is_some() {
            return;
        }
        let running = Running::default();
        self.options.job = Some(running.clone());
        self.options.note = Some(format!("Claude is looking for the placeholders of {plugin}. This takes a minute or two.").into());
        let model = self.model_id();
        cx.spawn_in(window, async move |this, cx| {
            let name = plugin.clone();
            let reply = cx.background_executor().spawn(async move { claude::placeholders(&name, model, &running) }).await;
            this.update_in(cx, |this, window, cx| {
                this.options.job = None;
                let note = match reply.map(|answer| placeholders::from_claude(&answer)) {
                    Err(why) => why,
                    Ok(found) => {
                        // What the user wrote down before is worth more.
                        let mine = this.settings.pairs("placeholders");
                        let new: Vec<_> = found.into_iter().filter(|(token, _)| !placeholders::known(token, &mine)).collect();
                        match new.len() {
                            0 => format!("Claude found no new placeholders for {plugin}."),
                            n => {
                                this.keep_own(new, window, cx);
                                format!("Claude added {n} for {plugin}. Check them against the plugin's own page.")
                            }
                        }
                    }
                };
                this.options.note = Some(note.into());
                this.show_hits(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The themes to pick from. `dark` leaves only those that fit one side.
    fn theme_cards(&self, key: &'static str, dark: Option<bool>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.text_of(key).to_string();
        let fits = self.themes.iter().filter(|t| dark.is_none_or(|dark| t.colors.dark == dark));
        let cards = fits.enumerate().map(|(i, theme)| {
            let (c, name) = (theme.colors, theme.name.clone());
            let on = name == now;
            let bar = |color: u32, width: f32| div().h(px(4.)).w(px(width)).rounded_full().bg(rgb(color));
            let page = div().flex().flex_col().flex_1().gap(px(5.)).p(px(8.)).rounded(px(6.)).bg(rgb(c.paper));
            let text = page.child(bar(c.accent, 26.)).child(bar(c.string, 40.)).child(bar(c.number, 20.)).child(bar(c.muted, 34.));
            div()
                .id((key, i))
                .flex()
                .flex_col()
                .gap(px(6.))
                .w(px(104.))
                .cursor_pointer()
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .h(px(62.))
                        .p(px(6.))
                        .rounded(px(10.))
                        .bg(rgb(c.desk))
                        .border_2()
                        .border_color(rgb(if on { ui().accent } else { ui().field }))
                        .child(div().flex().flex_col().gap(px(5.)).pt(px(8.)).child(bar(c.folder, 14.)).child(bar(c.muted, 18.)).child(bar(c.muted, 12.)))
                        .child(text),
                )
                .child(div().truncate().text_size(px(12.)).when(on, |d| d.font_weight(FontWeight::SEMIBOLD)).child(name.clone()))
                .on_click(cx.listener(move |this, _, window, cx| this.change(key, name.clone(), window, cx)))
        });
        div().flex().flex_none().flex_wrap().gap(px(12.)).children(cards.collect::<Vec<_>>())
    }

    fn switch(&self, key: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Switch::new(key)
            .checked(self.settings.flag(key))
            .on_click(cx.listener(move |this, on: &bool, window, cx| this.change(key, *on, window, cx)))
    }

    fn stepper(&self, key: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.number(key);
        let step = |id: &'static str, glyph, by: f32| {
            small_button(SharedString::from(format!("{key}{id}")), icon(glyph, 18., ui().muted), if by > 0. { "More" } else { "Less" })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings.set(key, now + by);
                    let value = this.settings.number(key);
                    this.change(key, value, window, cx)
                }))
        };
        let number = div().w(px(26.)).text_center().child(format!("{now}"));
        div().flex().flex_none().items_center().gap(px(2.)).child(step("-", "minus", -1.)).child(number).child(step("+", "plus", 1.))
    }

    /// The user's placeholders with the value that the preview shows.
    fn own_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.settings.pairs("placeholders").into_iter().enumerate().map(|(i, (token, value))| {
            let (edit, gone) = ((token.clone(), value.clone()), token.clone());
            div()
                .id(("own", i))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(px(32.))
                .pl(px(10.))
                .pr(px(4.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui().slot)))
                .text_size(px(13.))
                .child(div().flex_1().min_w_0().truncate().child(token))
                .child(div().flex_1().min_w_0().truncate().text_color(rgb(ui().muted)).child(value))
                .child(small_button(("own-gone", i), icon("trash", 16., ui().muted), "Remove").on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.settings.set_pair("placeholders", &gone, None);
                    this.apply_settings(window, cx);
                    this.remember(window, cx);
                })))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.options.token.update(cx, |f, cx| f.set_value(edit.0.clone(), window, cx));
                    this.options.value.update(cx, |f, cx| {
                        f.set_value(edit.1.clone(), window, cx);
                        f.focus(window, cx);
                    });
                }))
        });
        div().flex().flex_col().flex_none().children(rows.collect::<Vec<_>>())
    }

    /// The next line height, in place of a list for only three of them.
    fn pick_line_height(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = [("Compact", "compact"), ("Comfortable", "comfortable"), ("Wide", "wide")];
        let now = self.settings.text_of("editor.line_height").to_string();
        let entries = all.map(|(name, value)| {
            let about = if value == now { "In use" } else { "" };
            Entry::new(name, about, move |this, window, cx| this.change("editor.line_height", value, window, cx))
        });
        self.show_palette("Pick a line height", entries.into(), window, cx);
    }

    fn pick_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.set_game(&path.to_string_lossy(), window, cx)).ok();
            }
        })
        .detach();
    }

    fn set_game(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_icons();
        self.change("minecraft.folder", path, window, cx);
    }

    /// The profile as Discord draws it.
    fn preview(&self) -> impl IntoElement + use<> {
        let activity = self.activity();
        let grey = |text: String| div().text_size(px(13.)).text_color(rgb(ui().muted)).child(text);
        let time = activity.since.map(|since| {
            let past = super::presence::now().saturating_sub(since);
            let (hours, rest) = (past / 3600, format!("{:02}:{:02}", past / 60 % 60, past % 60));
            grey(if hours > 0 { format!("{hours}:{rest} elapsed") } else { format!("{rest} elapsed") })
        });
        let logo = div().flex().flex_none().items_center().justify_center().size(px(64.)).rounded(px(12.)).bg(rgb(0x2F2FE4));
        let on = self.settings.flag("discord.show");
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.))
            .child(small(if on { "Other people see this:" } else { "Other people would see this:" }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .p(px(16.))
                    .rounded(px(12.))
                    .bg(rgb(ui().slot))
                    .child(logo.child(mark_in(34., 0xFFFFFF, 0x080616)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Ourania"))
                            .child(div().truncate().text_size(px(13.)).child(activity.about))
                            .children(activity.folder.map(|folder| div().truncate().text_size(px(13.)).child(folder)))
                            .children(time),
                    ),
            )
    }

    fn setting(&self, (_, _, name, about, control): Setting, cx: &mut Context<Self>) -> AnyElement {
        let column = || div().flex().flex_col().flex_none().gap(px(10.));
        match control {
            Switch(key) => line(name, about, self.switch(key, cx)).into_any_element(),
            Step(key) => line(name, about, self.stepper(key, cx)).into_any_element(),
            Font => {
                let now = self.settings.text_of("editor.font_family").to_string();
                let field = choice("font", now).on_click(cx.listener(|this, _, window, cx| this.pick_font(window, cx)));
                line(name, about, field).into_any_element()
            }
            LineHeight => {
                let now = match self.settings.text_of("editor.line_height") {
                    "compact" => "Compact",
                    "wide" => "Wide",
                    _ => "Comfortable",
                };
                let field = choice("line-height", now).on_click(cx.listener(|this, _, window, cx| this.pick_line_height(window, cx)));
                line(name, about, field).into_any_element()
            }
            Sizes => {
                let reset = button("sizes", "Reset").on_click(cx.listener(|this, _, window, cx| {
                    for edge in [Edge::Files, Edge::Panel, Edge::Chat] {
                        this.settings.reset(edge.key());
                    }
                    this.edge_moved(window, cx);
                }));
                line(name, about, reset).into_any_element()
            }
            Themes if self.settings.flag("theme.system") => column()
                .child(small("While the system is light"))
                .child(self.theme_cards("theme.light", Some(false), cx))
                .child(small("While the system is dark"))
                .child(self.theme_cards("theme.dark", Some(true), cx))
                .into_any_element(),
            Themes => self.theme_cards("theme", None, cx).into_any_element(),
            Shortcuts => {
                let rows = super::palette::shortcuts().map(|(name, keys)| {
                    div().flex().items_center().h(px(32.)).child(div().flex_1().child(name)).child(small(keys).text_size(px(13.)))
                });
                div().flex().flex_col().flex_none().children(rows).into_any_element()
            }
            Game => {
                let picked = self.settings.text_of("minecraft.folder").to_string();
                let about = match (self.game_version(), picked.is_empty()) {
                    (Some(version), true) => format!("The pictures come from Minecraft {version}, which Ourania found itself."),
                    (Some(version), false) => format!("The pictures come from Minecraft {version} in {picked}."),
                    (None, true) => "Pictures need Minecraft 1.21.4 or newer. They are read when you open a menu.".into(),
                    (None, false) => format!("No Minecraft 1.21.4 or newer was read from {picked} so far."),
                };
                let reset = button("game-reset", "Find it again").on_click(cx.listener(|this, _, window, cx| this.set_game("", window, cx)));
                let buttons = div().flex().flex_none().gap(px(8.)).children((!picked.is_empty()).then_some(reset));
                let pick = button("game", "Choose").on_click(cx.listener(|this, _, window, cx| this.pick_game(window, cx)));
                line(name, about, buttons.child(pick)).into_any_element()
            }
            Placeholders => column()
                .child(small(about))
                .child(self.own_list(cx))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(8.))
                        .child(field(&self.options.token))
                        .child(field(&self.options.value))
                        .child(button("own-add", "Add").on_click(cx.listener(|this, _, window, cx| this.add_own(window, cx)))),
                )
                .into_any_element(),
            Learn => {
                let ask = if self.options.busy() {
                    button("learn", "Stop").on_click(cx.listener(|this, _, _, _| this.options.stop()))
                } else {
                    button("learn", "Ask Claude").on_click(cx.listener(|this, _, window, cx| this.ask_plugin(window, cx)))
                };
                column()
                    .child(div().child(name).child(small(about)))
                    .child(div().flex().flex_none().gap(px(8.)).child(field(&self.options.plugin)).child(ask))
                    .children(self.options.note().map(|note| small(note).text_size(px(13.))))
                    .into_any_element()
            }
            Models => {
                let now = self.model_id();
                let rows = claude::MODELS.iter().map(|(id, name)| {
                    let on = *id == now;
                    div()
                        .id(*id)
                        .flex()
                        .items_center()
                        .h(px(36.))
                        .px(px(12.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .map(|d| if on { d.bg(rgb(ui().tint)).font_weight(FontWeight::SEMIBOLD) } else { d.hover(|s| s.bg(rgb(ui().slot))) })
                        .child(div().flex_1().child(*name))
                        .children(on.then(|| small("In use")))
                        .on_click(cx.listener(move |this, _, window, cx| this.change("model", *id, window, cx)))
                });
                let rows: Vec<_> = rows.collect();
                column().child(small(about)).child(div().flex().flex_col().gap(px(2.)).children(rows)).into_any_element()
            }
            Preview => self.preview().into_any_element(),
        }
    }

    /// The pages with the parts of the open one below it.
    fn pages(&self, searching: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut rows = Vec::new();
        for page in PAGES {
            let on = page == self.options.page && !searching;
            rows.push(
                div()
                    .id(page)
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .map(|d| {
                        if on {
                            d.bg(rgb(ui().tint)).text_color(rgb(ui().accent)).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.hover(|s| s.bg(rgb(ui().field)))
                        }
                    })
                    .child(page)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.options.query.update(cx, |query, cx| query.set_value("", window, cx));
                        this.options.page = page;
                        this.options.part = 0;
                        this.options.scroll.set_offset(Point::default());
                        cx.notify();
                    })),
            );
            let mut parts: Vec<&str> = SETTINGS.iter().filter(|s| s.0 == page).map(|s| s.1).collect();
            parts.dedup();
            // One part needs no list.
            for (i, part) in parts.iter().copied().enumerate().filter(|_| on && parts.len() > 1) {
                rows.push(
                    div()
                        .id(part)
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(27.))
                        .pl(px(26.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .map(|d| {
                            if i == self.options.part {
                                d.font_weight(FontWeight::SEMIBOLD)
                            } else {
                                d.text_color(rgb(ui().muted)).hover(|s| s.text_color(rgb(ui().ink)))
                            }
                        })
                        .child(part)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.options.part = i;
                            this.options.scroll.scroll_to_top_of_item(i);
                            cx.notify();
                        })),
                );
            }
        }
        let search = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(34.))
            .mb(px(12.))
            .pl(px(11.))
            .rounded(px(9.))
            .bg(rgb(ui().field))
            .child(icon("search", 16., ui().muted))
            .child(div().flex_1().min_w_0().child(Input::new(&self.options.query).appearance(false).small()));
        let list = div().id("settings-pages").flex().flex_col().flex_1().min_h_0().gap(px(1.)).overflow_y_scroll().children(rows);
        div().flex().flex_col().flex_none().w(px(224.)).px(px(12.)).pt(px(18.)).pb(px(12.)).rounded_l(px(15.)).bg(rgb(ui().slot)).child(search).child(list)
    }

    pub fn options(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.options.open {
            return None;
        }
        let query = self.options.query.read(cx).value().trim().to_lowercase();
        let searching = !query.is_empty();
        let hit = |s: &&Setting| [s.0, s.1, s.2, s.3].iter().any(|text| text.to_lowercase().contains(&query));
        let shown: Vec<Setting> = SETTINGS.iter().filter(|s| if searching { hit(s) } else { s.0 == self.options.page }).copied().collect();
        let parts = shown.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)).map(|part| {
            let name = if searching { format!("{} > {}", part[0].0, part[0].1) } else { part[0].1.to_string() };
            let rows: Vec<_> = part.iter().map(|s| self.setting(*s, cx)).collect();
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(16.))
                .pb(px(28.))
                .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(name))
                .children(rows)
        });
        let parts: Vec<_> = parts.collect();
        let nothing = parts.is_empty();
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(66.))
            .pl(px(30.))
            .pr(px(18.))
            .child(div().flex_1().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(if searching { "Results" } else { self.options.page }))
            .child(button("settings-file", "Open settings.json").on_click(cx.listener(|this, _, window, cx| this.settings_file(window, cx))))
            .child(
                small_button("settings-close", icon("close", 18., ui().muted), "Close (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_options(&OpenSettings, window, cx))),
            );
        let body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(30.))
            .overflow_y_scroll()
            .track_scroll(&self.options.scroll)
            .on_scroll(cx.listener(|this, _, _, cx| {
                this.options.part = this.options.scroll.top_item();
                cx.notify();
            }))
            .children(parts)
            .when(nothing, |d| d.child(div().text_color(rgb(ui().muted)).child("No setting has these words.")));
        let card = div()
            .id("settings-card")
            .flex()
            .w(px(940.))
            .h(relative(0.86))
            .rounded(px(16.))
            .overflow_hidden()
            .bg(rgb(ui().paper))
            .border_1()
            .border_color(rgb(ui().field))
            .shadow_lg()
            .occlude()
            .child(self.pages(searching, cx))
            .child(div().flex().flex_col().flex_1().min_w_0().child(bar).child(body))
            // A list that opens above this is not a click outside.
            .when(self.palette.is_none(), |d| {
                d.on_mouse_down_out(cx.listener(|this, _, window, cx| {
                    this.options.open = false;
                    this.focus_text(window, cx);
                    cx.notify();
                }))
            });
        let back = div().absolute().inset_0().flex().items_center().justify_center().bg(rgba(0x00000055)).occlude();
        Some(back.child(card))
    }
}

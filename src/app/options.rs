//! The settings, drawn over the window. The same ones are in settings.json.

use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::claude::{self, Running};
use crate::placeholders;

pub struct Options {
    pub open: bool,
    token: Entity<InputState>,
    value: Entity<InputState>,
    plugin: Entity<InputState>,
    /// What came of the last question to Claude, or why something failed.
    note: Option<SharedString>,
    job: Option<Running>,
    _watch: [Subscription; 3],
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
        let _watch = [
            cx.subscribe_in(&token, window, add),
            cx.subscribe_in(&value, window, add),
            cx.subscribe_in(&plugin, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask_plugin(window, cx);
                }
            }),
        ];
        Self { open: false, token, value, plugin, note: None, job: None, _watch }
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
fn line(name: &'static str, about: &'static str, control: impl IntoElement) -> Div {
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
                .child(div().text_size(px(12.)).text_color(rgb(ui().muted)).child(about)),
        )
        .child(control)
}

fn head(name: &'static str) -> Div {
    div().flex_none().mt(px(8.)).font_weight(FontWeight::SEMIBOLD).child(name)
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
        }
        self.focus.focus(window, cx);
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

    fn theme_cards(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.text_of("theme").to_string();
        let cards = self.themes.iter().enumerate().map(|(i, theme)| {
            let (c, name) = (theme.colors, theme.name.clone());
            let on = name == now;
            let bar = |color: u32, width: f32| div().h(px(4.)).w(px(width)).rounded_full().bg(rgb(color));
            let page = div().flex().flex_col().flex_1().gap(px(5.)).p(px(8.)).rounded(px(6.)).bg(rgb(c.paper));
            let text = page.child(bar(c.accent, 26.)).child(bar(c.string, 40.)).child(bar(c.number, 20.)).child(bar(c.muted, 34.));
            div()
                .id(("theme", i))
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
                .on_click(cx.listener(move |this, _, window, cx| this.change("theme", name.clone(), window, cx)))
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

    pub fn options(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.options.open {
            return None;
        }
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(56.))
            .pl(px(24.))
            .pr(px(16.))
            .child(div().flex_1().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("Settings"))
            .child(button("settings-file", "Open settings.json").on_click(cx.listener(|this, _, window, cx| this.settings_file(window, cx))))
            .child(
                small_button("settings-close", icon("close", 18., ui().muted), "Close (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_options(&OpenSettings, window, cx))),
            );
        let ask = if self.options.busy() {
            button("learn", "Stop").on_click(cx.listener(|this, _, _, _| this.options.stop()))
        } else {
            button("learn", "Ask Claude").on_click(cx.listener(|this, _, window, cx| this.ask_plugin(window, cx)))
        };
        let body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .px(px(24.))
            .pb(px(24.))
            .overflow_y_scroll()
            .child(head("Theme").mt(px(0.)))
            .child(self.theme_cards(cx))
            .child(head("Editor"))
            .child(line("Text size", "Ctrl + and Ctrl - change it too.", self.stepper("editor.font_size", cx)))
            .child(line("Tab size", "Spaces for one step to the right.", self.stepper("editor.tab_size", cx)))
            .child(line("Wrap long lines", "Shows them below each other, the file stays the same.", self.switch("editor.word_wrap", cx)))
            .child(line("Line numbers", "To the left of the text.", self.switch("editor.line_numbers", cx)))
            .child(head("Files"))
            .child(line("Save automatically", "One second after the last change.", self.switch("files.auto_save", cx)))
            .child(line("Open the last folder", "When Ourania starts without a file.", self.switch("files.reopen_folder", cx)))
            .child(head("Your placeholders"))
            .child(
                div().flex_none().mt(px(-10.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(
                    "PlaceholderAPI's list is built in. Add those of your own plugins here, the value is what the preview shows.",
                ),
            )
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
            .child(div().flex().flex_none().gap(px(8.)).child(field(&self.options.plugin)).child(ask))
            .children(self.options.note().map(|note| div().flex_none().text_size(px(13.)).text_color(rgb(ui().muted)).child(note)));
        let card = div()
            .id("settings-card")
            .flex()
            .flex_col()
            .w(px(648.))
            .h(relative(0.86))
            .rounded(px(16.))
            .bg(rgb(ui().paper))
            .border_1()
            .border_color(rgb(ui().field))
            .shadow_lg()
            .occlude()
            .child(bar)
            .child(body)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.options.open = false;
                cx.notify();
            }));
        let back = div().absolute().inset_0().flex().items_center().justify_center().bg(rgba(0x00000055)).occlude();
        Some(back.child(card))
    }
}

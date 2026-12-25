//! The fields for the item in the picked slot.

use std::ops::Range;

use gpui_kit::component::Sizable;
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::menu::{self, Item};
use crate::placeholders::{self, Hit};
use crate::signs;

pub struct Form {
    name: Entity<InputState>,
    lore: Entity<TextareaState>,
    hex: Entity<InputState>,
    picker: Entity<ColorPickerState>,
    /// The field that a color goes to.
    in_lore: bool,
    failed: bool,
    /// The list of placeholders is open, with what fits the search in it.
    listing: bool,
    search: Entity<InputState>,
    hits: Vec<Hit>,
    /// Where the placeholder starts that is being typed into a field.
    typing: Option<usize>,
    _watch: [Subscription; 5],
}

impl Form {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let lore = cx.new(|cx| TextareaState::new(window, cx).rows(6).soft_wrap(false).placeholder("Lore, one line below the other"));
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#5CC8FF"));
        let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(rgb(0x5CC8FF)));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a placeholder"));
        let _watch = [
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.show_hits(cx),
                InputEvent::PressEnter { .. } => {
                    if let Some(hit) = this.panel.form.hits.first().cloned() {
                        this.use_placeholder(&hit.text, window, cx);
                    }
                }
                _ => {}
            }),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| this.typed(false, event, window, cx)),
            cx.subscribe_in(&lore, window, |this, _, event, window, cx| this.typed(true, event, window, cx)),
            cx.subscribe_in(&hex, window, |this, hex, event, window, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    let text = hex.read(cx).value();
                    let text = text.trim().trim_start_matches(['&', '#']);
                    if let (6, Ok(color)) = (text.len(), u32::from_str_radix(text, 16)) {
                        this.color(color, window, cx);
                    }
                }
            }),
            cx.subscribe_in(&picker, window, |this, _, ColorPickerEvent::Change(color), window, cx| {
                if let Some(color) = color {
                    let part = |c: f32| (c.clamp(0., 1.) * 255.).round() as u32;
                    let color = color.to_rgb();
                    this.color(part(color.r) << 16 | part(color.g) << 8 | part(color.b), window, cx);
                }
            }),
        ];
        Self { name, lore, hex, picker, in_lore: false, failed: false, listing: false, search, hits: Vec::new(), typing: None, _watch }
    }
}

impl Form {
    /// The text before the cursor in the field in use, from its first line on.
    fn before(&self, cx: &App) -> String {
        let (text, end) = if self.in_lore {
            let field = self.lore.read(cx);
            (field.value(), field.selected_range().end)
        } else {
            let field = self.name.read(cx);
            (field.value(), field.selected_range().end)
        };
        text.get(..end).unwrap_or_default().to_string()
    }
}

impl Ourania {
    /// The item that the panel shows for the picked slot.
    pub(super) fn picked(&self) -> Option<(&Tab, usize, &Item)> {
        let (tab, slot) = (self.tabs.get(self.active)?, self.panel.slot?);
        let items = tab.menu.as_ref()?.at(slot);
        Some((tab, slot, items.get(self.panel.nth % items.len().max(1))?))
    }

    /// Shows the picked item, unless the fields say the same already.
    pub fn fill_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((.., item)) = self.picked() else { return };
        let (name, lore) = (item.name.clone(), item.lore.join("\n"));
        let form = &mut self.panel.form;
        form.failed = false;
        if form.name.read(cx).value() != name {
            form.typing = None;
            form.name.update(cx, |f, cx| f.set_value(name, window, cx));
        }
        if form.lore.read(cx).value() != lore {
            form.typing = None;
            form.lore.update(cx, |f, cx| f.set_value(lore, window, cx));
        }
    }

    fn typed(&mut self, lore: bool, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Focus => self.panel.form.in_lore = lore,
            InputEvent::PressEnter { .. } if !lore && self.panel.form.typing.is_some() => {
                if let Some(hit) = self.panel.form.hits.first().cloned() {
                    self.use_placeholder(&hit.text, window, cx);
                }
            }
            InputEvent::Change => {
                let Some((tab, _, item)) = self.picked() else { return };
                let (editor, key) = (tab.editor.clone(), item.key.clone());
                let (old_name, old_lore) = (item.name.clone(), item.lore.join("\n"));
                let text = editor.read(cx).value();
                let form = &self.panel.form;
                let new = if lore {
                    let value = form.lore.read(cx).value();
                    if value == old_lore {
                        return;
                    }
                    let lines = if value.is_empty() { Vec::new() } else { value.split('\n').map(String::from).collect() };
                    menu::set_lore(&text, &key, lines)
                } else {
                    let value = form.name.read(cx).value();
                    if value == old_name {
                        return;
                    }
                    menu::set_name(&text, &key, &value)
                };
                let before = self.panel.form.before(cx);
                let line = before.rfind('\n').map_or(0, |i| i + 1);
                let typing = placeholders::typing(&before[line..]).map(|at| line + at);
                self.panel.form.failed = new.is_none();
                if let Some(new) = new {
                    self.put(&editor, &new, window, cx);
                }
                self.panel.form.typing = typing;
                self.panel.form.listing &= typing.is_none();
                self.show_hits(cx);
                cx.notify();
            }
            _ => {}
        }
    }

    /// Fills the list with what fits the search or the text being typed.
    pub fn show_hits(&mut self, cx: &mut Context<Self>) {
        let form = &self.panel.form;
        let query = match (form.listing, form.typing) {
            (true, _) => form.search.read(cx).value().to_string(),
            (false, Some(at)) => form.before(cx).get(at..).unwrap_or_default().to_string(),
            _ => return,
        };
        self.panel.form.hits = placeholders::find(&query, &self.completer.own.borrow());
        cx.notify();
    }

    fn use_placeholder(&mut self, token: &str, window: &mut Window, cx: &mut Context<Self>) {
        fn put<M: gpui_kit::base::input::InputModeKind>(
            field: &mut gpui_kit::base::input::InputBaseState<M>,
            from: Option<usize>,
            token: &str,
            window: &mut Window,
            cx: &mut Context<gpui_kit::base::input::InputBaseState<M>>,
        ) {
            let mut range: Range<usize> = field.selected_range();
            if let Some(from) = from {
                range = from..range.end;
            }
            field.set_selected_range(range, cx);
            field.replace(token.to_string(), window, cx);
            field.focus(window, cx);
        }
        let form = &mut self.panel.form;
        let from = form.typing.take();
        form.listing = false;
        let token = token.to_string();
        if form.in_lore {
            form.lore.clone().update(cx, |f, cx| put(f, from, &token, window, cx));
        } else {
            form.name.clone().update(cx, |f, cx| put(f, from, &token, window, cx));
        }
        cx.notify();
    }

    /// The placeholders to choose from and what to do when one is missing.
    fn placeholders(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let form = &self.panel.form;
        if !form.listing && (form.typing.is_none() || form.hits.is_empty()) {
            return None;
        }
        let draw = cx.processor(|this, range: Range<usize>, _, cx| {
            let hits = this.panel.form.hits.get(range.clone()).unwrap_or_default();
            let rows = range.clone().zip(hits).map(|(i, hit)| {
                let text = hit.text.clone();
                div()
                    .id(("hit", i))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui().slot)))
                    .text_size(px(12.))
                    .child(div().flex_1().min_w_0().truncate().child(hit.text.clone()))
                    .child(div().flex_none().max_w(px(100.)).truncate().text_color(rgb(ui().muted)).child(hit.group.clone()))
                    // Before the field loses the focus.
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.use_placeholder(&text, window, cx)
                    }))
            });
            rows.collect::<Vec<_>>()
        });
        let count = form.hits.len();
        let list = (count > 0).then(|| uniform_list("hits", count, draw).h(px(30. * count.min(6) as f32)));
        let query = form.search.read(cx).value().trim().to_string();
        let row = |id: &'static str, text: String| {
            div().id(id).px(px(8.)).py(px(6.)).rounded(px(7.)).cursor_pointer().hover(|s| s.bg(rgb(ui().slot))).text_size(px(12.)).child(text)
        };
        let missing = form.listing && !query.is_empty();
        let own = missing.then(|| placeholders::clean(&query)).flatten().filter(|t| !placeholders::known(t, &self.completer.own.borrow()));
        let own = own.map(|token| {
            row("own-new", format!("Add {token} as your own")).on_click(cx.listener(move |this, _, window, cx| {
                this.keep_own([(token.clone(), String::new())], window, cx);
                this.use_placeholder(&token, window, cx);
            }))
        });
        let learn = (missing && count == 0 && !self.options.busy()).then(|| {
            let plugin = query.trim_matches('%').split('_').next().unwrap_or_default().to_string();
            row("learn-new", format!("Let Claude look up the plugin \u{201c}{plugin}\u{201d}"))
                .on_click(cx.listener(move |this, _, window, cx| this.learn(plugin.clone(), window, cx)))
        });
        let note = self.options.note().filter(|_| form.listing);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(form.listing.then(|| div().flex().items_center().h(px(30.)).rounded(px(8.)).bg(rgb(ui().slot)).child(Input::new(&form.search).appearance(false).small())))
                .children(list)
                .children(own)
                .children(learn)
                .children(note.map(|n| div().px(px(8.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(n))),
        )
    }

    fn color(&mut self, color: u32, window: &mut Window, cx: &mut Context<Self>) {
        fn paint<M: gpui_kit::base::input::InputModeKind>(
            field: &mut gpui_kit::base::input::InputBaseState<M>,
            color: u32,
            window: &mut Window,
            cx: &mut Context<gpui_kit::base::input::InputBaseState<M>>,
        ) {
            let range: Range<usize> = field.selected_range();
            let (text, range) = menu::recolor(&field.value(), range, color);
            field.replace_all(text, window, cx);
            field.set_selected_range(range, cx);
        }
        let form = &self.panel.form;
        if form.in_lore {
            form.lore.update(cx, |f, cx| paint(f, color, window, cx));
        } else {
            form.name.update(cx, |f, cx| paint(f, color, window, cx));
        }
    }

    /// The colors of this menu, the most used first, then those of the game.
    fn swatches(&self) -> Vec<u32> {
        let mut count: Vec<(u32, usize)> = Vec::new();
        let items = self.tabs.get(self.active).and_then(|t| t.menu.as_ref()).map_or(&[][..], |m| &m.items);
        let texts = items.iter().flat_map(|i| std::iter::once(&i.name).chain(&i.lore));
        for color in texts.flat_map(|t| menu::spans(t)).filter_map(|s| s.color) {
            match count.iter_mut().find(|(c, _)| *c == color) {
                Some((_, n)) => *n += 1,
                None => count.push((color, 1)),
            }
        }
        count.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let mut out: Vec<u32> = count.into_iter().map(|(c, _)| c).take(6).collect();
        for i in [15, 7, 14, 6, 10, 11, 12, 13, 9, 8] {
            if !out.contains(&menu::COLORS[i]) {
                out.push(menu::COLORS[i]);
            }
        }
        out.truncate(12);
        out
    }

    /// The window for the picked item, to the left of the menu.
    pub fn form(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (tab, slot, item) = self.picked().filter(|_| self.panel.open)?;
        let count = tab.menu.as_ref().map_or(0, |m| m.at(slot).len());
        let small = |text: String| div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child(text);
        let customs = signs::custom(item);
        let what = customs.is_empty().then(|| small(super::panel::title(&item.material)));
        let chips = customs.into_iter().enumerate().map(|(i, key)| {
            let name = SharedString::from(signs::label(&key).to_string());
            let on = self.panel.choosing.as_ref() == Some(&key);
            div()
                .id(("custom", i))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .bg(rgb(if on { ui().field } else { ui().slot }))
                .hover(|s| s.bg(rgb(ui().field)))
                .cursor_pointer()
                .text_size(px(12.))
                .child(symbol(tab.signs.get(&key).copied().unwrap_or("box"), 14., signs::color(&key)))
                .child(div().max_w(px(90.)).truncate().child(name))
                .tooltip(|window, cx| Tooltip::new("Pick another symbol").build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let same = this.panel.choosing.as_ref() == Some(&key);
                    this.panel.choosing = (!same).then(|| key.clone());
                    cx.notify();
                }))
        });
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(24.))
            .child(small(format!("Slot {slot}")).text_color(rgb(ui().ink)).font_weight(FontWeight::SEMIBOLD))
            .child(div().id("customs").flex().flex_1().min_w_0().gap(px(6.)).overflow_x_scroll().children(what).children(chips))
            .when(count > 1, |d| {
                let label = format!("{} of {count}", self.panel.nth % count + 1);
                d.child(
                    small(label)
                        .id("next")
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(ui().field)))
                        .tooltip(|window, cx| Tooltip::new("Show the next item of this slot").build(window, cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.panel.nth = (this.panel.nth + 1) % count;
                            this.show_item(window, cx);
                        })),
                )
            })
            .child(
                div()
                    .id("clear")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui().field)))
                    .child(icon("trash", 16., ui().muted))
                    .tooltip(|window, cx| Tooltip::new("Empty this slot").build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let Some((tab, slot, item)) = this.picked() else { return };
                        let (editor, key) = (tab.editor.clone(), item.key.clone());
                        let new = menu::clear_slot(&editor.read(cx).value(), &key, slot);
                        this.apply(&editor, new, window, cx);
                    })),
            );
        let listed = self.placeholders(cx);
        let swatches = self.swatches().into_iter().enumerate().map(|(i, color)| {
            div()
                .id(("color", i))
                .size(px(20.))
                .flex_none()
                .rounded(px(6.))
                .bg(rgb(color))
                .border_1()
                .border_color(rgb(ui().field))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(ui().accent)))
                .tooltip(move |window, cx| Tooltip::new(format!("#{color:06X}")).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.color(color, window, cx);
                    let form = &this.panel.form;
                    if form.in_lore { form.lore.update(cx, |f, cx| f.focus(window, cx)) } else { form.name.update(cx, |f, cx| f.focus(window, cx)) }
                }))
        });
        let form = &self.panel.form;
        let close = div()
            .id("done")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(px(7.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui().field)))
            .child(icon("close", 16., ui().muted))
            .on_click(cx.listener(|this, _, _, cx| {
                this.panel.slot = None;
                this.panel.choosing = None;
                cx.notify();
            }));
        let card = div()
            .absolute()
            .top_0()
            .right(px(self.wide + 24.))
            .w(px(344.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(15.))
            .rounded(px(14.))
            .bg(rgb(ui().paper))
            .border_1()
            .border_color(rgb(ui().field))
            .shadow_lg()
            .occlude()
            .child(head.child(close))
            .child(div().rounded(px(9.)).bg(rgb(ui().slot)).child(Input::new(&form.name).appearance(false).text_size(px(13.))))
            .child(div().rounded(px(9.)).bg(rgb(ui().slot)).child(Textarea::new(&form.lore).appearance(false).text_size(px(13.))))
            .children(listed)
            .child(div().flex().gap(px(6.)).children(swatches))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ColorPicker::new(&form.picker).small().anchor(Anchor::TopLeft))
                    .child(div().flex_1().rounded(px(8.)).bg(rgb(ui().slot)).child(Input::new(&form.hex).appearance(false).small()))
                    .child(
                        small_button("placeholder", icon("percent", 17., if form.listing { ui().accent } else { ui().muted }), "Insert a placeholder")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let form = &mut this.panel.form;
                                form.listing = !form.listing;
                                if form.listing {
                                    form.search.clone().update(cx, |f, cx| {
                                        f.set_value("", window, cx);
                                        f.focus(window, cx);
                                    });
                                }
                                this.show_hits(cx);
                                cx.notify();
                            })),
                    ),
            )
            .when(form.failed, |d| d.child(small("Ourania cannot write this change yet. Change it in the text.".into()).text_color(rgb(ui().red))))
            .children(self.panel.choosing.as_ref().map(|key| self.symbols(key, cx)));
        Some(card)
    }
}

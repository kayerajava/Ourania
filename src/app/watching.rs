//! Shows what Claude Code does at this moment, here or in another program.

use std::path::Path;
use std::time::Duration;

use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::changes::Part;
use super::review::{CLAUDE, Whose, green};
use super::*;
use crate::live::{self, Live, Reader, Spot};
use crate::{claude, diff};

/// How often the steps are read.
const TICK: Duration = Duration::from_millis(300);

pub struct Watch {
    pub live: Live,
    reader: Reader,
    pub follow: bool,
    /// The tab that following opened last. It closes when Claude moves on.
    guest: Option<PathBuf>,
    spot: Option<Spot>,
    note: Option<SharedString>,
    busy: bool,
    /// Claude's name can only be placed once the text was drawn.
    settle: usize,
}

impl Watch {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        live::here();
        cx.spawn_in(window, async move |this, cx| {
            for tick in 1usize.. {
                cx.background_executor().timer(TICK).await;
                let going = this.update_in(cx, |this, window, cx| {
                    if tick % 16 == 0 {
                        live::here();
                        // A program in the terminal may have changed files while this window stayed in front.
                        let wrote = this.terminals.list.clone().iter().any(|t| t.update(cx, |t, _| std::mem::take(&mut t.busy)));
                        if wrote {
                            this.refresh(window, cx);
                        } else if this.part == Part::Git {
                            this.look_at_git(cx);
                        }
                    }
                    this.read_steps(window, cx)
                });
                if going.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.on_app_quit(|_, _| {
            live::leave();
            async {}
        })
        .detach();
        Self { live: Live::default(), reader: Reader::new(), follow: false, guest: None, spot: None, note: None, busy: false, settle: 0 }
    }
}

impl Ourania {
    fn read_steps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let steps = self.watch.reader.read();
        if steps.is_empty() {
            if self.watch.settle > 0 {
                self.watch.settle -= 1;
                cx.notify();
            }
            return;
        }
        self.watch.settle = 2;
        let mut wrote = false;
        for step in &steps {
            let Some(mut spot) = self.watch.live.take(step) else { continue };
            if spot.wrote {
                wrote = true;
                spot.line = self.arrived(&spot.path, window, cx);
            }
            self.watch.spot = Some(spot);
        }
        if wrote {
            self.reread(cx);
            self.look_at_git(cx);
        }
        if self.watch.follow {
            self.go_along(window, cx);
        }
        self.put_flag(cx);
        cx.notify();
    }

    /// Takes over a file that Claude wrote, and says where it changed.
    fn arrived(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let Ok((text, format)) = files::load(path) else { return 0 };
        let first = |old: &str| diff::hunks(old, &text).first().map_or(0, |h| h.new.start);
        let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) else {
            let before = self.watch.live.files.get(path).and_then(|f| f.before.clone()).flatten();
            return first(&before.unwrap_or_default());
        };
        let (line, editor) = (first(&tab.saved), tab.editor.clone());
        // Unsaved changes stay, saving them asks what to do.
        if !tab.dirty && tab.saved != text {
            (tab.saved, tab.format) = (text.clone(), format);
            self.put(&editor, &text, window, cx);
        }
        self.compare(&editor, cx);
        line
    }

    /// Goes to where Claude is without taking the keyboard away.
    fn go_along(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spot) = self.watch.spot.clone() else { return };
        if !spot.path.is_file() {
            return;
        }
        let focus = window.focused(cx);
        if !self.tabs.iter().any(|t| t.path == spot.path) {
            let changed = |this: &Self, path: &Path| this.watch.live.files.get(path).is_some_and(|f| f.before.is_some());
            let old = self.watch.guest.take().filter(|path| !changed(self, path));
            // A picture or another file that is no text is nothing to follow into.
            if files::load(&spot.path).is_err() {
                return;
            }
            self.open_file(spot.path.clone(), window, cx);
            if let Some(tab) = self.tabs.iter().find(|t| Some(&t.path) == old.as_ref() && !t.dirty) {
                let editor = tab.editor.clone();
                self.remove(&editor, window, cx);
            }
            self.watch.guest = Some(spot.path.clone());
        }
        if let Some(i) = self.tabs.iter().position(|t| t.path == spot.path) {
            if i != self.active {
                self.select(i, window, cx);
            }
            self.tabs[i].review = None;
            self.go_to_line(spot.line, window, cx);
        }
        if let Some(focus) = focus {
            focus.focus(window, cx);
        }
    }

    /// Marks the line that Claude is at.
    fn put_flag(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            let line = self.watch.spot.as_ref().filter(|s| s.path == tab.path).map(|s| s.line);
            if tab.marks.at.replace(line) != line {
                tab.editor.clone().update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// Claude's cursor with its name, where it is in this file.
    pub(super) fn flag(&self, tab: &Tab, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let line = tab.marks.at.get()?;
        let editor = tab.editor.read(cx);
        let (row, all) = (editor.row_bounds(line)?, editor.input_bounds());
        if row.origin.y < all.origin.y || row.bottom() > all.bottom() {
            return None;
        }
        let label = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(20.))
            .px(px(7.))
            .rounded(px(6.))
            .bg(rgb(CLAUDE))
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0x2B1108))
            .child("Claude");
        let bar = div().w(px(2.)).h(row.size.height).bg(rgb(CLAUDE));
        let at = point(row.right() - px(76.), row.origin.y);
        Some(deferred(anchored().position(at).child(div().flex().items_center().gap(px(0.)).child(bar).child(label))))
    }

    pub fn toggle_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch.follow = !self.watch.follow;
        if self.watch.follow {
            self.go_along(window, cx);
        }
        cx.notify();
    }

    fn connect(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.watch.busy {
            return;
        }
        self.watch.busy = true;
        self.watch.note = None;
        cx.spawn_in(window, async move |this, cx| {
            let work = async move { if on { live::write_plugin().and_then(|dir| claude::add_plugin(&dir)) } else { claude::remove_plugin() } };
            let done = cx.background_executor().spawn(work).await;
            this.update_in(cx, |this, window, cx| {
                this.watch.busy = false;
                match done {
                    Ok(()) => {
                        this.watch.note = on.then(|| "Connected. Claude Code sessions that you start from now on show up here.".into());
                        this.change("claude.connected", on, window, cx);
                    }
                    Err(why) => this.watch.note = Some(why.into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Opens a file from Claude's list, with its changes if there are any.
    fn open_touched(&mut self, path: PathBuf, changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file(path.clone(), window, cx);
        if self.tabs.get(self.active).is_some_and(|t| t.path == path) {
            self.review(changed.then_some(Whose::Claude), cx);
            self.put_flag(cx);
        }
    }

    /// Opens the first file that Claude changed.
    pub fn look_at_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_part(Part::Claude, cx);
        let first = self.watch.live.changed().next().map(|(path, _)| path.clone());
        if let Some(path) = first {
            self.open_touched(path, true, window, cx);
        }
    }

    pub fn keep_everything(&mut self, cx: &mut Context<Self>) {
        let all: Vec<_> = self.watch.live.changed().map(|(path, _)| path.clone()).collect();
        all.iter().for_each(|path| self.watch.live.keep(path));
        self.compare_all(cx);
        cx.notify();
    }

    pub fn claude_side(&self, cx: &mut Context<Self>) -> AnyElement {
        let live = &self.watch.live;
        let connected = self.settings.flag("claude.connected");
        let title = |text: String| div().flex_none().px(px(20.)).pt(px(12.)).pb(px(4.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(text);
        let mut list = div().id("claude-files").flex().flex_col().flex_1().min_h_0().pb(px(12.)).overflow_y_scroll();
        for (i, session) in live.sessions.values().enumerate() {
            let name = session.cwd.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let elsewhere = self.root.as_ref().is_none_or(|root| !session.cwd.starts_with(root) && !root.starts_with(&session.cwd));
            let cwd = session.cwd.clone();
            list = list.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(9.))
                    .px(px(20.))
                    .py(px(5.))
                    .child(icon("claude", 17., if session.doing.is_some() { CLAUDE } else { ui().muted }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                            .child(div().truncate().text_size(px(12.)).text_color(rgb(ui().muted)).child(session.doing.clone().unwrap_or_else(|| "Waits for you".into()))),
                    )
                    .when(elsewhere && cwd.is_dir(), |d| {
                        d.child(small_button(("go-there", i), icon("folder-open", 16., ui().muted), "Open this folder").on_click(cx.listener(move |this, _, _, cx| {
                            this.set_root(cwd.clone(), cx);
                        })))
                    }),
            );
        }
        let mut changed: Vec<_> = live.files.iter().filter(|(_, f)| f.before.is_some()).collect();
        let mut read: Vec<_> = live.files.iter().filter(|(_, f)| f.before.is_none()).collect();
        changed.sort_by_key(|(_, f)| !f.now);
        read.sort_by_key(|(_, f)| !f.now);
        if !changed.is_empty() {
            let all = div()
                .id("keep-everything")
                .cursor_pointer()
                .text_color(rgb(green()))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.opacity(0.8))
                .child("Keep all")
                .on_click(cx.listener(|this, _, _, cx| this.keep_everything(cx)));
            list = list.child(title("Changed".into()).flex().justify_between().child(all));
        }
        let dot = |now: bool| now.then(|| div().flex_none().size(px(7.)).rounded_full().bg(rgb(CLAUDE)));
        for (i, (path, file)) in changed.into_iter().enumerate() {
            let target = path.clone();
            let color = if matches!(file.before, Some(None)) { green() } else { review::amber() };
            list = list.child(
                self.file_line(("claude-changed", i), path, color)
                    .children(dot(file.now))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_touched(target.clone(), true, window, cx))),
            );
        }
        if !read.is_empty() {
            list = list.child(title("Read".into()));
        }
        for (i, (path, file)) in read.into_iter().enumerate() {
            let target = path.clone();
            list = list.child(
                self.file_line(("claude-read", i), path, ui().ink)
                    .children(dot(file.now))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_touched(target.clone(), false, window, cx))),
            );
        }
        let follow = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .mx(px(10.))
            .px(px(10.))
            .child(div().flex_1().child("Follow Claude"))
            .child(Switch::new("follow").checked(self.watch.follow).on_click(cx.listener(|this, _: &bool, window, cx| this.toggle_follow(window, cx))));
        let text = |text: SharedString| div().px(px(20.)).text_size(px(13.)).text_color(rgb(ui().muted)).child(text);
        let note = self.watch.note.clone().map(text);
        let card = (!connected).then(|| {
            let busy = self.watch.busy;
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(10.))
                .mx(px(10.))
                .mt(px(6.))
                .p(px(14.))
                .rounded(px(12.))
                .bg(rgb(ui().field))
                .text_size(px(13.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("See Claude Code at work"))
                .child("This adds a small plugin to Claude Code. It tells Ourania which files Claude reads and changes, in the terminal and in the Claude app. Nothing leaves this computer.")
                .child(
                    div()
                        .id("connect")
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(34.))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .bg(rgb(ui().accent))
                        .text_color(rgb(ui().paper))
                        .font_weight(FontWeight::SEMIBOLD)
                        .hover(|s| s.opacity(0.9))
                        .child(if busy { "Connecting" } else { "Connect Claude Code" })
                        .on_click(cx.listener(|this, _, window, cx| this.connect(true, window, cx))),
                )
        });
        let quiet = (connected && live.sessions.is_empty()).then(|| text("Start Claude Code anywhere on this computer and its files appear here.".into()));
        let off = connected.then(|| {
            div()
                .id("disconnect")
                .flex_none()
                .px(px(20.))
                .pt(px(8.))
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(rgb(ui().muted))
                .hover(|s| s.text_color(rgb(ui().ink)))
                .child(if self.watch.busy { "Working on it" } else { "Disconnect from Claude Code" })
                .on_click(cx.listener(|this, _, window, cx| this.connect(false, window, cx)))
        });
        div().flex().flex_col().flex_1().min_h_0().child(follow).children(card).children(note).children(quiet).child(list).children(off).into_any_element()
    }
}

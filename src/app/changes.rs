//! The list of files that changed since the last commit, and committing them.

use std::path::Path;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::review::{Whose, amber, green};
use super::*;
use crate::git::{self, Kind};
use palette::Entry;

/// What the left side shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Files,
    Git,
    Claude,
}

pub struct Repo {
    /// `None` for a folder that Git does not know.
    pub state: Option<git::State>,
    busy: bool,
    /// Something changed while Git was at work.
    again: bool,
    /// Files that stay out of the next commit.
    out: HashSet<PathBuf>,
    message: Entity<InputState>,
    committing: bool,
    note: Option<SharedString>,
    _watch: Subscription,
}

impl Repo {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        let message = cx.new(|cx| InputState::new(window, cx).placeholder("What did you change?"));
        let _watch = cx.subscribe_in(&message, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit(window, cx);
            }
        });
        Self { state: None, busy: false, again: false, out: HashSet::new(), message, committing: false, note: None, _watch }
    }

    pub fn kind(&self, path: &Path) -> Option<Kind> {
        let all = &self.state.as_ref()?.changes;
        all.binary_search_by(|c| c.path.as_path().cmp(path)).ok().map(|i| all[i].kind)
    }
}

pub fn color(kind: Kind) -> u32 {
    match kind {
        Kind::New => green(),
        Kind::Changed => amber(),
        Kind::Gone | Kind::Conflict => ui().red,
    }
}

impl Ourania {
    pub fn show_part(&mut self, part: Part, cx: &mut Context<Self>) {
        self.part = part;
        self.find.open = false;
        if part == Part::Git {
            self.look_at_git(cx);
        }
        cx.notify();
    }

    /// Asks Git again what is different.
    pub fn look_at_git(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        if self.repo.busy {
            self.repo.again = true;
            return;
        }
        self.repo.busy = true;
        let open: Vec<_> = self.tabs.iter().map(|t| t.path.clone()).collect();
        let old = self.repo.state.clone();
        cx.spawn(async move |this, cx| {
            let dir = root.clone();
            let state = cx.background_executor().spawn(async move { git::state(&dir, &open, old.as_ref()) }).await;
            this.update(cx, |this, cx| {
                this.repo.busy = false;
                let again = std::mem::take(&mut this.repo.again);
                if this.root.as_ref() == Some(&root) && this.repo.state != state {
                    this.repo.state = state;
                    this.compare_all(cx);
                    cx.notify();
                }
                if again || this.root.as_ref() != Some(&root) {
                    this.look_at_git(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &self.repo.state else { return };
        let message = self.repo.message.read(cx).value().trim().to_string();
        let picked: Vec<_> = state.changes.iter().map(|c| c.path.clone()).filter(|p| !self.repo.out.contains(p)).collect();
        if picked.is_empty() || self.repo.committing {
            return;
        }
        let unsaved = self.tabs.iter().find(|t| t.dirty && picked.contains(&t.path));
        let why = match (message.is_empty(), unsaved) {
            (true, _) => Some("Say what you changed first.".to_string()),
            (_, Some(tab)) => Some(format!("Save {} first, or its changes would be missing.", tab.name)),
            _ => None,
        };
        if why.is_some() {
            self.repo.note = why.map(Into::into);
            return cx.notify();
        }
        self.repo.committing = true;
        self.repo.note = None;
        let top = state.top.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_executor().spawn(async move { git::commit(&top, &message, &picked) }).await;
            this.update_in(cx, |this, window, cx| {
                this.repo.committing = false;
                match done {
                    Ok(()) => {
                        this.repo.out.clear();
                        this.repo.note = Some("Committed.".into());
                        this.repo.message.update(cx, |m, cx| m.set_value("", window, cx));
                    }
                    Err(why) => this.warn("Git did not make the commit", &why, window, cx),
                }
                this.look_at_git(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Lists the branches to change to another one.
    pub fn pick_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &self.repo.state else { return };
        let (top, now) = (state.top.clone(), state.branch.clone());
        cx.spawn_in(window, async move |this, cx| {
            let dir = top.clone();
            let names = cx.background_executor().spawn(async move { git::branches(&dir) }).await;
            this.update_in(cx, |this, window, cx| {
                let entries = names.into_iter().map(|name| {
                    let (top, about) = (top.clone(), if name == now { "In use" } else { "" });
                    Entry::new(name.clone(), about, move |this: &mut Ourania, window: &mut Window, cx: &mut Context<Ourania>| {
                        if this.unsaved() > 0 {
                            return this.warn("Save your files first", "Another branch has other versions of them.", window, cx);
                        }
                        match git::switch(&top, &name) {
                            Ok(()) => this.refresh(window, cx),
                            Err(why) => this.warn("Could not change the branch", &why, window, cx),
                        }
                    })
                });
                this.show_palette("Change to a branch", entries.collect(), window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Writes a file that was removed again.
    fn bring_back(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Some(text)) = self.repo.state.as_ref().and_then(|s| s.heads.get(&path)).cloned() else {
            return self.warn("Could not bring the file back", "It is no text, so use Git itself for it.", window, cx);
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let dir = path.parent().unwrap_or(&path).to_path_buf();
        match std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| files::create(&dir, &name, false, &text)) {
            Ok(path) => self.open_file(path, window, cx),
            Err(why) => self.warn(&format!("Could not bring {name} back"), &why, window, cx),
        }
        self.refresh(window, cx);
    }

    /// One file in a list on the left: its name, then its folder.
    pub fn file_line(&self, id: (&'static str, usize), path: &Path, color: u32) -> Stateful<Div> {
        let rel = files::relative(self.root.as_deref().unwrap_or(Path::new("")), path);
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
        let on = self.tabs.get(self.active).is_some_and(|t| t.path == path);
        div()
            .id(id)
            .group("line")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(30.))
            .mx(px(10.))
            .px(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .map(|d| if on { d.bg(rgb(ui().paper)) } else { d.hover(|s| s.bg(rgb(ui().field))) })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(7.))
                    .child(div().flex_none().max_w_full().truncate().text_color(rgb(color)).child(name.to_string()))
                    .child(div().min_w_0().truncate().text_size(px(12.)).text_color(rgb(ui().muted)).child(dir.to_string())),
            )
    }

    pub fn changes(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = |text: &'static str| div().px(px(20.)).text_size(px(13.)).text_color(rgb(ui().muted)).child(text).into_any_element();
        let Some(state) = &self.repo.state else {
            return note(if self.root.is_none() { "Open a folder first." } else { "This folder is in no Git repository." });
        };
        if state.changes.is_empty() {
            let said = self.repo.note.clone();
            return div().flex().flex_col().gap(px(6.)).children(said.map(|s| div().px(px(20.)).text_size(px(13.)).text_color(rgb(green())).child(s))).child(note("Nothing changed since the last commit.")).into_any_element();
        }
        let rows = state.changes.iter().take(git::MOST).enumerate().map(|(i, change)| {
            let (path, kind) = (change.path.clone(), change.kind);
            let (tick, on) = (path.clone(), !self.repo.out.contains(&path));
            let letter = match kind {
                Kind::New => "New",
                Kind::Changed => "",
                Kind::Gone => "Deleted",
                Kind::Conflict => "Conflict",
            };
            let check = Checkbox::new(("pick", i)).checked(on).on_click(cx.listener(move |this, on: &bool, _, cx| {
                if *on { this.repo.out.remove(&tick) } else { this.repo.out.insert(tick.clone()) };
                cx.notify();
            }));
            div()
                .flex()
                .flex_none()
                .items_center()
                .pl(px(18.))
                .child(check)
                .child(
                    self.file_line(("changed", i), &path, color(kind))
                        .flex_1()
                        .min_w_0()
                        .ml(px(2.))
                        .child(div().flex_none().text_size(px(12.)).text_color(rgb(color(kind))).child(letter))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if kind == Kind::Gone {
                                return this.ask_back(path.clone(), window, cx);
                            }
                            this.open_file(path.clone(), window, cx);
                            if this.tabs.get(this.active).is_some_and(|t| t.path == path) {
                                this.review(Some(Whose::Git), cx);
                            }
                        })),
                )
        });
        let count = state.changes.iter().filter(|c| !self.repo.out.contains(&c.path)).count();
        let label = match (self.repo.committing, count) {
            (true, _) => "Committing".to_string(),
            (_, 1) => "Commit 1 file".into(),
            _ => format!("Commit {count} files"),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(div().id("changes").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().children(rows))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(8.))
                    .px(px(10.))
                    .pt(px(10.))
                    .children(self.repo.note.clone().map(|n| div().px(px(10.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(n)))
                    .child(div().flex().items_center().h(px(36.)).px(px(4.)).rounded(px(10.)).bg(rgb(ui().field)).child(Input::new(&self.repo.message).appearance(false)))
                    .child(
                        div()
                            .id("commit")
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(36.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .bg(rgb(ui().accent))
                            .text_color(rgb(ui().paper))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(count == 0 || self.repo.committing, |d| d.opacity(0.5))
                            .hover(|s| s.opacity(0.9))
                            .child(label)
                            .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn ask_back(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let answer = window.prompt(PromptLevel::Info, &format!("{name} was deleted. Bring it back?"), Some("As it was at the last commit."), &["Bring it back", "Cancel"], cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update_in(cx, |this, window, cx| this.bring_back(path, window, cx)).ok();
            }
        })
        .detach();
    }
}

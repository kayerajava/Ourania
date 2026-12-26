//! What changed in a file: marks next to the text, and a view of the changes
//! where each one can be kept or taken back.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::Path;

use gpui_kit::component::diff::{Diff, DiffAnnotation, DiffFile, DiffHunkSeparator, DiffLinePosition, DiffMode, DiffSide, DiffState};
use gpui_kit::component::input::{LineDecoration, LineDecorationProvider};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::diff::{self, Hunk};

/// The color of Claude, wherever it shows up.
pub const CLAUDE: u32 = 0xD97757;

pub fn green() -> u32 {
    if ui().dark { 0x7CC48A } else { 0x2B7A3D }
}

pub fn amber() -> u32 {
    if ui().dark { 0xE0B15C } else { 0x9A6200 }
}

/// Which changes a view is about.
#[derive(Clone, Copy, PartialEq)]
pub enum Whose {
    /// Everything since the last commit.
    Git,
    /// What Claude did and the user did not look at yet.
    Claude,
}

/// The changes of one file, drawn next to its lines.
#[derive(Default)]
pub struct Marks {
    /// There is a version to compare with.
    known: Cell<bool>,
    git: RefCell<Vec<Hunk>>,
    claude: RefCell<Vec<Hunk>>,
    /// The line that Claude is at.
    pub at: Cell<Option<usize>>,
    run: Cell<usize>,
}

impl Marks {
    pub fn any(&self, whose: Whose) -> bool {
        !(if whose == Whose::Git { &self.git } else { &self.claude }).borrow().is_empty()
    }
}

impl LineDecorationProvider for Marks {
    fn line_decorations(&self, rows: Range<usize>, _: &App) -> Vec<LineDecoration> {
        let mut out = Vec::new();
        let inside = |lines: &Range<usize>| lines.start.max(rows.start)..lines.end.min(rows.end);
        for hunk in self.git.borrow().iter() {
            if hunk.new.is_empty() {
                out.push(LineDecoration::new(hunk.new.start.saturating_sub(1)).with_gutter_icon("ourania/gone.svg", rgb(ui().red).into()));
            }
            let color: Hsla = rgb(if hunk.old.is_empty() { green() } else { amber() }).into();
            out.extend(inside(&hunk.new).map(|row| LineDecoration::new(row).with_gutter_icon("ourania/bar.svg", color)));
        }
        for hunk in self.claude.borrow().iter() {
            let band = |color: u32| Hsla::from(rgb(color)).opacity(0.13);
            if hunk.new.is_empty() {
                out.push(LineDecoration::new(hunk.new.start.saturating_sub(1)).with_background(band(ui().red)));
            }
            out.extend(inside(&hunk.new).map(|row| LineDecoration::new(row).with_background(band(green()))));
        }
        out.extend(self.at.get().map(|row| LineDecoration::new(row).with_background(Hsla::from(rgb(CLAUDE)).opacity(0.16))));
        out
    }

    fn has_gutter_icons(&self) -> bool {
        self.known.get()
    }
}

/// The view of the changes in place of the text.
pub struct Review {
    pub whose: Whose,
    state: Entity<DiffState>,
    /// The text from before, `None` when there was no file.
    base: Option<String>,
    hunks: Vec<Hunk>,
}

/// A name for the comparison, only its end matters for the colors.
fn alias(path: &Path) -> String {
    format!("file.{}", path.extension().unwrap_or_default().to_string_lossy())
}

fn parse(path: &Path, base: Option<&str>, now: &str) -> Vec<DiffFile> {
    let files = DiffFile::parse(&diff::patch(&alias(path), base, Some(now))).unwrap_or_default();
    files.into_iter().map(|file| file.with_language(files::language(path))).collect()
}

fn word(id: impl Into<ElementId>, label: impl Into<SharedString>, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(26.))
        .px(px(9.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .hover(|s| s.bg(rgb(ui().field)))
        .child(label.into())
}

impl Ourania {
    /// The version to compare with. The outer `None` means that there is none.
    fn base(&self, whose: Whose, path: &Path) -> Option<Option<String>> {
        match whose {
            Whose::Git => self.repo.state.as_ref()?.heads.get(path).cloned(),
            Whose::Claude => self.watch.live.files.get(path)?.before.clone(),
        }
    }

    /// Looks again at what is different in a file.
    pub fn compare(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| &t.editor == editor) else { return };
        let (marks, text) = (tab.marks.clone(), editor.read(cx).value());
        // A file that Git does not know is new as a whole, which needs no marks.
        let (git, claude) = (self.base(Whose::Git, &tab.path).flatten(), self.base(Whose::Claude, &tab.path));
        marks.known.set(git.is_some());
        marks.run.set(marks.run.get() + 1);
        let (run, editor) = (marks.run.get(), editor.clone());
        cx.spawn(async move |this, cx| {
            let work = async move {
                let git = git.map(|old| diff::hunks(&old, &text)).unwrap_or_default();
                (git, claude.map(|old| diff::hunks(&old.unwrap_or_default(), &text)).unwrap_or_default())
            };
            let (git, claude) = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                if marks.run.get() != run {
                    return;
                }
                *marks.git.borrow_mut() = git;
                *marks.claude.borrow_mut() = claude;
                editor.update(cx, |_, cx| cx.notify());
                this.renew(&editor, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn compare_all(&mut self, cx: &mut Context<Self>) {
        let editors: Vec<_> = self.tabs.iter().map(|t| t.editor.clone()).collect();
        editors.iter().for_each(|editor| self.compare(editor, cx));
    }

    /// Fills an open view of the changes again.
    fn renew(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let Some(i) = self.tabs.iter().position(|t| &t.editor == editor && t.review.is_some()) else { return };
        let whose = self.tabs[i].review.as_ref().unwrap().whose;
        let base = self.base(whose, &self.tabs[i].path);
        let tab = &mut self.tabs[i];
        // The last change was kept, taken back or committed.
        let (Some(base), true) = (base, tab.marks.any(whose)) else { return tab.review = None };
        let text = editor.read(cx).value();
        let files = parse(&tab.path, base.as_deref(), &text);
        let review = tab.review.as_mut().unwrap();
        review.hunks = diff::hunks(base.as_deref().unwrap_or_default(), &text);
        review.base = base;
        review.state.update(cx, |state, cx| state.set_files(files, cx));
    }

    /// Shows the changes of the active file, or its text again.
    pub fn review(&mut self, whose: Option<Whose>, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let base = whose.and_then(|whose| Some((whose, self.base(whose, &tab.path)?)));
        let split = self.settings.flag("diff.split");
        let tab = &mut self.tabs[self.active];
        tab.review = base.map(|(whose, base)| {
            let text = tab.editor.read(cx).value();
            let files = parse(&tab.path, base.as_deref(), &text);
            let state = cx.new(|cx| DiffState::new(files, cx).with_mode(if split { DiffMode::Split } else { DiffMode::Unified }));
            Review { whose, state, hunks: diff::hunks(base.as_deref().unwrap_or_default(), &text), base }
        });
        cx.notify();
    }

    /// Opens the changes of the active file, those of Claude if there are any.
    pub fn toggle_review(&mut self, _: &ShowChanges, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let whose = if tab.marks.any(Whose::Claude) { Whose::Claude } else { Whose::Git };
        self.review(tab.review.is_none().then_some(whose), cx);
    }

    /// Puts one change, or all of them, back to how it was.
    fn take_back(&mut self, nth: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let Some(review) = &tab.review else { return };
        let (editor, dirty, path) = (tab.editor.clone(), tab.dirty, tab.path.clone());
        let new = match (nth, &review.base) {
            // There was no file, so the way back is to remove it.
            (None, None) => return self.delete(path, window, cx),
            (None, Some(base)) => base.clone(),
            (Some(nth), base) => {
                let Some(hunk) = review.hunks.get(nth).cloned() else { return };
                diff::swap(&editor.read(cx).value(), hunk.new, base.as_deref().unwrap_or_default(), hunk.old)
            }
        };
        self.put(&editor, &new, window, cx);
        // Without other changes in the file it can go to the disk at once.
        if !dirty {
            self.save_tab(&editor, false, window, cx);
        }
        self.compare(&editor, cx);
    }

    /// Agrees with one change of Claude, or with all of them.
    pub fn keep(&mut self, nth: Option<usize>, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let Some(review) = &tab.review else { return };
        let (path, editor, text) = (tab.path.clone(), tab.editor.clone(), tab.editor.read(cx).value());
        let hunk = nth.and_then(|nth| review.hunks.get(nth)).cloned();
        match hunk {
            Some(hunk) if review.hunks.len() > 1 => {
                let base = diff::swap(review.base.as_deref().unwrap_or_default(), hunk.old, &text, hunk.new);
                if let Some(file) = self.watch.live.files.get_mut(&path) {
                    file.before = Some(Some(base));
                }
            }
            _ => self.watch.live.keep(&path),
        }
        self.compare(&editor, cx);
    }

    /// The line above the changes.
    pub fn review_head(&self, review: &Review, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (added, removed) = diff::count(&review.hunks);
        let claude = review.whose == Whose::Claude;
        let split = self.settings.flag("diff.split");
        let go = |id: &'static str, glyph, tip, next: bool| {
            let state = review.state.clone();
            small_button(id, icon(glyph, 16., ui().muted), tip).on_click(move |_, _, cx| {
                state.update(cx, |state, cx| if next { state.next_change(cx) } else { state.previous_change(cx) });
            })
        };
        let state = review.state.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(48.))
            .pl(px(24.))
            .pr(px(12.))
            .text_size(px(13.))
            .children(claude.then(|| icon("claude", 16., CLAUDE)))
            .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(if claude { "Changes by Claude" } else { "Changes since the last commit" }))
            .child(div().flex_none().text_color(rgb(green())).child(format!("+{added}")))
            .child(div().flex_none().text_color(rgb(ui().red)).child(format!("-{removed}")))
            .child(div().flex_1())
            .child(go("change-back", "chevron-up", "Change above", false))
            .child(go("change-next", "chevron-down", "Change below", true))
            .child(small_button("change-split", icon("split", 16., if split { ui().accent } else { ui().muted }), "Before and after side by side").on_click(
                cx.listener(move |this, _, window, cx| {
                    state.update(cx, |state, cx| state.set_mode(if split { DiffMode::Unified } else { DiffMode::Split }, cx));
                    this.change("diff.split", !split, window, cx);
                }),
            ))
            .children(claude.then(|| word("keep-all", "Keep all", green()).on_click(cx.listener(|this, _, _, cx| this.keep(None, cx)))))
            .when(!review.hunks.is_empty(), |d| {
                d.child(word("back-all", "Take all back", ui().red).on_click(cx.listener(|this, _, window, cx| this.take_back(None, window, cx))))
            })
            .child(small_button("review-close", icon("close", 16., ui().muted), "Back to the text (Ctrl Shift D)").on_click(cx.listener(|this, _, _, cx| this.review(None, cx))))
    }

    /// The changes with buttons below each one.
    pub(super) fn review_body(&self, tab: &Tab, review: &Review, cx: &mut Context<Self>) -> AnyElement {
        if review.hunks.is_empty() {
            return div().flex().flex_1().items_center().justify_center().text_color(rgb(ui().muted)).child("Nothing is different.").into_any_element();
        }
        let name = alias(&tab.path);
        let notes = review.hunks.iter().enumerate().map(|(i, hunk)| {
            let (side, line) = if hunk.new.is_empty() { (DiffSide::Original, hunk.old.end) } else { (DiffSide::Modified, hunk.new.end) };
            DiffAnnotation::line(("change", i), DiffLinePosition::new(name.clone(), side, line))
        });
        let (view, claude) = (cx.entity(), review.whose == Whose::Claude);
        let font = self.settings.number("editor.font_size");
        let look = Diff::new(&review.state)
            .header_visible(false)
            .hunk_separator(DiffHunkSeparator::Simple)
            .annotations(notes)
            .render_annotation(move |note, window, _| {
                let ElementId::NamedInteger(_, nth) = note.id().clone() else { return div() };
                let nth = nth as usize;
                let back = window.listener_for(&view, move |this, _: &ClickEvent, window, cx| this.take_back(Some(nth), window, cx));
                let keep = window.listener_for(&view, move |this, _: &ClickEvent, _, cx| this.keep(Some(nth), cx));
                div()
                    .flex()
                    .justify_end()
                    .gap(px(2.))
                    .px(px(12.))
                    .my(px(-13.))
                    .font_family("Inter")
                    .children(claude.then(|| word(("keep", nth), "Keep", green()).on_click(keep)))
                    .child(word(("back", nth), "Take back", ui().red).on_click(back))
            })
            .size_full()
            .border_0()
            .text_size(px(font));
        div().flex_1().min_h_0().px(px(8.)).pb(px(10.)).child(look).into_any_element()
    }
}

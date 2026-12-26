//! Searches the text of every file in the folder, in place of the file list.

use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::files::Hit;

const MOST: usize = 500;

pub struct Find {
    pub open: bool,
    input: Entity<InputState>,
    case: bool,
    found: Vec<(PathBuf, Vec<Hit>)>,
    /// Counts the searches, so that an old one cannot replace a newer one.
    run: usize,
    /// The words that `found` belongs to.
    done: String,
    _watch: Subscription,
}

impl Find {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search in all files"));
        let _watch = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.search_text(cx),
            InputEvent::PressEnter { .. } => {
                if let Some((path, at)) = this.find.found.first().map(|(path, hits)| (path.clone(), hits[0].at.clone())) {
                    this.open_hit(path, at, window, cx);
                }
            }
            _ => {}
        });
        Self { open: false, input, case: false, found: Vec::new(), run: 0, done: String::new(), _watch }
    }
}

impl Find {
    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }
}

impl Ourania {
    /// Starts a search, with the words that are selected in the text.
    pub fn find_text(&mut self, _: &FindText, window: &mut Window, cx: &mut Context<Self>) {
        if self.root.is_none() {
            return;
        }
        self.find.open = true;
        let picked = self.tabs.get(self.active).map(|t| t.editor.read(cx).selected_value().to_string());
        let picked = picked.filter(|text| !text.trim().is_empty() && !text.contains('\n'));
        self.find.input.update(cx, |input, cx| {
            if let Some(text) = picked {
                input.set_value(text, window, cx);
            }
            input.focus(window, cx);
            let end = input.value().len();
            input.set_selected_range(0..end, cx);
        });
        self.search_text(cx);
    }

    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = false;
        self.focus_text(window, cx);
        cx.notify();
    }

    fn search_text(&mut self, cx: &mut Context<Self>) {
        self.find.run += 1;
        let (run, case, query) = (self.find.run, self.find.case, self.find.input.read(cx).value().to_string());
        // What is not saved yet counts too.
        let open: HashMap<PathBuf, String> =
            self.tabs.iter().filter(|t| t.dirty).map(|t| (t.path.clone(), t.editor.read(cx).value().to_string())).collect();
        let files = self.files.clone();
        cx.spawn(async move |this, cx| {
            // Waits until the typing pauses.
            cx.background_executor().timer(Duration::from_millis(120)).await;
            if !this.read_with(cx, |this, _| this.find.run == run).unwrap_or(false) {
                return;
            }
            let words = query.clone();
            let work = async move {
                let (mut out, mut left) = (Vec::new(), MOST);
                for path in files {
                    if left == 0 || words.trim().is_empty() {
                        break;
                    }
                    let Some(text) = open.get(&path).cloned().or_else(|| Some(files::load(&path).ok()?.0)) else { continue };
                    let hits = files::grep(&text, &words, case, left);
                    left -= hits.len();
                    if !hits.is_empty() {
                        out.push((path, hits));
                    }
                }
                out
            };
            let found = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                if this.find.run == run {
                    this.find.found = found;
                    this.find.done = query;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open_hit(&mut self, path: PathBuf, at: std::ops::Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file(path.clone(), window, cx);
        let Some(tab) = self.tabs.get(self.active).filter(|t| t.path == path) else { return };
        tab.editor.clone().update(cx, |editor, cx| {
            // The file may have changed after the search.
            let text = editor.value();
            if text.get(at.clone()).is_none() {
                return;
            }
            let line = text[..at.start].matches('\n').count();
            let column = text[..at.start].rsplit('\n').next().map_or(0, |l| l.chars().count());
            let place = gpui_kit::component::input::Position::new(line as u32, column as u32);
            editor.unfold_at(place, cx);
            editor.set_cursor_position(place, window, cx);
            editor.set_selected_range(at, cx);
        });
    }

    pub fn found(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let field = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(36.))
            .mx(px(10.))
            .mb(px(8.))
            .pl(px(12.))
            .pr(px(5.))
            .rounded(px(10.))
            .bg(rgb(ui().field))
            .child(icon("search", 17., ui().muted))
            .child(div().flex_1().min_w_0().child(Input::new(&self.find.input).appearance(false)))
            .child(
                div()
                    .id("find-case")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(26.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if self.find.case { ui().accent } else { ui().muted }))
                    .when(self.find.case, |d| d.bg(rgb(ui().tint)))
                    .hover(|s| s.bg(rgb(ui().tint)))
                    .child("Aa")
                    .tooltip(|window, cx| Tooltip::new("Tell capital letters apart").build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.find.case = !this.find.case;
                        this.search_text(cx);
                    })),
            )
            .child(
                small_button("find-close", icon("close", 16., ui().muted), "Back to the files (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            );
        let count: usize = self.find.found.iter().map(|(_, hits)| hits.len()).sum();
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let line = match (self.find.done.trim().is_empty(), count) {
            (true, _) => "Type what you are looking for.".into(),
            (_, 0) => "No file has these words.".into(),
            (_, MOST) => format!("The first {MOST} results"),
            _ => format!("{count} result{} in {} file{}", s(count), self.find.found.len(), s(self.find.found.len())),
        };
        let root = self.root.clone().unwrap_or_default();
        let here = self.tabs.get(self.active).map(|t| (&t.path, t.cursor.0 as usize));
        let mut rows = Vec::new();
        for (i, (path, hits)) in self.find.found.iter().enumerate() {
            let rel = files::relative(&root, path);
            rows.push(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .mt(px(4.))
                    .px(px(20.))
                    .child(icon("file", 16., ui().muted))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(rel))
                    .child(div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child(hits.len().to_string()))
                    .into_any_element(),
            );
            for (n, hit) in hits.iter().enumerate() {
                let (target, at) = (path.clone(), hit.at.clone());
                let look = HighlightStyle { background_color: Some(rgb(ui().tint).into()), ..Default::default() };
                let on = here == Some((path, hit.line));
                rows.push(
                    div()
                        .id(SharedString::from(format!("hit-{i}-{n}")))
                        .flex_none()
                        .h(px(26.))
                        .line_height(px(26.))
                        .mx(px(10.))
                        .pl(px(34.))
                        .pr(px(8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .truncate()
                        .text_size(px(12.5))
                        .font_family(SharedString::from(self.settings.text_of("editor.font_family").to_string()))
                        .map(|d| if on { d.bg(rgb(ui().paper)) } else { d.hover(|s| s.bg(rgb(ui().field))) })
                        .child(StyledText::new(hit.shown.clone()).with_highlights([(hit.mark.clone(), look)]))
                        .on_click(cx.listener(move |this, _, window, cx| this.open_hit(target.clone(), at.clone(), window, cx)))
                        .into_any_element(),
                );
            }
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(field)
            .child(div().flex_none().px(px(20.)).pb(px(4.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(line))
            .child(div().id("found").flex().flex_col().flex_1().min_h_0().pb(px(12.)).overflow_y_scroll().children(rows))
    }
}

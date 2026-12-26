//! What the window shows while no file is open.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use palette::Entry;

/// The keys worth knowing first.
const KEYS: [(&str, &str); 6] = [
    ("Find a file", "Ctrl P"),
    ("Find a command", "Ctrl Shift P"),
    ("Search in all files", "Ctrl Shift F"),
    ("Ask Claude", "Ctrl Shift A"),
    ("Terminal", "Ctrl J"),
    ("Two files side by side", "Ctrl \\"),
];

fn name_of(dir: &std::path::Path) -> String {
    dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy().into_owned()
}

impl Ourania {
    /// Lists the folders from before, and a way to any other one.
    pub fn switch_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let recent = settings::recent().into_iter().filter(|dir| Some(dir) != self.root.as_ref());
        let mut entries = vec![Entry::new("Open another folder", "Ctrl O", |this, window, cx| this.pick_folder(&OpenFolder, window, cx))];
        entries.extend(recent.map(|dir| {
            let about = dir.parent().unwrap_or(&dir).to_string_lossy().into_owned();
            Entry::new(name_of(&dir), about, move |this, _, cx| this.set_root(dir.clone(), cx))
        }));
        self.show_palette("Open a folder", entries, window, cx);
    }

    pub fn welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let head = |text: &'static str| div().pb(px(6.)).text_size(px(12.)).text_color(rgb(ui().muted)).child(text);
        let row = |id: (&'static str, usize)| {
            div().id(id).flex().items_center().gap(px(10.)).h(px(34.)).mx(px(-10.)).px(px(10.)).rounded(px(8.)).cursor_pointer().hover(|s| s.bg(rgb(ui().slot)))
        };
        let brand = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(mark(54.))
            .child(
                div()
                    .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).child("Ourania"))
                    .child(div().text_color(rgb(ui().muted)).child("Write code and see what Claude changes in it.")),
            );
        let left = match &self.root {
            None => {
                let recent = settings::recent();
                let some = !recent.is_empty();
                let rows = recent.into_iter().take(6).enumerate().map(|(i, dir)| {
                    let above = dir.parent().unwrap_or(&dir).to_string_lossy().into_owned();
                    row(("recent", i))
                        .child(icon("folder", 17., ui().folder))
                        .child(div().flex_none().max_w(px(200.)).truncate().child(name_of(&dir)))
                        .child(div().min_w_0().truncate().text_size(px(12.)).text_color(rgb(ui().muted)).child(above))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_root(dir.clone(), cx)))
                });
                div()
                    .child(head("Start"))
                    .child(row(("start", 0)).child(icon("folder-open", 17., ui().accent)).child("Open a folder").on_click(cx.listener(|this, _, window, cx| this.pick_folder(&OpenFolder, window, cx))))
                    .child(row(("start", 1)).child(icon("claude", 17., review::CLAUDE)).child("See Claude Code at work").on_click(cx.listener(|this, _, _, cx| this.show_part(Part::Claude, cx))))
                    .child(row(("start", 2)).child(icon("settings", 17., ui().muted)).child("Settings").on_click(cx.listener(|this, _, window, cx| this.toggle_options(&OpenSettings, window, cx))))
                    .children(some.then(|| head("Folders from before").pt(px(18.))))
                    .children(rows)
            }
            Some(_) => {
                let changed = self.repo.state.as_ref().map_or(0, |s| s.changes.len());
                let label = if changed == 1 { "1 changed file".to_string() } else { format!("{changed} changed files") };
                div()
                    .child(head("Start"))
                    .child(row(("start", 0)).child(icon("search", 17., ui().accent)).child("Find a file").on_click(cx.listener(|this, _, window, cx| this.find_file(window, cx))))
                    .child(row(("start", 1)).child(icon("file-add", 17., ui().accent)).child("New file").on_click(cx.listener(|this, _, window, cx| this.make(Make::File, window, cx))))
                    .child(row(("start", 2)).child(icon("claude", 17., review::CLAUDE)).child("Ask Claude about this folder").on_click(cx.listener(|this, _, window, cx| this.start_prompt(window, cx))))
                    .child(row(("start", 3)).child(icon("terminal", 17., ui().accent)).child("Open the terminal").on_click(cx.listener(|this, _, window, cx| this.toggle_terminal(&ShowTerminal, window, cx))))
                    .children((changed > 0).then(|| row(("start", 4)).child(icon("git", 17., ui().accent)).child(label).on_click(cx.listener(|this, _, _, cx| this.show_part(Part::Git, cx)))))
            }
        };
        let keys = KEYS.iter().map(|(name, keys)| {
            div().flex().items_center().justify_between().h(px(34.)).child(*name).child(div().text_size(px(12.)).text_color(rgb(ui().muted)).child(*keys))
        });
        let right = div().child(head("Shortcuts")).children(keys);
        let page = div()
            .flex()
            .flex_col()
            .w(px(620.))
            .max_w_full()
            .p(px(24.))
            .gap(px(36.))
            .child(brand)
            .child(div().flex().gap(px(56.)).child(left.flex_1().min_w_0()).child(right.flex_none().w(px(210.))));
        div().id("welcome").flex().flex_1().min_h_0().items_center().justify_center().overflow_y_scroll().child(page).into_any_element()
    }
}

//! New files, new names and the right-click menus.

use std::path::Path;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::menu;

#[derive(Clone, PartialEq)]
pub enum Make {
    File,
    Folder,
    Menu,
    /// Another name for this one.
    Rename(PathBuf),
}

/// The name that is being typed in the file list.
pub struct Naming {
    pub dir: PathBuf,
    pub make: Make,
    input: Entity<InputState>,
    failed: Option<String>,
    _watch: Subscription,
}

type Do = fn(&mut Ourania, PathBuf, &mut Window, &mut Context<Ourania>);

fn entry(view: &Entity<Ourania>, window: &Window, label: &'static str, path: &Path, run: Do) -> PopupMenuItem {
    let path = path.to_path_buf();
    PopupMenuItem::new(label).on_click(window.listener_for(view, move |this, _: &ClickEvent, window, cx| run(this, path.clone(), window, cx)))
}

const REVEAL: &str = if cfg!(windows) {
    "Show in Explorer"
} else if cfg!(target_os = "macos") {
    "Show in Finder"
} else {
    "Show in the file manager"
};

/// The entries that files and tabs share.
fn paths(menu: PopupMenu, view: &Entity<Ourania>, path: &Path, window: &Window) -> PopupMenu {
    menu.item(entry(view, window, "Copy path", path, |_, path, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(path.to_string_lossy().into_owned()));
    }))
    .item(entry(view, window, "Copy relative path", path, |this, path, _, cx| {
        let root = this.root.clone().unwrap_or_default();
        cx.write_to_clipboard(ClipboardItem::new_string(files::relative(&root, &path)));
    }))
    .item(entry(view, window, REVEAL, path, |_, path, _, cx| cx.reveal_path(&path)))
}

/// The menu for a row of the file list.
pub fn row_menu(menu: PopupMenu, view: &Entity<Ourania>, path: &Path, folder: bool, open: bool, window: &Window) -> PopupMenu {
    let item = |label, run: Do| entry(view, window, label, path, run);
    let menu = if folder {
        menu.item(item("New file", |this, path, window, cx| this.name(path, Make::File, window, cx)))
            .item(item("New folder", |this, path, window, cx| this.name(path, Make::Folder, window, cx)))
            .item(item("New DeluxeMenus menu", |this, path, window, cx| this.name(path, Make::Menu, window, cx)))
            .separator()
    } else {
        let menu = menu
            .item(item("Open", |this, path, window, cx| this.open_file(path, window, cx)))
            .item(item("Open beside this one", |this, path, window, cx| this.open_beside(path, window, cx)));
        let menu = if open {
            menu.item(item("Close", |this, path, window, cx| this.close_where(|t| t.path == path, window, cx)))
                .item(item("Close everything else", |this, path, window, cx| this.close_others(path, window, cx)))
        } else {
            menu
        };
        menu.separator().item(item("Duplicate", |this, path, window, cx| match files::duplicate(&path) {
            Ok(copy) => {
                this.reread(cx);
                this.open_file(copy, window, cx);
            }
            Err(why) => this.warn("Could not copy the file", &why, window, cx),
        }))
    };
    let menu = menu
        .item(item("Rename", |this, path, window, cx| {
            this.name(path.parent().unwrap_or(&path).to_path_buf(), Make::Rename(path.clone()), window, cx)
        }))
        .item(item("Delete", Ourania::delete).danger())
        .separator();
    paths(menu, view, path, window)
}

/// The menu for the empty part of the file list.
pub fn root_menu(menu: PopupMenu, view: &Entity<Ourania>, root: &Path, window: &Window) -> PopupMenu {
    let item = |label, run: Do| entry(view, window, label, root, run);
    menu.item(item("New file", |this, path, window, cx| this.name(path, Make::File, window, cx)))
        .item(item("New folder", |this, path, window, cx| this.name(path, Make::Folder, window, cx)))
        .item(item("New DeluxeMenus menu", |this, path, window, cx| this.name(path, Make::Menu, window, cx)))
        .separator()
        .item(item("Close all folders", |this, _, _, cx| {
            this.open.clear();
            this.reread(cx);
        }))
        .item(item(REVEAL, |_, path, _, cx| cx.reveal_path(&path)))
}

/// The menu for a tab.
pub fn tab_menu(menu: PopupMenu, view: &Entity<Ourania>, path: &Path, window: &Window) -> PopupMenu {
    let item = |label, run: Do| entry(view, window, label, path, run);
    let menu = menu
        .item(item("Close", |this, path, window, cx| this.close_where(|t| t.path == path, window, cx)))
        .item(item("Close everything else", |this, path, window, cx| this.close_others(path, window, cx)))
        .item(item("Close tabs to the right", |this, path, window, cx| {
            let from = this.tabs.iter().position(|t| t.path == path).unwrap_or(usize::MAX);
            let right: HashSet<PathBuf> = this.tabs.iter().skip(from.saturating_add(1)).map(|t| t.path.clone()).collect();
            this.close_where(|t| right.contains(&t.path), window, cx)
        }))
        .item(item("Close saved tabs", |this, _, window, cx| this.close_where(|t| !t.dirty, window, cx)))
        .item(item("Close all tabs", |this, _, window, cx| this.close_where(|_| true, window, cx)))
        .separator();
    let menu = paths(menu, view, path, window);
    menu.item(item("Show in the file list", |this, path, _, cx| {
        this.unfold(&path);
        cx.notify();
    }))
}

impl Ourania {
    fn close_others(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.select(i, window, cx);
        }
        self.close_where(|t| t.path != path, window, cx);
    }

    /// Reads the file list again.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        self.rows = files::rows(&root, &self.open);
        cx.spawn(async move |this, cx| {
            let dir = root.clone();
            let found = cx.background_executor().spawn(async move { files::index(&dir) }).await;
            this.update(cx, |this, cx| {
                if this.root.as_ref() == Some(&root) {
                    this.files = found;
                    this.search(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Asks for the name of something new, next to the open file if that is in
    /// the folder.
    pub fn make(&mut self, make: Make, window: &mut Window, cx: &mut Context<Self>) {
        let near = self.tabs.get(self.active).and_then(|t| t.path.parent());
        let near = near.filter(|dir| self.root.as_ref().is_some_and(|root| dir.starts_with(root))).map(Path::to_path_buf);
        let dir = near.or_else(|| self.root.clone()).unwrap_or_default();
        self.name(dir, make, window, cx)
    }

    pub fn rename_active(&mut self, _: &Rename, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.tabs.get(self.active).map(|t| t.path.clone()) else { return };
        // Only the file list has a field for the name.
        if let Some(dir) = path.parent().filter(|dir| self.root.as_ref().is_some_and(|root| dir.starts_with(root))) {
            self.unfold(&path);
            self.name(dir.to_path_buf(), Make::Rename(path.clone()), window, cx)
        }
    }

    /// Asks for a name inside the file list.
    pub fn name(&mut self, dir: PathBuf, make: Make, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = &self.root else { return self.pick_folder(&OpenFolder, window, cx) };
        if dir != *root {
            self.open.insert(dir.clone());
        }
        self.rows = files::rows(root, &self.open);
        self.find.open = false;
        self.hits.clear();
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        let old = match &make {
            Make::Rename(path) => path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            _ => String::new(),
        };
        let hint = match make {
            Make::Folder => "Folder name",
            Make::Menu => "Menu name",
            _ => "File name",
        };
        // The part before the extension is what people want to change.
        let stem = old.rfind('.').filter(|i| *i > 0).unwrap_or(old.len());
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(old));
        let _watch = cx.subscribe_in(&input, window, |this, input, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.named(window, cx),
            InputEvent::Change => {
                if let Some(naming) = &mut this.naming {
                    naming.failed = None;
                    cx.notify();
                }
            }
            InputEvent::Blur if this.naming.as_ref().is_some_and(|n| n.input == *input) => {
                this.naming = None;
                cx.notify();
            }
            _ => {}
        });
        self.naming = Some(Naming { dir, make, input: input.clone(), failed: None, _watch });
        // The menu gives the focus back when it closes, so this has to wait.
        cx.defer_in(window, move |_, window, cx| {
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.set_selected_range(0..stem, cx);
            })
        });
        cx.notify();
    }

    fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = &mut self.naming else { return };
        let name = naming.input.read(cx).value().trim().to_string();
        let done = match &naming.make {
            Make::Rename(old) if old.file_name().is_some_and(|n| *n == *name) => Ok(old.clone()),
            Make::Rename(old) => files::rename(old, &name),
            Make::Folder => files::create(&naming.dir, &name, true, ""),
            Make::File => files::create(&naming.dir, &name, false, ""),
            Make::Menu => {
                let stem = name.trim_end_matches(".yml").trim_end_matches(".yaml").trim();
                let file = if stem.is_empty() { String::new() } else { format!("{stem}.yml") };
                files::create(&naming.dir, &file, false, &menu::new(stem))
            }
        };
        let path = match done {
            Ok(path) => path,
            Err(why) => {
                naming.failed = Some(why);
                return cx.notify();
            }
        };
        match self.naming.take().unwrap().make {
            Make::Rename(old) => {
                // Open files keep their tabs, also those inside a folder.
                for tab in &mut self.tabs {
                    if let Ok(rest) = tab.path.strip_prefix(&old) {
                        tab.path = if rest.as_os_str().is_empty() { path.clone() } else { path.join(rest) };
                        tab.name = tab.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into();
                        tab.cursor = (u32::MAX, 0);
                    }
                }
                let moved = |p: &PathBuf| p.strip_prefix(&old).ok().map(|r| if r.as_os_str().is_empty() { path.clone() } else { path.join(r) });
                let editors: Vec<_> = self.tabs.iter().map(|t| t.editor.clone()).collect();
                editors.iter().for_each(|editor| self.track(editor, cx));
                self.open = self.open.iter().map(|p| moved(p).unwrap_or_else(|| p.clone())).collect();
                self.reread(cx);
                self.focus.focus(window, cx);
            }
            Make::Folder => {
                self.open.insert(path);
                self.reread(cx);
                self.focus.focus(window, cx);
            }
            Make::File | Make::Menu => {
                self.reread(cx);
                self.open_file(path, window, cx);
            }
        }
    }

    pub fn delete(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let detail = "You can bring it back from the recycle bin.";
        let answer = window.prompt(PromptLevel::Warning, &format!("Delete {name}?"), Some(detail), &["Delete", "Cancel"], cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let target = path.clone();
            let done = cx.background_executor().spawn(async move { files::recycle(&target) }).await;
            this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(()) => {
                        // A tab with changes stays, its text is all that is left.
                        let gone: Vec<_> = this.tabs.iter().filter(|t| !t.dirty && t.path.starts_with(&path)).map(|t| t.editor.clone()).collect();
                        gone.iter().for_each(|editor| this.remove(editor, window, cx));
                    }
                    Err(why) => this.warn(&format!("Could not delete {name}"), &why, window, cx),
                }
                this.reread(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The rows of the file list with the field for a name among them.
    pub fn tree(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let naming = self.naming.as_ref();
        let new_in = naming.filter(|n| !matches!(n.make, Make::Rename(_))).map(|n| &n.dir);
        if new_in.is_some() && new_in == self.root.as_ref() {
            out.push(self.name_row(0, cx));
        }
        for (i, row) in self.rows.iter().enumerate() {
            if naming.is_some_and(|n| n.make == Make::Rename(row.path.clone())) {
                out.push(self.name_row(row.depth, cx));
            } else {
                out.push(self.row(i, row, None, cx).into_any_element());
            }
            if new_in == Some(&row.path) {
                out.push(self.name_row(row.depth + 1, cx));
            }
        }
        out
    }

    fn name_row(&self, depth: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(naming) = &self.naming else { return div().into_any_element() };
        let folder = match &naming.make {
            Make::Rename(path) => path.is_dir(),
            make => *make == Make::Folder,
        };
        let glyph = if folder { icon("folder", 17., ui().folder) } else { icon("file", 17., ui().muted) };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .mx(px(10.))
            .pl(px(10. + depth as f32 * 18.))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.naming = None;
                    this.focus.focus(window, cx);
                    cx.notify();
                }
            }))
            .child(
                div().flex().items_center().h(px(32.)).child(glyph).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .ml(px(5.))
                        .rounded(px(7.))
                        .bg(rgb(ui().paper))
                        .border_1()
                        .border_color(rgb(if naming.failed.is_some() { ui().red } else { ui().accent }))
                        .child(Input::new(&naming.input).appearance(false).h(px(28.))),
                ),
            )
            .children(naming.failed.clone().map(|why| div().pl(px(24.)).pb(px(4.)).text_size(px(12.)).text_color(rgb(ui().red)).child(why)))
            .into_any_element()
    }
}

//! The right side for a menu file: its slots, the items of the game and Claude.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::input::{Input, InputEvent, InputState, Position};
use gpui_kit::base::input::{Diagnostic, DiagnosticSeverity};
use gpui_kit::component::text::TextView;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::*;
use crate::claude::{self, Running};
use crate::mc::{self, Game};
use crate::mc::Font;
use crate::menu::{self, Item, Material};
use crate::placeholders;
use crate::signs;

use super::form::Form;
use super::tip::{Tip, picture};

const CELL: f32 = 42.;
const GAP: f32 = 3.;
use super::review::CLAUDE;

/// The items of the installed game and their pictures.
#[derive(Default)]
struct Icons {
    version: String,
    names: Vec<SharedString>,
    images: HashMap<SharedString, Arc<RenderImage>>,
    font: Option<Arc<Font>>,
}

/// What the mouse carries: a filled slot or an item of the game.
#[derive(Clone)]
enum Carry {
    Slot(usize),
    Item(SharedString),
}

/// How a material looks.
#[derive(Clone)]
enum Look {
    Nothing,
    Game(Arc<RenderImage>),
    Own(&'static str),
    Symbol(&'static str, u32),
}

impl Look {
    /// `size` is that of a game icon, symbols are a bit smaller.
    fn draw(&self, size: f32) -> AnyElement {
        match self {
            Look::Nothing => div().into_any_element(),
            Look::Game(image) => img(image.clone()).flex_none().size(px(size)).into_any_element(),
            Look::Own(name) => icon(name, size * 0.7, ui().accent).into_any_element(),
            Look::Symbol(name, color) => symbol(name, size * 0.75, *color).into_any_element(),
        }
    }
}

/// Follows the mouse during a drag.
struct Ghost(Look, f32);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().flex().items_center().justify_center().size(px(CELL)).child(self.0.draw(self.1))
    }
}

pub struct Panel {
    pub open: bool,
    /// The slot that the user picked.
    pub slot: Option<usize>,
    /// Which one, when more than one item can appear in it.
    pub nth: usize,
    pub form: Form,
    /// The custom item or glyph that gets another symbol.
    pub choosing: Option<String>,
    /// The list of Claude's models is open.
    models: bool,
    /// `None` while the game is being read.
    icons: Option<Icons>,
    /// Icon size in real pixels, 0 before the icons are needed.
    pixels: u32,
    /// Real pixels for each one of the layout.
    pub scale: f32,
    search: Entity<InputState>,
    found: Vec<SharedString>,
    prompt: Entity<InputState>,
    /// The field for questions about the whole folder.
    wide: Entity<InputState>,
    /// The user wants to talk about the folder although a menu is open.
    whole: bool,
    /// The file that Claude works on now, `None` for the whole folder.
    job: Option<(Option<Entity<EditorState>>, Running)>,
    _watch: [Subscription; 3],
}

/// What was said about one file.
#[derive(Default)]
pub struct Talk {
    session: Option<String>,
    lines: Vec<(bool, SharedString)>,
    scroll: ScrollHandle,
}

fn load(size: u32, folder: &str) -> Icons {
    let Some(mut game) = mc::versions_in(folder).and_then(|dir| Game::find(&dir)) else { return Icons::default() };
    let names: Vec<SharedString> = game.items().into_iter().map(Into::into).collect();
    let mut images = HashMap::new();
    for name in &names {
        if let Some(icon) = game.icon(name, size) {
            // An empty edge, or a neighbor in the texture of the GPU shows at the side.
            let mut framed = image::RgbaImage::new(size + 2, size + 2);
            image::imageops::replace(&mut framed, &icon, 1, 1);
            images.insert(name.clone(), picture(framed));
        }
    }
    let font = game.font().map(Arc::new);
    Icons { version: game.version, names, images, font }
}

impl Panel {
    pub fn new(window: &mut Window, cx: &mut Context<Ourania>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find an item").clean_on_escape());
        let prompt = cx.new(|cx| InputState::new(window, cx).placeholder("Ask Claude to change this menu"));
        let wide = cx.new(|cx| InputState::new(window, cx).placeholder("Ask Claude about this folder"));
        let _watch = [
            cx.subscribe_in(&wide, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask_folder(window, cx);
                }
            }),
            cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.panel.find(cx);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&prompt, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask(window, cx);
                }
            }),
        ];
        cx.on_app_quit(|this, _| {
            this.panel.stop();
            this.options.stop();
            async {}
        })
        .detach();
        let scale = window.scale_factor();
        Self { open: true, slot: None, nth: 0, form: Form::new(window, cx), choosing: None, models: false, icons: None, pixels: 0, scale, search, found: Vec::new(), prompt, wide, whole: false, job: None, _watch }
    }

    fn find(&mut self, cx: &App) {
        let query = self.search.read(cx).value().trim().to_lowercase().replace(' ', "_");
        let names = self.icons.iter().flat_map(|i| &i.names);
        self.found = names.filter(|name| name.contains(&query)).cloned().collect();
    }

    fn stop(&self) {
        if let Some((_, running)) = &self.job {
            claude::stop(running);
        }
    }

    fn look(&self, raw: &str, signs: &HashMap<String, &'static str>) -> Look {
        let game = |id: &str| self.icons.as_ref()?.images.get(id).map(|i| Look::Game(i.clone()));
        match menu::material(raw) {
            Material::Vanilla(id) if id == "air" => Look::Nothing,
            Material::Vanilla(id) => game(&id).unwrap_or_else(|| {
                Look::Own(match id.as_str() {
                    id if id.ends_with("_bed") => "bed",
                    id if id.ends_with("_banner") => "flag",
                    id if id.ends_with("_head") => "head",
                    "shield" => "shield",
                    _ => "box",
                })
            }),
            Material::Head => game("player_head").unwrap_or(Look::Own("head")),
            Material::Plugin(..) | Material::Placeholder(_) => Look::Symbol(signs.get(raw).copied().unwrap_or("box"), signs::color(raw)),
        }
    }

    fn font(&self) -> Option<Arc<Font>> {
        self.icons.as_ref()?.font.clone()
    }
}

/// The name of a material without its item's own name.
pub fn title(raw: &str) -> String {
    match menu::material(raw) {
        Material::Vanilla(id) => words(&id),
        Material::Head => "Player head".into(),
        Material::Plugin(..) | Material::Placeholder(_) => signs::label(raw).into(),
    }
}

fn words(id: &str) -> String {
    let mut out = id.replace('_', " ");
    if let Some(first) = out.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    out
}

/// Text in the colors of the game. Those that cannot be read here become plain.
fn painted(raw: &str, plain: u32) -> impl IntoElement {
    let parts = menu::spans(raw).into_iter().filter(|s| !s.glyph).map(move |menu::Span { color, text, .. }| {
        div().flex_none().whitespace_nowrap().text_color(rgb(color.filter(|c| themes::contrast(*c, ui().paper) > 2.).unwrap_or(plain))).child(text)
    });
    div().flex().min_h(px(18.)).overflow_hidden().children(parts)
}

impl Ourania {
    /// Reads the menu again after its text changed.
    pub fn read_menu(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let text = editor.read(cx).value();
        let Some(tab) = self.tabs.iter_mut().find(|t| &t.editor == editor) else { return };
        let new = menu::read(&text);
        // Half-typed YAML does not parse, so the last good state stays.
        tab.broken = new.is_none() && tab.menu.is_some();
        if let Some(new) = new {
            tab.signs = Rc::new(signs::assign(&new, &self.settings.pairs("symbols")));
            tab.menu = Some(new);
        }
        self.check(editor, cx);
    }

    /// Looks for mistakes in a file and marks them in the text.
    pub fn check(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let wanted = self.settings.flag("editor.problems") && editor.read(cx).language_name() == "yaml";
        let game = self.panel.icons.as_ref().filter(|i| !i.names.is_empty()).map(|i| (i.version.as_str(), i.names.as_slice()));
        let found = if wanted { menu::problems(&editor.read(cx).value(), game) } else { Vec::new() };
        let Some(tab) = self.tabs.iter_mut().find(|t| &t.editor == editor) else { return };
        let marks: Vec<_> = found
            .iter()
            .map(|p| {
                let at = |column: usize| Position::new(p.line as u32, column as u32);
                Diagnostic::new(at(p.from)..at(p.to), p.text.clone())
                    .with_severity(if p.error { DiagnosticSeverity::Error } else { DiagnosticSeverity::Warning })
            })
            .collect();
        tab.problems = found;
        editor.update(cx, |editor, cx| {
            let text = editor.text().clone();
            if let Some(set) = editor.diagnostics_mut() {
                set.reset(&text);
                set.extend(marks);
            }
            cx.notify();
        });
    }

    pub fn check_all(&mut self, cx: &mut Context<Self>) {
        let editors: Vec<_> = self.tabs.iter().map(|t| t.editor.clone()).collect();
        editors.iter().for_each(|editor| self.check(editor, cx));
    }

    /// Forgets the pictures, so that they are read from the folder in use now.
    pub fn forget_icons(&mut self) {
        self.panel.pixels = 0;
    }

    /// The version of the game that the pictures come from.
    pub fn game_version(&self) -> Option<&str> {
        self.panel.icons.as_ref().map(|i| i.version.as_str()).filter(|v| !v.is_empty())
    }

    /// Puts the cursor into the field for Claude.
    pub fn start_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_menu() {
            self.panel.open = true;
        } else if self.root.is_none() {
            return self.pick_folder(&OpenFolder, window, cx);
        } else if !self.settings.flag("claude.panel") {
            self.flip("claude.panel", window, cx);
        }
        let field = if self.whole() { &self.panel.wide } else { &self.panel.prompt };
        field.clone().update(cx, |prompt, cx| prompt.focus(window, cx));
        cx.notify();
    }

    /// The size of a slot, nine of them fill the panel.
    fn cell(&self) -> f32 {
        ((self.wide - 36. - 8. * GAP) / 9.).floor().max(24.)
    }

    /// Icons keep whole pixels of the game where there is room for them.
    fn icon_pixels(&self) -> u32 {
        let room = self.cell() * 0.78 * self.panel.scale;
        if room < 16. { room as u32 } else { (room / 16.).round() as u32 * 16 }
    }

    /// Draws the pictures of the items, again if their size has changed.
    pub fn read_icons(&mut self, cx: &mut Context<Self>) {
        let size = self.icon_pixels();
        let wanted = self.tabs.iter().any(|t| t.menu.is_some());
        if !wanted || self.panel.pixels == size {
            return;
        }
        self.panel.pixels = size;
        let folder = self.settings.text_of("minecraft.folder").to_string();
        cx.spawn(async move |this, cx| {
            let icons = cx.background_executor().spawn(async move { load(size, &folder) }).await;
            this.update(cx, |this, cx| {
                if this.panel.pixels != size {
                    return;
                }
                for (_, image) in this.panel.icons.replace(icons).into_iter().flat_map(|old| old.images) {
                    cx.drop_image(image, None);
                }
                this.panel.find(cx);
                this.check_all(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Changes only the part of the text that differs, so undo and the scroll
    /// position keep working.
    pub fn put(&mut self, editor: &Entity<EditorState>, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        let old = editor.read(cx).value();
        let (range, part) = difference(&old, new);
        self.completer.quiet.set(true);
        editor.update(cx, |editor, cx| {
            editor.set_selected_range(range, cx);
            editor.replace(part.to_string(), window, cx);
        });
        self.completer.quiet.set(false);
        self.read_menu(editor, cx);
        cx.notify();
    }

    fn pick_slot(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.slot != Some(slot) {
            self.panel.nth = 0;
        }
        self.panel.slot = Some(slot);
        self.show_item(window, cx);
    }

    /// Fills the fields and finds the item in the text.
    pub fn show_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.choosing = None;
        self.fill_form(window, cx);
        if let Some((tab, _, item)) = self.picked() {
            let line = item.line;
            tab.editor.clone().update(cx, |e, cx| {
                let column = e.value().lines().nth(line).map_or(0, |l| (l.len() - l.trim_start().len()) as u32);
                e.unfold_at(Position::new(line as u32, column), cx);
                e.set_cursor_position(Position::new(line as u32, column), window, cx)
            });
        }
        cx.notify();
    }

    /// Takes over a change that the panel made, or says that it could not.
    pub fn apply(&mut self, editor: &Entity<EditorState>, new: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        match new {
            Some(new) => {
                self.put(editor, &new, window, cx);
                self.show_item(window, cx);
            }
            None => self.warn("Could not change this slot", "Its item is written in a way that Ourania cannot edit yet.", window, cx),
        }
    }

    /// Gives a slot an item of the game.
    fn fill_slot(&mut self, slot: usize, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_slot(slot, window, cx);
        let Some(editor) = self.tabs.get(self.active).map(|t| t.editor.clone()) else { return };
        let text = editor.read(cx).value();
        let new = match self.picked() {
            Some((.., item)) => menu::set_material(&text, &item.key, id),
            None => menu::add_item(&text, slot, id),
        };
        self.apply(&editor, new, window, cx);
    }

    fn drop_on(&mut self, slot: usize, carry: &Carry, window: &mut Window, cx: &mut Context<Self>) {
        match carry {
            Carry::Item(id) => self.fill_slot(slot, &id.clone(), window, cx),
            Carry::Slot(from) if *from == slot => {}
            Carry::Slot(from) => {
                let Some(editor) = self.tabs.get(self.active).map(|t| t.editor.clone()) else { return };
                let new = menu::move_slot(&editor.read(cx).value(), *from, slot);
                self.panel.slot = Some(slot);
                self.panel.nth = 0;
                self.apply(&editor, new, window, cx);
            }
        }
    }

    fn pick_symbol(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.panel.choosing.take() else { return };
        self.settings.set_pair("symbols", &key, Some(name));
        self.apply_settings(window, cx);
        self.remember(window, cx);
    }

    /// The model that answers, the first one unless the user picked another.
    pub fn model_id(&self) -> &'static str {
        let want = self.settings.text_of("model");
        claude::MODELS.iter().find(|(id, _)| *id == want).unwrap_or(&claude::MODELS[0]).0
    }

    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.panel.prompt.read(cx).value().trim().to_string();
        let slot = self.panel.slot;
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        if prompt.is_empty() || self.panel.job.is_some() {
            return;
        }
        let (editor, text) = (tab.editor.clone(), tab.editor.read(cx).value());
        tab.talk.lines.push((true, prompt.clone().into()));
        tab.talk.scroll.scroll_to_bottom();
        let session = tab.talk.session.clone();
        let mut full = prompt;
        if let (Some(slot), Some(menu)) = (slot, &tab.menu) {
            let item = menu.at(slot).first().map_or("empty".into(), |i| format!("item `{}`, line {}", i.key, i.line + 1));
            full += &format!("\n\n(The user has slot {slot} selected: {item}.)");
        }
        let dir = std::env::temp_dir().join(format!("ourania-{}-{}", std::process::id(), editor.entity_id()));
        let running = Running::default();
        let model = self.model_id();
        let list = placeholders::list(&self.completer.own.borrow());
        self.panel.job = Some((Some(editor.clone()), running.clone()));
        self.panel.prompt.update(cx, |p, cx| p.set_value("", window, cx));
        cx.spawn_in(window, async move |this, cx| {
            let sent = text.clone();
            let work = async move { claude::ask(&dir, &sent, &list, &full, model, session.as_deref(), &running) };
            let reply = cx.background_executor().spawn(work).await;
            this.update_in(cx, |this, window, cx| {
                this.panel.job = None;
                let mut say = match reply {
                    Err(why) => why,
                    Ok(reply) => {
                        if let Some(tab) = this.tabs.iter_mut().find(|t| t.editor == editor) {
                            tab.talk.session = reply.session;
                        }
                        if reply.menu == *text {
                            reply.answer
                        } else if editor.read(cx).value() != text {
                            "You changed the file while Claude worked, so its edit was left out. Ask again.".into()
                        } else if menu::read(&reply.menu).is_none() {
                            "Claude's edit broke the menu, so it was left out. Ask again.".into()
                        } else {
                            this.put(&editor, &reply.menu, window, cx);
                            reply.answer
                        }
                    }
                };
                if say.is_empty() {
                    say = "Done.".into();
                }
                if let Some(tab) = this.tabs.iter_mut().find(|t| t.editor == editor) {
                    tab.talk.lines.push((false, say.into()));
                    tab.talk.scroll.scroll_to_bottom();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Whether the talk is about the folder and not about one menu.
    fn whole(&self) -> bool {
        !self.in_menu() || (self.panel.whole && self.root.is_some())
    }

    /// What Claude cannot see in the folder: which file is open, and for a
    /// menu its slots and problems.
    fn around(&self, cx: &App) -> String {
        let Some(tab) = self.tabs.get(self.active) else { return String::new() };
        let mut out = format!("The user has {} open, the cursor is in line {}.", tab.path.display(), tab.cursor.0.wrapping_add(1));
        let editor = tab.editor.read(cx);
        let picked = editor.selected_value();
        if !picked.trim().is_empty() && picked.len() < 4000 {
            out += &format!(" This part is selected:\n{picked}\n");
        }
        for problem in tab.problems.iter().take(20) {
            out += &format!("\nProblem in line {}: {}", problem.line + 1, problem.text);
        }
        if let Some(menu) = &tab.menu {
            out += &format!(
                "\nIt is a menu of the Minecraft plugin DeluxeMenus with {} slots, counted from 0 with nine in a row. \
                 placeholders.txt in the other folder lists placeholders that work, items.txt the items of the game. Search them instead of guessing a name.\nIts items:",
                menu.size
            );
            for item in menu.items.iter().take(120) {
                out += &format!("\n- {} ({}), line {}, slots {:?}", item.key, item.material, item.line + 1, item.slots);
            }
            if let Some(slot) = self.panel.slot {
                out += &format!("\nThe user has slot {slot} selected.");
            }
        }
        out
    }

    fn ask_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.panel.wide.read(cx).value().trim().to_string();
        let Some(root) = self.root.clone() else { return };
        if prompt.is_empty() || self.panel.job.is_some() {
            return;
        }
        // Claude works on the files on the disk.
        let unsaved = self.tabs.iter().filter(|t| t.dirty && t.path.starts_with(&root)).map(|t| t.name.to_string()).collect::<Vec<_>>();
        if !unsaved.is_empty() {
            self.talk.lines.push((false, format!("Save {} first, so that Claude sees your changes.", unsaved.join(", ")).into()));
            self.talk.scroll.scroll_to_bottom();
            return cx.notify();
        }
        let full = format!("{prompt}\n\n({})", self.around(cx));
        self.talk.lines.push((true, prompt.into()));
        self.talk.scroll.scroll_to_bottom();
        let running = Running::default();
        self.panel.job = Some((None, running.clone()));
        self.panel.wide.update(cx, |p, cx| p.set_value("", window, cx));
        let (session, model, dir) = (self.talk.session.clone(), self.model_id(), root.clone());
        let more = std::env::temp_dir().join(format!("ourania-{}-lists", std::process::id()));
        let list = placeholders::list(&self.completer.own.borrow());
        let items = self.panel.icons.iter().flat_map(|i| &i.names).map(|n| n.to_uppercase()).collect::<Vec<_>>().join("\n");
        cx.spawn_in(window, async move |this, cx| {
            let work = async move {
                let io = |e: std::io::Error| e.to_string();
                std::fs::create_dir_all(&more).map_err(io)?;
                std::fs::write(more.join("placeholders.txt"), list).map_err(io)?;
                std::fs::write(more.join("items.txt"), items).map_err(io)?;
                claude::work(&dir, &more, &full, model, session.as_deref(), &running)
            };
            let reply = cx.background_executor().spawn(work).await;
            this.update_in(cx, |this, window, cx| {
                this.panel.job = None;
                // The answer belongs to a folder that is no longer open.
                if this.root.as_ref() == Some(&root) {
                    let say = match reply {
                        Err(why) => why,
                        Ok((answer, session)) => {
                            this.talk.session = session;
                            if answer.is_empty() { "Done.".into() } else { answer }
                        }
                    };
                    this.talk.lines.push((false, say.into()));
                    this.talk.scroll.scroll_to_bottom();
                }
                this.refresh(window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The real size of a game icon on the screen.
    fn icon_size(&self) -> f32 {
        (self.icon_pixels() + 2) as f32 / self.panel.scale
    }

    fn slot(&self, slot: usize, tab: &Tab, items: &[&Item], here: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picked = self.panel.slot == Some(slot);
        let shown = items.get(if picked { self.panel.nth % items.len().max(1) } else { 0 }).copied();
        let (cell, size) = (self.cell(), self.icon_size());
        let look = shown.map(|item| self.panel.look(&item.material, &tab.signs));
        div()
            .id(("slot", slot))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size(px(cell))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(rgb(if here { ui().tint } else { ui().slot }))
            .border_2()
            .border_color(if picked { rgb(ui().accent).into() } else { transparent_black() })
            .when(!picked, |d| d.hover(|s| s.bg(rgb(ui().field))))
            .children(look.as_ref().map(|l| l.draw(size)))
            // More than one item can appear here, the requirements decide.
            .when(items.len() > 1, |d| {
                let count = div().absolute().right(px(3.)).bottom(px(0.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD);
                d.child(count.child(items.len().to_string()))
            })
            .when_some(shown.zip(look), |d, (item, look)| {
                let (item, font, signs) = (filled(item, &self.completer.own.borrow()), self.panel.font(), tab.signs.clone());
                d.tooltip_show_delay(std::time::Duration::ZERO)
                    .tooltip(move |window, cx| Tip::item(&item, &title(&item.material), font.as_deref(), &signs, window, cx))
                    .on_drag(Carry::Slot(slot), move |_, _, _, cx| cx.new(|_| Ghost(look.clone(), size)))
            })
            .drag_over::<Carry>(|s, _, _, _| s.bg(rgb(ui().tint)).border_color(rgb(ui().accent)))
            .on_drop(cx.listener(move |this, carry: &Carry, window, cx| this.drop_on(slot, carry, window, cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_slot(slot, window, cx)))
    }

    fn items(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = |text: &'static str| div().flex_1().pt(px(8.)).text_color(rgb(ui().muted)).child(text).into_any_element();
        match &self.panel.icons {
            None => return note("Reading the items from your Minecraft."),
            Some(icons) if icons.names.is_empty() => {
                return note("Item pictures come from your own Minecraft. Install 1.21.4 or newer to see them.");
            }
            _ if self.panel.found.is_empty() => return note("No item has that name."),
            _ => {}
        }
        let rows = self.panel.found.len().div_ceil(9);
        let (cell, size) = (self.cell(), self.icon_size());
        let draw = cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
            range
                .map(|row| {
                    let found = this.panel.found.iter().enumerate().skip(row * 9).take(9);
                    let cells: Vec<_> = found
                        .map(|(i, name)| {
                            let (id, label, font) = (name.clone(), words(name), this.panel.font());
                            let look = this.panel.look(name, &HashMap::new());
                            div()
                                .id(("item", i))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(cell))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(ui().field)))
                                .child(look.draw(size))
                                .tooltip(move |window, cx| Tip::name(&label, font.as_deref(), window, cx))
                                .on_drag(Carry::Item(name.clone()), move |_, _, _, cx| cx.new(|_| Ghost(look.clone(), size)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(slot) = this.panel.slot {
                                        this.fill_slot(slot, &id, window, cx);
                                    }
                                }))
                        })
                        .collect();
                    div().flex().gap(px(GAP)).pb(px(GAP)).children(cells)
                })
                .collect()
        });
        uniform_list("items", rows, draw).flex_1().min_h(px(cell + GAP)).into_any_element()
    }

    /// The symbols to choose from.
    pub fn symbols(&self, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let draw = cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            let color = this.panel.choosing.as_deref().map_or(ui().accent, signs::color);
            range
                .map(|row| {
                    let cells = (row * 7..(row * 7 + 7).min(signs::count())).map(|i| {
                        div()
                            .id(("symbol", i))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(CELL))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(ui().field)))
                            .child(symbol(signs::name(i), 24., color))
                            .on_click(cx.listener(move |this, _, window, cx| this.pick_symbol(signs::name(i), window, cx)))
                    });
                    div().flex().gap(px(GAP)).pb(px(GAP)).children(cells.collect::<Vec<_>>())
                })
                .collect()
        });
        let list = uniform_list("symbols", signs::count().div_ceil(7), draw).h(px((CELL + GAP) * 5.));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .child(div().flex_1().min_w_0().truncate().child(format!("Symbol for {}", signs::label(key))))
            .child(
                div()
                    .id("keep")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui().field)))
                    .child(icon("close", 16., ui().muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.panel.choosing = None;
                        cx.notify();
                    })),
            );
        div().flex().flex_col().flex_none().gap(px(4.)).child(head).child(list).into_any_element()
    }

    /// The name of the model in Claude's color. A click lists the others.
    fn model(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.model_id();
        let name = claude::MODELS.iter().find(|(id, _)| *id == now).map_or("", |(_, name)| name);
        let list = self.panel.models.then(|| {
            let rows = claude::MODELS.iter().map(|(id, name)| {
                let on = *id == now;
                div()
                    .id(*id)
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .hover(|s| s.bg(rgb(ui().slot)))
                    .when(on, |d| d.text_color(rgb(CLAUDE)).font_weight(FontWeight::SEMIBOLD))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.panel.models = false;
                        this.change("model", *id, window, cx);
                    }))
            });
            deferred(
                div()
                    .absolute()
                    .bottom(px(38.))
                    .right_0()
                    .w(px(170.))
                    .p(px(5.))
                    .rounded(px(10.))
                    .bg(rgb(ui().paper))
                    .border_1()
                    .border_color(rgb(ui().field))
                    .shadow_md()
                    .occlude()
                    .children(rows)
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.panel.models = false;
                        cx.notify();
                    })),
            )
        });
        div().relative().flex_none().mr(px(6.)).children(list).child(
            div()
                .id("model")
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(30.))
                .px(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui().field)))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(CLAUDE))
                .child(name)
                .child(icon("claude", 16., CLAUDE))
                // The list closes on the way down, so a click on the open one must not open it again.
                .when(!self.panel.models, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| {
                        this.panel.models = true;
                        cx.notify();
                    }))
                }),
        )
    }

    fn talk(&self, tab: Option<&Tab>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (whole, menu) = (self.whole(), self.in_menu());
        let busy = self.panel.job.as_ref();
        let talk = tab.filter(|_| !whole).map_or(&self.talk, |tab| &tab.talk);
        let here = busy.is_some_and(|(editor, _)| if whole { editor.is_none() } else { editor.as_ref() == tab.map(|t| &t.editor) });
        let lines = talk.lines.iter().enumerate().map(|(i, (mine, text))| {
            let line = div().flex_none().max_w(relative(0.9)).text_size(px(13.));
            if *mine {
                line.self_end().px(px(12.)).py(px(6.)).rounded(px(10.)).bg(rgb(ui().tint)).child(text.clone())
            } else if whole {
                line.self_start().max_w_full().child(TextView::markdown(("answer", i), text.clone()).selectable(true))
            } else {
                line.self_start().child(text.clone())
            }
        });
        let which = |id: &'static str, label: &'static str, on: bool, want: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(9.))
                .rounded(px(7.))
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(rgb(if on { ui().ink } else { ui().muted }))
                .when(on, |d| d.bg(rgb(ui().slot)).font_weight(FontWeight::SEMIBOLD))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.panel.whole = want;
                    cx.notify();
                }))
        };
        let head = if menu && self.root.is_some() {
            Some(div().flex().flex_none().gap(px(2.)).child(which("about-menu", "This menu", !whole, false)).child(which("about-folder", "Whole folder", whole, true)))
        } else {
            let title = div().flex().flex_none().items_center().gap(px(8.)).h(px(26.)).px(px(4.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD);
            let again = small_button("new-talk", icon("plus", 17., ui().muted), "Start over").on_click(cx.listener(|this, _, _, cx| {
                if this.panel.job.is_none() {
                    this.talk = Talk::default();
                    cx.notify();
                }
            }));
            (!menu).then(|| title.child(icon("claude", 18., CLAUDE)).child(div().flex_1().child("Claude")).children((!talk.lines.is_empty()).then_some(again)))
        };
        let changed = self.watch.live.changed().count();
        let review = (whole && changed > 0).then(|| {
            let link = |id: &'static str, label: &'static str, color: u32| {
                div().id(id).flex_none().cursor_pointer().font_weight(FontWeight::SEMIBOLD).text_color(rgb(color)).hover(|s| s.opacity(0.8)).child(label)
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(14.))
                .px(px(12.))
                .h(px(34.))
                .rounded(px(9.))
                .bg(rgb(ui().slot))
                .text_size(px(12.))
                .child(div().flex_1().child(if changed == 1 { "1 changed file".into() } else { format!("{changed} changed files") }))
                .child(link("talk-look", "Look at them", ui().accent).on_click(cx.listener(|this, _, window, cx| this.look_at_changes(window, cx))))
                .child(link("talk-keep", "Keep all", super::review::green()).on_click(cx.listener(|this, _, _, cx| this.keep_everything(cx))))
        });
        let doing = self.root.as_ref().filter(|_| whole).and_then(|root| self.watch.live.sessions.values().find(|s| s.cwd == *root)?.doing.clone());
        let field = if whole { &self.panel.wide } else { &self.panel.prompt };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .map(|d| if menu { d.flex_none().h(relative(self.settings.number("layout.chat_height"))) } else { d.flex_1().min_h_0() })
            .min_h(px(120.))
            .gap(px(12.))
            .p(px(14.))
            .bg(rgb(ui().paper))
            .rounded(px(14.))
            .children(head)
            .map(|d| {
                if talk.lines.is_empty() {
                    let hint = if whole {
                        "Ask something about this folder or say what to change. You see every change before you keep it."
                    } else {
                        "Say what to change, for example: fill the empty slots with glass."
                    };
                    let text = div().max_w(px(260.)).text_center().text_size(px(13.)).text_color(rgb(ui().muted)).child(hint);
                    return d.child(div().flex().flex_1().min_h_0().items_center().justify_center().child(text));
                }
                let list = div().id("talk").flex().flex_col().flex_1().min_h_0().gap(px(10.)).px(px(4.)).overflow_y_scroll();
                let wait = here.then(|| div().flex_none().text_size(px(13.)).text_color(rgb(ui().muted)).child(doing.unwrap_or_else(|| "Claude is working on it".into())));
                d.child(list.track_scroll(&talk.scroll).children(lines).children(wait))
            })
            .children(review)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(42.))
                    .pl(px(4.))
                    .pr(px(6.))
                    .rounded(px(10.))
                    .bg(rgb(ui().slot))
                    .child(div().flex_1().min_w_0().child(Input::new(field).appearance(false).text_size(px(13.))))
                    .child(self.model(cx))
                    .child(
                        div()
                            .id("send")
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(30.))
                            .rounded(px(8.))
                            .bg(rgb(ui().accent))
                            .hover(|s| s.opacity(0.9))
                            .cursor_pointer()
                            .child(icon(if busy.is_some() { "stop" } else { "send" }, 16., ui().paper))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.panel.job.is_some() {
                                    this.panel.stop()
                                } else if whole {
                                    this.ask_folder(window, cx)
                                } else {
                                    this.ask(window, cx)
                                }
                            })),
                    ),
            )
    }

    pub fn panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.shows_panel() {
            return None;
        }
        let tab = self.tabs.get(self.active);
        let Some((tab, menu)) = tab.and_then(|tab| Some((tab, tab.menu.as_ref()?))) else {
            let cards = div().flex().flex_col().flex_none().w(px(self.wide)).mr(px(12.)).child(self.talk(tab, cx));
            return Some(div().flex().flex_none().child(self.edge(Edge::Panel, cx)).child(cards));
        };
        // The item that the cursor is in.
        let here = menu.items.iter().filter(|i| i.line <= tab.cursor.0 as usize).max_by_key(|i| i.line);
        let mut rows = Vec::new();
        for row in 0..menu.size / 9 {
            let slots = (row * 9..row * 9 + 9)
                .map(|slot| self.slot(slot, tab, &menu.at(slot), here.is_some_and(|i| i.slots.contains(&slot)), cx).into_any_element());
            rows.push(div().flex().flex_none().gap(px(GAP)).children(slots.collect::<Vec<_>>()));
        }
        let title = if menu::spans(&menu.title).iter().all(|s| s.glyph || s.text.trim().is_empty()) {
            // Such a title is a picture from the resource pack.
            div().truncate().child(tab.name.trim_end_matches(".yml").to_string()).into_any_element()
        } else {
            painted(&placeholders::fill(&menu.title, &self.completer.own.borrow()), ui().ink).into_any_element()
        };
        let version = self.panel.icons.as_ref().filter(|i| !i.version.is_empty()).map(|i| format!("Minecraft {}", i.version));
        let find = div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(36.))
                        .px(px(12.))
                        .rounded(px(10.))
                        .bg(rgb(ui().slot))
                        .child(icon("search", 16., ui().muted))
                        .child(div().flex_1().min_w_0().child(Input::new(&self.panel.search).appearance(false)))
                        .children(version.map(|v| div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child(v)));
        let line = match (self.panel.slot, self.picked()) {
            (None, _) => "Pick a slot to change its item, or drag it to another one.".into(),
            (Some(slot), None) => format!("Slot {slot} is empty. Pick an item below to fill it."),
            (Some(slot), Some((.., item))) => format!("Slot {slot}, {}", self::title(&item.material)),
        };
        let top = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(px(12.))
                .px(px(18.))
                .pb(px(14.))
                .bg(rgb(ui().paper))
                .rounded(px(14.))
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.))
                        .h(px(48.))
                        .mb(px(-12.))
                        .child(div().flex_1().min_w_0().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().flex_none().text_size(px(12.)).text_color(rgb(ui().muted)).child(format!("{} slots", menu.size))),
                )
                .when(tab.broken, |d| {
                    d.child(div().text_size(px(13.)).text_color(rgb(ui().red)).child("The YAML has an error. This is the last state that worked."))
                })
                .child(div().id("grid").flex().flex_col().min_h(px(self.cell() * 2.)).gap(px(GAP)).overflow_y_scroll().children(rows))
                .child(div().flex_none().text_size(px(13.)).text_color(rgb(ui().muted)).truncate().child(line))
                .child(find)
                .child(self.items(cx));
        let cards = div().flex().flex_col().flex_none().w(px(self.wide)).mr(px(12.));
        let cards = cards.child(top).child(self.edge(Edge::Chat, cx)).child(self.talk(Some(tab), cx));
        Some(div().flex().flex_none().child(self.edge(Edge::Panel, cx)).child(cards))
    }
}

/// The item as a player would see it, with values for its placeholders.
fn filled(item: &Item, own: &placeholders::Own) -> Item {
    let mut item = item.clone();
    item.name = placeholders::fill(&item.name, own);
    item.lore.iter_mut().for_each(|line| *line = placeholders::fill(line, own));
    item
}

/// The range of `old` that has to become the returned part of `new`.
fn difference<'a>(old: &str, new: &'a str) -> (std::ops::Range<usize>, &'a str) {
    let same = |a: &mut dyn Iterator<Item = (char, char)>| a.take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let start = same(&mut old.chars().zip(new.chars()));
    let end = same(&mut old[start..].chars().rev().zip(new[start..].chars().rev()));
    (start..old.len() - end, &new[start..new.len() - end])
}

#[cfg(test)]
mod tests {
    use super::difference;

    #[test]
    fn only_the_changed_part_is_replaced() {
        for (old, new) in [("a: çö\n", "a: çü\n"), ("aa", "aaa"), ("aaa", "aa"), ("", "x"), ("same", "same")] {
            let (range, part) = difference(old, new);
            assert_eq!(format!("{}{part}{}", &old[..range.start], &old[range.end..]), new);
        }
        assert_eq!(difference("slot: 1\nname: a", "slot: 2\nname: a"), (6..7, "2"));
    }
}

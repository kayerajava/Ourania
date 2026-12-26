//! A terminal below the text. The library of Alacritty runs the shell and
//! keeps the screen, this file draws it and passes the keys on.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point as Cell, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::tty::{self, Options as Pty, Shell};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::review::{amber, green};
use super::{Edge, Ourania, ShowTerminal, icon, small_button};
use crate::themes::{self, ui};

/// How often new output is drawn at most.
const FRAME: Duration = Duration::from_millis(16);

/// Collects what the shell did until the next frame.
#[derive(Clone, Default)]
struct Mail(Arc<Mutex<Vec<Event>>>);

impl EventListener for Mail {
    fn send_event(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

pub struct Terminal {
    term: Arc<FairMutex<Term<Mail>>>,
    send: EventLoopSender,
    pub focus: FocusHandle,
    pub title: SharedString,
    font: SharedString,
    size: f32,
    /// Columns and lines.
    grid: (usize, usize),
    /// Where the text begins, and how large one letter is.
    origin: Point<Pixels>,
    letter: Size<Pixels>,
    /// Part of a line that the wheel moved so far.
    rest: f32,
    /// Letters that the keyboard of the system is still putting together.
    marked: String,
    /// Something was written since the last look at the folder.
    pub busy: bool,
}

/// The shell has ended.
pub struct Over;

impl EventEmitter<Over> for Terminal {}

fn shell() -> Option<Shell> {
    if !cfg!(windows) {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    let new = std::env::split_paths(&path).map(|dir| dir.join("pwsh.exe")).find(|p| p.is_file());
    Some(Shell::new(new.map_or("powershell.exe".into(), |p| p.to_string_lossy().into_owned()), vec!["-NoLogo".into()]))
}

/// Starts a shell and the thread that reads from it.
fn start(dir: Option<PathBuf>) -> std::io::Result<(Arc<FairMutex<Term<Mail>>>, EventLoopSender, Mail)> {
    let (mail, room) = (Mail::default(), WindowSize { num_lines: 24, num_cols: 80, cell_width: 8, cell_height: 16 });
    let env = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "ourania")];
    let env = env.map(|(k, v)| (k.to_string(), v.to_string())).into();
    let pty = tty::new(&Pty { shell: shell(), working_directory: dir, env, ..Default::default() }, room, 0)?;
    let term = Arc::new(FairMutex::new(Term::new(Config::default(), &TermSize::new(80, 24), mail.clone())));
    let line = EventLoop::new(term.clone(), mail.clone(), pty, false, false)?;
    let send = line.channel();
    line.spawn();
    Ok((term, send, mail))
}

impl Terminal {
    fn new((term, send, mail): (Arc<FairMutex<Term<Mail>>>, EventLoopSender, Mail), font: SharedString, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                // ponytail: looks at an empty list 60 times a second, a channel that wakes it up would save that.
                cx.background_executor().timer(FRAME).await;
                let events = std::mem::take(&mut *mail.0.lock().unwrap());
                if this.update(cx, |this, cx| this.take(events, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            term,
            send,
            focus: cx.focus_handle(),
            title: "Terminal".into(),
            font,
            size: 13.,
            grid: (80, 24),
            origin: Point::default(),
            letter: gpui_kit::size(px(8.), px(16.)),
            rest: 0.,
            marked: String::new(),
            busy: false,
        }
    }

    fn take(&mut self, events: Vec<Event>, cx: &mut Context<Self>) {
        if events.is_empty() {
            return;
        }
        for event in events {
            match event {
                Event::PtyWrite(text) => self.write(text),
                Event::Title(title) => {
                    // Windows names a shell by its whole path.
                    let name = title.rsplit(['\\', '/']).next().unwrap_or_default().trim_end_matches(".exe");
                    self.title = if name.is_empty() { "Terminal".into() } else { name.to_string().into() };
                }
                Event::ResetTitle => self.title = "Terminal".into(),
                Event::ClipboardStore(_, text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                Event::ColorRequest(at, form) => {
                    let color = match at {
                        257 => ui().paper,
                        0..=255 => indexed(at as u8),
                        _ => ui().ink,
                    };
                    self.write(form(Rgb { r: (color >> 16) as u8, g: (color >> 8) as u8, b: color as u8 }));
                }
                Event::Exit | Event::ChildExit(_) => cx.emit(Over),
                // Reading the clipboard stays with the user, so ClipboardLoad gets no answer.
                _ => {}
            }
        }
        self.busy = true;
        cx.notify();
    }

    fn write(&self, text: impl Into<Vec<u8>>) {
        self.send.send(Msg::Input(text.into().into())).ok();
    }

    /// Sends what the user typed, and shows the end of the output again.
    fn typed(&self, text: impl Into<Vec<u8>>) {
        let mut term = self.term.lock();
        term.scroll_display(Scroll::Bottom);
        term.selection = None;
        drop(term);
        self.write(text);
    }

    fn paste_text(&self, text: &str) {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let marks = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        // An escape inside the text could end the paste early and run the rest.
        let text = text.replace('\x1b', "");
        self.typed(if marks { format!("\x1b[200~{text}\x1b[201~") } else { text });
    }

    fn copy(&self, cx: &mut App) -> bool {
        let mut term = self.term.lock();
        let Some(text) = term.selection_to_string().filter(|t| !t.is_empty()) else { return false };
        term.selection = None;
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let command = held.control && !held.alt;
        let done = match key {
            "c" if command && (held.shift || self.term.lock().selection.is_some()) => self.copy(cx) || held.shift,
            "v" if command => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.paste_text(&text);
                }
                true
            }
            "pageup" | "pagedown" if held.shift => {
                self.term.lock().scroll_display(if key == "pageup" { Scroll::PageUp } else { Scroll::PageDown });
                true
            }
            _ => false,
        };
        let app = self.term.lock().mode().contains(TermMode::APP_CURSOR);
        if done {
        } else if let Some(text) = sequence(key, held, app) {
            self.typed(text);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The cell below the mouse and the half of it.
    fn cell(&self, at: Point<Pixels>) -> (Cell, Side) {
        let x = ((at.x - self.origin.x) / self.letter.width).clamp(0., self.grid.0 as f32 - 0.01);
        let y = ((at.y - self.origin.y) / self.letter.height).clamp(0., self.grid.1 as f32 - 0.01);
        let back = self.term.lock().grid().display_offset() as i32;
        (Cell::new(Line(y as i32 - back), Column(x as usize)), if x.fract() < 0.5 { Side::Left } else { Side::Right })
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.rest += event.delta.pixel_delta(self.letter.height).y / self.letter.height;
        let lines = self.rest.trunc();
        self.rest -= lines;
        if lines == 0. {
            return;
        }
        let (at, _) = self.cell(event.position);
        let mut term = self.term.lock();
        let mode = *term.mode();
        let count = lines.abs() as usize;
        if mode.intersects(TermMode::MOUSE_MODE) && mode.contains(TermMode::SGR_MOUSE) {
            let (button, x, y) = (if lines > 0. { 64 } else { 65 }, at.column.0 + 1, at.line.0.max(0) + 1);
            drop(term);
            self.write(format!("\x1b[<{button};{x};{y}M").repeat(count));
        } else if mode.contains(TermMode::ALT_SCREEN) {
            drop(term);
            self.write(if lines > 0. { "\x1b[A" } else { "\x1b[B" }.repeat(count));
        } else {
            term.scroll_display(Scroll::Delta(lines as i32));
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Fits the shell to the room that there is.
    fn fit(&mut self, bounds: Bounds<Pixels>, letter: Size<Pixels>) {
        (self.origin, self.letter) = (bounds.origin, letter);
        let grid = (((bounds.size.width / letter.width) as usize).max(10), ((bounds.size.height / letter.height) as usize).max(2));
        if self.grid != grid {
            self.grid = grid;
            self.term.lock().resize(TermSize::new(grid.0, grid.1));
            let size = WindowSize {
                num_lines: grid.1 as u16,
                num_cols: grid.0 as u16,
                cell_width: f32::from(letter.width) as u16,
                cell_height: f32::from(letter.height) as u16,
            };
            self.send.send(Msg::Resize(size)).ok();
        }
    }

    fn draw(&self, focused: bool, window: &mut Window, cx: &mut App) {
        let term = self.term.lock();
        let content = term.renderable_content();
        let (selected, back) = (content.selection, content.display_offset as i32);
        let font = Font { family: self.font.clone(), ..font("") };
        let cursor = (content.cursor.shape != CursorShape::Hidden).then_some(content.cursor.point);
        let mut lines: Vec<(String, Vec<TextRun>)> = vec![Default::default(); self.grid.1];
        for cell in content.display_iter {
            let Some((text, runs)) = usize::try_from(cell.point.line.0 + back).ok().and_then(|y| lines.get_mut(y)) else { continue };
            let (mut fg, mut bg) = (color(cell.fg), (cell.bg != Color::Named(NamedColor::Background)).then(|| color(cell.bg)));
            if cell.flags.contains(Flags::INVERSE) {
                (fg, bg) = (bg.unwrap_or(ui().paper), Some(fg));
            }
            // Programs guess whether the window is dark, and some guess wrong.
            if themes::contrast(fg, bg.unwrap_or(ui().paper)) < 2. {
                fg = if themes::contrast(ui().ink, bg.unwrap_or(ui().paper)) >= 4. { ui().ink } else { ui().paper };
            }
            let mut background = bg.map(|c| Hsla::from(rgb(c)));
            if selected.is_some_and(|s| s.contains(cell.point)) {
                background = Some(Hsla::from(rgb(ui().accent)).opacity(0.3));
            }
            if focused && cursor == Some(cell.point) {
                (fg, background) = (ui().paper, Some(rgb(ui().accent).into()));
            }
            let hidden = cell.flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) || cell.c.is_control();
            let from = text.len();
            text.push(if hidden { ' ' } else { cell.c });
            text.extend(cell.zerowidth().into_iter().flatten());
            let mut font = font.clone();
            if cell.flags.contains(Flags::BOLD) {
                font.weight = FontWeight::BOLD;
            }
            if cell.flags.contains(Flags::ITALIC) {
                font.style = FontStyle::Italic;
            }
            let ink = Hsla::from(rgb(fg)).opacity(if cell.flags.contains(Flags::DIM) { 0.7 } else { 1. });
            let line = |on: bool| on.then(|| px(1.));
            let run = TextRun {
                len: text.len() - from,
                font,
                color: ink,
                background_color: background,
                underline: line(cell.flags.intersects(Flags::ALL_UNDERLINES)).map(|thickness| UnderlineStyle { thickness, ..Default::default() }),
                strikethrough: line(cell.flags.contains(Flags::STRIKEOUT)).map(|thickness| StrikethroughStyle { thickness, ..Default::default() }),
            };
            match runs.last_mut() {
                Some(last) if (TextRun { len: run.len, ..last.clone() }) == run => last.len += run.len,
                _ => runs.push(run),
            }
        }
        drop(term);
        for (y, (text, runs)) in lines.into_iter().enumerate() {
            let at = self.origin + point(px(0.), self.letter.height * y as f32);
            let line = window.text_system().shape_line(text.into(), px(self.size), &runs, Some(self.letter.width));
            line.paint_background(at, self.letter.height, TextAlign::Left, None, window, cx).ok();
            line.paint(at, self.letter.height, TextAlign::Left, None, window, cx).ok();
        }
        if let Some(at) = cursor.filter(|_| !focused) {
            let corner = self.origin + point(self.letter.width * at.column.0 as f32, self.letter.height * (at.line.0 + back) as f32);
            window.paint_quad(outline(Bounds::new(corner, self.letter), rgb(ui().muted), BorderStyle::Solid));
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.send.send(Msg::Shutdown).ok();
    }
}

/// The colors of a terminal, taken from the theme.
fn color(color: Color) -> u32 {
    match color {
        Color::Spec(c) => u32::from_be_bytes([0, c.r, c.g, c.b]),
        Color::Indexed(i) => indexed(i),
        Color::Named(name) => match name {
            NamedColor::Background => ui().paper,
            name if (name as usize) < 16 => indexed(name as u8),
            NamedColor::DimBlack => indexed(0),
            NamedColor::DimRed => indexed(1),
            NamedColor::DimGreen => indexed(2),
            NamedColor::DimYellow => indexed(3),
            NamedColor::DimBlue => indexed(4),
            NamedColor::DimMagenta => indexed(5),
            NamedColor::DimCyan => indexed(6),
            NamedColor::DimWhite => indexed(7),
            _ => ui().ink,
        },
    }
}

fn indexed(i: u8) -> u32 {
    let c = ui();
    match i {
        0 => if c.dark { c.field } else { c.ink },
        1 | 9 => c.red,
        2 | 10 => green(),
        3 | 11 => amber(),
        4 | 12 => c.accent,
        5 | 13 => c.special,
        6 | 14 => c.string,
        7 => if c.dark { c.ink } else { c.muted },
        8 => c.muted,
        15 => c.ink,
        16..232 => {
            let part = |by: u8| [0, 95, 135, 175, 215, 255][((i - 16) / by % 6) as usize];
            part(36) << 16 | part(6) << 8 | part(1)
        }
        _ => (8 + (i as u32 - 232) * 10) * 0x010101,
    }
}

/// What a key without a letter means to a program in a terminal.
fn sequence(key: &str, held: Modifiers, app: bool) -> Option<String> {
    let with = 1 + held.shift as u8 + 2 * held.alt as u8 + 4 * held.control as u8;
    let letter = |end: char| match (with, app) {
        (1, true) => format!("\x1bO{end}"),
        (1, false) => format!("\x1b[{end}"),
        _ => format!("\x1b[1;{with}{end}"),
    };
    let number = |n: u8| if with == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{with}~") };
    Some(match key {
        // Claude Code and other programs take this for a new line.
        "enter" if held.shift || held.alt => "\x1b\r".into(),
        "enter" => "\r".into(),
        "backspace" if held.control => "\x17".into(),
        "backspace" if held.alt => "\x1b\x7f".into(),
        "backspace" => "\x7f".into(),
        "tab" if held.control => return None,
        "tab" => if held.shift { "\x1b[Z".into() } else { "\t".into() },
        "escape" => "\x1b".into(),
        "space" if held.control => "\0".into(),
        "up" => letter('A'),
        "down" => letter('B'),
        "right" => letter('C'),
        "left" => letter('D'),
        "home" => letter('H'),
        "end" => letter('F'),
        "insert" => number(2),
        "delete" => number(3),
        "pageup" => number(5),
        "pagedown" => number(6),
        "f1" | "f2" | "f3" | "f4" => {
            let end = (b'P' + key.as_bytes()[1] - b'1') as char;
            if with == 1 { format!("\x1bO{end}") } else { format!("\x1b[1;{with}{end}") }
        }
        "f5" => number(15),
        "f6" => number(17),
        "f7" => number(18),
        "f8" => number(19),
        "f9" => number(20),
        "f10" => number(21),
        "f11" => number(23),
        "f12" => number(24),
        _ => {
            let [byte] = key.as_bytes() else { return None };
            match byte {
                // Ctrl and Alt together write a sign on many keyboards.
                _ if held.control && held.alt => return None,
                b'a'..=b'z' | b'[' | b'\\' | b']' | b'^' | b'_' if held.control => ((byte & 0x1f) as char).into(),
                _ if held.alt => format!("\x1b{}", if held.shift { key.to_uppercase() } else { key.into() }),
                _ => return None,
            }
        }
    })
}

impl EntityInputHandler for Terminal {
    fn text_for_range(&mut self, _: std::ops::Range<usize>, _: &mut Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked.clear();
    }

    fn replace_text_in_range(&mut self, _: Option<std::ops::Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        if !text.is_empty() {
            self.typed(text);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.into();
        cx.notify();
    }

    fn bounds_for_range(&mut self, _: std::ops::Range<usize>, _: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let at = self.term.lock().grid().cursor.point;
        let corner = self.origin + point(self.letter.width * at.column.0 as f32, self.letter.height * at.line.0 as f32);
        Some(Bounds::new(corner, self.letter))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Render for Terminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (view, focus) = (cx.entity(), self.focus.clone());
        let screen = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
                let this = view.read(cx);
                let id = window.text_system().resolve_font(&Font { family: this.font.clone(), ..font("") });
                let width = window.text_system().ch_advance(id, px(this.size)).unwrap_or(px(8.));
                let letter = size(width, px((this.size * 1.4).round()));
                let on = focus.is_focused(window);
                view.update(cx, |this, cx| {
                    this.fit(bounds, letter);
                    this.draw(on, window, cx);
                });
            },
        );
        div()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .cursor_text()
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    let (at, side) = this.cell(event.position);
                    let kind = match event.click_count {
                        1 => SelectionType::Simple,
                        2 => SelectionType::Semantic,
                        _ => SelectionType::Lines,
                    };
                    this.term.lock().selection = Some(Selection::new(kind, at, side));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    let (at, side) = this.cell(event.position);
                    if let Some(selection) = &mut this.term.lock().selection {
                        selection.update(at, side);
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    let mut term = this.term.lock();
                    if term.selection.as_ref().is_some_and(Selection::is_empty) {
                        term.selection = None;
                    }
                }),
            )
            // As in the terminal of Windows: copies what is selected, otherwise pastes.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    if !this.copy(cx)
                        && let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
                    {
                        this.paste_text(&text);
                    }
                    cx.notify();
                }),
            )
            .child(screen.size_full())
    }
}

#[derive(Default)]
pub struct Terminals {
    pub open: bool,
    pub list: Vec<Entity<Terminal>>,
    at: usize,
}

impl Ourania {
    /// Shows the terminal and goes into it, or hides it again.
    pub fn toggle_terminal(&mut self, _: &ShowTerminal, window: &mut Window, cx: &mut Context<Self>) {
        self.terminals.open = !self.terminals.open;
        if !self.terminals.open {
            self.focus_text(window, cx);
        } else if self.terminals.list.is_empty() {
            self.new_terminal(window, cx);
        } else {
            self.terminals.list[self.terminals.at].read(cx).focus.clone().focus(window, cx);
        }
        cx.notify();
    }

    pub fn new_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.root.clone().or_else(std::env::home_dir);
        let font = SharedString::from(self.settings.text_of("editor.font_family").to_string());
        let line = match start(dir) {
            Ok(line) => line,
            Err(why) => {
                self.terminals.open = !self.terminals.list.is_empty();
                return self.warn("The terminal did not start", &why.to_string(), window, cx);
            }
        };
        let terminal = cx.new(|cx| Terminal::new(line, font, cx));
        cx.subscribe_in(&terminal, window, |this, terminal, _: &Over, window, cx| {
            if let Some(i) = this.terminals.list.iter().position(|t| t == terminal) {
                this.end_terminal(i, window, cx);
            }
        })
        .detach();
        // Its name is in the row above it.
        cx.observe(&terminal, |_, _, cx| cx.notify()).detach();
        terminal.read(cx).focus.clone().focus(window, cx);
        self.terminals.list.push(terminal);
        self.terminals.at = self.terminals.list.len() - 1;
        self.terminals.open = true;
        cx.notify();
    }

    fn end_terminal(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let list = &mut self.terminals;
        if i < list.list.len() {
            list.list.remove(i);
        }
        if i < list.at || list.at >= list.list.len() {
            list.at = list.at.saturating_sub(1);
        }
        if list.list.is_empty() {
            list.open = false;
            self.focus_text(window, cx);
        } else {
            list.list[list.at].read(cx).focus.clone().focus(window, cx);
        }
        cx.notify();
    }

    pub fn terminal(&self, cx: &mut Context<Self>) -> Option<Div> {
        let now = self.terminals.list.get(self.terminals.at).filter(|_| self.terminals.open)?;
        let tabs = self.terminals.list.iter().enumerate().map(|(i, terminal)| {
            let on = i == self.terminals.at;
            div()
                .id(("terminal", i))
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(26.))
                .pl(px(9.))
                .pr(px(4.))
                .rounded(px(7.))
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(rgb(if on { ui().ink } else { ui().muted }))
                .when(on, |d| d.bg(rgb(ui().slot)).font_weight(FontWeight::SEMIBOLD))
                .child(div().max_w(px(180.)).truncate().child(terminal.read(cx).title.clone()))
                .child(small_button(("terminal-end", i), icon("close", 13., ui().muted), "End it").size(px(18.)).on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.end_terminal(i, window, cx)
                })))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.terminals.at = i;
                    this.terminals.list[i].read(cx).focus.clone().focus(window, cx);
                    cx.notify();
                }))
        });
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(40.))
            .pl(px(12.))
            .pr(px(10.))
            .child(div().mr(px(4.)).child(icon("terminal", 17., ui().muted)))
            .children(tabs.collect::<Vec<_>>())
            .child(small_button("terminal-new", icon("plus", 16., ui().muted), "Another terminal").on_click(cx.listener(|this, _, window, cx| this.new_terminal(window, cx))))
            .child(div().flex_1())
            .child(small_button("terminal-hide", icon("chevron-down", 16., ui().muted), "Hide (Ctrl J)").on_click(cx.listener(|this, _, window, cx| this.toggle_terminal(&ShowTerminal, window, cx))));
        let card = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(rgb(ui().paper))
            .rounded(px(14.))
            .overflow_hidden()
            .child(head)
            .child(div().flex_1().min_h_0().pl(px(16.)).pr(px(8.)).pb(px(10.)).child(now.clone()));
        let tall = relative(self.settings.number("layout.terminal_height"));
        Some(div().flex().flex_col().flex_none().h(tall).min_h(px(120.)).child(self.edge(Edge::Terminal, cx)).child(card))
    }
}

#[cfg(test)]
mod tests {
    use super::{Modifiers, indexed, sequence};

    #[test]
    fn keys_become_what_programs_expect() {
        let (none, ctrl) = (Modifiers::none(), Modifiers { control: true, ..Default::default() });
        let shift = Modifiers { shift: true, ..Default::default() };
        for (key, held, app, want) in [
            ("up", none, false, Some("\x1b[A")), ("up", none, true, Some("\x1bOA")), ("left", ctrl, true, Some("\x1b[1;5D")),
            ("c", ctrl, false, Some("\x03")), ("enter", none, false, Some("\r")), ("tab", shift, false, Some("\x1b[Z")),
            ("delete", none, false, Some("\x1b[3~")), ("a", none, false, None), ("ş", none, false, None),
            ("q", Modifiers { control: true, alt: true, ..Default::default() }, false, None),
        ] {
            assert_eq!(sequence(key, held, app).as_deref(), want, "{key}");
        }
    }

    #[test]
    fn the_wide_palette_has_the_usual_colors() {
        assert_eq!((indexed(16), indexed(196), indexed(231), indexed(232), indexed(255)), (0, 0xFF0000, 0xFFFFFF, 0x080808, 0xEEEEEE));
    }
}

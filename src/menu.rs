//! Reads a DeluxeMenus menu out of YAML text and keeps the line of every value,
//! so that a click on a slot can find its place in the file.

mod check;

use std::ops::Range;

use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::Marker;

pub use check::{Problem, find as problems};

#[derive(Debug)]
enum Node {
    Text(String),
    List(Vec<Node>),
    Map(Vec<(String, usize, Node)>),
}

#[derive(Default)]
struct Builder {
    stack: Vec<(Node, Option<(String, usize)>)>,
    root: Option<Node>,
}

impl Builder {
    fn add(&mut self, node: Node, line: usize) {
        match self.stack.last_mut() {
            None => {
                self.root.get_or_insert(node);
            }
            Some((Node::List(list), _)) => list.push(node),
            Some((Node::Map(map), key)) => match (key.take(), node) {
                (Some((name, at)), node) => map.push((name, at, node)),
                (None, Node::Text(name)) => *key = Some((name, line)),
                (None, _) => *key = Some((String::new(), line)),
            },
            Some((Node::Text(_), _)) => {}
        }
    }
}

impl MarkedEventReceiver for Builder {
    fn on_event(&mut self, event: Event, mark: Marker) {
        let line = mark.line().saturating_sub(1);
        match event {
            Event::Scalar(text, ..) => self.add(Node::Text(text), line),
            Event::Alias(_) => self.add(Node::Text(String::new()), line),
            Event::SequenceStart(..) => self.stack.push((Node::List(Vec::new()), None)),
            Event::MappingStart(..) => self.stack.push((Node::Map(Vec::new()), None)),
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some((node, _)) = self.stack.pop() {
                    self.add(node, line);
                }
            }
            _ => {}
        }
    }
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        let Node::Map(map) = self else { return None };
        map.iter().find(|(name, ..)| name == key).map(|(.., node)| node)
    }
    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Node::Text(text) => Some(text),
            _ => None,
        }
    }
    fn list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Some(Node::Text(text)) => vec![text.clone()],
            Some(Node::List(list)) => {
                list.iter().filter_map(|n| if let Node::Text(t) = n { Some(t.clone()) } else { None }).collect()
            }
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    /// The line of the item's key, counted from zero.
    pub line: usize,
    pub material: String,
    pub slots: Vec<usize>,
    pub name: String,
    pub lore: Vec<String>,
    pub priority: i64,
    pub conditional: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: String,
    pub size: usize,
    pub items: Vec<Item>,
}

#[derive(Debug, PartialEq)]
pub enum Material<'a> {
    /// An item of the game, by its id.
    Vanilla(String),
    /// A player head: `head-`, `basehead-`, `texture-` and friends.
    Head,
    /// From another plugin, such as Nexo or ItemsAdder.
    Plugin(&'a str, &'a str),
    /// Only known on a running server.
    Placeholder(&'a str),
}

pub fn material(raw: &str) -> Material<'_> {
    if raw.contains('%') && !raw.starts_with("head-") {
        return Material::Placeholder(raw.strip_prefix("placeholder-").unwrap_or(raw));
    }
    match raw.split_once('-') {
        Some((kind, _)) if matches!(kind, "head" | "basehead" | "texture" | "hdb") => Material::Head,
        Some((kind, id)) => Material::Plugin(kind, id),
        None => Material::Vanilla(raw.trim_start_matches("minecraft:").to_lowercase()),
    }
}

/// Numbers and ranges: `4`, `0-8`.
fn slots(node: &Node) -> Vec<usize> {
    let mut raw = node.list("slots");
    if raw.is_empty() {
        raw = node.list("slot");
    }
    raw.iter()
        .flat_map(|text| {
            let (from, to) = text.split_once('-').unwrap_or((text, text));
            match (from.trim().parse::<usize>(), to.trim().parse::<usize>()) {
                (Ok(from), Ok(to)) => (from..=to.min(53)).collect(),
                _ => Vec::new(),
            }
        })
        .filter(|slot| *slot < 54)
        .collect()
}

/// `None` when the text is not valid YAML or not a DeluxeMenus menu.
///
/// A menu has items that name a material and a place, and at least one of the
/// settings that only a menu has.
pub fn read(text: &str) -> Option<Menu> {
    let mut builder = Builder::default();
    Parser::new_from_str(text).load(&mut builder, false).ok()?;
    from(&builder.root?)
}

fn from(root: &Node) -> Option<Menu> {
    let Some(Node::Map(entries)) = root.get("items") else { return None };
    let items: Vec<Item> = entries
        .iter()
        .filter_map(|(key, line, node)| {
            Some(Item {
                key: key.clone(),
                line: *line,
                material: node.text("material")?.to_string(),
                slots: slots(node),
                name: node.text("display_name").unwrap_or_default().to_string(),
                lore: node.list("lore"),
                priority: node.text("priority").and_then(|p| p.parse().ok()).unwrap_or(0),
                conditional: node.get("view_requirement").is_some(),
            })
        })
        .collect();
    let named = ["menu_title", "open_command", "inventory_type", "register_command"];
    if !items.iter().any(|i| !i.slots.is_empty()) || !named.iter().any(|key| root.get(key).is_some()) {
        return None;
    }
    let size = root.text("size").and_then(|s| s.parse::<usize>().ok()).unwrap_or(54);
    Some(Menu {
        title: root.text("menu_title").unwrap_or_default().to_string(),
        size: size.clamp(9, 54).div_ceil(9) * 9,
        items,
    })
}

/// A name in a YAML file that somebody may want to go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// The names around it, outermost first.
    pub above: Vec<String>,
    pub line: usize,
}

/// Every name in a file. A menu only gives its settings and items, without
/// the settings of each item.
pub fn places(text: &str) -> Vec<Place> {
    fn walk(node: &Node, above: &[String], deep: usize, out: &mut Vec<Place>) {
        match node {
            Node::Map(map) if above.len() < deep => {
                for (name, line, below) in map.iter().filter(|(name, ..)| !name.is_empty()) {
                    out.push(Place { name: name.clone(), above: above.to_vec(), line: *line });
                    walk(below, &[above, &[name.clone()]].concat(), deep, out);
                }
            }
            Node::List(list) => list.iter().for_each(|n| walk(n, above, deep, out)),
            _ => {}
        }
    }
    let mut builder = Builder::default();
    // What comes before a mistake is still worth going to.
    Parser::new_from_str(text).load(&mut builder, false).ok();
    let mut out = Vec::new();
    if let Some(root) = builder.root {
        walk(&root, &[], if from(&root).is_some() { 2 } else { usize::MAX }, &mut out);
    }
    out
}

impl Menu {
    /// Everything that can appear in a slot, the one the server tries first in front.
    pub fn at(&self, slot: usize) -> Vec<&Item> {
        let mut found: Vec<_> = self.items.iter().filter(|i| i.slots.contains(&slot)).collect();
        found.sort_by_key(|i| i.priority);
        found
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn blank(line: &str) -> bool {
    let line = line.trim_start();
    line.is_empty() || line.starts_with('#')
}

/// The first line of an item's settings and the line after its last one.
fn body(lines: &[&str], item: &Item) -> Option<(usize, usize)> {
    let edge = indent(lines.get(item.line)?);
    let inside = |i: &usize| !blank(lines[*i]) && indent(lines[*i]) > edge;
    let stop = (item.line + 1..lines.len()).find(|i| !blank(lines[*i]) && indent(lines[*i]) <= edge).unwrap_or(lines.len());
    let first = (item.line + 1..stop).find(inside)?;
    Some((first, (first..stop).rfind(inside)? + 1))
}

/// The lines of one setting of an item, with the lists or text below it.
fn setting(lines: &[&str], item: &Item, name: &str) -> Option<(usize, usize)> {
    let (first, end) = body(lines, item)?;
    let edge = indent(lines[first]);
    let start = (first..end).find(|i| {
        indent(lines[*i]) == edge && lines[*i][edge..].strip_prefix(name).is_some_and(|rest| rest.starts_with(':'))
    })?;
    // A list may start in the same column as its name.
    let below = |i: &usize| indent(lines[*i]) > edge || lines[*i][edge..].starts_with('-');
    let stop = (start + 1..end).find(|i| !blank(lines[*i]) && !below(i)).unwrap_or(end);
    Some((start, (start..stop).rfind(|i| !blank(lines[*i]))? + 1))
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Reads the result back: only the wanted change may show.
fn checked(new: String, mut want: Menu) -> Option<String> {
    let mut got = read(&new)?;
    got.items.iter_mut().chain(&mut want.items).for_each(|i| i.line = 0);
    (got == want).then_some(new)
}

/// Puts `block` in place of a setting, or below the material when it is new.
fn put(text: &str, item: &Item, name: &str, block: &str) -> Option<String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let (start, end) = setting(&lines, item, name).or_else(|| {
        let (_, end) = setting(&lines, item, "material")?;
        Some((end, end))
    })?;
    lines.splice(start..end, (!block.is_empty()).then_some(block));
    Some(lines.join("\n"))
}

fn set_value(text: &str, item: &Item, name: &str, value: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let edge = " ".repeat(indent(lines[body(&lines, item)?.0]));
    let comment = setting(&lines, item, name).map_or("", |(start, _)| {
        let old = &lines[start][edge.len() + name.len() + 1..];
        let from = old.rfind(['\'', '"']).unwrap_or(0);
        old[from..].find(" #").map_or("", |i| &old[from + i..])
    });
    put(text, item, name, &format!("{edge}{name}: {value}{comment}"))
}

/// Entries that stay the same keep the way they are written.
fn set_list(text: &str, item: &Item, name: &str, old: &[String], new: &[String], write: fn(&str) -> String) -> Option<String> {
    if new.is_empty() {
        return put(text, item, name, "");
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let (first, end) = body(&lines, item)?;
    let edge = indent(lines[first]);
    let mut head = format!("{}{name}:", " ".repeat(edge));
    // Each entry with the comments below it.
    let mut raw: Vec<Vec<&str>> = Vec::new();
    if let Some((start, end)) = setting(&lines, item, name) {
        for line in &lines[start + 1..end] {
            match raw.last_mut() {
                _ if line.trim_start().starts_with('-') => raw.push(vec![line]),
                Some(entry) => entry.push(line),
                None => head += &format!("\n{line}"),
            }
        }
    }
    let dash = raw.first().map(|entry| entry[0]).or_else(|| lines[first..end].iter().copied().find(|l| l.trim_start().starts_with('-')));
    let pad = " ".repeat(dash.map_or(edge + 2, indent));
    let known = raw.len() == old.len();
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let mut out = vec![head];
    for (i, value) in new.iter().enumerate() {
        let from = if i < start { Some(i) } else { (i + tail >= new.len()).then(|| i + old.len() - new.len()) };
        match from.filter(|_| known) {
            Some(from) => out.extend(raw[from].iter().map(|l| l.to_string())),
            None => out.push(format!("{pad}- {}", write(value))),
        }
    }
    put(text, item, name, &out.join("\n"))
}

/// Changes one item and keeps every byte that the change does not need.
/// `None` when it is written in a way that this cannot change safely.
fn change(text: &str, key: &str, edit: impl FnOnce(&mut Item), write: impl FnOnce(&Item, &Item) -> Option<String>) -> Option<String> {
    let mut want = read(text)?;
    let item = want.items.iter_mut().find(|i| i.key == key)?;
    let old = item.clone();
    edit(item);
    let new = write(&old, item)?;
    checked(new, want)
}

pub fn set_material(text: &str, key: &str, id: &str) -> Option<String> {
    change(text, key, |i| i.material = id.to_uppercase(), |old, new| set_value(text, old, "material", &new.material))
}

pub fn set_name(text: &str, key: &str, name: &str) -> Option<String> {
    change(text, key, |i| i.name = name.into(), |old, new| set_value(text, old, "display_name", &quoted(&new.name)))
}

pub fn set_lore(text: &str, key: &str, lore: Vec<String>) -> Option<String> {
    change(text, key, |i| i.lore = lore, |old, new| set_list(text, old, "lore", &old.lore, &new.lore, quoted))
}

fn set_slots(text: &str, key: &str, slots: Vec<usize>) -> Option<String> {
    change(text, key, |i| i.slots = slots, |old, new| {
        let lines: Vec<&str> = text.split('\n').collect();
        let words = |slots: &[usize]| slots.iter().map(usize::to_string).collect::<Vec<_>>();
        if setting(&lines, old, "slots").is_some() {
            return set_list(text, old, "slots", &words(&old.slots), &words(&new.slots), str::to_string);
        }
        match new.slots[..] {
            [slot] => set_value(text, old, "slot", &slot.to_string()),
            _ => None,
        }
    })
}

/// Moves what is in one slot to another. Two filled slots trade places.
pub fn move_slot(text: &str, from: usize, to: usize) -> Option<String> {
    let mut text = text.to_string();
    for item in read(&text)?.items {
        let swap = |slot: &usize| if *slot == from { to } else if *slot == to { from } else { *slot };
        let slots: Vec<usize> = item.slots.iter().map(swap).collect();
        if slots != item.slots && !(item.slots.contains(&from) && item.slots.contains(&to)) {
            text = set_slots(&text, &item.key, slots)?;
        }
    }
    Some(text)
}

/// Takes an item out of a slot, and out of the file with its last slot.
pub fn clear_slot(text: &str, key: &str, slot: usize) -> Option<String> {
    let mut menu = read(text)?;
    let at = menu.items.iter().position(|i| i.key == key)?;
    let slots: Vec<usize> = menu.items[at].slots.iter().copied().filter(|s| *s != slot).collect();
    if !slots.is_empty() {
        return set_slots(text, key, slots);
    }
    let item = menu.items.remove(at);
    let mut lines: Vec<&str> = text.split('\n').collect();
    let (_, end) = body(&lines, &item)?;
    lines.drain(item.line..end);
    checked(lines.join("\n"), menu)
}

/// The same text with a new item after the last one.
pub fn add_item(text: &str, slot: usize, id: &str) -> Option<String> {
    let menu = read(text)?;
    let mut lines: Vec<&str> = text.split('\n').collect();
    let last = menu.items.iter().max_by_key(|i| i.line)?;
    let (first, end) = body(&lines, last)?;
    let key = (1..)
        .map(|n| if n == 1 { id.to_string() } else { format!("{id}_{n}") })
        .find(|key| menu.items.iter().all(|i| i.key != *key))?;
    let (outer, inner) = (" ".repeat(indent(lines[last.line])), " ".repeat(indent(lines[first])));
    let new = format!("{outer}{key}:\n{inner}material: {}\n{inner}slot: {slot}", id.to_uppercase());
    lines.insert(end, &new);
    let text = lines.join("\n");
    let after = read(&text)?;
    let added = after.items.iter().any(|i| i.key == key && i.slots == [slot]);
    (added && after.items.len() == menu.items.len() + 1).then_some(text)
}

/// A small menu to begin with.
pub fn new(name: &str) -> String {
    let plain = |c: char| "çğıöşü".chars().position(|t| t == c).map_or(c, |i| ['c', 'g', 'i', 'o', 's', 'u'][i]);
    let command: String = name.to_lowercase().chars().map(plain).filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let command = if command.is_empty() { "menu".into() } else { command };
    let title = name.replace('\'', "''");
    format!(
        "menu_title: '{title}'\nopen_command: {command}\nsize: 27\nitems:\n  profile:\n    material: head-%player_name%\n    slot: 13\n    \
         display_name: '&6%player_name%'\n    lore:\n    - '&7Balance: &f%vault_eco_balance_formatted%'\n  close:\n    material: BARRIER\n    \
         slot: 26\n    display_name: '&cClose'\n    left_click_commands:\n    - '[close]'\n"
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub color: Option<u32>,
    pub bold: bool,
    pub text: String,
    /// `text` names a picture of the resource pack.
    pub glyph: bool,
}

pub const COLORS: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55, 0x55FFFF,
    0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

fn hex(text: &str) -> Option<u32> {
    (text.len() == 6 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

/// The color code that `text` starts with and its length.
fn color_code(text: &str) -> Option<(u32, usize)> {
    if let Some(after) = text.strip_prefix(['&', '§']) {
        let start = text.len() - after.len();
        if let Some(value) = after.strip_prefix('#').and_then(|s| s.get(..6)).and_then(hex) {
            return Some((value, start + 7));
        }
        let code = after.chars().next()?.to_digit(16)?;
        return Some((COLORS[code as usize], start + 1));
    }
    let value = text.strip_prefix("<#")?;
    (value.get(6..7)? == ">").then_some(())?;
    Some((hex(value.get(..6)?)?, 9))
}

/// Text cut into pieces by its color codes and glyph tags.
pub fn spans(raw: &str) -> Vec<Span> {
    let (mut out, mut color, mut bold, mut rest): (Vec<Span>, _, _, _) = (Vec::new(), None, false, raw);
    while let Some(c) = rest.chars().next() {
        if let Some((value, len)) = color_code(rest) {
            (color, bold, rest) = (Some(value), false, &rest[len..]);
            continue;
        }
        let after = &rest[c.len_utf8()..];
        if (c == '&' || c == '§')
            && let Some(code) = after.chars().next().map(|c| c.to_ascii_lowercase()).filter(|c| "klmnor".contains(*c))
        {
            match code {
                'r' => (color, bold) = (None, false),
                'l' => bold = true,
                _ => {}
            }
            rest = &after[1..];
            continue;
        }
        if c == '<'
            && let Some((tag, next)) = after.split_once('>')
        {
            if let Some(name) = tag.strip_prefix("glyph:") {
                out.push(Span { color, bold, text: name.into(), glyph: true });
                rest = next;
                continue;
            }
            if tag.starts_with("shift:") || tag.starts_with('/') {
                rest = next;
                continue;
            }
        }
        match out.last_mut() {
            Some(last) if !last.glyph && (last.color, last.bold) == (color, bold) => last.text.push(c),
            _ => out.push(Span { color, bold, text: c.into(), glyph: false }),
        }
        rest = after;
    }
    out
}

/// Colors the selection, or the piece of text that the cursor is in. Returns
/// the text and the range to select, so that another color can follow.
pub fn recolor(text: &str, range: Range<usize>, color: u32) -> (String, Range<usize>) {
    let code = format!("&#{color:06X}");
    let codes: Vec<Range<usize>> =
        text.char_indices().filter_map(|(i, _)| color_code(&text[i..]).map(|(_, len)| i..i + len)).collect();
    let line = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let before = codes.iter().rfind(|c| c.start >= line && c.start <= range.start);
    if range.is_empty() {
        let old = before.cloned().unwrap_or(line..line);
        let at = (range.start.max(old.end) - old.end) + old.start + code.len();
        return (format!("{}{code}{}", &text[..old.start], &text[old.end..]), at..at);
    }
    // Each line starts without a color, so each gets its own code.
    let (mut out, mut at, start) = (text.to_string(), range.end, range.start);
    let mut end = 0;
    loop {
        let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let from = line.max(start);
        let last = codes.iter().rfind(|c| c.start >= line && c.end <= at && c.end > line);
        let first = codes.iter().find(|c| c.end == from).map_or(from, |c| c.start);
        let mut plain = String::new();
        let mut i = from;
        while i < at {
            match codes.iter().find(|c| c.start == i) {
                Some(c) => i = c.end,
                None => {
                    let c = text[i..].chars().next().unwrap();
                    plain.push(c);
                    i += c.len_utf8();
                }
            }
        }
        // What follows keeps the color that it had.
        let follows = !text[at..].is_empty() && !text[at..].starts_with('\n') && !text[at..].starts_with("&r") && codes.iter().all(|c| c.start != at);
        let back = if follows { last.map_or("&r", |c| &text[c.clone()]) } else { "" };
        let new = if plain.is_empty() { String::new() } else { format!("{code}{plain}{back}") };
        let shift = new.len() as isize - (at.max(i) - first) as isize;
        end = if end == 0 { first + new.len() - back.len() } else { (end as isize + shift) as usize };
        out.replace_range(first..at.max(i), &new);
        if from == start {
            return (out, (first + code.len()).min(end)..end);
        }
        at = line - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KITS: &str = "# top\nmenu_title: '&8Kits'\nopen_command: kits\nsize: 27\nitems:\n  starter:\n    material: CHEST\n    slot: 11\n    priority: 2\n    display_name: '&6Starter'\n    lore:\n    - 'a'\n    - ''\n  glass:\n    material: BLACK_STAINED_GLASS_PANE\n    slots:\n    - 0-8\n    - 11\n    priority: 1\n    view_requirement:\n      requirements: {}\n";

    #[test]
    fn a_menu_is_read_with_its_lines() {
        let menu = read(KITS).unwrap();
        assert_eq!((menu.title.as_str(), menu.size, menu.items.len()), ("&8Kits", 27, 2));
        let starter = &menu.items[0];
        assert_eq!((starter.line, starter.slots.as_slice(), starter.lore.len()), (5, &[11][..], 2));
        assert_eq!(menu.items[1].slots, [0, 1, 2, 3, 4, 5, 6, 7, 8, 11]);
        let keys: Vec<_> = menu.at(11).iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["glass", "starter"], "the lower priority number is tried first");
    }

    #[test]
    fn places_have_their_names_and_lines() {
        let brief = |text: &str| places(text).into_iter().map(|p| format!("{} {}/{}", p.line, p.above.join("/"), p.name)).collect::<Vec<_>>();
        assert_eq!(brief("a:\n  b:\n    - c: 1\nd: 2\n"), ["0 /a", "1 a/b", "2 a/b/c", "3 /d"]);
        assert_eq!(brief("menu_title: x\nitems:\n  one:\n    material: STONE\n    slot: 1\n"), ["0 /menu_title", "1 /items", "2 items/one"]);
    }

    #[test]
    fn a_new_menu_can_be_read() {
        assert!(new("Yeni Menü").contains("open_command: yenimenu\n"));
        for name in ["kits", "It's çok güzel", ""] {
            let menu = read(&new(name)).unwrap();
            assert_eq!((menu.title.as_str(), menu.size, menu.items.len()), (name, 27, 2));
            assert_eq!(menu.at(26)[0].key, "close");
        }
    }

    #[test]
    fn other_yaml_is_not_a_menu() {
        for text in [
            "name: build\non: push\njobs: {}\n",
            "gui_menus:\n  kits:\n    file: kits.yml\n",
            "items:\n  sword:\n    material: STONE\n    itemname: x\n",
            "menu_title: x\nitems: {}\n",
            "menu_title: 'broken\nitems:\n",
            "",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn materials_are_told_apart() {
        assert_eq!(material("CHEST"), Material::Vanilla("chest".into()));
        assert_eq!(material("nexo-kodeks_bos"), Material::Plugin("nexo", "kodeks_bos"));
        assert_eq!(material("basehead-eyJ0"), Material::Head);
        assert_eq!(material("placeholder-%a_b%"), Material::Placeholder("%a_b%"));
    }

    #[test]
    fn colors_split_the_text() {
        let span = |color, text: &str| Span { color, text: text.into(), ..Span::default() };
        assert_eq!(spans("<shift:-8><glyph:ana>"), [Span { glyph: true, ..span(None, "ana") }]);
        assert_eq!(spans("&#F0A945Reh&lber"), [span(Some(0xF0A945), "Reh"), Span { bold: true, ..span(Some(0xF0A945), "ber") }]);
        assert_eq!(spans("a &6b<#8C9EFF>ç"), [span(None, "a "), span(Some(0xFFAA00), "b"), span(Some(0x8C9EFF), "ç")]);
        assert_eq!(spans("x & y &"), [span(None, "x & y &")]);
    }

    #[test]
    fn a_color_reaches_only_what_was_picked() {
        let at = |text: &str, range, want: &str| {
            let (new, range) = recolor(text, range, 0x112233);
            assert_eq!(new, want);
            let again = recolor(&new, range, 0xAABBCC).0;
            assert_eq!(again, want.replace("112233", "AABBCC"), "a second color replaces the first");
        };
        at("Reh", 1..1, "&#112233Reh");
        at("&#F0A945Reh &7x", 9..9, "&#112233Reh &7x");
        at("a\n&7bç", 7..7, "a\n&#112233bç");
        at("&7one two", 6..9, "&7one &#112233two");
        at("&7one two", 2..5, "&#112233one&7 two");
        at("one two", 0..3, "&#112233one&r two");
        at("&7ab\n&8cd", 3..9, "&7a&#112233b\n&#112233cd");
    }

    #[test]
    fn names_and_lore_change_without_touching_the_rest() {
        let new = set_name(KITS, "starter", "&6It's").unwrap();
        assert_eq!(new, KITS.replace("'&6Starter'", "'&6It''s'"));
        assert!(set_name(KITS, "glass", "x").unwrap().contains("GLASS_PANE\n    display_name: 'x'\n    slots:"));
        let text = KITS.replace("    - 'a'\n", "    - a # keep\n");
        let new = set_lore(&text, "starter", vec!["a".into(), "b".into(), "".into()]).unwrap();
        assert_eq!(new, text.replace("# keep\n", "# keep\n    - 'b'\n"));
        assert!(!set_lore(&text, "starter", vec![]).unwrap().contains("lore"));
        assert!(set_lore(KITS, "glass", vec!["x".into()]).is_some());
    }

    #[test]
    fn slots_move_trade_places_and_empty() {
        let text = KITS.replace("    - 11\n", "    - 12\n");
        let new = move_slot(&text, 11, 20).unwrap();
        assert_eq!(new, text.replace("slot: 11", "slot: 20"));
        let new = move_slot(&text, 11, 12).unwrap();
        assert_eq!((read(&new).unwrap().at(12)[0].key.as_str(), read(&new).unwrap().at(11)[0].key.as_str()), ("starter", "glass"));
        let new = read(&move_slot(&text, 3, 26).unwrap()).unwrap();
        assert_eq!(new.items[1].slots, [0, 1, 2, 26, 4, 5, 6, 7, 8, 12], "a range is taken apart");
        let new = clear_slot(&text, "starter", 11).unwrap();
        assert!(!new.contains("starter") && new.starts_with("# top\n") && read(&new).unwrap().items.len() == 1);
        assert_eq!(read(&clear_slot(&text, "glass", 12).unwrap()).unwrap().items[1].slots.len(), 9);
    }

    #[test]
    fn a_new_material_changes_one_line() {
        let text = KITS.replace("material: CHEST", "material: CHEST # box");
        let new = set_material(&text, "starter", "stone").unwrap();
        assert_eq!(new, text.replace("CHEST", "STONE"));
        assert_eq!(set_material("menu_title: a\nitems: {a: {material: STONE, slot: 1}}\n", "a", "dirt"), None);
    }

    #[test]
    fn a_new_item_goes_after_the_last_one() {
        let text = format!("{KITS}\n# end\nother: 1\n");
        let new = add_item(&text, 20, "chest").unwrap();
        let block = "      requirements: {}\n  chest:\n    material: CHEST\n    slot: 20\n\n# end";
        assert!(new.contains(block), "{new}");
        assert!(add_item(&new, 21, "chest").unwrap().contains("  chest_2:\n"));
    }

    /// Set OURANIA_MENUS to a folder of real menus to check them all.
    #[test]
    fn real_menus_are_recognised() {
        let Some(dir) = std::env::var_os("OURANIA_MENUS") else { return };
        let files = crate::files::index(dir.as_ref());
        let missed: Vec<_> = files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "yml"))
            .filter(|p| read(&crate::files::load(p).unwrap().0).is_none())
            .collect();
        println!("{} files, missed {missed:?}", files.len());
        for path in files.iter().filter(|p| p.extension().is_some_and(|e| e == "yml")) {
            let text = crate::files::load(path).unwrap().0;
            let Some(menu) = read(&text) else { continue };
            assert!(set_material(&text, &menu.items[0].key, "stone").is_some(), "material in {path:?}");
            assert!(add_item(&text, 0, "stone").is_some(), "new item in {path:?}");
            for item in &menu.items {
                assert_eq!(set_name(&text, &item.key, "x").and_then(|t| set_name(&t, &item.key, &item.name)).is_some(), true, "{path:?}");
                assert!(set_lore(&text, &item.key, vec!["x".into(), "".into()]).is_some(), "lore of {} in {path:?}", item.key);
            }
            for slot in (0..menu.size).filter(|slot| !menu.at(*slot).is_empty()) {
                let moved = move_slot(&text, slot, (slot + 10) % menu.size);
                assert!(moved.is_some(), "slot {slot} in {path:?}");
                assert_eq!(move_slot(&moved.unwrap(), slot, (slot + 10) % menu.size).as_ref(), Some(&text), "there and back in {path:?}");
            }
        }
        assert!(missed.is_empty());
    }
}

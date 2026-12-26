//! Finds mistakes in the text of a file: YAML that does not parse, names that
//! are used twice, and items or slots that a menu cannot have.

use std::collections::HashSet;

use yaml_rust2::parser::Parser;

use super::{Builder, Material, Node, from, material, setting};

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: usize,
    /// The first and the last column plus one, counted in characters.
    pub from: usize,
    pub to: usize,
    pub text: String,
    /// The file does not work at all, or only a part of it is wrong.
    pub error: bool,
}

/// Places that DeluxeMenus accepts instead of an item.
const SPECIAL: [&str; 8] =
    ["air", "main_hand", "off_hand", "armor_helmet", "armor_chestplate", "armor_leggings", "armor_boots", "water_bottle"];

/// A problem with the part of a line that `part` says, or with all of it.
fn on(lines: &[&str], line: usize, part: &str, text: String, error: bool) -> Problem {
    let row = lines.get(line).copied().unwrap_or_default();
    let body = row.trim();
    let part = if !part.is_empty() && row.contains(part) { part } else { body };
    let start = row.find(part).unwrap_or(0);
    let from = row[..start].chars().count();
    Problem { line, from, to: from + part.chars().count().max(1), text, error }
}

fn twice(node: &Node, lines: &[&str], out: &mut Vec<Problem>) {
    match node {
        Node::Text(_) => {}
        Node::List(list) => list.iter().for_each(|n| twice(n, lines, out)),
        Node::Map(map) => {
            let mut seen = HashSet::new();
            for (key, line, below) in map {
                if !key.is_empty() && key != "<<" && !seen.insert(key) {
                    out.push(on(lines, *line, key, format!("{key} is here twice, only one of them counts."), false));
                }
                twice(below, lines, out);
            }
        }
    }
}

/// How many letters have to change to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let best = (corner + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row[b.len()]
}

/// Every mistake in a YAML file, the first line first. `game` is the version
/// that is installed and its items, which only a menu needs.
pub fn find<S: AsRef<str>>(text: &str, game: Option<(&str, &[S])>) -> Vec<Problem> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut builder = Builder::default();
    if let Err(why) = Parser::new_from_str(text).load(&mut builder, false) {
        // The parser may only notice on the empty lines below.
        let at = why.marker().line().saturating_sub(1).min(lines.len() - 1);
        let at = (0..=at).rev().find(|i| !lines[*i].trim().is_empty()).unwrap_or(0);
        return vec![on(&lines, at, "", format!("This is not valid YAML: {}.", why.info()), true)];
    }
    let mut out = Vec::new();
    let Some(root) = builder.root else { return out };
    twice(&root, &lines, &mut out);
    let Some(menu) = from(&root) else {
        out.sort_by_key(|p| (p.line, p.from));
        return out;
    };
    for item in &menu.items {
        let line = |name| setting(&lines, item, name).map_or(item.line, |(start, _)| start);
        if let (Some((version, names)), Material::Vanilla(id)) = (game, material(&item.material))
            && !SPECIAL.contains(&id.as_str())
            && !names.iter().any(|n| n.as_ref() == id)
        {
            let near = names.iter().map(|n| (distance(&id, n.as_ref()), n.as_ref())).min().filter(|(far, _)| *far <= 2);
            let hint = near.map_or(String::new(), |(_, name)| format!(" Did you mean {}?", name.to_uppercase()));
            let raw = item.material.as_str();
            out.push(on(&lines, line("material"), raw, format!("Minecraft {version} has no item {}.{hint}", id.to_uppercase()), false));
        }
        if let Some(slot) = item.slots.iter().find(|s| **s >= menu.size) {
            let name = if setting(&lines, item, "slots").is_some() { "slots" } else { "slot" };
            out.push(on(&lines, line(name), "", format!("Slot {slot} is outside this menu, its last one is {}.", menu.size - 1), false));
        }
    }
    out.sort_by_key(|p| (p.line, p.from));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: Option<(&str, &[&str])> = Some(("1.21.11", &["stone", "grass_block"]));

    fn brief(text: &str) -> Vec<(usize, usize, usize, String)> {
        find(text, GAME).into_iter().map(|p| (p.line, p.from, p.to, p.text)).collect()
    }

    #[test]
    fn broken_yaml_is_one_error() {
        let found = find("a: 1\nb: [1, 2\n\n", GAME);
        assert!(found.len() == 1 && found[0].error && found[0].line == 1, "{found:?}");
        assert!(find("", GAME).is_empty() && find("a: 1\n", GAME).is_empty());
    }

    #[test]
    fn a_name_that_is_used_twice_is_found() {
        let found = brief("çay:\n  a: 1\n  b: 2\n  a: 3\nlist:\n  - a: 1\n  - a: 1\n");
        assert_eq!(found, [(3, 2, 3, "a is here twice, only one of them counts.".into())]);
    }

    #[test]
    fn a_menu_is_checked_against_the_game() {
        let text = "menu_title: x\nsize: 9\nitems:\n  a:\n    material: GRAS_BLOCK\n    slot: 0\n  b:\n    material: head-%player_name%\n    slot: 12\n  c:\n    material: OFF_HAND\n    slot: 1\n  d:\n    material: nexo-coin\n    slot: 2\n";
        assert_eq!(
            brief(text),
            [
                (4, 14, 24, "Minecraft 1.21.11 has no item GRAS_BLOCK. Did you mean GRASS_BLOCK?".into()),
                (8, 4, 12, "Slot 12 is outside this menu, its last one is 8.".into()),
            ]
        );
        // Without the game there is nothing to compare with.
        assert_eq!(find::<&str>(text, None).len(), 1);
    }
}

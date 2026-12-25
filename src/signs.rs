//! Items and glyphs of other plugins only exist on the server, so each gets a
//! symbol of its own. The user can pick another one, which is remembered.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use crate::menu::{Item, Material, Menu, material, spans};

/// The name and the drawing of every symbol, from the Solar icon set.
static ALL: LazyLock<Vec<(&str, &str)>> =
    LazyLock::new(|| include_str!("../assets/symbols.txt").lines().filter_map(|line| line.split_once('\t')).collect());

/// Words that say what an item is, in English and Turkish.
const HINTS: [(&str, &str); 24] = [
    ("sol_tik", "mouse"), ("click", "mouse"), ("kilit", "lock-keyhole"), ("lock", "lock-keyhole"), ("hazir", "gift"),
    ("reward", "gift"), ("alindi", "check-circle"), ("tamam", "check-circle"), ("bekle", "hourglass"), ("altin", "coins"),
    ("gold", "coins"), ("gumus", "medal-star"), ("para", "money-bag"), ("coin", "dollar"), ("olta", "fishing-rod"),
    ("inci", "diamond"), ("gem", "diamond"), ("fish", "fish"), ("balik", "fish"), ("sword", "sledgehammer"), ("key", "key"),
    ("ocean", "ship"), ("river", "waterdrop"), ("close", "close-circle"),
];

pub fn count() -> usize {
    ALL.len()
}

pub fn name(i: usize) -> &'static str {
    ALL[i].0
}

pub fn svg(name: &str) -> Option<String> {
    let (_, body) = ALL.iter().find(|(n, _)| *n == name)?;
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{body}</svg>"#))
}

/// What the item needs a symbol for: its material and the glyphs in its text.
pub fn custom(item: &Item) -> Vec<String> {
    let mut out = Vec::new();
    if matches!(material(&item.material), Material::Plugin(..) | Material::Placeholder(_)) {
        out.push(item.material.clone());
    }
    for text in std::iter::once(&item.name).chain(&item.lore) {
        out.extend(spans(text).into_iter().filter(|s| s.glyph).map(|s| format!("glyph:{}", s.text)));
    }
    let mut seen = HashSet::new();
    out.retain(|key| seen.insert(key.clone()));
    out
}

/// The part of a key that a person reads.
pub fn label(key: &str) -> &str {
    let key = key.strip_prefix("glyph:").or_else(|| key.strip_prefix("placeholder-")).unwrap_or(key);
    if key.contains('%') { key.trim_matches('%') } else { key.split_once('-').map_or(key, |(_, id)| id) }
}

fn number(key: &str) -> usize {
    // The standard hasher may change between versions, the symbols should not.
    key.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) as usize
}

/// One color per key, readable on the light or dark theme in use.
pub fn color(key: &str) -> u32 {
    let light = [0x2F2FE4, 0x8A3FD8, 0x0B7F86, 0xC2500F, 0xC0286F, 0x2C7D3A, 0x956A00];
    let dark = [0x9A9AFF, 0xCB9CFF, 0x5FD3DA, 0xFFA36B, 0xFF8FBF, 0x86D995, 0xF0C75E];
    (if crate::themes::ui().dark { dark } else { light })[number(key) / 131 % 7]
}

/// A symbol for everything in the menu that needs one, none twice while enough are left.
pub fn assign(menu: &Menu, chosen: &BTreeMap<String, String>) -> HashMap<String, &'static str> {
    let mut out: HashMap<String, &'static str> = HashMap::new();
    let mut used = HashSet::new();
    let keys: Vec<String> = menu.items.iter().flat_map(custom).collect();
    for key in &keys {
        if let Some((name, _)) = chosen.get(key).and_then(|want| ALL.iter().find(|(n, _)| n == want)) {
            out.insert(key.clone(), name);
            used.insert(*name);
        }
    }
    for key in &keys {
        if out.contains_key(key) {
            continue;
        }
        let hint = HINTS.iter().find(|(word, _)| label(key).to_lowercase().contains(word)).map(|(_, name)| *name);
        let start = number(key) % ALL.len();
        let mut free = (0..ALL.len()).map(|i| ALL[(start + i) % ALL.len()].0).filter(|name| !used.contains(name));
        let name = hint.filter(|name| !used.contains(name)).or_else(|| free.next()).unwrap_or(ALL[start].0);
        out.insert(key.clone(), name);
        used.insert(name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_custom_item_gets_its_own_symbol() {
        let items: String = (0..60).map(|i| format!("  a{i}:\n    material: nexo-thing_{i}\n    slot: 1\n")).collect();
        let menu = crate::menu::read(&format!("menu_title: x\nitems:\n{items}")).unwrap();
        let chosen = BTreeMap::from([("nexo-thing_7".to_string(), "fish".to_string())]);
        let signs = assign(&menu, &chosen);
        assert_eq!(signs["nexo-thing_7"], "fish");
        assert_eq!(signs.values().collect::<HashSet<_>>().len(), 60);
        assert_eq!(signs, assign(&menu, &chosen));
    }

    #[test]
    fn hints_and_labels_name_real_symbols() {
        assert!(HINTS.iter().all(|(_, name)| svg(name).is_some()));
        assert_eq!([label("nexo-a_b"), label("glyph:x"), label("placeholder-%a_b%")], ["a_b", "x", "a_b"]);
    }
}

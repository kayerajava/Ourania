//! The placeholders of PlaceholderAPI, those that the user added, and what
//! they look like with a value in place.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use serde_json::Value;

/// The user's own placeholders and the value to show for each.
pub type Own = BTreeMap<String, String>;

/// Expansion and placeholder, from the list in the wiki of PlaceholderAPI.
static ALL: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    let mut group = "";
    let mut out = Vec::new();
    for line in include_str!("../assets/placeholders.txt").lines() {
        match line.strip_prefix("# ") {
            Some(name) => group = name,
            None => out.push((group, line)),
        }
    }
    out
});

/// What the most used ones show in a preview.
const SAMPLES: [(&str, &str); 24] = [
    ("%player_name%", "Steve"),
    ("%player_displayname%", "Steve"),
    ("%player_uuid%", "8667ba71-b85a-4004-af54-457a9734eed7"),
    ("%player_level%", "30"),
    ("%player_exp%", "0.5"),
    ("%player_health%", "20"),
    ("%player_max_health%", "20"),
    ("%player_food_level%", "20"),
    ("%player_ping%", "24"),
    ("%player_world%", "world"),
    ("%player_x%", "128"),
    ("%player_y%", "64"),
    ("%player_z%", "-256"),
    ("%player_gamemode%", "SURVIVAL"),
    ("%server_name%", "Server"),
    ("%server_online%", "42"),
    ("%server_max_players%", "100"),
    ("%server_tps%", "20.0"),
    ("%vault_eco_balance%", "12500.0"),
    ("%vault_eco_balance_fixed%", "12500"),
    ("%vault_eco_balance_formatted%", "12.5k"),
    ("%vault_eco_balance_commas%", "12,500"),
    ("%vault_group%", "member"),
    ("%vault_prefix%", "[Member] "),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// The plugin it belongs to, or that it is the user's own.
    pub group: String,
    pub text: String,
}

/// Where the placeholders are in a text.
pub fn tokens(text: &str) -> Vec<Range<usize>> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(start) = text[at..].find('%').map(|i| at + i) {
        let Some(end) = text[start + 1..].find('%').map(|i| start + 1 + i) else { break };
        let inner = &text[start + 1..end];
        if inner.contains('_') && !inner.contains(char::is_whitespace) {
            out.push(start..end + 1);
            at = end + 1;
        } else {
            // This one closed nothing, so it may open the next.
            at = end;
        }
    }
    out
}

/// Whether `text` fits `pattern`, whose `<parts>` stand for any text.
fn fits(pattern: &str, text: &str) -> bool {
    let close = |open| match open {
        '<' => '>',
        '{' => '}',
        '[' => ']',
        _ => ')',
    };
    let Some(open) = pattern.find(['<', '{', '[', '(']) else { return pattern.eq_ignore_ascii_case(text) };
    let c = pattern[open..].chars().next().unwrap();
    let Some(end) = pattern[open..].find(close(c)).map(|i| open + i + 1) else { return pattern.eq_ignore_ascii_case(text) };
    let Some(head) = text.get(..open).filter(|t| t.eq_ignore_ascii_case(&pattern[..open])) else { return false };
    let rest = &text[head.len()..];
    // Brackets may also be written as they are.
    rest.char_indices().skip(1).any(|(i, _)| fits(&pattern[end..], &rest[i..]))
}

/// Every placeholder on a line of its own, for Claude to search.
pub fn list(own: &Own) -> String {
    let mine = own.iter().map(|(token, value)| format!("{token} (the user's own, for example {value})"));
    mine.chain(ALL.iter().map(|(group, token)| format!("{token} ({group})"))).collect::<Vec<_>>().join("\n")
}

pub fn known(token: &str, own: &Own) -> bool {
    own.contains_key(token) || ALL.iter().any(|(_, p)| fits(p, token))
}

/// Puts values in place of the placeholders that have one.
pub fn fill(text: &str, own: &Own) -> String {
    let mut out = String::new();
    let mut at = 0;
    for range in tokens(text) {
        let token = &text[range.clone()];
        let sample = || SAMPLES.iter().find(|(p, _)| *p == token).map(|(_, v)| *v);
        let value = own.get(token).map(String::as_str).filter(|v| !v.is_empty()).or_else(sample).unwrap_or(token);
        out += &text[at..range.start];
        out += value;
        at = range.end;
    }
    out + &text[at..]
}

/// Matches for a search, the closest first.
pub fn find(query: &str, own: &Own) -> Vec<Hit> {
    let query = query.trim().trim_start_matches('%').to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mine = own.keys().map(|p| ("Your own", p.as_str()));
    let usual = SAMPLES.iter().filter_map(|(s, _)| ALL.iter().find(|(_, p)| p == s).copied());
    let mut seen = HashSet::new();
    let mut hits: Vec<(usize, Hit)> = mine
        .chain(usual)
        .chain(ALL.iter().copied())
        .filter(|(_, text)| seen.insert(*text))
        .filter_map(|(group, text)| {
            let (low, name) = (text[1..].to_lowercase(), group.to_lowercase());
            let rank = if low.starts_with(&query) {
                0
            } else if words.iter().all(|w| low.contains(w)) {
                1
            } else if words.iter().all(|w| low.contains(w) || name.contains(w)) {
                2
            } else {
                return None;
            };
            Some((rank, Hit { group: group.into(), text: text.into() }))
        })
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, hit)| hit).collect()
}

/// Where the placeholder starts that the end of `line` is in the middle of.
pub fn typing(line: &str) -> Option<usize> {
    let done = tokens(line).last().map_or(0, |r| r.end);
    let start = done + line[done..].rfind('%')?;
    let rest = &line[start + 1..];
    rest.chars().all(|c| c.is_ascii_alphanumeric() || "_-.:".contains(c)).then_some(start)
}

/// A placeholder that the user typed, with its percent signs, if it can be one.
pub fn clean(text: &str) -> Option<String> {
    let text = text.trim();
    let inner = text.strip_prefix('%').and_then(|t| t.strip_suffix('%')).unwrap_or(text);
    let good = inner.contains('_') && !inner.contains(|c: char| c == '%' || c.is_whitespace() || c.is_control());
    good.then(|| format!("%{inner}%"))
}

/// The placeholders in an answer of Claude, which should hold a JSON object.
pub fn from_claude(answer: &str) -> Own {
    let json = answer.find('{').zip(answer.rfind('}')).and_then(|(a, b)| answer.get(a..=b)).unwrap_or_default();
    let value: Value = serde_json::from_str(json).unwrap_or_default();
    let pairs = value.as_object().into_iter().flatten().take(500);
    pairs
        .filter_map(|(key, value)| {
            let value = value.as_str().map_or_else(|| value.to_string(), String::from);
            let value: String = value.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
            Some((clean(key)?, value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Own {
        Own::from([("%kit_left%".into(), "3".into()), ("%player_name%".into(), "Alex".into())])
    }

    #[test]
    fn the_list_is_whole() {
        assert!(ALL.len() > 3000);
        assert!(ALL.iter().all(|(group, p)| !group.is_empty() && p.starts_with('%') && p.ends_with('%') && p.len() > 3));
        assert!(SAMPLES.iter().all(|(p, _)| ALL.iter().any(|(_, a)| a == p)), "every sample is a real placeholder");
    }

    #[test]
    fn placeholders_are_found_in_text() {
        let at = |text: &str| tokens(text).into_iter().map(|r| text[r].to_string()).collect::<Vec<_>>();
        assert_eq!(at("&6%player_name% ç %a_b-c.1%"), ["%player_name%", "%a_b-c.1%"]);
        assert_eq!(at("50% off, 20% more"), [""; 0]);
        assert_eq!(at("100%%player_name%"), ["%player_name%"]);
        assert_eq!(at("%%, %x%, %a_b\n%"), [""; 0]);
    }

    #[test]
    fn known_ones_may_have_variable_parts() {
        for p in ["%player_name%", "%vault_eco_balance_2dp%", "%vault_hasgroup_vip%", "%kit_left%", "%PLAYER_name%"] {
            assert!(known(p, &own()), "{p}");
        }
        for p in ["%player_nmae%", "%vault_hasgroup_%", "%baso_rank%"] {
            assert!(!known(p, &own()), "{p}");
        }
    }

    #[test]
    fn a_preview_puts_values_in() {
        assert_eq!(fill("&a%player_name%: %kit_left%, %baso_rank%", &own()), "&aAlex: 3, %baso_rank%");
        assert_eq!(fill("%player_name%", &Own::new()), "Steve");
        assert_eq!(fill("50% ç", &own()), "50% ç");
    }

    #[test]
    fn a_search_puts_own_ones_and_close_matches_first() {
        let names = |q: &str| find(q, &own()).into_iter().map(|h| h.text.to_string()).collect::<Vec<_>>();
        assert_eq!(names("kit_l")[0], "%kit_left%");
        assert_eq!(names("%player_na")[0], "%player_name%");
        assert_eq!(names("%player_na").iter().filter(|n| *n == "%player_name%").count(), 1);
        assert!(names("eco balance").contains(&"%vault_eco_balance%".into()));
        assert!(names("luckperms").len() > 5, "the plugin's name works too");
        assert!(names("zzzz").is_empty());
        assert_eq!(find("", &Own::new()).len(), ALL.len(), "none is listed twice");
        assert_eq!(find("", &Own::new())[0].group, "Player", "the most used ones come first");
    }

    #[test]
    fn what_is_being_typed_is_recognised() {
        let typing = |line: &str| typing(line).map(|i| line[i..].to_string());
        assert_eq!(typing("name: '%pla"), Some("%pla".into()));
        assert_eq!(typing("name: '%"), Some("%".into()));
        assert_eq!(typing("name: '%player_name% %va"), Some("%va".into()));
        assert_eq!(typing("name: '%player_name%"), None);
        assert_eq!(typing("50% off"), None);
        assert_eq!(typing("name"), None);
    }

    #[test]
    fn only_real_placeholders_are_accepted_as_own() {
        assert_eq!(clean("baso_rank"), Some("%baso_rank%".into()));
        assert_eq!(clean(" %baso_rank% "), Some("%baso_rank%".into()));
        for bad in ["", "%", "baso", "a b_c", "%a_b% %c_d%", "a_\nb"] {
            assert_eq!(clean(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn claude_answers_are_read_carefully() {
        let text = "Here:\n```json\n{\"%baso_rank%\": \"VIP\", \"%baso_n%\": 3, \"bad one\": \"x\", \"%baso_long%\": \"a\\nb\"}\n```";
        let got = from_claude(text);
        assert_eq!(got, Own::from([("%baso_rank%".into(), "VIP".into()), ("%baso_n%".into(), "3".into()), ("%baso_long%".into(), "a b".into())]));
        assert!(from_claude("I do not know this plugin.").is_empty());
    }
}

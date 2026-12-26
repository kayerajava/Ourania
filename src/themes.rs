//! Color themes. The bundled ones are in `assets/themes.json`, the user can
//! add files of the same form to the `themes` folder next to the settings.

use std::cell::Cell;
use std::path::Path;

use serde_json::{Value, json};

macro_rules! palette {
    ($($name:ident),*) => {
        /// The colors that the whole window is drawn with.
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Palette {
            pub dark: bool,
            $(pub $name: u32,)*
        }

        impl Palette {
            /// Colors that the file leaves out come from `base`.
            fn read(dark: bool, colors: &Value, base: Palette) -> Self {
                Self { dark, $($name: color(&colors[stringify!($name)]).unwrap_or(base.$name),)* }
            }
        }
    };
}

palette!(desk, field, paper, slot, tint, ink, muted, faint, accent, folder, red, string, number, comment, special);

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub colors: Palette,
}

thread_local!(static NOW: Cell<Palette> = Cell::new(bundled()[0].colors));

/// The colors of the theme in use.
pub fn ui() -> Palette {
    NOW.get()
}

pub fn set(colors: Palette) {
    NOW.set(colors);
}

fn color(value: &Value) -> Option<u32> {
    let hex = value.as_str()?.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(hex, 16).ok())?
}

fn one(value: &Value, base: &[Theme]) -> Option<Theme> {
    let name = value["name"].as_str().filter(|n| !n.trim().is_empty())?;
    let dark = value["mode"] == "dark";
    let base = base.iter().find(|t| t.colors.dark == dark).map(|t| t.colors).unwrap_or_default();
    Some(Theme { name: name.into(), colors: Palette::read(dark, &value["colors"], base) })
}

pub fn bundled() -> Vec<Theme> {
    let all: Value = serde_json::from_str(include_str!("../assets/themes.json")).expect("themes.json is valid");
    all.as_array().into_iter().flatten().filter_map(|v| one(v, &[])).collect()
}

/// The bundled themes and those in `dir`. A file there may replace a bundled one.
pub fn all(dir: Option<&Path>) -> Vec<Theme> {
    let mut out = bundled();
    let base = out.clone();
    let mut files: Vec<_> = dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "json")) {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let Some(theme) = serde_json::from_str(&text).ok().and_then(|v| one(&v, &base)) else { continue };
        match out.iter_mut().find(|t| t.name == theme.name) {
            Some(old) => *old = theme,
            None => out.push(theme),
        }
    }
    out
}

fn light(color: u32) -> f32 {
    let part = |shift: u32| {
        let c = (color >> shift & 0xFF) as f32 / 255.;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

/// How well one color reads on the other, from 1 to 21.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The same theme for the parts that the component library draws.
pub fn config(theme: &Theme, font_size: f32) -> Value {
    let c = theme.colors;
    let hex = |color: u32| format!("#{color:06X}");
    let syntax = |color: u32| json!({ "color": hex(color) });
    let selection = format!("{}40", hex(c.accent));
    json!({
        "name": theme.name,
        "mode": if c.dark { "dark" } else { "light" },
        "font.size": 14,
        "mono_font.size": font_size,
        "radius": 8,
        "radius.lg": 12,
        "shadow": false,
        "colors": {
            "background": hex(c.paper), "foreground": hex(c.ink), "border": hex(c.field), "caret": hex(c.accent),
            "input.border": hex(c.field), "ring": hex(c.accent),
            "muted.background": hex(c.slot), "muted.foreground": hex(c.muted),
            "accent.background": hex(c.field), "accent.foreground": hex(c.ink),
            "primary.background": hex(c.accent), "primary.hover.background": hex(c.accent),
            "primary.active.background": hex(c.accent), "primary.foreground": hex(c.paper),
            "secondary.background": hex(c.slot), "secondary.hover.background": hex(c.field),
            "secondary.active.background": hex(c.field), "secondary.foreground": hex(c.ink),
            "popover.background": hex(c.paper), "popover.foreground": hex(c.ink),
            "danger.background": hex(c.red), "danger.foreground": hex(c.paper),
            "list.active.background": hex(c.tint), "list.hover.background": hex(c.field),
            "selection.background": selection,
            "scrollbar.background": format!("{}00", hex(c.paper)),
            "scrollbar.thumb.background": hex(c.faint), "scrollbar.thumb.hover.background": hex(c.folder)
        },
        "highlight": {
            "editor.foreground": hex(c.ink), "editor.background": hex(c.paper),
            "editor.active_line.background": format!("{}14", hex(c.accent)),
            "editor.line_number": hex(c.faint), "editor.active_line_number": hex(c.accent),
            "syntax": {
                "attribute": syntax(c.accent), "keyword": syntax(c.accent), "property": syntax(c.accent),
                "boolean": syntax(c.number), "constant": syntax(c.number), "number": syntax(c.number),
                "comment": syntax(c.comment), "string": syntax(c.string),
                "label": syntax(c.special), "type": syntax(c.special), "constructor": syntax(c.special),
                "function": syntax(c.special), "tag": syntax(c.accent), "variable.special": syntax(c.number),
                "string.escape": syntax(c.number), "string.regex": syntax(c.number), "string.special": syntax(c.number),
                "title": syntax(c.accent), "link_text": syntax(c.accent), "link_uri": syntax(c.string),
                "text.literal": syntax(c.string), "operator": syntax(c.muted), "preproc": syntax(c.accent),
                "punctuation": syntax(c.muted), "punctuation.bracket": syntax(c.muted),
                "punctuation.delimiter": syntax(c.muted), "punctuation.special": syntax(c.muted)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_theme_is_whole_and_readable() {
        let raw: Value = serde_json::from_str(include_str!("../assets/themes.json")).unwrap();
        assert!(raw.as_array().unwrap().iter().all(|t| t["colors"].as_object().unwrap().values().filter(|c| color(c).is_some()).count() == 15));
        for Theme { name, colors: c } in bundled() {
            for (what, color, on, least) in [
                ("ink", c.ink, c.paper, 7.), ("ink on field", c.ink, c.field, 7.), ("muted", c.muted, c.paper, 4.5),
                ("muted on desk", c.muted, c.desk, 4.5), ("muted on slot", c.muted, c.slot, 4.5), ("accent", c.accent, c.paper, 4.5),
                ("accent on tint", c.ink, c.tint, 7.), ("red", c.red, c.paper, 4.5), ("string", c.string, c.paper, 4.5),
                ("number", c.number, c.paper, 4.5), ("comment", c.comment, c.paper, 4.5), ("special", c.special, c.paper, 4.5),
            ] {
                let got = contrast(color, on);
                assert!(got >= least, "{name}: {what} has {got:.2}");
            }
        }
    }

    #[test]
    fn a_theme_file_may_leave_colors_out() {
        let dir = std::env::temp_dir().join(format!("ourania-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), r##"{"name":"Mine","mode":"dark","colors":{"accent":"#FF0000","ink":"red"}}"##).unwrap();
        std::fs::write(dir.join("b.json"), "{ broken").unwrap();
        let themes = all(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(themes.len(), bundled().len() + 1);
        let (mine, dark) = (themes.last().unwrap().colors, bundled()[1].colors);
        assert_eq!(mine, Palette { accent: 0xFF0000, ..dark });
    }
}

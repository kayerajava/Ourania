//! Draws the icon of every item from the Minecraft that is installed on this
//! computer. Mojang does not allow others to hand out its textures, so none of
//! them are part of Ourania: no Minecraft here means no icons.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use serde_json::Value;
use zip::ZipArchive;

const ROOT: &str = "assets/minecraft/";
type V3 = [f32; 3];

pub struct Game {
    zip: ZipArchive<BufReader<File>>,
    pub version: String,
    textures: HashMap<String, Option<RgbaImage>>,
}

struct Face {
    corners: [V3; 4],
    /// In texture units from 0 to 16, one per corner.
    uv: [[f32; 2]; 4],
    texture: String,
    tint: Option<usize>,
}

pub fn versions_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(dir).join(".minecraft/versions"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let mac = home.join("Library/Application Support/minecraft/versions");
    Some(if mac.is_dir() { mac } else { home.join(".minecraft/versions") })
}

/// The folder with the versions, in the Minecraft folder that the user picked
/// or where the game puts it.
pub fn versions_in(picked: &str) -> Option<PathBuf> {
    if picked.trim().is_empty() {
        return versions_folder();
    }
    let dir = PathBuf::from(picked.trim());
    let inside = dir.join("versions");
    Some(if inside.is_dir() { inside } else { dir })
}

fn open(jar: &Path) -> Option<(i64, bool, Game)> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(jar).ok()?)).ok()?;
    let info: Value = serde_json::from_reader(zip.by_name("version.json").ok()?).ok()?;
    // Item definitions, which list every item, exist since 1.21.4.
    zip.by_name("assets/minecraft/items/stone.json").ok()?;
    let game = Game { zip, version: info["name"].as_str()?.to_string(), textures: HashMap::new() };
    Some((info["world_version"].as_i64()?, info["stable"].as_bool().unwrap_or(false), game))
}

impl Game {
    /// The newest release that is installed, or the newest snapshot without one.
    pub fn find(versions: &Path) -> Option<Self> {
        let found = std::fs::read_dir(versions).ok()?.flatten().filter_map(|dir| {
            let name = dir.file_name().into_string().ok()?;
            open(&dir.path().join(format!("{name}.jar")))
        });
        found.max_by_key(|(world, stable, _)| (*stable, *world)).map(|(.., game)| game)
    }

    pub fn items(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .zip
            .file_names()
            .filter_map(|n| Some(n.ok()?.strip_prefix(ROOT)?.strip_prefix("items/")?.strip_suffix(".json")?.to_string()))
            .filter(|n| n != "air")
            .collect();
        out.sort();
        out
    }

    fn json(&mut self, path: &str) -> Option<Value> {
        serde_json::from_reader(self.zip.by_name(&format!("{ROOT}{path}.json")).ok()?).ok()
    }

    fn texture(&mut self, name: &str) -> Option<&RgbaImage> {
        let name = name.trim_start_matches("minecraft:");
        if !self.textures.contains_key(name) {
            let mut bytes = Vec::new();
            let image = self
                .zip
                .by_name(&format!("{ROOT}textures/{name}.png"))
                .ok()
                .and_then(|mut f| f.read_to_end(&mut bytes).ok())
                .and_then(|_| image::load_from_memory(&bytes).ok())
                .map(|i| i.to_rgba8());
            self.textures.insert(name.to_string(), image);
        }
        self.textures[name].as_ref()
    }

    /// `None` for an unknown item and for the few that the game draws in code.
    pub fn icon(&mut self, item: &str, size: u32) -> Option<RgbaImage> {
        let definition = self.json(&format!("items/{item}"))?;
        let mut parts = Vec::new();
        resolve(&definition["model"], &mut parts);
        let mut canvas = RgbaImage::new(size * 2, size * 2);
        let mut depth = vec![f32::MIN; (size * size * 4) as usize];
        let mut drawn = false;
        for part in parts {
            drawn |= self.draw(&part, &mut canvas, &mut depth).is_some();
        }
        drawn.then(|| half(&canvas))
    }

    /// The model with everything it inherits.
    fn model(&mut self, name: &str) -> Option<Value> {
        let mut out = serde_json::Map::new();
        let mut textures = serde_json::Map::new();
        let mut display = Value::Null;
        let mut next = Some(name.to_string());
        for _ in 0..16 {
            let Some(name) = next.take() else { break };
            let name = name.trim_start_matches("minecraft:").to_string();
            if name.starts_with("builtin/") {
                out.insert("flat".into(), true.into());
                break;
            }
            let model = self.json(&format!("models/{name}"))?;
            for (key, value) in model["textures"].as_object().into_iter().flatten() {
                textures.entry(key.clone()).or_insert_with(|| value.clone());
            }
            if display.is_null() {
                display = model["display"]["gui"].clone();
            }
            for key in ["elements", "gui_light"] {
                if !model[key].is_null() {
                    out.entry(key).or_insert_with(|| model[key].clone());
                }
            }
            next = model["parent"].as_str().map(String::from);
        }
        out.insert("textures".into(), textures.into());
        out.insert("display".into(), display);
        Some(out.into())
    }

    fn draw(&mut self, part: &Value, canvas: &mut RgbaImage, depth: &mut [f32]) -> Option<()> {
        let special = part["type"] == "minecraft:special";
        let model = self.model(part[if special { "base" } else { "model" }].as_str()?)?;
        let tints: Vec<u32> = part["tints"].as_array().into_iter().flatten().map(tint).collect();
        if !special && model["flat"] == true && model["elements"].is_null() {
            return self.layers(&model, &tints, canvas);
        }
        let faces = if special { entity(&part["model"])? } else { elements(&model) };
        let gui = &model["display"];
        let get = |key: &str, default: f32| match gui[key].as_array() {
            Some(v) => [0, 1, 2].map(|i| v[i].as_f64().unwrap_or(default as f64) as f32),
            None => [default; 3],
        };
        let (turn, shift, scale) = (get("rotation", 0.), get("translation", 0.), get("scale", 1.));
        let flat_light = model["gui_light"] == "front";
        let place = |p: V3| {
            let p = [0, 1, 2].map(|i| (p[i] / 16. - 0.5) * scale[i]);
            let p = rotate(rotate(rotate(p, 2, turn[2]), 1, turn[1]), 0, turn[0]);
            [0, 1, 2].map(|i| p[i] + shift[i] / 16.)
        };
        for face in faces {
            let normal = cross(sub(face.corners[1], face.corners[0]), sub(face.corners[2], face.corners[0]));
            let light = match () {
                _ if flat_light => 1.,
                _ if normal[1].abs() > normal[0].abs().max(normal[2].abs()) => 1.,
                _ if normal[2].abs() >= normal[0].abs() => 0.8,
                _ => 0.6,
            };
            let color = face.tint.and_then(|i| tints.get(i)).copied().unwrap_or(0xFFFFFF);
            if let Some(texture) = self.texture(&face.texture) {
                quad(canvas, depth, face.corners.map(place), face.uv, texture, color, light);
            }
        }
        Some(())
    }

    fn layers(&mut self, model: &Value, tints: &[u32], canvas: &mut RgbaImage) -> Option<()> {
        for i in 0..8 {
            let Some(name) = lookup(&model["textures"], &format!("layer{i}")) else {
                return (i > 0).then_some(());
            };
            let texture = self.texture(&name)?;
            let (side, size) = (texture.width(), canvas.width());
            let color = tints.get(i).copied().unwrap_or(0xFFFFFF);
            for (x, y, to) in canvas.enumerate_pixels_mut() {
                let from = *texture.get_pixel(x * side / size, (y * side / size).min(texture.height() - 1));
                let from = shade(from, color, 1.);
                if from[3] == 255 || to[3] == 0 {
                    if from[3] > 0 {
                        *to = from;
                    }
                } else if from[3] > 0 {
                    let a = from[3] as f32 / 255.;
                    for c in 0..3 {
                        to[c] = (from[c] as f32 * a + to[c] as f32 * (1. - a)) as u8;
                    }
                    to[3] = to[3].max(from[3]);
                }
            }
        }
        Some(())
    }
}

/// Half the size. Clear pixels carry no color, so they must not darken the edge.
fn half(big: &RgbaImage) -> RgbaImage {
    RgbaImage::from_fn(big.width() / 2, big.height() / 2, |x, y| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| big.get_pixel(x * 2 + i, y * 2 + j).0.map(u32::from));
        let alpha: u32 = four.iter().map(|p| p[3]).sum();
        let part = |c: usize| (four.iter().map(|p| p[c] * p[3]).sum::<u32>() / alpha.max(1)) as u8;
        Rgba([part(0), part(1), part(2), (alpha / 4) as u8])
    })
}

struct Glyph {
    image: RgbaImage,
    ascent: i32,
}

/// The letters of the game. Characters outside its own pictures, for which
/// the game loads Unifont, show as an empty box.
pub struct Font(HashMap<char, Glyph>);

impl Game {
    pub fn font(&mut self) -> Option<Font> {
        let info = self.json("font/include/default")?;
        let mut font = HashMap::new();
        for provider in info["providers"].as_array()?.iter().filter(|p| p["type"] == "bitmap") {
            let file = provider["file"].as_str()?.trim_start_matches("minecraft:").trim_end_matches(".png");
            let rows: Vec<Vec<char>> =
                provider["chars"].as_array()?.iter().filter_map(|r| Some(r.as_str()?.chars().collect())).collect();
            let ascent = provider["ascent"].as_i64()? as i32;
            let sheet = self.texture(file)?;
            let (w, h) = (sheet.width() / rows.first()?.len() as u32, sheet.height() / rows.len() as u32);
            for (y, row) in rows.iter().enumerate() {
                for (x, c) in row.iter().enumerate().filter(|(_, c)| !matches!(c, '\0' | ' ')) {
                    let cell = image::imageops::crop_imm(sheet, x as u32 * w, y as u32 * h, w, h).to_image();
                    let used = cell.enumerate_pixels().filter(|(.., p)| p[3] > 0).map(|(x, ..)| x + 1).max().unwrap_or(0);
                    let image = image::imageops::crop_imm(&cell, 0, 0, used.max(1), h).to_image();
                    font.entry(*c).or_insert(Glyph { image, ascent });
                }
            }
        }
        Some(Font(font))
    }
}

impl Font {
    /// Rows above the baseline and in all, in the pixels of the font.
    pub const ASCENT: i32 = 10;
    pub const HEIGHT: i32 = 14;

    /// One line with the shadow of the game. Every font pixel becomes a
    /// square with a side of `scale`.
    pub fn write(&self, text: &str, color: u32, bold: bool, scale: u32) -> RgbaImage {
        let missing = Glyph {
            image: RgbaImage::from_fn(5, 8, |x, y| {
                let edge = x == 0 || x == 4 || y == 0 || y == 7;
                Rgba([255, 255, 255, if edge { 255 } else { 0 }])
            }),
            ascent: 7,
        };
        let glyph = |c: char| self.0.get(&c).unwrap_or(&missing);
        let wide = |c: char| if c == ' ' { 4 } else { glyph(c).image.width() + 1 } + bold as u32;
        let width: u32 = text.chars().map(wide).sum();
        let mut out = RgbaImage::new((width + 1) * scale, Self::HEIGHT as u32 * scale);
        let dark = (color >> 2) & 0x3F3F3F;
        for (shift, color) in [(1, dark), (0, color)] {
            let paint = Rgba([(color >> 16) as u8, (color >> 8) as u8, color as u8, 255]);
            let mut left = shift;
            for c in text.chars() {
                if c != ' ' {
                    let glyph = glyph(c);
                    for (x, y, _) in glyph.image.enumerate_pixels().filter(|(.., p)| p[3] > 0) {
                        let y = y as i32 + Self::ASCENT - glyph.ascent + shift as i32;
                        for x in left + x..=left + x + bold as u32 {
                            for (i, j) in (0..scale * scale).map(|n| (n % scale, n / scale)) {
                                if let Some(to) = out.get_pixel_mut_checked(x * scale + i, y.max(0) as u32 * scale + j) {
                                    *to = paint;
                                }
                            }
                        }
                    }
                }
                left += wide(c);
            }
        }
        out
    }
}

/// Picks the parts an item shows when nobody holds, uses or damages it.
fn resolve(node: &Value, out: &mut Vec<Value>) {
    match node["type"].as_str().unwrap_or_default().trim_start_matches("minecraft:") {
        "model" | "special" => out.push(node.clone()),
        "composite" => node["models"].as_array().into_iter().flatten().for_each(|m| resolve(m, out)),
        "condition" => resolve(&node["on_false"], out),
        "select" => {
            // A menu shows items the way the inventory does.
            let gui = node["cases"].as_array().into_iter().flatten().find(|case| match &case["when"] {
                Value::Array(list) => list.iter().any(|v| v == "gui"),
                one => one == "gui",
            });
            match gui {
                Some(case) => resolve(&case["model"], out),
                None if !node["fallback"].is_null() => resolve(&node["fallback"], out),
                None => resolve(&node["cases"][0]["model"], out),
            }
        }
        "range_dispatch" if !node["entries"][0].is_null() => resolve(&node["entries"][0]["model"], out),
        "range_dispatch" => resolve(&node["fallback"], out),
        _ => {}
    }
}

fn tint(source: &Value) -> u32 {
    match source["value"].as_i64().or_else(|| source["default"].as_i64()) {
        Some(color) => color as u32 & 0xFFFFFF,
        None if source["type"] == "minecraft:grass" => 0x7CBD6B,
        None => 0xFFFFFF,
    }
}

/// Follows `#name` references to a texture path.
fn lookup(textures: &Value, key: &str) -> Option<String> {
    let mut key = key.trim_start_matches('#').to_string();
    for _ in 0..16 {
        let value = &textures[&key];
        let name = value.as_str().or_else(|| value["sprite"].as_str())?;
        match name.strip_prefix('#') {
            Some(next) => key = next.to_string(),
            None => return Some(name.to_string()),
        }
    }
    None
}

const SIDES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

fn corners(side: &str, [x0, y0, z0]: V3, [x1, y1, z1]: V3) -> [V3; 4] {
    match side {
        "down" => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
        "up" => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        "north" => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
        "south" => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
        "west" => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        _ => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
    }
}

fn uv_corners([u0, v0, u1, v1]: [f32; 4], turn: usize) -> [[f32; 2]; 4] {
    let uv = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
    [0, 1, 2, 3].map(|i| uv[(i + turn) % 4])
}

fn elements(model: &Value) -> Vec<Face> {
    let v3 = |v: &Value| [0, 1, 2].map(|i| v[i].as_f64().unwrap_or(0.) as f32);
    let mut out = Vec::new();
    for element in model["elements"].as_array().into_iter().flatten() {
        let (a, b) = (v3(&element["from"]), v3(&element["to"]));
        let spin = &element["rotation"];
        for side in SIDES {
            let face = &element["faces"][side];
            let Some(texture) = face["texture"].as_str().and_then(|t| lookup(&model["textures"], t)) else { continue };
            let uv = match face["uv"].as_array() {
                Some(uv) => [0, 1, 2, 3].map(|i| uv[i].as_f64().unwrap_or(0.) as f32),
                None => match side {
                    "down" => [a[0], 16. - b[2], b[0], 16. - a[2]],
                    "up" => [a[0], a[2], b[0], b[2]],
                    "north" => [16. - b[0], 16. - b[1], 16. - a[0], 16. - a[1]],
                    "south" => [a[0], 16. - b[1], b[0], 16. - a[1]],
                    "west" => [a[2], 16. - b[1], b[2], 16. - a[1]],
                    _ => [16. - b[2], 16. - b[1], 16. - a[2], 16. - a[1]],
                },
            };
            let corners = corners(side, a, b).map(|p| {
                let origin = v3(&spin["origin"]);
                let mut p = sub(p, origin);
                for (i, name) in ["x", "y", "z"].iter().enumerate() {
                    let angle = if spin["axis"] == *name { &spin["angle"] } else { &spin[*name] };
                    let angle = angle.as_f64().unwrap_or(0.) as f32;
                    if angle == 0. {
                        continue;
                    }
                    p = rotate(p, i, angle);
                    if spin["rescale"] == true {
                        let grow = 1. / angle.to_radians().cos();
                        (0..3).filter(|j| *j != i).for_each(|j| p[j] *= grow);
                    }
                }
                [0, 1, 2].map(|i| p[i] + origin[i])
            });
            out.push(Face {
                corners,
                uv: uv_corners(uv, face["rotation"].as_u64().unwrap_or(0) as usize / 90),
                texture,
                tint: face["tintindex"].as_u64().map(|i| i as usize),
            });
        }
    }
    out
}

/// Chests, shulker boxes and heads have no model file, the game builds them
/// from boxes. Beds, banners, shields and statues stay without an icon.
fn entity(model: &Value) -> Option<Vec<Face>> {
    let kind = model["type"].as_str()?.trim_start_matches("minecraft:");
    let named = model["texture"].as_str().unwrap_or("normal").trim_start_matches("minecraft:");
    // position, size, place in the texture; whether the texture stands on its head
    let (texture, tall, upside_down, boxes): (String, f32, bool, Vec<(V3, V3, [f32; 2])>) = match kind {
        "chest" => (
            format!("entity/chest/{named}"),
            64.,
            true,
            vec![
                ([1., 0., 1.], [14., 10., 14.], [0., 19.]),
                ([1., 9., 1.], [14., 5., 14.], [0., 0.]),
                ([7., 7., 15.], [2., 4., 1.], [0., 0.]),
            ],
        ),
        "shulker_box" => (
            format!("entity/shulker/{named}"),
            64.,
            false,
            vec![([0., 0., 0.], [16., 8., 16.], [0., 28.]), ([0., 4., 0.], [16., 12., 16.], [0., 0.])],
        ),
        "head" | "player_head" => {
            let (name, tall) = match model["kind"].as_str().unwrap_or("player") {
                "skeleton" => ("skeleton/skeleton", 32.),
                "wither_skeleton" => ("skeleton/wither_skeleton", 32.),
                "zombie" => ("zombie/zombie", 64.),
                "creeper" => ("creeper/creeper", 32.),
                "player" => ("player/wide/steve", 64.),
                _ => return None,
            };
            (format!("entity/{name}"), tall, false, vec![([4., 0., 4.], [8., 8., 8.], [0., 0.])])
        }
        _ => return None,
    };
    let mut out = Vec::new();
    for (at, [w, h, d], [u, v]) in boxes {
        let to = [at[0] + w, at[1] + h, at[2] + d];
        for side in SIDES {
            let (x, y, dx, dy) = match side {
                "up" if !upside_down => (u + d, v, w, d),
                "down" if upside_down => (u + d, v, w, d),
                "up" | "down" => (u + d + w, v, w, d),
                "west" => (u, v + d, d, h),
                "east" => (u + d + w, v + d, d, h),
                // The front is the third strip on a chest and the second on a head.
                "south" if !upside_down => (u + d, v + d, w, h),
                "north" if upside_down => (u + d, v + d, w, h),
                _ => (u + d * 2. + w, v + d, w, h),
            };
            let (mut top, mut bottom) = (y, y + dy);
            if upside_down {
                (top, bottom) = (bottom, top);
            }
            let uv = [x / 4., top * 16. / tall, (x + dx) / 4., bottom * 16. / tall];
            out.push(Face { corners: corners(side, at, to), uv: uv_corners(uv, 0), texture: texture.clone(), tint: None });
        }
    }
    Some(out)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn rotate(p: V3, axis: usize, degrees: f32) -> V3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut out = p;
    out[a] = p[a] * cos - p[b] * sin;
    out[b] = p[a] * sin + p[b] * cos;
    out
}

fn shade(p: Rgba<u8>, tint: u32, light: f32) -> Rgba<u8> {
    let part = |i: usize, shift: u32| (p[i] as f32 * ((tint >> shift) & 0xFF) as f32 / 255. * light) as u8;
    Rgba([part(0, 16), part(1, 8), part(2, 0), p[3]])
}

fn quad(out: &mut RgbaImage, depth: &mut [f32], p: [V3; 4], uv: [[f32; 2]; 4], texture: &RgbaImage, tint: u32, light: f32) {
    let size = out.width() as f32;
    let p = p.map(|[x, y, z]| [(x + 0.5) * size, (0.5 - y) * size, z]);
    let (w, frame) = (texture.width() as f32, texture.width().min(texture.height()) as f32);
    // Animated textures stack their frames, everything else spans its full height.
    let h = if texture.height() > texture.width() { frame } else { texture.height() as f32 };
    for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
        let area = (p[b][0] - p[a][0]) * (p[c][1] - p[a][1]) - (p[c][0] - p[a][0]) * (p[b][1] - p[a][1]);
        if area.abs() < 1e-4 {
            continue;
        }
        let range = |i: usize| {
            let low = p[a][i].min(p[b][i]).min(p[c][i]).floor().max(0.) as u32;
            let high = p[a][i].max(p[b][i]).max(p[c][i]).ceil().clamp(0., size) as u32;
            low..high
        };
        for y in range(1) {
            for x in range(0) {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let wb = ((fx - p[a][0]) * (p[c][1] - p[a][1]) - (p[c][0] - p[a][0]) * (fy - p[a][1])) / area;
                let wc = ((p[b][0] - p[a][0]) * (fy - p[a][1]) - (fx - p[a][0]) * (p[b][1] - p[a][1])) / area;
                let wa = 1. - wb - wc;
                if wa < -1e-4 || wb < -1e-4 || wc < -1e-4 {
                    continue;
                }
                let z = p[a][2] * wa + p[b][2] * wb + p[c][2] * wc;
                let at = (y * out.width() + x) as usize;
                if z <= depth[at] {
                    continue;
                }
                let mix = |i: usize| (uv[a][i] * wa + uv[b][i] * wb + uv[c][i] * wc) / 16.;
                let tx = (mix(0) * w).clamp(0., w - 1.) as u32;
                let ty = (mix(1) * h).clamp(0., h - 1.) as u32;
                let color = shade(*texture.get_pixel(tx, ty), tint, light);
                if color[3] < 26 {
                    continue;
                }
                depth[at] = z;
                out.put_pixel(x, y, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_definitions_resolve_to_what_the_inventory_shows() {
        let plain = |name: &str| serde_json::json!({"type": "minecraft:model", "model": name});
        let node = serde_json::json!({"type": "minecraft:select", "fallback": plain("hand"), "cases": [
            {"when": ["gui", "ground"], "model": {"type": "minecraft:condition", "on_true": plain("used"), "on_false": plain("idle")}}]});
        let mut out = Vec::new();
        resolve(&node, &mut out);
        assert_eq!(out, [plain("idle")]);
    }

    /// Needs Minecraft.
    #[test]
    fn the_font_writes_turkish() {
        let Some(font) = versions_folder().and_then(|dir| Game::find(&dir)).map(|mut g| g.font().unwrap()) else { return };
        let missing: String = "AaZz09.,:!?'%/ğĞşŞıİçÇöÖüÜ»•→★✔❤☠".chars().filter(|c| !font.0.contains_key(c)).collect();
        println!("letters: {}, missing {missing:?}", font.0.len());
        assert!(!missing.contains(|c: char| c.is_alphanumeric()));
        assert_eq!(font.write("Il", 0xFFFFFF, false, 2).width(), (4 + 3 + 1) * 2);
        if let Some(path) = std::env::var_os("OURANIA_TEXT") {
            font.write("Şifalı ığdır İÇİN tıkla! gjpq", 0xFFAA00, false, 3).save(path).unwrap();
        }
    }

    /// Needs Minecraft. OURANIA_SHEET names a PNG that shows every icon.
    #[test]
    fn nearly_every_installed_item_gets_an_icon() {
        let Some(mut game) = versions_folder().and_then(|dir| Game::find(&dir)) else { return };
        let items = game.items();
        let mut sheet = RgbaImage::from_pixel(50 * 36, (items.len() as u32).div_ceil(50) * 36, Rgba([243, 243, 254, 255]));
        let mut missing = Vec::new();
        for (i, item) in items.iter().enumerate() {
            match game.icon(item, 32) {
                Some(icon) => image::imageops::overlay(&mut sheet, &icon, (i % 50 * 36 + 2) as i64, (i / 50 * 36 + 2) as i64),
                None => missing.push(item.as_str()),
            }
        }
        println!("{}: {} items, {} without icon: {missing:?}", game.version, items.len(), missing.len());
        if let Some(path) = std::env::var_os("OURANIA_SHEET") {
            sheet.save(path).unwrap();
        }
        assert!(missing.len() * 10 < items.len());
    }
}

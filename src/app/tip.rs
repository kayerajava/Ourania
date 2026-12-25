//! The tooltip of the game: its font, its shadow and its frame.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::mc::Font;
use crate::menu::{self, Item, Span};

pub struct Tip {
    lines: Vec<Vec<Piece>>,
    /// One font pixel on the screen.
    unit: f32,
}

enum Piece {
    Text(Arc<RenderImage>, f32),
    Plain(SharedString, u32),
    Symbol(&'static str, u32),
}

/// GPUI wants blue first.
pub fn picture(mut image: image::RgbaImage) -> Arc<RenderImage> {
    image.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

impl Tip {
    fn new(lines: Vec<(Vec<Span>, u32)>, font: Option<&Font>, signs: &HashMap<String, &'static str>, window: &Window, cx: &mut App) -> AnyView {
        let scale = (window.scale_factor() * 1.6).round().max(1.);
        let unit = scale / window.scale_factor();
        let piece = |span: Span, plain: u32| {
            let color = span.color.unwrap_or(plain);
            if span.glyph {
                return Piece::Symbol(signs.get(&format!("glyph:{}", span.text)).copied().unwrap_or("question-circle"), color);
            }
            match font {
                Some(font) => {
                    let image = font.write(&span.text, color, span.bold, scale as u32);
                    let width = image.width() as f32 / window.scale_factor();
                    Piece::Text(picture(image), width)
                }
                None => Piece::Plain(span.text.into(), color),
            }
        };
        let lines = lines.into_iter().map(|(spans, plain)| spans.into_iter().map(|s| piece(s, plain)).collect()).collect();
        cx.new(|cx: &mut Context<Self>| {
            cx.on_release(|tip, cx| {
                for piece in tip.lines.drain(..).flatten() {
                    if let Piece::Text(image, _) = piece {
                        cx.drop_image(image, None);
                    }
                }
            })
            .detach();
            Self { lines, unit }
        })
        .into()
    }

    /// What the game shows for an item of a menu.
    pub fn item(item: &Item, plain: &str, font: Option<&Font>, signs: &HashMap<String, &'static str>, window: &Window, cx: &mut App) -> AnyView {
        let name = if item.name.is_empty() { plain } else { &item.name };
        let mut lines = vec![(menu::spans(name), 0xFFFFFF)];
        // Text without a color is purple in the lore.
        lines.extend(item.lore.iter().map(|line| (menu::spans(line), 0xAA00AA)));
        Self::new(lines, font, signs, window, cx)
    }

    pub fn name(name: &str, font: Option<&Font>, window: &Window, cx: &mut App) -> AnyView {
        let span = Span { text: name.into(), ..Span::default() };
        Self::new(vec![(vec![span], 0xFFFFFF)], font, &HashMap::new(), window, cx)
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let u = |n: f32| px(n * self.unit);
        let lines = self.lines.iter().enumerate().map(|(i, line)| {
            let pieces = line.iter().map(|piece| match piece {
                Piece::Text(image, width) => img(image.clone())
                    .flex_none()
                    .w(px(*width))
                    .h(u(Font::HEIGHT as f32))
                    .mt(u(7. - Font::ASCENT as f32))
                    .mr(u(-1.))
                    .into_any_element(),
                Piece::Plain(text, color) => {
                    div().whitespace_nowrap().text_size(u(8.)).line_height(u(9.)).text_color(rgb(*color)).child(text.clone()).into_any_element()
                }
                Piece::Symbol(name, color) => super::symbol(name, 10. * self.unit, *color).mt(u(-1.)).mr(u(1.)).into_any_element(),
            });
            // The game leaves a gap below the name.
            div().flex().flex_none().h(u(10.)).when(i == 0 && self.lines.len() > 1, |d| d.mb(u(2.))).children(pieces)
        });
        let back = || div().absolute().bg(rgb(0x100010));
        div().pl(px(14.)).child(
            div()
                .relative()
                .child(back().left(u(1.)).right(u(1.)).top_0().bottom_0())
                .child(back().left_0().right_0().top(u(1.)).bottom(u(1.)))
                .child(
                    div().absolute().left(u(1.)).right(u(1.)).top(u(1.)).bottom(u(1.)).p(u(1.)).bg(linear_gradient(
                        180.,
                        linear_color_stop(rgb(0x2D0A63), 0.),
                        linear_color_stop(rgb(0x1B0238), 1.),
                    ))
                    .child(div().size_full().bg(rgb(0x100010))),
                )
                .child(div().relative().flex().flex_col().px(u(4.)).pt(u(4.)).pb(u(2.)).children(lines)),
        )
    }
}

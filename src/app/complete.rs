//! Offers placeholders while one is being typed in the text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::base::input::CompletionProvider;
use gpui_kit::component::input::{Rope, RopeExt};
use gpui_kit::*;
use lsp_types::{CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit, TextEdit};

use crate::placeholders::{self, Own};

#[derive(Clone, Default)]
pub struct Completer {
    pub own: Rc<RefCell<Own>>,
    /// Set while the panel changes the text, which is not typing.
    pub quiet: Rc<Cell<bool>>,
    /// The user does not want suggestions.
    pub off: Rc<Cell<bool>>,
}

impl CompletionProvider for Completer {
    fn completions(&self, text: &Rope, offset: usize, _: CompletionContext, _: &mut Window, _: &mut App) -> Task<Result<CompletionResponse>> {
        let point = text.offset_to_position(offset);
        let start = text.position_to_offset(&lsp_types::Position::new(point.line, 0));
        let line = text.slice(start..offset).to_string();
        let mut out = Vec::new();
        if let Some(at) = placeholders::typing(&line) {
            let range = lsp_types::Range::new(text.offset_to_position(start + at), point);
            let hits = placeholders::find(&line[at..], &self.own.borrow());
            out.extend(hits.into_iter().take(80).map(|hit| CompletionItem {
                label: hit.text.clone(),
                detail: Some(hit.group),
                kind: Some(CompletionItemKind::VARIABLE),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(range, hit.text))),
                ..CompletionItem::default()
            }));
        }
        Task::ready(Ok(CompletionResponse::Array(out)))
    }

    fn is_completion_trigger(&self, _: usize, new: &str, _: &mut App) -> bool {
        let mut chars = new.chars();
        let typed = matches!((chars.next(), chars.next()), (Some(c), None) if c.is_ascii_alphanumeric() || "%_-.:".contains(c));
        typed && !self.quiet.get() && !self.off.get()
    }
}

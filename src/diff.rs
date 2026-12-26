//! What is different between two versions of a text, a block of lines at a time.

use std::ops::Range;
use std::time::Duration;

use similar::{DiffOp, TextDiff};

/// Lines of the old text that became lines of the new one. One of the two may
/// be empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// The longest that a comparison may take. After that it is coarser, not wrong.
const PATIENCE: Duration = Duration::from_millis(150);

pub fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    for op in TextDiff::configure().timeout(PATIENCE).diff_lines(old, new).ops() {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        let (old, new) = (op.old_range(), op.new_range());
        match out.last_mut() {
            Some(last) if last.old.end == old.start && last.new.end == new.start => (last.old.end, last.new.end) = (old.end, new.end),
            _ => out.push(Hunk { old, new }),
        }
    }
    out
}

/// Added and removed lines.
pub fn count(hunks: &[Hunk]) -> (usize, usize) {
    hunks.iter().fold((0, 0), |(a, r), h| (a + h.new.len(), r + h.old.len()))
}

/// `text` with some of its lines replaced by lines of `other`.
pub fn swap(text: &str, lines: Range<usize>, other: &str, by: Range<usize>) -> String {
    let all: Vec<&str> = text.split_inclusive('\n').collect();
    let part: String = other.split_inclusive('\n').skip(by.start).take(by.len()).collect();
    let after = all[lines.end.min(all.len())..].concat();
    let mut out = all[..lines.start.min(all.len())].concat();
    // The last line of a file may have no line break.
    if !part.is_empty() && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out += &part;
    if !after.is_empty() && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out + &after
}

/// The changes in the form that `git diff` has. `None` is a file that is not there.
pub fn patch(name: &str, old: Option<&str>, new: Option<&str>) -> String {
    let side = |text: Option<&str>, letter| if text.is_some() { format!("{letter}/{name}") } else { "/dev/null".into() };
    TextDiff::configure()
        .timeout(PATIENCE)
        .diff_lines(old.unwrap_or_default(), new.unwrap_or_default())
        .unified_diff()
        .context_radius(3)
        .header(&side(old, 'a'), &side(new, 'b'))
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_back_every_change_gives_the_old_text() {
        let cases = [("a\nb\nc\n", "a\nx\ny\nc\nd\n"), ("a\nb", "a\nb\nc"), ("a\nb\n", "b\n"), ("", "new\n"), ("old", ""), ("a\nb\nc", "b\nc\nd"), ("a", "b\n")];
        for (old, new) in cases {
            let mut text = new.to_string();
            for hunk in hunks(old, new).into_iter().rev() {
                text = swap(&text, hunk.new, old, hunk.old);
            }
            assert_eq!(text.trim_end(), old.trim_end(), "{new:?}");
            // Keeping a change means to do it in the old text.
            let mut base = old.to_string();
            for hunk in hunks(old, new).into_iter().rev() {
                base = swap(&base, hunk.old, new, hunk.new);
            }
            assert_eq!(base.trim_end(), new.trim_end());
        }
    }

    #[test]
    fn lines_are_found_and_counted() {
        let (old, new) = ("a\nb\nc\nd\n", "a\nB\nc\nd\ne\n");
        let all = hunks(old, new);
        assert_eq!(all, [Hunk { old: 1..2, new: 1..2 }, Hunk { old: 4..4, new: 4..5 }]);
        assert_eq!(count(&all), (2, 1));
        assert!(patch("my file.rs", Some(old), Some(new)).starts_with("--- a/my file.rs\n+++ b/my file.rs\n@@ "));
        assert!(patch("x", None, Some("a")).starts_with("--- /dev/null\n+++ b/x\n"));
    }
}

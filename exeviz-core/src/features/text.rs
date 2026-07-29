//! Bounded schema strings (design §3.3, §3.5, §10 mechanism 10).
//!
//! Every counted collection in `Features` has a cap; strings are the one
//! dimension that does not scale with a count, and they come verbatim from the
//! input. [`SYMBOL_NAME_MAX_BYTES`] bounds them, and this module owns the one
//! truncation rule producers apply, so PR 2 and PR 5 cannot invent two —
//! a name truncated two ways would be two different sidecars for one binary.
//!
//! The rule is **middle truncation**, the shape §7.2.7 already uses for
//! mandala labels: the head and tail of a symbol both carry signal (namespace
//! and leaf, or hash suffix), while the middle of a 40 KiB mangled name does
//! not. The marker is ASCII `...`, which survives the Latin-1 `tEXt`
//! transliteration of §7.4.4 unchanged.

use std::borrow::Cow;

/// The marker middle truncation splices in, three ASCII bytes.
pub const TRUNCATION_MARKER: &str = "...";

/// Middle-truncate `text` to at most `max_bytes` bytes.
///
/// Returns the input untouched when it already fits. Otherwise the result is
/// `head ‖ "..." ‖ tail`, where head and tail are the longest UTF-8-boundary
/// prefix and suffix that fit in the budget left by the marker — so the result
/// is never longer than `max_bytes`, may be one or two bytes shorter when a
/// multi-byte character straddles the cut, and is a deterministic function of
/// `(text, max_bytes)` alone.
///
/// `max_bytes` below `TRUNCATION_MARKER.len() + 2` is treated as that minimum:
/// there is no useful truncation narrower than one byte either side.
#[must_use]
pub fn truncate_middle(text: &str, max_bytes: usize) -> Cow<'_, str> {
    if text.len() <= max_bytes {
        return Cow::Borrowed(text);
    }
    let max_bytes = max_bytes.max(TRUNCATION_MARKER.len() + 2);
    let budget = max_bytes - TRUNCATION_MARKER.len();
    let head_budget = budget.div_ceil(2);
    let tail_budget = budget - head_budget;

    let mut head_end = head_budget;
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len() - tail_budget;
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }

    let mut out = String::with_capacity(max_bytes);
    out.push_str(&text[..head_end]);
    out.push_str(TRUNCATION_MARKER);
    out.push_str(&text[tail_start..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::limits::SYMBOL_NAME_MAX_BYTES;

    #[test]
    fn short_names_pass_through_unallocated() {
        let name = "_ZN6exeviz4main17h0123456789abcdefE";
        assert!(matches!(
            truncate_middle(name, SYMBOL_NAME_MAX_BYTES),
            Cow::Borrowed(_)
        ));
        assert_eq!(truncate_middle(name, SYMBOL_NAME_MAX_BYTES), name);
        // Exactly at the cap is still untouched.
        let exact = "x".repeat(SYMBOL_NAME_MAX_BYTES);
        assert_eq!(truncate_middle(&exact, SYMBOL_NAME_MAX_BYTES), exact);
    }

    #[test]
    fn long_names_keep_both_ends_within_the_cap() {
        let name = format!("{}MIDDLE{}", "head".repeat(200), "tail".repeat(200));
        let short = truncate_middle(&name, SYMBOL_NAME_MAX_BYTES);
        assert_eq!(short.len(), SYMBOL_NAME_MAX_BYTES);
        assert!(short.starts_with("headhead"), "{short}");
        assert!(short.ends_with("tailtail"), "{short}");
        assert!(short.contains(TRUNCATION_MARKER));
        assert!(!short.contains("MIDDLE"), "the middle is what gets dropped");
        // Deterministic: same input, same output, forever.
        assert_eq!(truncate_middle(&name, SYMBOL_NAME_MAX_BYTES), short);
    }

    #[test]
    fn truncation_respects_utf8_boundaries() {
        // Four-byte characters straddling both cuts.
        let name = "🭇".repeat(200);
        let short = truncate_middle(&name, 32);
        assert!(short.len() <= 32, "{}", short.len());
        assert!(short.is_char_boundary(0));
        assert!(std::str::from_utf8(short.as_bytes()).is_ok());
        assert!(short.contains(TRUNCATION_MARKER));
        // A name of multi-byte characters that fits is still untouched.
        let tiny = "🭇🭇";
        assert_eq!(truncate_middle(tiny, 32), tiny);
    }

    #[test]
    fn degenerate_budgets_do_not_panic() {
        for max in 0..8usize {
            let short = truncate_middle("abcdefghijklmnop", max);
            assert!(short.len() <= TRUNCATION_MARKER.len() + 2 || short.len() <= max);
            assert!(short.contains(TRUNCATION_MARKER));
        }
    }
}

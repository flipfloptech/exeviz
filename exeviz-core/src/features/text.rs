//! Bounded schema strings (design §3.3, §3.5, §10 mechanism 10).
//!
//! Every counted collection in `Features` has a cap; strings are the one
//! dimension that does not scale with a count, and they come verbatim from the
//! input. [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES)
//! bounds them, and this module owns the one truncation rule — applied by
//! `finalize()` (§3.9), so there is exactly one implementation of it in the
//! tree and a producer cannot invent a second.
//!
//! The rule is **middle truncation with a digest**, the §7.2.7 label shape plus
//! one addition:
//!
//! ```text
//! head ‖ "..." ‖ <16 hex of BLAKE3(name)> ‖ "..." ‖ tail
//! ```
//!
//! The head and tail of a symbol both carry signal (namespace and leaf, or
//! hash suffix) while the middle of a 40 KiB mangled name does not — but plain
//! middle truncation is **not injective**, and two imports that collapse to one
//! string are two call targets that the sidecar can no longer tell apart. That
//! matters twice over: `Import` carries one record per symbol (§3.3), and
//! §5.2's fingerprint tokens quote `lib!symbol` verbatim, so a collision would
//! blur two distinct calls in the identity. Measured on 594 real shared
//! objects, plain truncation at 256 bytes maps `librustc_driver`'s 19,639
//! symbols onto 19,545 — 38 collision groups — so this is a property of real
//! mangled names, not a hypothetical. The digest makes a collision require a
//! BLAKE3 collision on 64 bits rather than a shared prefix and suffix.
//!
//! Everything here is ASCII: `.` and lower-case hex survive the Latin-1 `tEXt`
//! transliteration of §7.4.4 unchanged, and the whole function is a pure,
//! deterministic map from `(text, max_bytes)` — the property rebuild-invariance
//! (§11.6) needs.

use std::borrow::Cow;

/// The marker middle truncation splices in on each side of the digest.
pub const TRUNCATION_MARKER: &str = "...";

/// Hex characters of BLAKE3 the marker carries — 64 bits of the original name.
pub const TRUNCATION_DIGEST_HEX: usize = 16;

/// Bytes the marker form costs: two markers plus the digest.
pub const TRUNCATION_OVERHEAD: usize = 2 * TRUNCATION_MARKER.len() + TRUNCATION_DIGEST_HEX;

/// Smallest budget the marker form fits in, with one byte either side of it.
pub const TRUNCATION_MIN_BUDGET: usize = TRUNCATION_OVERHEAD + 2;

/// Middle-truncate `text` to at most `max_bytes` bytes, deterministically.
///
/// Three branches, in order:
///
/// 1. `text` already fits — returned untouched, unallocated.
/// 2. `max_bytes >= TRUNCATION_MIN_BUDGET` — the marker form
///    `head ‖ "..." ‖ digest ‖ "..." ‖ tail`, where head and tail are the
///    longest UTF-8-boundary prefix and suffix that fit the budget the marker
///    leaves, and the digest is the first 8 bytes of `BLAKE3(text)` — the
///    whole text, not the elided middle — in lower-case hex. Distinct inputs
///    therefore produce distinct outputs unless BLAKE3 collides on 64 bits, at
///    any budget and even when the elided middle is empty.
/// 3. a budget too small for the marker form — the longest UTF-8-boundary
///    prefix that fits, because at that size there is nothing to mark.
///
/// The result is never longer than `max_bytes` and never longer than the
/// input, may be a byte or two shorter than the budget when a multi-byte
/// character straddles a cut, and never repeats input bytes: head and tail
/// cannot overlap.
#[must_use]
pub fn truncate_middle(text: &str, max_bytes: usize) -> Cow<'_, str> {
    if text.len() <= max_bytes {
        return Cow::Borrowed(text);
    }
    if max_bytes < TRUNCATION_MIN_BUDGET {
        return Cow::Borrowed(&text[..char_boundary_at_or_below(text, max_bytes)]);
    }

    let budget = max_bytes - TRUNCATION_OVERHEAD;
    let head_budget = budget.div_ceil(2);
    let tail_budget = budget - head_budget;

    let head_end = char_boundary_at_or_below(text, head_budget);
    let mut tail_start = text.len() - tail_budget;
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    // The budget arithmetic keeps these apart, but a clamp costs nothing and
    // makes "never repeats input bytes" true by construction rather than by
    // argument.
    let tail_start = tail_start.max(head_end);

    let digest = blake3::hash(text.as_bytes());
    let mut out = String::with_capacity(max_bytes);
    out.push_str(&text[..head_end]);
    out.push_str(TRUNCATION_MARKER);
    for byte in &digest.as_bytes()[..TRUNCATION_DIGEST_HEX / 2] {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out.push_str(TRUNCATION_MARKER);
    out.push_str(&text[tail_start..]);
    Cow::Owned(out)
}

/// The largest char boundary of `text` at or below `at`.
fn char_boundary_at_or_below(text: &str, at: usize) -> usize {
    let mut boundary = at.min(text.len());
    while boundary > 0 && !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    boundary
}

/// Escape a name for quoting into a fingerprint token (§5.2).
///
/// `\` becomes `\\`, and every byte below 0x20 plus 0x7F becomes `\xNN` in
/// lower-case hex. Everything else passes through, so an ordinary mangled
/// symbol is returned untouched and unallocated.
///
/// **The escape of the escape is what makes this injective**, and injectivity
/// is the whole point: §5.3 joins tokens with `'\n'`, and `.dynstr` permits
/// every byte but NUL inside a symbol name, so an unescaped newline would let
/// two different token streams hash alike. Escaping the newline alone does not
/// fix it — then the literal four characters `\x0a` and a real newline both
/// produce `\x0a`, and the collision comes back one layer down. This looks
/// like §4.7's `\xNN` escaping of `StringRef::text` and is not the same rule:
/// that one is for display, where a collision costs nothing.
#[must_use]
pub fn escape_name_for_token(name: &str) -> Cow<'_, str> {
    let needs_escape = |byte: u8| byte < 0x20 || byte == 0x7f || byte == b'\\';
    if !name.bytes().any(needs_escape) {
        return Cow::Borrowed(name);
    }
    let mut out = String::with_capacity(name.len() + 8);
    for character in name.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            control if (control as u32) < 0x20 || control == '\u{7f}' => {
                out.push_str(&format!("\\x{:02x}", control as u32));
            }
            other => out.push(other),
        }
    }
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

    /// The property `Import`'s uniqueness rule and §5.2's `lib!symbol` tokens
    /// depend on: names that share a head and a tail still truncate apart.
    #[test]
    fn truncation_separates_names_that_share_a_head_and_tail() {
        let head = "_ZN4core3fmt".repeat(20); // 240 bytes
        let tail = "17h9f1c2d3e4b5a6978E";
        let left = format!("{head}LEFT_DIFFERENCE{tail}");
        let right = format!("{head}RIGHT_DIFFERENCE{tail}");
        assert!(left.len() > SYMBOL_NAME_MAX_BYTES && right.len() > SYMBOL_NAME_MAX_BYTES);

        let left_short = truncate_middle(&left, SYMBOL_NAME_MAX_BYTES);
        let right_short = truncate_middle(&right, SYMBOL_NAME_MAX_BYTES);
        assert_ne!(
            left_short, right_short,
            "plain middle truncation would collide here"
        );
        assert_eq!(left_short.len(), SYMBOL_NAME_MAX_BYTES);
        assert_eq!(right_short.len(), SYMBOL_NAME_MAX_BYTES);

        // The digest is the only difference, and it is lower-case hex.
        let digest_of = |truncated: &str| {
            let start = truncated.find(TRUNCATION_MARKER).unwrap() + TRUNCATION_MARKER.len();
            truncated[start..start + TRUNCATION_DIGEST_HEX].to_owned()
        };
        let left_digest = digest_of(&left_short);
        assert_ne!(left_digest, digest_of(&right_short));
        assert!(left_digest
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));
    }

    /// A sweep for accidental collisions over names built to share prefixes and
    /// suffixes — the shape real mangled names take.
    #[test]
    fn truncation_is_injective_over_a_family_of_similar_names() {
        let mut truncated = std::collections::BTreeSet::new();
        let head = "_ZN11collections6vector".repeat(12);
        for index in 0..512u32 {
            let name = format!("{head}{index}_generic_parameter_{index}{}", "T".repeat(200));
            assert!(truncated.insert(truncate_middle(&name, SYMBOL_NAME_MAX_BYTES).into_owned()));
        }
        assert_eq!(truncated.len(), 512);
    }

    #[test]
    fn truncation_respects_utf8_boundaries() {
        // Four-byte characters straddling both cuts.
        let name = "🭇".repeat(200);
        let short = truncate_middle(&name, 32);
        assert!(short.len() <= 32, "{}", short.len());
        assert!(std::str::from_utf8(short.as_bytes()).is_ok());
        assert!(short.contains(TRUNCATION_MARKER));
        // A name of multi-byte characters that fits is still untouched.
        let tiny = "🭇🭇";
        assert_eq!(truncate_middle(tiny, 32), tiny);
    }

    /// §5.2's escape has to be injective or §5.3's `'\n'` join is not, and the
    /// only way to get there is to escape the escape.
    #[test]
    fn token_escaping_is_injective() {
        // The two names that collide when `\\` is left alone.
        assert_eq!(escape_name_for_token("b\nc"), "b\\x0ac");
        assert_eq!(escape_name_for_token("b\\x0ac"), "b\\\\x0ac");
        assert_ne!(
            escape_name_for_token("b\nc"),
            escape_name_for_token("b\\x0ac")
        );

        // Ordinary names are untouched, and unallocated.
        let plain = "_ZN4core3fmt9Formatter3pad17h0123456789abcdefE";
        assert!(matches!(escape_name_for_token(plain), Cow::Borrowed(_)));
        assert_eq!(escape_name_for_token("\u{7f}"), "\\x7f");
        assert_eq!(escape_name_for_token("a\tb"), "a\\x09b");
        // No escaped token can contain a raw newline, which is what §5.3's
        // join needs.
        assert!(!escape_name_for_token("a\nb\nc").contains('\n'));

        // Exhaustive sweep over the alphabet that makes collisions possible:
        // every name of length 1..=6 over {a, \, x, 0, \n, 1}.
        let alphabet = ['a', '\\', 'x', '0', '\n', '1'];
        let mut names: Vec<String> = alphabet.iter().map(|c| c.to_string()).collect();
        let mut frontier = names.clone();
        for _ in 1..6 {
            let mut next = Vec::with_capacity(frontier.len() * alphabet.len());
            for name in &frontier {
                for character in alphabet {
                    next.push(format!("{name}{character}"));
                }
            }
            names.extend(next.iter().cloned());
            frontier = next;
        }
        assert_eq!(names.len(), 55_986, "6 + 6² + … + 6⁶");
        let tokens: std::collections::BTreeSet<String> = names
            .iter()
            .map(|name| escape_name_for_token(name).into_owned())
            .collect();
        assert_eq!(
            tokens.len(),
            names.len(),
            "escaping must be injective; without escaping `\\` this is 55,865"
        );
    }

    #[test]
    fn degenerate_budgets_never_grow_or_repeat_the_input() {
        for max in 0..=TRUNCATION_MIN_BUDGET {
            for text in ["", "a", "abcdef", "abcdefghijklmnopqrstuvwxyz", "🭇🭇🭇🭇"] {
                let short = truncate_middle(text, max);
                assert!(
                    short.len() <= max,
                    "{text:?}/{max}: {short:?} exceeds the budget"
                );
                assert!(
                    short.len() <= text.len(),
                    "{text:?}/{max}: {short:?} is longer than the input"
                );
                assert!(
                    text.starts_with(short.as_ref()) || short.contains(TRUNCATION_MARKER),
                    "{text:?}/{max}: {short:?} is neither a prefix nor a marked truncation"
                );
            }
        }
        // The two cases from the review, specifically.
        assert_eq!(truncate_middle("a", 0), "");
        assert_eq!(truncate_middle("abcdef", 4), "abcd");
    }
}

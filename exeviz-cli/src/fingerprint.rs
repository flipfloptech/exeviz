//! `exeviz fingerprint` (design §8.1, §8.2) — print a binary's identity.
//!
//! §8.2: "prints `kind`, fingerprint hex, `normalization_version`, and the 8
//! sketch lanes (hex); `--json` for machine form." This subcommand is a
//! *projection of the sidecar* and nothing more — every value it prints is a
//! field of `Features::identity`, so `exeviz fingerprint x` and
//! `exeviz features x | jq .identity` cannot disagree.
//!
//! # Three decisions worth stating
//!
//! * **The full pipeline runs.** Identity needs only canonical phase 1
//!   (§4.4.2), so this could skip the prologue scan and print the same eight
//!   lanes. It does not: the equality of the two is the *property* §11.6
//!   tests, and a command that quietly relied on it would be asserting the
//!   thing under test. What is printed is what a plain `features` run puts in
//!   the sidecar.
//! * **The JSON form spells lanes as hex strings**, like the human form. A
//!   lane is a full-width `u64`; JSON has one number type, and readers that
//!   parse it as an IEEE double silently round anything past 2⁵³ — which is
//!   seven lanes in eight. The sidecar keeps the numeric form for programs
//!   that want arithmetic (`Identity::sketch`, §3.2); this output keeps the
//!   form that survives a `jq` round-trip.
//! * **The JSON is written by hand, not by `serde_json`.** §2.3 keeps this
//!   crate's dependencies to `exeviz-core`, `exeviz-render` and `clap`, and
//!   adding a serializer for four fields would be the wrong trade — but only
//!   because the four are provably escape-free. Three of them are built here:
//!   a `u32`, eight `{:016x}` lanes, and one of two literal enum spellings.
//!   The fourth, the fingerprint, is *data* off the schema, so
//!   [`is_hex_fingerprint`] checks it rather than assuming it.

use exeviz_core::analysis;
use exeviz_core::features::{FingerprintKind, Identity};

use crate::analyze;
use crate::cli::FingerprintArgs;
use crate::error::CliError;

/// Run the subcommand.
///
/// # Errors
/// [`CliError`], already carrying its §8.3 row.
pub(crate) fn run(args: &FingerprintArgs) -> Result<(), CliError> {
    let input = args.input.as_path();
    let data = analyze::read(input)?;
    let features = analyze::analyze(&data, input, analysis::Options::default())?;
    analyze::report_warnings(&features);

    let mut text = if args.json {
        json(&features.identity)
    } else {
        table(&features.identity)
    };
    text.push('\n');
    analyze::write_stdout(text.as_bytes())
}

/// The human form: one `key: value` per line, in §8.2's order.
fn table(identity: &Identity) -> String {
    format!(
        "kind: {}\nfingerprint: {}\nnormalization_version: {}\nsketch: {}",
        kind(identity.kind),
        identity.fingerprint,
        identity.normalization_version,
        lanes(&identity.sketch).join(" ")
    )
}

/// The machine form: one line of JSON, in the same field order.
fn json(identity: &Identity) -> String {
    let sketch = lanes(&identity.sketch)
        .iter()
        .map(|lane| format!("\"{lane}\""))
        .collect::<Vec<_>>()
        .join(",");
    let fingerprint = &identity.fingerprint;
    format!(
        "{{\"kind\":\"{}\",\"fingerprint\":\"{}\",\"normalization_version\":{},\"sketch\":[{}]}}",
        kind(identity.kind),
        // A fingerprint reaching here that is not canonical hex would be a
        // `finalize()` bug (§3.2 requires 64 lower-case hex characters), and
        // the honest thing to print is a value that is visibly not one rather
        // than JSON this function cannot promise is well formed.
        if is_hex_fingerprint(fingerprint) {
            fingerprint.as_str()
        } else {
            "invalid"
        },
        identity.normalization_version,
        sketch
    )
}

/// Is this the canonical fingerprint form — exactly 64 lower-case hex
/// characters (§3.2)?
///
/// Checked rather than assumed because it is the one value this module
/// interpolates that came from outside it, and "a fingerprint can never
/// contain a quote" is exactly the kind of claim that stops being true three
/// PRs later. A value that fails is a `finalize()` bug (§3.2), and printing a
/// visibly wrong token beats emitting JSON this function cannot promise is
/// well formed.
fn is_hex_fingerprint(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The sidecar's own spelling of the identity kind, so a reader can grep for
/// the same token in both places (§3.2).
fn kind(kind: FingerprintKind) -> &'static str {
    match kind {
        FingerprintKind::Semantic => "semantic",
        FingerprintKind::ByteOnly => "byte_only",
    }
}

/// The eight lanes as fixed-width lower-case hex, in lane order — which is
/// normative, since §6.4 maps lane *positions* onto parameters.
fn lanes(sketch: &[u64; 8]) -> Vec<String> {
    sketch.iter().map(|lane| format!("{lane:016x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use exeviz_core::features::DiscoveryProvenance;

    fn identity(kind: FingerprintKind) -> Identity {
        Identity {
            kind,
            fingerprint: "ab".repeat(32),
            normalization_version: 1,
            sketch: [
                0,
                1,
                u64::MAX,
                0x0123_4567_89ab_cdef,
                4,
                5,
                6,
                0x8000_0000_0000_0000,
            ],
            discovery: DiscoveryProvenance::none(),
        }
    }

    #[test]
    fn the_human_form_carries_every_field_section_8_2_names() {
        let text = table(&identity(FingerprintKind::Semantic));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "kind: semantic");
        assert_eq!(lines[1], format!("fingerprint: {}", "ab".repeat(32)));
        assert_eq!(lines[2], "normalization_version: 1");
        assert_eq!(
            lines[3],
            "sketch: 0000000000000000 0000000000000001 ffffffffffffffff 0123456789abcdef \
             0000000000000004 0000000000000005 0000000000000006 8000000000000000"
        );
        assert_eq!(lines.len(), 4);
    }

    /// The machine form is a contract, so it is pinned as bytes rather than
    /// re-parsed: a consumer reads these exact keys in this exact order.
    #[test]
    fn the_json_form_is_one_pinned_line() {
        let text = json(&identity(FingerprintKind::ByteOnly));
        assert!(!text.contains('\n'));
        assert_eq!(
            text,
            format!(
                "{{\"kind\":\"byte_only\",\"fingerprint\":\"{}\",\
                 \"normalization_version\":1,\"sketch\":[\
                 \"0000000000000000\",\"0000000000000001\",\"ffffffffffffffff\",\
                 \"0123456789abcdef\",\"0000000000000004\",\"0000000000000005\",\
                 \"0000000000000006\",\"8000000000000000\"]}}",
                "ab".repeat(32)
            )
        );
    }

    /// The one value this module interpolates that it did not build is
    /// checked, and a value that fails says so instead of emitting broken
    /// JSON.
    #[test]
    fn only_escape_free_values_reach_the_json() {
        assert!(is_hex_fingerprint(&"ab".repeat(32)));
        assert!(!is_hex_fingerprint(""));
        assert!(
            !is_hex_fingerprint(&"AB".repeat(32)),
            "upper case is not canonical"
        );
        assert!(
            !is_hex_fingerprint(&"ab".repeat(31)),
            "64 characters exactly"
        );
        assert!(!is_hex_fingerprint("\"quoted\""));

        let mut hostile = identity(FingerprintKind::Semantic);
        hostile.fingerprint = "\",\"injected\":\"".to_owned();
        let text = json(&hostile);
        assert!(text.contains("\"fingerprint\":\"invalid\""), "{text}");
        assert!(!text.contains("injected"), "{text}");
    }
}

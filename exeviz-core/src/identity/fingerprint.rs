//! The two fingerprints (§5.4, §5.6) and the eight sketch lanes (§5.5).
//!
//! Both constructions are byte-exact specifications, so this module is mostly
//! `Hasher::update` in the order the design writes it. Two properties are worth
//! naming because they are the reason for that order:
//!
//! * **The fingerprint is link-order invariant** because both of its inputs are
//!   sorted — the canonical `norm_hash` multiset ascending as byte strings
//!   (duplicates kept: two functions with identical normalized bodies are two
//!   functions), and the imports in canonical `(library, symbol)` order.
//! * **The sketch is a MinHash**, so each lane is an independent draw and a
//!   lane survives an f-fraction change to the canonical multiset with
//!   probability ≈ 1 − 2f (§5.5). That is what keeps *coarse* look stable while
//!   the full fingerprint avalanches.
//!
//! The import half is [`Container::canonical_import_blob`] verbatim: §5.4 says
//! in as many words that PR 8 hashes those bytes rather than re-deriving the
//! length framing, and the framing is what stops `{("a","b"),("c","d")}` and
//! `{("a","b\nc!d")}` hashing alike.

use crate::features::limits::{DIGRAM_CELLS, NORM_HASH_HEX_LEN, SKETCH_LANES};
use crate::features::{splitmix64, ByteFeatures, Container, NORMALIZATION_VERSION};

use super::Budget;

/// Bytes of a per-function `norm_hash` (§5.3): the first 16 of a BLAKE3 digest.
pub(super) const NORM_HASH_BYTES: usize = NORM_HASH_HEX_LEN / 2;

/// One function's normalized-body digest (§5.3).
pub(super) type NormHash = [u8; NORM_HASH_BYTES];

/// §5.3's domain separator.
const NORM_CONTEXT: &[u8] = b"exeviz norm v1\0";
/// §5.4's domain separator.
const FINGERPRINT_CONTEXT: &[u8] = b"exeviz fingerprint v1\0";
/// §5.6's domain separator.
const BYTE_ONLY_CONTEXT: &[u8] = b"exeviz byteonly fingerprint v1\0";

/// The empty-set value of a MinHash lane.
///
/// `min` over no elements. Reachable for the ByteOnly lanes of a file shorter
/// than three bytes (no trigram points at all); the Semantic lanes cannot see
/// it, because an empty canonical set is itself a §5.6 trigger.
const EMPTY_LANE: u64 = u64::MAX;

/// §5.3's per-function hash, over a token stream already joined with `'\n'`.
///
/// The caller streams tokens into the hasher rather than building the joined
/// string, so a 40,000-instruction function costs one hasher and no
/// intermediate buffer.
#[derive(Debug)]
pub(super) struct NormHasher {
    hasher: blake3::Hasher,
}

impl NormHasher {
    /// A hasher primed with §5.3's context.
    pub(super) fn new() -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(NORM_CONTEXT);
        NormHasher { hasher }
    }

    /// Absorb one token, terminated by the `'\n'` §5.3 joins with.
    ///
    /// **Terminator, not separator.** §5.3 writes `token₀ ‖ '\n' ‖ token₁ ‖
    /// '\n' ‖ …`, i.e. a newline after each token; with an injective escape on
    /// every quoted name (§5.2) the two readings are equally unambiguous, and
    /// this one streams without a lookahead for the last token.
    pub(super) fn token(&mut self, token: &str) {
        self.hasher.update(token.as_bytes());
        self.hasher.update(b"\n");
    }

    /// The digest: the first 16 bytes, and the 32 lower-case hex characters
    /// `Function::norm_hash` carries.
    pub(super) fn finish(self) -> (NormHash, String) {
        let digest = self.hasher.finalize();
        let mut bytes = [0u8; NORM_HASH_BYTES];
        bytes.copy_from_slice(&digest.as_bytes()[..NORM_HASH_BYTES]);
        let hex = digest.to_hex();
        (bytes, hex[..NORM_HASH_HEX_LEN].to_owned())
    }
}

/// §5.4's fingerprint over the canonical multiset and the canonical imports.
///
/// `members` must already be sorted ascending; the caller sorts it once and
/// reuses the order for [`semantic_sketch`], which does not care.
///
/// `budget` pays for [`Container::canonical_import_blob`], which is the one
/// piece of work in this stage that happens inside somebody else's function:
/// it caps, sorts, deduplicates and re-allocates up to `MAX_IMPORTS` pairs.
/// It is bounded — the parser admits at most 262,144 import records and
/// `MAX_IDENTITY_STEPS` already budgets for that many — but "bounded by
/// somebody else's budget" is the sentence this module's own rule refuses, so
/// the call is charged like every loop here.
pub(super) fn semantic_fingerprint(
    members: &[NormHash],
    container: &Container,
    budget: &mut Budget,
) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(FINGERPRINT_CONTEXT);
    hasher.update(&NORMALIZATION_VERSION.to_le_bytes());
    debug_assert!(members.windows(2).all(|pair| pair[0] <= pair[1]));
    for member in members {
        hasher.update(member);
    }
    // Length-framed per half, produced by the schema so the encoding exists
    // once (§5.4).
    budget.steps(container.imports.len() as u64);
    hasher.update(&container.canonical_import_blob());
    hasher.finalize()
}

/// §5.5's eight lanes over the canonical multiset.
pub(super) fn semantic_sketch(members: &[NormHash]) -> [u64; SKETCH_LANES] {
    let mut lanes = [EMPTY_LANE; SKETCH_LANES];
    for (lane, slot) in lanes.iter_mut().enumerate() {
        let salt = lane_salt(lane);
        for member in members {
            // §5.5: LE u64 of `norm_hash[0..8]`.
            let element = u64::from_le_bytes([
                member[0], member[1], member[2], member[3], member[4], member[5], member[6],
                member[7],
            ]);
            *slot = (*slot).min(splitmix64(element ^ salt));
        }
    }
    lanes
}

/// §5.6's fingerprint over byte-pass products alone.
///
/// Every input here is computed by §4.2 before discovery runs and independent
/// of it — file size, the dense digram grid, the entropy curve — which is what
/// makes ByteOnly identity flag-independent. The class map is **excluded** on
/// purpose: its `Code`/`CodeUnclaimed` runs embed phase-2 results (§4.6), so
/// hashing it would couple identity to `--no-prologue-scan`.
pub(super) fn byte_only_fingerprint(file_size: u64, bytes: &ByteFeatures) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BYTE_ONLY_CONTEXT);
    hasher.update(&file_size.to_le_bytes());
    for count in digram_counts(bytes) {
        hasher.update(&count.to_le_bytes());
    }
    for value in &bytes.entropy.values_q {
        hasher.update(&value.to_le_bytes());
    }
    hasher.finalize()
}

/// §5.6's lanes over the stride-sampled trigram cloud.
///
/// The element is the point's three bytes as a 24-bit big-endian value —
/// `p₀‖p₁‖p₂`, the order §5.6 writes them and the order they were sampled
/// from the file.
pub(super) fn byte_only_sketch(bytes: &ByteFeatures) -> [u64; SKETCH_LANES] {
    let points = bytes.trigram.points().unwrap_or_default();
    let mut lanes = [EMPTY_LANE; SKETCH_LANES];
    for (lane, slot) in lanes.iter_mut().enumerate() {
        let salt = lane_salt(lane);
        for point in &points {
            let element =
                (u64::from(point[0]) << 16) | (u64::from(point[1]) << 8) | u64::from(point[2]);
            *slot = (*slot).min(splitmix64(element ^ salt));
        }
    }
    lanes
}

/// §5.5's lane salt: the LE u64 of the first 8 bytes of
/// `BLAKE3("exeviz sketch v1 lane {j}")`.
///
/// Derived rather than committed as a literal table, so the salt and the
/// context string cannot drift apart; `lane_salts_are_pinned` in `tests.rs`
/// holds the eight values, which is what makes a change to either loud.
pub(super) fn lane_salt(lane: usize) -> u64 {
    let digest = blake3::hash(format!("exeviz sketch v1 lane {lane}").as_bytes());
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest.as_bytes()[..8]);
    u64::from_le_bytes(first)
}

/// The dense digram grid, or a grid of zeros.
///
/// The fallback is unreachable from the pipeline — §4.2 fills the grid for
/// every input, `--raw-salvage` included, and `Features::verify` rejects a
/// sidecar without one — but §9.6 forbids a panic on the path that would find
/// out, and a zero grid is a value rather than a guess.
fn digram_counts(bytes: &ByteFeatures) -> Vec<u32> {
    bytes
        .digram
        .counts()
        .unwrap_or_else(|_| vec![0; DIGRAM_CELLS])
}

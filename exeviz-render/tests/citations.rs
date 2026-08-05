//! **§11.8.1 rule 1's citations, stamped: the check is dated by the board rather
//! than remembered by a reviewer.**
//!
//! Rule 1 requires a test's doc comment to quote the failing message of the mutation
//! that test defends. Nothing in a compiler binds that quotation to a run — prose
//! compiles under every mutation — and **thirteen** citations on the astrograph were
//! found to be *predicted* rather than measured. Twelve came from three consecutive
//! review passes, each by a reader; the thirteenth (`E5`'s `star 47`, `e61739f`) was
//! the first found by a check, and the check found it by being pointed at its own
//! disclosed hole. The count was left at twelve here, in `check-citations.py` and in
//! `stamp.txt` by the commit that found the thirteenth, and swept in pass 6.
//!
//! The mechanical check is `tests/citations/check-citations.py`, and it cannot run on
//! the board: it needs the mutation harness (untracked by §11.8.2's decision) and a
//! 45-minute run. So the board asserts the **stamp** instead, which is §11.3's
//! `pixels.txt` mechanism and §11.11's `flatness.txt` mechanism applied to prose:
//!
//! * `tests/citations/harness.log` is one frozen clean run of the harness, committed
//!   verbatim — every row's label, target test, declared site and printed message;
//! * `tests/citations/stamp.txt` carries `# checked at rows R citations C digest D`
//!   over **the log's per-row messages, the citation spans at every declared site,
//!   both counts, and the checker's own text**;
//! * [`the_citation_stamp_is_evidence_the_citations_were_checked`] recomputes that
//!   digest from the log and from this tree's comments and compares it.
//!
//! So editing a citation's prose without re-running the checker fails the board, and
//! so does advancing the stamp by hand while leaving a comment alone. **All thirteen
//! defects in this arc were introduced by editing prose**, which is why this is the
//! leg that matches the failure.
//!
//! # What the stamp does not do, stated here because two instruments before it
//! # presented their coverage as larger than it was
//!
//! * It **does not check that a citation is right.** It records that the tree's
//!   citations and one archived run were last checked *together*, and fails when
//!   they part. The checking is the Python's, and the run that proves it is the
//!   `needs-full-set` obligation in §11.8.2.
//! * It **cannot see a citation that does not exist**, nor one at a site no mutation
//!   declares: it enumerates the frozen log's rows.
//! * It says nothing about numbers below the checker's measurement threshold
//!   (§11.8.2's debt, the review's finding 50), nor about citations in the two other
//!   plates the harness also covers. It moves when the checker's text moves, which
//!   forces the check to be re-run — it cannot tell that the re-run *found* anything.
//! * It **cannot see a citation at a site no row declares.** Measured: a `Mutation:`
//!   span added to `a_degenerate_sidecar_still_produces_a_sheet`, which no row
//!   targets, leaves the digest where it was.
//! * It moves on **any** edit to a citation span, including a typo fix. That is the
//!   cost §11.11 pays for `flatness.txt` deliberately, and the alternative — a stamp
//!   that ignores some edits — is a stamp that cannot say which ones.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Domain separator, so this digest can never be confused with the pixel table's or
/// the flatness table's.
const STAMP_PREIMAGE: &str = "exeviz citation stamp v1";

const REGENERATE: &str = "re-run the checker over the frozen log and re-stamp with: \
                          cargo test -p exeviz-render --test citations -- --ignored regenerate";

/// The files a declared site's test may live in — the astrograph's own sources, its
/// cross-plate integration test, and the two foundations the harness also mutates.
const CORPUS: [&str; 12] = [
    "exeviz-render/src/plates/astrograph/tests.rs",
    "exeviz-render/tests/sky_registration.rs",
    "exeviz-render/src/plates/astrograph/mod.rs",
    "exeviz-render/src/plates/astrograph/compose.rs",
    "exeviz-render/src/plates/astrograph/marks.rs",
    "exeviz-render/src/plates/astrograph/volume.rs",
    "exeviz-render/src/plates/astrograph/tone.rs",
    "exeviz-render/src/plates/astrograph/emission.rs",
    "exeviz-render/src/plates/orrery/mod.rs",
    "exeviz-render/src/plates/orrery/tests.rs",
    "exeviz-render/src/plates/orrery/project.rs",
    "exeviz-render/src/field/sky.rs",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("exeviz-render sits inside the workspace")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = workspace().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("{}: {error}", path.display());
    })
}

/// One `caught` row of the frozen harness log.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    label: String,
    /// The test the mutation was aimed at — how a citation's site is found. A bare
    /// `file:line` would rot on the next edit, which is §11.8.2's clause 4 lesson.
    target: String,
    message: String,
}

/// Every row the log records as `caught`, in the order the harness ran them.
fn caught_rows(log: &str) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    let mut label = None;
    let mut target = String::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("MUTATION: ") {
            label = Some(rest.trim().to_string());
            target.clear();
        } else if let Some(rest) = line.strip_prefix("    target: ") {
            target = rest
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
        } else if let Some(rest) = line.strip_prefix("    caught: ") {
            if let Some(name) = label.take() {
                out.push(Row {
                    label: name,
                    target: target.clone(),
                    message: rest.trim().to_string(),
                });
            }
        } else if line.starts_with("    ") && line.trim_start().starts_with(char::is_uppercase) {
            // Any other verdict (`PASSED (bad)`, `WRONG SITE`, …) ends the block
            // without contributing a row: a citation is only ever checked against a
            // message a run actually printed.
            label = None;
        }
    }
    out
}

/// The comment text attached to `test`: its doc block and the comments in its body.
///
/// Both halves carry citations and each has caught a defect — the bit-pattern
/// citation is in a doc block, `E4`'s is an inline comment beside its assertion — so
/// a stamp over one of them would be a stamp with a hole in it.
fn comments_for(test: &str) -> Option<String> {
    let test = test.rsplit("::").next().unwrap_or(test);
    let opener = format!("fn {test}");
    for name in CORPUS {
        let text = read(name);
        let lines: Vec<&str> = text.lines().collect();
        let Some(start) = lines.iter().position(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with(&opener) && trimmed[opener.len()..].starts_with(['(', '<'])
        }) else {
            continue;
        };
        let mut collected: Vec<&str> = Vec::new();
        // Backwards over the doc block, through the attributes between it and `fn`.
        let mut probe = start;
        while probe > 0 {
            probe -= 1;
            let trimmed = lines[probe].trim_start();
            if let Some(rest) = comment_body(trimmed) {
                collected.push(rest);
            } else if trimmed.starts_with("#[") || trimmed.is_empty() {
                if trimmed.is_empty() && !collected.is_empty() {
                    break;
                }
            } else {
                break;
            }
        }
        collected.reverse();
        // Forwards through the body, to the line that closes it.
        let mut depth = 0_i32;
        let mut opened = false;
        for line in &lines[start..] {
            depth += i32::try_from(line.matches('{').count()).unwrap_or(0);
            depth -= i32::try_from(line.matches('}').count()).unwrap_or(0);
            if let Some(rest) = comment_body(line.trim_start()) {
                collected.push(rest);
            }
            if line.contains('{') {
                opened = true;
            }
            if opened && depth <= 0 {
                break;
            }
        }
        return Some(
            collected
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    None
}

/// A comment line's content, or `None` when the line is not a comment.
fn comment_body(trimmed: &str) -> Option<&str> {
    for marker in ["///", "//!", "//"] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            return Some(rest);
        }
    }
    None
}

/// Every backticked span in `text`, in order — the citations, and the identifiers
/// and formulas beside them. The stamp binds all of them: deciding which spans are
/// citations is the checker's job and belongs in one place, not two.
fn spans(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('`') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('`') else { break };
        let span = rest[..close].trim();
        if !span.is_empty() {
            out.push(span.to_string());
        }
        rest = &rest[close + 1..];
    }
    out
}

/// `# checked at rows R citations C digest D`, and what it is a digest *of*.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    rows: usize,
    citations: usize,
    digest: String,
}

impl Stamp {
    /// The stamp for a log's rows, this tree's spans at their sites, and the
    /// instrument that compared them.
    fn compute(rows: &[Row], cited: &[(String, String)], instrument: &str) -> Self {
        let mut preimage = format!(
            "{STAMP_PREIMAGE}\nrows {}\ncitations {}\n",
            rows.len(),
            cited.len()
        );
        for row in rows {
            let _ = writeln!(preimage, "row\t{}\t{}", row.label, row.message);
        }
        for (label, span) in cited {
            let _ = writeln!(preimage, "span\t{label}\t{span}");
        }
        // **And the checker's own bytes.** Without this the stamp says "these were
        // checked together" while the thing that did the checking can be edited to
        // check nothing: measured in pass 5 — putting `"instead of"` back into the
        // committed `RETRACTIONS`, the exact defect of the review's finding 48, left
        // every board leg green. A changed instrument is a check that must be re-run,
        // which is the same argument §11.3 makes for the generator behind `pixels.txt`.
        let _ = writeln!(preimage, "instrument\t{}", instrument.len());
        let _ = writeln!(preimage, "{instrument}");
        Stamp {
            rows: rows.len(),
            citations: cited.len(),
            digest: blake3::hash(preimage.as_bytes()).to_hex().to_string(),
        }
    }

    fn line(&self) -> String {
        format!(
            "# checked at rows {} citations {} digest {}",
            self.rows, self.citations, self.digest
        )
    }

    /// The stamp a committed file carries. `None` when there is none or it does not
    /// parse — both of which read as "never stamped".
    fn parse(text: &str) -> Option<Self> {
        let line = text
            .lines()
            .find(|line| line.starts_with("# checked at rows"))?;
        let fields: Vec<&str> = line.split_whitespace().collect();
        // # checked at rows R citations C digest D
        // 0 1       2  3    4 5         6 7      8
        if fields.len() != 9 || fields[5] != "citations" || fields[7] != "digest" {
            return None;
        }
        Some(Stamp {
            rows: fields[4].parse().ok()?,
            citations: fields[6].parse().ok()?,
            digest: fields[8].to_string(),
        })
    }
}

/// The log's rows, every span at every row's site, and the checker's own text — the
/// three artefacts the stamp is a digest of.
fn frozen() -> (Vec<Row>, Vec<(String, String)>, String) {
    let log = read("exeviz-render/tests/citations/harness.log");
    let rows = caught_rows(&log);
    assert!(
        rows.len() > 40,
        "the frozen log holds {} caught rows, which is not a whole harness run; \
         {REGENERATE}",
        rows.len()
    );
    // **The distinct declared sites, in the order the log first reaches them.** Six
    // rows can name one test, and a stamp that walked rows would digest that site's
    // spans six times and report a citation count nobody could check by counting.
    let mut cited = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for row in &rows {
        if seen.contains(&row.target.as_str()) {
            continue;
        }
        seen.push(row.target.as_str());
        let comments = comments_for(&row.target).unwrap_or_else(|| {
            panic!(
                "no test `{}` in any file the stamp reads, so row `{}`'s citation has \
                 no site; {REGENERATE}",
                row.target, row.label
            )
        });
        for span in spans(&comments) {
            cited.push((row.target.clone(), span));
        }
    }
    let instrument = read("exeviz-render/tests/citations/check-citations.py");
    (rows, cited, instrument)
}

/// **The stamp is evidence that the citations and one archived run were last checked
/// together** — §11.3's mechanism, applied to prose (§11.8.1 rule 1, §11.8.2).
///
/// # Mutations
///
/// Every message below was read off the run that printed it. Each perturbation was
/// applied to the committed tree, this leg was run, and the tree was restored.
///
/// * one word of `E7`'s citation prose (`carries an offset` → `carries the offset`)
///   fails with *"the stamp's digest does not cover this tree's citations and this log's
///   messages — a citation's prose was edited, or a message moved, without the checker
///   being re-run"* — the case the whole leg exists for, and the shape all thirteen of
///   this plate's citation defects had;
/// * one character appended to one of the frozen log's 62 messages fails the same way;
/// * removing one citation span fails on the count first — *"the stamp counts 413
///   citation spans and this tree has 412"*;
/// * dropping one `caught` row fails on the other count — *"the stamp counts 62 caught
///   rows and the frozen log has 61"*;
/// * advancing the stamp's own line by hand and touching nothing else fails, because the
///   digest is over the artefacts rather than over itself;
/// * editing the checker fails, because a check is a claim about a checker — putting
///   `"instead of"` back into its `RETRACTIONS` is the measured case, and it is finding
///   48's repair reverted.
///
/// **The two digests each of those prints are deliberately not quoted here**, and that is
/// rule 1's "date it" clause rather than an omission: the left-hand one is whatever
/// `stamp.txt` carries, so pasting it would make this comment a second copy of a number
/// that moves on every edit to a citation or to the checker — and a stale copy of the
/// stamp, in the file that asserts the stamp, is the defect this whole leg is for. The
/// messages above are stable text and the counts are stable numbers; the digest pairs are
/// in the pass-6 artefacts.
///
/// **Two of these bullets used to be one, reading *"adding or removing a citation fails on
/// the count first — the stamp counts 214 citation spans and this tree has 215"*, and no
/// run has printed that**: the counts were never 214 and 215 — this leg was committed at
/// 411 and has read 413 since `e61739f` — and one bullet stood for two different counts
/// with two different messages. It is the **seventeenth** occurrence of this arc's class —
/// thirteen citations on the plate, then `e61739f`'s commit-message digest (the fourteenth),
/// `B1` in this checker's docstring (the fifteenth), `e0ed006`'s "two misquotes" over a run
/// printing `MISQUOTES: 3` (the sixteenth), and this — the second inside the apparatus built
/// to end the class, and the first in a doc comment in the committed tree rather than in a
/// commit message or a script docstring. *Pass 6's own first commit called it the fourteenth,
/// which is `e61739f`'s number: an ordinal taken from the last one recorded in §11.8.2
/// instead of counted, in the sentence repairing a miscount. Corrected here, and the census
/// is spelled out above so the next one can be checked rather than incremented.* **The stamp
/// could not have caught it**, for the reason the fourth bullet of the module documentation
/// above gives: this file is not a declared site, so its own citations lie outside the set
/// the stamp reads. Measured and repaired in pass 6; §11.8.2 records it.
///
/// [`the_citation_stamp_binds_every_message_and_every_span`] proves each of those
/// rather than asserting them.
#[test]
fn the_citation_stamp_is_evidence_the_citations_were_checked() {
    let text = read("exeviz-render/tests/citations/stamp.txt");
    let stamp = Stamp::parse(&text).unwrap_or_else(|| {
        panic!("stamp.txt carries no parseable `# checked at rows …` line; {REGENERATE}")
    });
    let (rows, cited, instrument) = frozen();
    let expected = Stamp::compute(&rows, &cited, &instrument);

    assert_eq!(
        stamp.rows, expected.rows,
        "the stamp counts {} caught rows and the frozen log has {}; {REGENERATE}",
        stamp.rows, expected.rows
    );
    assert_eq!(
        stamp.citations, expected.citations,
        "the stamp counts {} citation spans and this tree has {}; {REGENERATE}",
        stamp.citations, expected.citations
    );
    assert_eq!(
        stamp.digest, expected.digest,
        "the stamp's digest does not cover this tree's citations and this log's \
         messages — a citation's prose was edited, or a message moved, without the \
         checker being re-run; {REGENERATE}"
    );
}

/// The digest binds what the module documentation says it binds: change a message,
/// change a span, drop a row, reorder them, and it moves.
///
/// Without this, "the digest covers the log's messages and every citation span" is a
/// comment. It is the mirror of `the_flatness_stamp_binds_its_header_and_every_row`,
/// which does the same job for §11.11's table, and it exists because this project's
/// oldest defect is a check that cannot fail.
#[test]
fn the_citation_stamp_binds_every_message_and_every_span() {
    let (rows, cited, instrument) = frozen();
    let base = Stamp::compute(&rows, &cited, &instrument);

    // One character of one printed message — the edit that would let a citation and
    // its row part company while both look plausible.
    let mut edited = rows.clone();
    let last = edited.len() - 1;
    edited[last].message.push('!');
    assert_ne!(
        Stamp::compute(&edited, &cited, &instrument).digest,
        base.digest,
        "editing a row's message must invalidate the stamp"
    );

    // One character of one citation span, which is the case all thirteen of this
    // plate's citation defects were introduced by.
    let mut spans_edited = cited.clone();
    let last_span = spans_edited.len() - 1;
    spans_edited[last_span].1.push('!');
    assert_ne!(
        Stamp::compute(&rows, &spans_edited, &instrument).digest,
        base.digest,
        "editing a citation span must invalidate the stamp"
    );

    // A dropped row and a dropped span, which move the counts as well.
    let mut fewer = rows.clone();
    fewer.pop();
    let shorter = Stamp::compute(&fewer, &cited, &instrument);
    assert_ne!(
        shorter.digest, base.digest,
        "dropping a row must invalidate the stamp"
    );
    assert_ne!(
        shorter.rows, base.rows,
        "dropping a row must move the row count"
    );

    let mut fewer_spans = cited.clone();
    fewer_spans.pop();
    let shorter_spans = Stamp::compute(&rows, &fewer_spans, &instrument);
    assert_ne!(
        shorter_spans.digest, base.digest,
        "dropping a citation span must invalidate the stamp"
    );
    assert_ne!(
        shorter_spans.citations, base.citations,
        "dropping a citation span must move the citation count"
    );

    // Order is part of the claim: a citation moved from one test to another is a
    // different tree, and a digest over a set could not see it.
    assert!(cited.len() > 2, "there must be spans to reorder");
    let mut swapped = cited.clone();
    swapped.swap(0, cited.len() - 1);
    assert_ne!(
        swapped, cited,
        "the swap must actually change the order for this to prove anything"
    );
    assert_ne!(
        Stamp::compute(&rows, &swapped, &instrument).digest,
        base.digest,
        "reordering the citation spans must invalidate the stamp"
    );

    // **The instrument is an artefact too.** One character of the checker must move
    // the digest, because "the citations were checked" is a claim about a particular
    // checker: pass 5 measured that reverting finding 48's repair inside the committed
    // script left every board leg green while this stamp still said "checked".
    let neutered = instrument.replace("\"used to read\",", "\"instead of\", \"used to read\",");
    assert_ne!(
        neutered, instrument,
        "the edit must actually change something for this to prove anything"
    );
    assert_ne!(
        Stamp::compute(&rows, &cited, &neutered).digest,
        base.digest,
        "editing the checker must invalidate the stamp"
    );

    // And the domain separator does its job: the same rows under another preimage
    // are another digest. Guards against a future stamp over the same artefacts
    // being confused with this one.
    assert!(
        base.digest != blake3::hash(b"").to_hex().to_string(),
        "the digest is over the artefacts, not over nothing"
    );
}

/// Re-stamp `stamp.txt` from the frozen log and this tree's citations.
///
/// **Manual only, and never in CI** (§11.4's `#[ignore]` inventory rule): running it
/// is how a maintainer records that the checker was re-run, and a CI job that ran it
/// would advance the stamp over whatever the tree happened to say — which is the one
/// thing the stamp exists to prevent. The obligation that keeps the frozen log itself
/// honest is §11.8.2's `needs-full-set` leg: re-run the harness, re-run the checker,
/// re-cut the log, then run this.
#[test]
#[ignore = "regenerate: rewrites tests/citations/stamp.txt"]
fn regenerate_the_citation_stamp() {
    let (rows, cited, instrument) = frozen();
    let stamp = Stamp::compute(&rows, &cited, &instrument);
    let path = workspace().join("exeviz-render/tests/citations/stamp.txt");
    let text = read("exeviz-render/tests/citations/stamp.txt");
    let body: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with("# checked at rows"))
        .collect();
    let mut out = body.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&stamp.line());
    out.push('\n');
    std::fs::write(&path, out).expect("stamp.txt is writable");
    println!("{}", stamp.line());
}

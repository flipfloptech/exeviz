#!/usr/bin/env python3
"""Every citation checked against **its own** mutation's run, in both directions.

Run it as `check-citations.py <harness log> [more logs]`, from the workspace root.

## What it is for

§11.8.1 rule 1 requires a test's doc comment to quote the failing message of the
mutation the test defends. Nothing in the tree binds that quotation to a run: prose
compiles under every mutation, so a citation can be *predicted* instead of measured.
Thirteen such defects have been found on this plate — twelve by three consecutive
review passes and the thirteenth (`E5`'s `star 47`) by this script, pointed at the
measurement threshold it discloses below. This is the mechanical check for them, and
it is the third instrument written for the job — each of the first two was defeated
by a *wording*, so this file states what it does not cover as plainly as what it does.

## The four questions, asked per row at the citation's own site

* **A. Does the row exist?** A declared breaking mutation with no `caught` line is a
  citation with nothing behind it. (Only askable when the declaration list is
  available — see *Declarations*, below.)
* **B. Is the run quoted at its own site?** The longest verbatim fragment the printed
  message and the site's own comments share must be at least `FRAGMENT` characters.
* **C. Does the citation quote this run correctly?** Every measured number in a span
  that is *proved* to quote a run must be a number that run printed, or one the
  mutation's own edit names. Anything else is a **misquote**, and it fails the run.
* **D. Does every `Mutation:` span name the row it came from?** The convention is
  `` `…the message…` (`E7`) ``. A message-shaped span in a `Mutation:` sentence that
  names no row is unbacked by construction — the state in which nothing can be
  compared with anything — so it fails the run too. This is the review's finding 49.

## Retractions are a claim, not an escape

This project retracts a figure by annotating it rather than deleting it, so a checker
that cannot see the annotation reports every retraction as a defect. The **first**
version of this rule took any of eleven phrases in the 70 characters before a span —
including "instead of" — as an exemption, and the reviewer walked an invented number
straight through it (finding 48). A retraction is now a claim with two checkable
halves, both required:

1. its numbers appear in **no** row's message at its own site — that is what
   "retracted" means; and
2. its own sentence, or the one on either side of it, names the row or quotes the
   figure that supersedes it.

A span that fails half 1 with a *live* number at its own site is a **misquote**. The
marker vocabulary is three unambiguous phrases rather than eleven ordinary ones, and
the marker must be in the span's **own sentence**.

**Half 2 is weak here, and the count is what actually guards the section.** Measured:
`used to read` over an invented number, with nothing whatever superseding it, and the
same span with `` (`C10`) `` naming its successor, produce **byte-identical** output —
because half 2 accepts any adjacent sentence naming any row, and this plate's own
convention (every `Mutation:` span names its row, and they are everywhere) supplies one
beside nearly every citation. Narrowing it to the span's own sentence is not available:
**all six** marker-bearing spans in this plate name their successor in the *previous*
sentence, so that rule would reject every one of them. *That said "all five labelled
retractions", which is the count of the spans that are retractions by half 1 — section
E's four, plus `E5`'s `star 47`, which the measurement threshold hides — and not the
count of spans carrying a marker, which is six on lines 548, 560, 680, 1019, 1771 and
2121 of this plate's tests. The sixth is `1.0000, wanted 2.9412`, section E2's, whose
numbers row `10` does print. Both counts support the argument and the sentence named
the wrong one; pass 6 counted them.* What closes the hole instead is
`EXPECTED_RETRACTIONS`: section E's size is checked, so a retraction cannot be
*introduced* without an edit to this committed script that a reviewer sees.

A third case is reported and not judged (section E2): a marker over a span whose every
number is live. `E2`'s comment retracts `1.0000, wanted 2.9412`, and **row `10`** —
another plate's, in `orrery/project.rs`, whose test name differs from `E2`'s by two
words — prints exactly that. A figure retracted at one site can be another site's
measurement, so a verdict there would repeat finding 48's own complaint about `C11`.
It used to be printed in no section at all.

(The review's own pass-3 note attributes that message to `B1`. `B1` prints
`0.3400, wanted 2.9412`; the `1.0000` variant is row `10`'s. The attribution this
script prints was read off the log, which is the whole argument for having it.)

## What this does NOT cover, stated because the last two instruments did not

* **Numbers below the measurement threshold are never compared.** `NUMBER` matches a
  decimal with two or more places, a three-or-more digit integer, or exponent form, so
  a two-digit count is invisible: `12 of 262144` → `44 of 262144` passes unflagged
  (the review's finding 50, measured). The threshold exists to suppress prose numbers
  — section numbers, percentiles, error codes — and inside a *proved* quotation there
  are none to suppress, so the repair is one line; it is recorded as debt in §11.8.2
  rather than taken here, and the measurement that would settle it is in the notes.
* **Citations are typed, not generated.** The end state is a citation pasted from the
  row by a tool (§11.8.2's debt); until then a human types digits beside a row.
* **A subset log cannot be judged for misquotes.** When rows are missing this refuses
  to judge section C and says so (finding 51): a span whose sibling rows are absent
  would be compared with the wrong run. `EXPECTED_RETRACTIONS` is not enforced on a
  subset either, for the same reason — a retraction whose row is absent is not found.
* **A retraction substituted for another is not seen.** `EXPECTED_RETRACTIONS` counts
  section E; deleting one real retraction while adding one invented one keeps the count
  and passes. Deleting a real one is a visible edit and moves the board's stamp, so
  this is a residual rather than a hole, and it is named here rather than in a commit
  message.
* **The board notices when this file changes, and nothing more than that.** The stamp
  in `tests/citations/stamp.txt` digests this script's text along with the log's
  messages, the tree's citation spans and both counts, so editing it - putting
  `"instead of"` back into `RETRACTIONS`, say, which used to leave every board leg
  green - now fails the board until the check is re-run and re-stamped. What that
  cannot do is notice that the re-run *found* anything: the stamp dates the check, and
  reading the result is still a reader's job.
* **It reads comments, not rendered documentation.** A citation inside a macro, a
  string literal or a generated doc is out of scope.
* **It cannot know that a message is the *right* message** — that a mutation was aimed
  at the mechanism it names is clause 4's job, in the harness, not here.

## Declarations

The declaration of record is `mutate.py`'s `MUTATIONS` when the untracked harness is
importable (§11.8.2), and otherwise the frozen log itself — which carries every row's
label, target test, declared site and message. Without the harness, question A cannot
be asked and this says so rather than reporting `0 of 0`.
"""

from __future__ import annotations

import difflib
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
try:
    import mutate  # noqa: E402  (the harness is the declaration of record when present)

    DECLARED = [m for m in mutate.MUTATIONS if not m.neutral]
except Exception:  # pragma: no cover - the committed copy runs without the harness
    mutate = None
    DECLARED = []

#: The shortest run of characters that proves a comment is quoting a run rather
#: than coinciding with it. **Sixteen, because the shortest fragment any row shares
#: with its own site is seventeen** — `the orrery's warp`, row `C1`'s — measured over
#: all 62 rows of the frozen log; the next shortest is twenty-one
#: (`1.0000, wanted 2.9412`, shared by five rows) and every other row shares more.
#: Below the threshold there is exactly one row, `C8`, whose message is
#: `assertion left == right failed left: 3 right: 8` — nothing quotable in it — and
#: it is reported as `THIN` in section B2 rather than compared.
#:
#: *This comment used to read "because the shortest real citation fragment in this
#: plate is `") round-trips to ("` at eighteen", and no measurement gives eighteen:
#: that fragment does occur, in a citation this plate has since retracted, but it is
#: not the minimum and the minimum is `C1`'s at seventeen. The constant does not move,
#: because sixteen is under the minimum either way — which is the property that has to
#: hold — but a threshold justified by a figure nobody measured is this arc's own
#: class, in the sentence explaining this instrument's one free parameter. Pass 6
#: measured it.*
FRAGMENT = 16

#: A *measured* number. See "What this does NOT cover" above: a two-digit count is
#: not matched, and that is a known hole rather than a design choice.
NUMBER = re.compile(r"\d+\.\d+e[-+]?\d+|\d+\.\d{2,}|\b\d{3,}\b")

#: A span introduced by one of these, **in its own sentence**, claims to be a figure
#: this comment has retracted. Three phrases, all unambiguous; the eleven-phrase list
#: this replaces included "instead of", which is ordinary English and which the
#: review's attack A used to walk an invented number past the only section that fails.
RETRACTIONS = (
    "used to read",
    "used to quote",
    "used to give",
    "used to say",
    "no run has printed",
    "no run has ever printed",
    "no run printed",
    "no run has ever printed it",
)

#: **How many labelled retractions this tree is known to contain**, over the frozen
#: log — and the reason a retraction can no longer be *introduced* in silence.
#:
#: The review's finding 48 asked for three things at minimum: narrow the markers (done
#: — three phrases, not eleven ordinary ones), require the marker in the span's own
#: sentence (done — `Span.sentence`, not seventy preceding characters), and **count
#: section E in the exit status when it grows** (this).
#:
#: It is here rather than in a data file because this script is committed: growing the
#: number is then an edit to the instrument, visible in a diff, which is the whole
#: mechanism. Section E's other half — "its sentence names what supersedes it" — is
#: satisfied by *any* adjacent sentence naming *any* row, and this plate's convention
#: (every `Mutation:` span names its row) puts such a sentence beside nearly every
#: citation, so its discriminating power here is close to none: an honest retraction
#: and a dishonest one produce the same verdict. This count is what actually guards
#: the section, and its residual is stated in "What this does NOT cover", below.
EXPECTED_RETRACTIONS = 4

#: The files this plate owns, and the only ones the row-naming rule (finding 49) is
#: *enforced* in. The harness also carries PR 33b's twenty-one rows, whose citations
#: live in `field/sky.rs` and the orrery's tests: retro-fitting a new convention into
#: two other plates' files is a change this PR has no business making (the review's
#: own "two files this PR should not have needed to touch"), so those are reported
#: apart and recorded as debt in §11.8.2 rather than enforced here.
OURS = (
    "exeviz-render/src/plates/astrograph/",
    "exeviz-render/tests/sky_registration.rs",
)

#: The files a test may live in. The declared site's file is looked in first.
CORPUS = [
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
]

#: A git ref to read the tree from, or `None` for the worktree.
AT: str | None = None


def read_text(path: Path) -> str:
    """`path`'s content in the tree under examination."""
    if AT is None:
        return path.read_text() if path.exists() else ""
    done = subprocess.run(
        ["git", "show", f"{AT}:{path.as_posix()}"], cwd=ROOT, capture_output=True, text=True
    )
    return done.stdout


def normalise(text: str) -> str:
    """One spelling for two typographies, so a comparison is about the numbers."""
    text = text.replace("\u2014", "-").replace("\u2013", "-")
    text = text.replace("\u2018", "'").replace("\u2019", "'")
    text = text.replace("\u201c", '"').replace("\u201d", '"')
    text = text.replace("`", "").replace("**", "").replace("*", "")
    text = re.sub(r"(?<=\d),(?=\d\d\d)", "", text)
    return re.sub(r"\s+", " ", text).strip()


def normalise_spans(text: str) -> str:
    """`normalise` without dropping the backticks that delimit a span."""
    keep = text.replace("`", "\x00")
    return normalise(keep).replace("\x00", "`")


def sentences(text: str) -> list[tuple[int, int]]:
    """`(start, end)` of each sentence in `text`, split so that `0.55` is not two.

    A citation's context is a sentence rather than a fixed number of characters,
    which is the review's finding 48: "instead of" seventy characters away used to
    exempt a span from the only section that fails.
    """
    bounds = [0]
    # A decimal point never has a space after it, so no digit guard is needed — and
    # one was there, which swallowed the boundary after a sentence ending in `0.0.`
    # and pulled the *previous* sentence's spans into a retraction's own sentence.
    for hit in re.finditer(r"\.\s+(?=[A-Z(*`\u2022])|;\s+|\?\s+", text):
        bounds.append(hit.end())
    bounds.append(len(text))
    return [(bounds[i], bounds[i + 1]) for i in range(len(bounds) - 1)]


def strip_markers(line: str) -> str | None:
    """A comment line's content, or `None` if the line is not a comment."""
    bare = line.strip()
    for marker in ("///", "//!", "//"):
        if bare.startswith(marker):
            return bare[len(marker) :]
    return None


@dataclass
class Span:
    """One backticked span, with the sentence it sits in and its neighbours."""

    text: str
    sentence: str
    context: str

    @property
    def message_shaped(self) -> bool:
        """Is this a *quoted failure message* rather than an identifier or a formula?

        A message has a number in it and at least three words. `GLARE_WEIGHT`, `+=`
        and `Draw::SHEET` have no words with a number; `0.5·√2 / 0.3536 = 2.0` and
        `r = √u, θ = 2πv` are arithmetic and have no words at all. Both kinds appear
        inside `Mutation:` sentences, and neither is a citation, which is what keeps
        the row-naming rule off them.
        """
        bare = normalise(self.text)
        if re.fullmatch(r"[\w:.]+\([^`]*\)", bare):
            return False  # a call expression: `sky.stars_in_frame(0.6 / DISC_RADIUS)`
        words = [token for token in re.split(r"[^A-Za-z]+", bare) if len(token) >= 2]
        return bool(re.search(r"\d", bare)) and len(words) >= 3


@dataclass
class Scope:
    """One citation's own site: the test's doc comment, inline comments and code."""

    doc: str
    inline: str
    code: str

    @property
    def text(self) -> str:
        return normalise(f"{self.doc} {self.inline}")

    @property
    def all_text(self) -> str:
        return normalise(f"{self.doc} {self.inline} {self.code}")

    @property
    def spans(self) -> list[Span]:
        text = normalise_spans(f"{self.doc} {self.inline}")
        window = sentences(text)
        out: list[Span] = []
        for hit in re.finditer(r"`([^`]+)`", text):
            index = next(
                (i for i, (start, end) in enumerate(window) if start <= hit.start() < end),
                0,
            )
            start, end = window[index]
            before = window[index - 1] if index > 0 else (start, start)
            after = window[index + 1] if index + 1 < len(window) else (end, end)
            out.append(
                Span(
                    hit.group(1),
                    text[start:end],
                    text[before[0] : after[1]],
                )
            )
        return out


def scope_for(path: Path, test: str) -> Scope | None:
    """The comments attached to `test`: its doc block, its body and its code."""
    test = test.split("::")[-1]
    start = None
    lines: list[str] = []
    for candidate in [path, *(Path(name) for name in CORPUS)]:
        lines = read_text(candidate).split("\n")
        start = None
        for index, line in enumerate(lines):
            if re.match(rf"\s*(pub(\(\w+\))? )?fn {re.escape(test)}\s*[(<]", line):
                start = index
                break
        if start is not None:
            break
    if start is None:
        return None
    doc: list[str] = []
    probe = start - 1
    while probe >= 0:
        bare = lines[probe].strip()
        content = strip_markers(lines[probe])
        if content is not None:
            doc.append(content)
        elif bare.startswith("#[") or bare == "":
            if bare == "" and doc:
                break
        else:
            break
        probe -= 1
    inline: list[str] = []
    code: list[str] = []
    depth = 0
    opened = False
    for line in lines[start:]:
        depth += line.count("{") - line.count("}")
        content = strip_markers(line)
        if content is None:
            code.append(line)
        else:
            inline.append(content)
        if "{" in line:
            opened = True
        if opened and depth <= 0:
            break
    return Scope(" ".join(reversed(doc)), " ".join(inline), " ".join(code))


def longest_shared(left: str, right: str) -> str:
    """The longest run of characters `left` and `right` have in common."""
    if not left or not right:
        return ""
    match = difflib.SequenceMatcher(None, left, right, autojunk=False).find_longest_match(
        0, len(left), 0, len(right)
    )
    return left[match.a : match.a + match.size]


def numbers(text: str) -> list[str]:
    return list(dict.fromkeys(NUMBER.findall(text)))


def rows(log: Path) -> dict[str, dict[str, str]]:
    """`{label: {verdict, message, expects, target}}` from a harness log."""
    out: dict[str, dict[str, str]] = {}
    label = None
    for line in log.read_text().split("\n"):
        hit = re.match(r"^MUTATION: (.+)$", line.rstrip())
        if hit:
            label = hit.group(1)
            out.setdefault(
                label, {"verdict": "", "message": "", "expects": "", "target": ""}
            )
            continue
        if label is None:
            continue
        hit = re.match(r"^    target: (\S+)", line.rstrip())
        if hit:
            out[label]["target"] = hit.group(1)
            continue
        hit = re.match(r"^    expects: (.+)$", line.rstrip())
        if hit:
            out[label]["expects"] = hit.group(1)
            continue
        hit = re.match(r"^    ([A-Z][A-Z 0-9]+|caught|neutral ok): (.*)$", line.rstrip())
        if hit:
            out[label]["verdict"] = hit.group(1)
            out[label]["message"] = hit.group(2)
            label = None
    return out


LABEL = re.compile(r"^([A-Z]\d{1,2}[a-z]?|\d{1,2}[a-z]?)$")


def main() -> int:  # noqa: PLR0912, PLR0915 - one report, printed in order
    global AT
    arguments = sys.argv[1:]
    if arguments and arguments[0] == "--at":
        AT = arguments[1]
        arguments = arguments[2:]
        print(f"** reading every comment from `{AT}` rather than from the worktree **")
    logs = [Path(argument) for argument in arguments]
    if not logs:
        print(__doc__)
        return 2

    observed: dict[str, dict[str, str]] = {}
    for log in logs:
        observed.update(rows(log))
    caught = {
        label: row for label, row in observed.items() if row["verdict"] == "caught"
    }
    messages = {label.split(".")[0]: normalise(row["message"]) for label, row in caught.items()}
    every_message = " || ".join(messages.values())
    # Every label and every declared edit as one string: `5.00 -> 2.40` is the *edit*
    # a citation may name rather than a number the run printed, and flagging those
    # would make this unusable.
    every_edit = normalise(" ".join(observed))
    if mutate is not None:
        every_edit += " " + normalise(
            " ".join(f"{e.old} {e.new}" for m in DECLARED for e in m.edits)
        )
    seen_retraction: set[str] = set()
    #: `(test, span)` of every span the row-naming rule has already judged, so that a
    #: site named by six rows contributes one defect rather than six.
    seen_unnamed: set[tuple[str, str]] = set()
    # The rows that share a `(site, test)`, which is exactly the set of runs a
    # citation at that site can be quoting. A retraction is tested against *these*
    # messages rather than against every message in the log: `0.75` occurs in some
    # row's output somewhere, and a rule that reads "no row anywhere printed it"
    # therefore refuses legitimate retractions of a constant's value.
    siblings: dict[tuple[str, str], list[str]] = {}
    for label, row in caught.items():
        key = (row["expects"].rsplit(":", 1)[0], row["target"])
        siblings.setdefault(key, []).append(label.split(".")[0])

    if DECLARED:
        declared = [(m.label, m.test, m.site.path if m.site else None) for m in DECLARED]
        source = f"mutate.py ({len(declared)} breaking rows)"
    else:
        # **A neutral control is not a declared breaking mutation.** `mutate.py`'s own
        # list is filtered on `not m.neutral`, and reading declarations off the log has
        # to filter the same way: the four `neutral ok` rows of a *complete* run were
        # landing in "declared mutations with no caught row", which set `subset` and so
        # demoted section C to questions on a full log. Measured in pass 5: the
        # committed copy — the only one a reader without the untracked harness can run
        # — reported the review's attack A as `QUESTION C10: 0.9999` and exited **0**.
        # Finding 51's repair had disabled the one section that is a verdict, in the
        # copy that is the merge condition's artefact.
        declared = [
            (label, row["target"], Path(row["expects"].rsplit(":", 1)[0]) if row["expects"] else None)
            for label, row in observed.items()
            if row["verdict"] != "neutral ok"
        ]
        neutral = len(observed) - len(declared)
        source = (
            f"the log(s) themselves ({len(declared)} breaking rows, {neutral} neutral "
            "controls set aside) — the harness is not importable"
        )
    print(f"declarations from: {source}")
    if not DECLARED:
        print(
            "  ** and so `rows missing` counts only rows these logs name themselves: a\n"
            "     subset log reads as complete, and section C is judged. It is safe to\n"
            "     judge it — measured on an eight-row run, 0 misquotes, because every\n"
            "     `Mutation:` span names its row and a span naming an absent row is\n"
            "     skipped rather than attributed to a stranger. What you may not read\n"
            "     off it is that the harness ran clean; only question A says that. **"
        )

    checked = quoted = 0
    no_row: list[str] = []
    no_citation: list[tuple[str, str]] = []
    thin: list[tuple[str, str]] = []
    misquoted: list[tuple[str, str, str, str]] = []
    unnamed: list[tuple[str, str]] = []
    outside: list[tuple[str, str, str, str]] = []
    questions: list[tuple[str, str, str]] = []
    retracted: list[tuple[str, str, str]] = []
    mislabelled: list[tuple[str, str, str]] = []
    uncited: list[tuple[str, str]] = []

    for label, test, site in declared:
        short = label.split(".")[0]
        checked += 1
        row = caught.get(label)
        if row is None:
            verdict = observed.get(label, {}).get("verdict") or "no row in any log"
            no_row.append(f"{short:4s} {verdict}: {label[:70]}")
            continue
        message = normalise(row["message"])
        if site is None:
            no_citation.append((short, "no declared site, so there is no site to check"))
            continue
        ours = any(site.as_posix().startswith(prefix) for prefix in OURS)
        here = siblings.get((row["expects"].rsplit(":", 1)[0], row["target"]), [short])
        near = " || ".join(messages.get(label, "") for label in here)
        scope = scope_for(site, test)
        if scope is None:
            no_citation.append((short, f"no fn {test} in {site}"))
            continue
        edits = normalise(label)
        if mutate is not None:
            for declaration in DECLARED:
                if declaration.label == label:
                    edits += " " + normalise(
                        " ".join(f"{e.old} {e.new}" for e in declaration.edits)
                    )
        shared = longest_shared(scope.text, message)
        if message.startswith("assertion") and not numbers(message):
            thin.append((short, message[:70]))
        elif len(shared) < FRAGMENT:
            elsewhere = longest_shared(
                normalise(
                    "\n".join(read_text(Path(name)) for name in CORPUS)
                ),
                message,
            )
            no_citation.append(
                (
                    short,
                    f"the longest fragment of its own message at its own site is "
                    f"{len(shared)} chars ({shared.strip()!r}); the whole corpus's "
                    f"longest is {len(elsewhere)} ({elsewhere.strip()[:60]!r})",
                )
            )
        else:
            quoted += 1

        for span in scope.spans:
            named = [
                token
                for token in re.findall(r"`([^`]+)`", span.sentence)
                if LABEL.match(token.strip())
            ]
            # **The row-naming rule (finding 49).** A `Mutation:` sentence's message
            # span must name the row it was copied from, so that a citation can be
            # checked from the citation's side rather than only from the row's.
            #
            # **Counted once per span, not once per row that shares its site.** Six
            # rows can name one test, and this loop re-reads that test's comments on
            # each of their turns, so the first draft reported one unnamed span as six
            # defects and printed six in its summary. A count that overstates what it
            # found is the shape of pass 2's finding 47, in the instrument written to
            # end that class.
            if "Mutation" in span.sentence and not named and span.message_shaped:
                naming_key = (test, normalise(span.text))
                if naming_key in seen_unnamed:
                    pass
                elif ours:
                    seen_unnamed.add(naming_key)
                    unnamed.append((short, span.text.strip()[:88]))
                else:
                    seen_unnamed.add(naming_key)
                    outside.append(
                        (short, "", span.text.strip()[:88], "names no row")
                    )
            span_numbers = numbers(span.text)
            if not span_numbers:
                continue
            # **A retraction is judged once, at the row it quotes, on whichever row's
            # turn finds it.** Its claim is about the whole log rather than about one
            # row, so it is tested before the attribution below: skipping it because a
            # sibling row quotes the span more closely left two labelled retractions
            # unjudged in the first draft of this rule.
            marker = next((m for m in RETRACTIONS if m in span.sentence.lower()), None)
            if marker is not None:
                key = normalise(span.text)
                if key in seen_retraction:
                    continue
                seen_retraction.add(key)
                owner = max(
                    (named or list(messages)),
                    key=lambda label: len(longest_shared(key, messages.get(label, ""))),
                )
                wrong = [
                    number
                    for number in span_numbers
                    if number not in messages.get(owner, "") and number not in every_edit
                ]
                if not wrong:
                    # **Labelled as retracted, and every number in it is one some row
                    # printed.** The docstring's half 1 says that is not a retraction,
                    # and this used to `continue` — reporting it in *no* section, so
                    # `used to read` over a live figure passed in silence.
                    #
                    # It is reported and not judged, because the benign shape is real
                    # and is in this tree: `E2`'s comment retracts `1.0000, wanted
                    # 2.9412`, which row **`10`** prints — another plate's row, whose
                    # test name differs from `E2`'s by two words. A figure retracted
                    # from one site can be another site's measurement, and a verdict
                    # here would fail that, which is finding 48's own complaint
                    # (`C11`) in the new vocabulary.
                    mislabelled.append(
                        (
                            owner,
                            marker,
                            span.text.strip()[:80],
                        )
                    )
                    continue
                stale = [number for number in wrong if number not in near]
                superseded = [
                    token
                    for token in re.findall(r"`([^`]+)`", span.context)
                    if LABEL.match(token.strip())
                ] or [
                    number for number in numbers(span.context) if number in every_message
                ]
                if len(stale) == len(wrong) and superseded:
                    retracted.append((owner, ", ".join(wrong), span.text.strip()[:80]))
                    continue
                why = (
                    f"{[n for n in wrong if n in near]} is a number a row at this very "
                    "site did print, so this is not a retraction"
                    if len(stale) != len(wrong)
                    else "its sentence and the ones on either side name no superseding "
                    "row and quote no superseding figure"
                )
                (misquoted if ours else outside).append(
                    (
                        owner,
                        ", ".join(wrong),
                        span.text.strip()[:88],
                        f"claims to be retracted ({marker!r}) and is not: {why}",
                    )
                )
                continue
            if short not in named and named:
                # Another row is named by this sentence and is checked there.
                continue
            if not named:
                # No row is named, so attribute the span to the row it quotes best.
                best = max(
                    (len(longest_shared(normalise(span.text), text)) for text in messages.values()),
                    default=0,
                )
                if len(longest_shared(normalise(span.text), message)) < best:
                    continue
            proof = longest_shared(normalise(span.text), message)
            wrong = [
                number
                for number in span_numbers
                if number not in message and number not in edits
            ]
            if not wrong:
                continue
            # Naming a row makes a **message** span checkable against that row; a
            # formula or an identifier in the same sentence (`0.5·√2 / 0.3536 = 2.0`)
            # is not a quotation of anything and cannot be a misquotation of it.
            if len(proof) >= FRAGMENT or (short in named and span.message_shaped):
                for number in wrong:
                    misquoted.append(
                        (
                            short,
                            number,
                            span.text.strip()[:88],
                            (
                                f"names this row and the run printed no {number}"
                                if short in named
                                else f"quotes this run ({proof.strip()[:40]!r}) but the "
                                f"run printed no {number}"
                            ),
                        )
                    )
            else:
                questions.append((short, ", ".join(wrong), span.text.strip()[:80]))
        absent = [number for number in numbers(message) if number not in scope.all_text]
        if absent:
            uncited.append((short, f"printed {absent} — not cited at its own site"))

    subset = bool(no_row)

    print("=" * 78)
    print("A. DECLARED MUTATIONS WITH NO CAUGHT ROW — a citation with nothing behind it")
    print("=" * 78)
    if not DECLARED:
        print("  (not askable: the declaration list is the log itself)")
    for line in no_row:
        print(f"  NO ROW   {line}")
    print(f"  ({len(no_row)} of {checked})")

    print()
    print("=" * 78)
    print("B. CAUGHT ROWS WHOSE OWN SITE DOES NOT QUOTE THE RUN")
    print("=" * 78)
    for short, why in no_citation:
        print(f"  NO CITATION  {short}: {why}")
    print(f"  ({len(no_citation)} of {checked})")

    print()
    print("=" * 78)
    print("B2. ROWS WHOSE MESSAGE CANNOT BE QUOTED — a limit, not a verdict")
    print("=" * 78)
    for short, message in thin:
        print(f"  THIN     {short}: {message}")
    print(f"  ({len(thin)})")

    print()
    print("=" * 78)
    print("C. MISQUOTES — a span that names or provably quotes a row, and a number it")
    print("   did not print")
    print("=" * 78)
    if subset:
        print("  ** THIS LOG IS A SUBSET — see section A. Section C is printed as")
        print("     QUESTIONS and judged as none: a span whose sibling rows are absent")
        print("     is compared with the wrong run (the review's finding 51). **")
    for short, number, span, why in misquoted:
        print(f"  {'QUESTION' if subset else 'MISQUOTE'} {short}: {number}")
        print(f"           in `{span}`")
        print(f"           {why}")
    print(f"  ({len(misquoted)})")

    print()
    print("=" * 78)
    print("C2. `Mutation:` SPANS THAT NAME NO ROW — unbacked by construction")
    print("=" * 78)
    for short, span in unnamed:
        print(f"  UNNAMED  {short}: `{span}`")
    print(f"  ({len(unnamed)})")

    print()
    print("=" * 78)
    print("C3. THE SAME TWO RULES OUTSIDE THIS PLATE — reported, not enforced")
    print("=" * 78)
    print("  (PR 33b's twenty-one rows cite from `field/sky.rs` and the orrery's")
    print("   tests; retro-fitting a convention into two other plates' files is not")
    print("   this PR's to do, so these are §11.8.2 debt rather than failures)")
    for short, number, span, why in outside:
        print(f"  OUTSIDE  {short}: {number} — {why}")
        print(f"           in `{span}`")
    print(f"  ({len(outside)})")

    print()
    print("=" * 78)
    print("D. QUESTIONS — a measured number in a span this run did not print")
    print("=" * 78)
    print("  (a span that quotes no fragment of this message and names no row: a")
    print("   design figure, a formula, another test's citation)")
    for short, wrong, span in questions:
        print(f"  QUESTION {short}: {wrong}   in `{span}`")
    print(f"  ({len(questions)})")

    print()
    print("=" * 78)
    print("E. VERIFIED RETRACTIONS — numbers no row printed, with what supersedes them")
    print("=" * 78)
    for short, wrong, span in retracted:
        print(f"  RETRACTED {short}: {wrong}   in `{span}`")
    print(f"  ({len(retracted)}, and {EXPECTED_RETRACTIONS} expected)")
    if not subset and len(retracted) > EXPECTED_RETRACTIONS:
        print(
            f"  ** SECTION E GREW from {EXPECTED_RETRACTIONS} to {len(retracted)}. A"
            " labelled retraction is\n     the one way to write a number no run"
            " printed and pass, so growing this set is\n     a review, not a"
            " wording: check the new entry, then raise"
            " EXPECTED_RETRACTIONS\n     in this script in the same commit."
            " (finding 48) **"
        )

    print()
    print("=" * 78)
    print("E2. LABELLED AS RETRACTED, AND EVERY NUMBER IN IT IS LIVE — reported, not")
    print("    judged")
    print("=" * 78)
    print("  (the label says the figure is gone and some row still prints it. The")
    print("   benign shape is real — `E2` retracts a figure that is live in `B1` —")
    print("   so this is a question. Before it existed these were printed nowhere)")
    for short, marker, span in mislabelled:
        print(f"  MISLABELLED {short}: {marker!r}")
        print(f"              in `{span}`")
    print(f"  ({len(mislabelled)})")

    print()
    print("=" * 78)
    print("F. NUMBERS PRINTED AND NOWHERE AT THEIR OWN SITE — not in its comments and")
    print("   not in the assertion's own format string either")
    print("=" * 78)
    for short, why in uncited:
        print(f"  UNCITED  {short}: {why}")
    print(f"  ({len(uncited)})")

    print()
    print(
        f"breaking mutations declared: {checked}   with a caught row: "
        f"{checked - len(no_row)}   quoting their run at their own site: {quoted}"
    )
    grew = not subset and len(retracted) > EXPECTED_RETRACTIONS
    print(
        f"MISQUOTES: {0 if subset else len(misquoted)}   unnamed Mutation spans: "
        f"{len(unnamed)}   outside this plate, reported only: {len(outside)}   "
        f"sites not quoting their run: {len(no_citation)}   "
        f"rows missing: {len(no_row)}   questions: {len(questions)}   "
        f"verified retractions: {len(retracted)} of {EXPECTED_RETRACTIONS} expected"
        f"{' — GREW' if grew else ''}   mislabelled: {len(mislabelled)}"
    )
    print(
        "A misquote, an unnamed `Mutation:` span and a grown section E are defects. "
        "Sections B2, D, E2\nand F are questions, and section C is demoted to a "
        "question on a subset log. What this cannot\nsee at all is in the docstring, "
        "above: two-digit numbers, generated citations, a retraction\nsubstituted for "
        "another, and whether a mutation is aimed right."
    )
    if subset:
        return 1 if (unnamed or no_citation) else 0
    return 1 if (misquoted or unnamed or no_row or no_citation or grew) else 0


if __name__ == "__main__":
    sys.exit(main())

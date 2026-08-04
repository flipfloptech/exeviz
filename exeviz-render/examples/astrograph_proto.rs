//! §7.16's astrograph, as a **prototype**: the orrery's sky with its ink
//! replaced by light, and §7.16.6's join test — plus a third condition — run on
//! the result.
//!
//! ```text
//! exeviz features /usr/bin/ls --out /tmp/astro/ls.json
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json gallery/v2 2048
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 flow
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 sweep
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 score a.png b.png
//! ```
//!
//! This is PR 33a and it is **not a plate**. Nothing is registered, no golden
//! is cut, no version moves, nothing under `src/` is touched.
//!
//! # Round 2, and what round 1 got wrong
//!
//! Round 1 passed the gate and failed the picture: a posterised camouflage
//! disc with glitter on it. The diagnosis was not banding. **The orrery's tone
//! field is a stipple density map** — smooth, low-frequency and blobby by
//! construction, because an engraver's halftone wants it that way — and
//! recolouring a blobby field cannot produce a nebula, because gas looks like
//! gas by being *turbulent*: stretched and folded into filaments across many
//! scales.
//!
//! Four changes, and every one of them moves measured material rather than
//! inventing any:
//!
//! 1. **Filaments by advection.** The emission field is carried through the
//!    plate's own divergence-free flow ([`field::noise`]'s `Curl`, §7.8 stage
//!    3) for [`FIELD_ADVECTION`] units of time rather than the warp's one. The
//!    flow is **area-preserving**, so it moves the field without creating any
//!    of it: a bright filament is high-entropy material that has been stirred,
//!    and the histogram of the field is unchanged to the precision of the
//!    integrator. This is the opposite of the caustics §7.8 rejected, where a
//!    compressing map manufactured density. The fold area and `det J` are
//!    measured at every integration time in the `flow` mode.
//! 2. **Dynamic range**, from `archive/proto-nebula`, which is the half of the
//!    photograph round 1 lacked: an `asinh` stretch with its knee at the 55th
//!    percentile mixed with a log-histogram equalisation, a deepening
//!    exponent, two wide haze blurs, additive compositing in linear light and
//!    a filmic `1 − exp(−exposure · x)` shoulder. Every one of those is a
//!    **monotone** map of the measured tone, so the ordering §7.16.4 asks for
//!    survives all of it.
//! 3. **Dust lanes as absorption.** The low-entropy end of the same measured
//!    field, applied **multiplicatively**: `exp(−k · dust)` against the light
//!    the haze has spread from its neighbours, so a cold table silhouettes
//!    against the glow behind it. This needs no depth order and so is not the
//!    extinction §7.16.3 cut: absorption inside one emissive layer is a
//!    product, not a sort.
//! 4. **The two known defects.** Hue is dithered across the entropy curve's
//!    quantisation rather than read straight off `values_q`, and the
//!    diffraction vanes are gauged to a *fraction* of the star population
//!    (§7.2.3 tier 1) instead of §7.16.7's fixed 256, which on a 327-star sky
//!    spiked four fifths of it.
//!
//! **Nothing here adds fractal noise, turbulence textures or any invented
//! field as nebulosity.** The only noise in this program is the plate's flow
//! (which transports and does not emit), the ground grain (§7.2.1's dark is
//! not a hole) and the hue dither (which is sub-quantum and centred). Every
//! luminous thing on the sheet is the measured field, moved or tone-mapped.
//!
//! # What is copied, and why copying is the right move here
//!
//! §7.16.1's promotion into `field::sky` is PR 33b and has to be proved
//! pixel-neutral for the orrery first, so this prototype **copies** the four
//! projection stages, the tone field, the star statistic and the clustering
//! out of `plates/orrery/` rather than refactoring them.
//!
//! # The gate
//!
//! * **A**, the decider (§7.16.6): 64 equal-area patches, each patch's mean
//!   colour over its inked pixels, renormalised to a common luminance, median
//!   pairwise distance in sRGB code values, bar 6 on three of four subjects.
//! * **B**, the wiring assertion: the hue channel's between-patch variance
//!   share must beat a spatially permuted render by 25 points.
//! * **C**, new this round, because A passed a camouflage disc 4 of 4 and
//!   cannot see posterisation: the share of the disc lying in **flat
//!   plateaus**, a plateau being a pixel whose 3 × 3 luminance neighbourhood
//!   spans less than the two sRGB codes this document already uses as the
//!   boundary of what a reader can see.
//!
//! # Round 4: what a photograph is, measured against photographs
//!
//! Round 3's sheets read as astrophotography on two subjects and as marbled
//! ink on two. The brief for this round was "make it read more like a Hubble
//! photograph", and the method was to stop arguing from memory: three press
//! images from the ordinary catalogue — the 2015 Pillars of Creation, the
//! Carina panorama, the Lagoon — were measured with the same instruments the
//! prototype turns on itself, and **the measurement contradicted the diagnosis
//! everyone including the author started from.**
//!
//! ## The five things the references say, in numbers
//!
//! | | the references | round 3 |
//! |---|---|---|
//! | Oklab lightness p5 / p50 / p95 | 0.24–0.35 / 0.43–0.53 / 0.54–0.80 | **0.07 / 0.24 / 0.96** |
//! | Oklab chroma, median | 0.043–0.098 | **0.006–0.012** |
//! | condition C, over the lit frame or disc | **0.34–1.83%** | 19.6–40.5% |
//! | share within 1 code of maximum, any channel | ~0 | 0.00–2.76% |
//! | share unlit (under 8 codes of luminance) | ~0 (99–100% lit) | 7–45% |
//!
//! The reference figures are taken at 1,280 px, which is the size the press
//! images are published at; the plate's are taken on the disc at 2048². Condition
//! C is resolution-dependent, so the comparison is repeated in the notes with
//! both downscaled to the same 1,280 px, where the references read 0.34–1.83%
//! and round 4's four sheets read **14.2–33.3%**. That factor of eight to a
//! hundred is the honest measure of the distance still to go, and it is
//! structure rather than tone or colour: on lightness and on the p95 of chroma
//! the sheets now sit *inside* the references' distribution.
//!
//! **A press image is mid-toned, with no black and no white in it, and it is
//! more colourful than round 3 was — at the median, by a factor of four to
//! eight.** Round 3's sheet is the opposite of what everyone calls it: not
//! over-saturated but *under*-saturated over most of its area, because a fifth
//! of the disc was at literally zero chroma from being black, and the colour
//! was confined to the narrow band where there was any light at all. The
//! high-contrast tone chain is the cause of both, and it was the first thing
//! fixed.
//!
//! ## What was wrong, and what each repair was worth
//!
//! 1. **The filmic shoulder was applied per channel** ([`Shoulder`]). `1 −
//!    exp(−x)` is concave, so it compresses a large channel harder than a small
//!    one and drives any bright coloured pixel toward white. Round 3's
//!    `kernel32` highlight decile measures mean sRGB saturation **0.032**
//!    against **0.547** at the median, with 88.8% of it flat to within two
//!    codes — a bleached, structureless slab that a clipping counter cannot
//!    see, because only **0.01%** of that disc is actually within a code of
//!    maximum. On `bat` the same curve pins two channels at maximum and the
//!    lobe comes out as a slab of one saturated cyan instead. The repair is to
//!    curve **luminance** and put the chroma back at the ratio the curve
//!    changed, desaturating only as far as the display gamut forces, in closed
//!    form. It also *strengthens* §7.16.4: the final luminance is now exactly a
//!    monotone function of the composited light whatever the hue, where the
//!    per-channel curve made it hue-dependent.
//! 2. **The tone chain was far too contrasty** ([`BRIGHT_EXPONENT`] 5.60 →
//!    2.40, [`EMISSION_GAIN`] 3.20 → 0.75, swept as pictures against the
//!    reference percentiles in the `dose` mode).
//! 3. **Two thirds of the sheet was blurred emission** ([`CORE_WEIGHT`] 0.35 →
//!    0.70 against [`HAZE_WEIGHT`]), and a blur mixes *hue* across space, which
//!    is the other half of why the colour read as two territories of paint.
//!    Some of it is kept, because the haze is also the only thing on the sheet
//!    that makes gas glow.
//! 4. **The palette's two ends were one chroma** ([`Palette`]): rust at 0.132
//!    and a pale cyan at 0.045, against round 3's teal at 0.11, which is above
//!    the p95 of two of the three references. The argument for unequal chroma
//!    is in [`Palette`]'s own docs and it turns on chroma carrying no
//!    measurement here.
//! 5. **The extinction §7.16.3 unlocked in round 3 was barely spent**
//!    ([`DUST_DEPTH`] 3.6 → 7.5). This is the one lever that makes brightness
//!    and hue *covary* the way they do in every reference frame, where the cold
//!    dense material is a silhouette and not a bright warm band.
//! 6. **The disc was not full-bleed**, which §7.16.7's own *Authored* list has
//!    required since it was written. [`DISC_RADIUS`] 0.43 → **0.75**, swept
//!    (0.43 / 0.50 / 0.575 / 0.675 / 0.7071 / 0.75 / 0.85) rather than argued:
//!    0.75 is the smallest radius at which neither the rim nor §7.16.3's
//!    boundary fold is inside the frame. It costs **43% of the disc and 43% of
//!    the stars**, which is a bandwidth cost and is declared as one.
//! 7. **The stars were a uniform glitter** ([`Stars`]): a 0.72 px core is
//!    narrower than the instrument being imitated, the Moffat wings were too
//!    steep and too short to be visible at viewing size, and the magnitude
//!    ladder was linear enough in the rank to put the median star at 27% of
//!    full scale. And they now carry **colour from a measurement the plate
//!    already has** — the ramp at the entropy of the star's own offset, at an
//!    authored amplitude, which costs nothing in luminance because the ramp is
//!    normalised to unit luminance.
//! 8. **There was no veiling glare** ([`add_glare`]), which every real
//!    telescope image has. It is a photographic effect and not a datum, and it
//!    is declared as such.
//! 9. **The grain was invisible** ([`GRAIN_AMPLITUDE`] 0.0016 → 0.0075), and a
//!    photograph has noise in it. §7.2.1 corollary 1 exempts uniform ground
//!    texture by name; this stays inside the exemption and is reported under
//!    §11.8.1 rule 6, because grain improves condition C without removing
//!    anything.
//!
//! ## The two instruments round 4 added, and the two it weakened
//!
//! [`spearman_at`] measures **§7.16.4's surviving claim** rather than asserting
//! it. Round 3 said every step of its chain was monotone in the measured tone;
//! that is true of the per-pixel steps and **false of the haze**, which is a
//! spatial average, so the claim was never exactly true of any round from 2 on.
//! Measured on the field alone at the **shipped** exponent of 5.00, the rank
//! correlation is **0.96400** with the haze and **0.95263** with the glare added,
//! against 1.00000 with neither — so the glare costs 0.0114 where the haze costs
//! 0.036, **a third**, which is the argument for keeping it. *(At round 4's
//! exponent of 2.40 the same figures were 0.9888 and 0.9874, an eighth; those are
//! round 4's and are what §11.8.1 rule 1's row 22 records as falsified, because
//! the haze's cost scales with the contrast it blurs across.)*
//!
//! [`highlight_colour`] measures the bleach, because the obvious instrument — a
//! count of clipped pixels — reports **no defect at all** on the sheet whose
//! right lobe is a white slab.
//!
//! **Condition C got worse and most of that is the instrument.** The crop
//! magnifies the field 1.74×, so the same structure covers three times the
//! pixels and more of the disc sits inside a two-code neighbourhood; C is
//! already known to be resolution-dependent (6.71% at 512², 27.43% at 2048² on
//! one round-3 sheet). Every round-4 C is therefore quoted twice, at the shipped
//! crop and at round 3's disc radius, and once more with the grain suppressed.

//! # Round 5: the structural gap, and what it is made of
//!
//! Round 4's sheets are tonally inside the reference distribution and
//! structurally nowhere near it — condition C at matched pixel dimensions reads
//! 0.34–1.83% on three press images and 14.2–33.3% on round 4's four sheets.
//! Round 5 went after that difference with four structural moves, **three of
//! which its own measurements rejected**, and re-ran the seeded field that round
//! 3 declined on a measurement round 4 voided. It ships nothing: the deliverable
//! is `gallery/v2/decision/`, four panels a subject, for a decision made by eye.
//!
//! ## The finding, in one sentence
//!
//! **The only source of local contrast this plate has is its global contrast.**
//! A real nebula is turbulent at every scale, so it can be narrow in tone *and*
//! rich in structure; this plate's emission is a smooth measured field carried by
//! a smooth flow, so a narrow tonal band is a flat one. Everything below is a
//! consequence.
//!
//! ## Adopted
//!
//! * **Intermittency** ([`BRIGHT_EXPONENT`] 2.40 → 5.00, [`EMISSION_GAIN`] 0.75 →
//!   1.75). A steeper *monotone* transfer concentrates the bright material and
//!   leaves the rest faint. C falls from 21.40 to 16.18 on `kernel32` and 19.17 to
//!   9.97 on `ls` at 1024²; the cost is a 95th percentile of 217 codes against the
//!   references' 99–188, and the ordering (below).
//! * **The ramp's cool end** 197° → 172°. Our chroma *maximum* is 0.092 against
//!   the references' 0.154–0.171, so the top end never overshot — the middle
//!   undershot, and a saturated pixel against a near-neutral surround reads as
//!   electric. Two colours and one straight stretch still, so §7.16.5 is untouched.
//!
//! ## Rejected, each by its own measurement
//!
//! * **An additive emission floor** ([`EMISSION_FLOOR`], now 0.0). The one
//!   operation that provably cannot cost the ordering anything, and it *flattens*
//!   the sheet: C 16.18 → 26.96 on `kernel32` at a floor of 0.055, because a
//!   pedestal compresses the relative contrast of everything standing on it.
//! * **A steeper absorption transfer** ([`DUST_EXPONENT`], stays 2.4). At the
//!   dusty end the exponent does nothing, so all a steeper one can do is remove
//!   absorption from the middle of the ramp — which is where the structure is.
//! * **A finer transport spectrum** (the `spectra` mode). The premise was that the
//!   fine octaves barely fold; the *shear* goes as `(persistence × lacunarity)^n =
//!   1.86^n`, so the finest octave dominates the folding by six to one. Every finer
//!   spectrum folds for real — 1.02% of the square at persistence 0.90 and 11.62%
//!   at six octaves, **after refining the estimator's step 64×** — and a folded map
//!   throws caustics, which is §7.8's rejected warp and §7.2.1 corollary 1's
//!   forbidden band. **The spectra that look more like gas are the ones that fold.**
//!
//! ## The seeded field, re-measured
//!
//! Round 3 declined it because it moved a median of 10 sRGB codes and changed the
//! gate almost nothing — on a sheet with median Oklab chroma 0.006–0.012 and a
//! fifth of its disc at zero chroma. On round 4's chain the same noise moves a
//! median of **21** codes over **97.1%** of the disc and takes C from 35.28% to
//! 23.38%, where on round 3's chain it made C *worse*. Swept over amplitudes
//! 1.4–7.0, so it is a fact about the noise and not about one setting.
//!
//! **And condition C is exactly the instrument that cannot support that
//! conclusion** (§11.8.1 rule 6): round 4 moved C fifteen points with *grain*
//! alone. By eye the seeded field buys a soft mottle where the smooth interiors
//! were — real, modest, much less than a halving of C sounds, and no change at all
//! to the large-scale swirl topology. The declaration it would need is drafted in
//! `docs/DESIGN.md` as **proposed, not adopted**.
//!
//! ## What it cost the ordering
//!
//! The intermittency is monotone and the integral alone still measures ρ =
//! 1.00000. The composite fell from 0.98878 to **0.96400** with the haze, because
//! **a blur's reordering scales with the contrast it blurs across** — so a blur's
//! cost to an ordering claim is not a constant of the blur. §11.8.1 rule 1's row
//! 22, and the fourth time in that table a replacement claim has needed replacing.

//! # Round 6: the last structural round, and two honest failures
//!
//! Round 6 built the instrument five rounds were flown without, then tried the
//! one structurally different idea left inside the rules, and **ships no pixel
//! change**: the shipped sheet is round 5's, byte for byte. Both of those are
//! results rather than an absence of one.
//!
//! ## The instrument — `gallery/shape.py`
//!
//! Condition C counts pixels whose 3 × 3 luminance neighbourhood spans under two
//! sRGB codes. It moved fifteen points on round 4's grain and halved on round 5's
//! seeded noise, in neither case because a defect was removed. What it cannot see
//! at all is the defect that is there: **the shape of the iso-luminance
//! contours.** The new statistic takes the isophote curvature `|k|` at an explicit
//! ladder of scales `s` and reports the dimensionless `|k|·s`. Its controls are
//! the point of it — an analytic laminar field reads slope **+1.29**, white noise
//! **+0.06**, and the three reference photographs **+0.14 to +0.16**, agreeing
//! with one another to 0.02. The references therefore occupy a band with **two**
//! sides, which is the property condition C never had.
//!
//! **Its medians are resolution-stable and its slope is not**, which is finding 6
//! and is the reason every comparison is pinned at 1280 px: over 2048 → 640 px the
//! `s` ≥ 8 medians hold to **±0.02** and the fitted slope swings **+0.35 → +0.12**,
//! about three times the +0.08…+0.10 gap it is used to measure. Condition C over
//! **renders** at 2048 / 1024 / 512 moves **27.52 / 16.12 / 7.89** — a factor of
//! 3.5 over 4×, 1.7 per doubling — and over **box-average downscales** of the one
//! 2048² sheet, **27.52 / 17.87 / 9.60**, which the `one` mode prints. Two
//! operations, two ladders, and which is meant has to be said: the first draft
//! said "3× over 2×", which was neither.
//!
//! **What it says, compared per scale, which is the whole point of a
//! scale-explicit statistic: no strong subject is inside the band at any scale,
//! and the deficit does not close.** As a share of the band's lower edge:
//!
//! | | s=2 | s=4 | s=8 | s=16 | s=32 |
//! |---|---|---|---|---|---|
//! | `kernel32` | 55% | 77% | **85%** | 78% | 77% |
//! | `bat` | 58% | 86% | **99%** | 95% | 93% |
//! | `ls` | 35% | 54% | 75% | 87% | **101%** |
//! | sparse | 44% | 68% | 98% | **113%** | **115%** |
//!
//! The deficit is **worst in the finest two octaves** (55–58% on the strong
//! subjects), narrowest at `s` = 8, and then **re-opens** — `kernel32` is at 77%
//! of the lower edge at `s` = 4 and 77% again at `s` = 32. Round 5's
//! source-separation measurement locates the fine end of that from the other
//! side: the field is stirred until adjacent pixels sample material 1.78 px
//! apart, so its finest octave arrives as aliasing.
//!
//! **The two subjects that do enter the band are `ls` and sparse, the two that
//! read worst, and that is not a contradiction — measured, not argued.**
//! `shape.py --single-scale` sweeps four families of synthetic scale content
//! against the same band (shares of its lower edge, 1280 px):
//!
//! | family | member | s=2 | s=8 | s=32 | slope |
//! |---|---|---|---|---|---|
//! | arcs, one wavelength | 213 px | 1% | 4% | 35% | **+1.29** |
//! | blobs, one scale | ~20 px | 24% | 71% | 145% | **+0.80** |
//! | power law `k^−β` | β = 1 | 154% | 155% | 132% | +0.08 |
//! | low pass, floor + broad band | floor ~8 px | 52% | 129% | 143% | **+0.51** |
//! | `ls` | — | 35% | 75% | 101% | **+0.51** |
//!
//! **What survives is the load-bearing half:** a field can sit far below the band
//! finely and inside it coarsely, so `ls`'s and sparse's coarse entries say where
//! their content is and not that they read as photographs. **The band must be
//! read with the slope.** What does *not* survive is this comment's first
//! explanation, "which is what a slope of +0.50 means": one characteristic scale
//! is the **+1** regime above — the arcs measure +0.75…+1.29, at 1–2% of the band
//! at `s` = 2 rising to 3–35% at `s` = 32 — and the blobs whose profile resembles
//! `ls` read +0.80…+0.94. What `ls` matches is a **structure floor with broad-band
//! content above it**: the floor ~8 px field's slope is +0.51 exactly and it sits
//! at **1.4–1.7×** `ls`'s level, the ratio near-constant across the ladder
//! (1.49 / 1.61 / 1.72 / 1.66 / 1.42). Whether that floor *is* the transport's
//! 1.78 px separation is **not established** and is not claimed. §11.8.1 rule 1's
//! rows 26, 28 — the second for the "at every scale" this comment carried, and
//! the "1.4×" here was a spread quoted as its own minimum, which is the review's
//! finding 35 and the defect the pass that wrote it had just corrected in
//! DESIGN's encode figure.
//!
//! An earlier version of this comment said "at `s` ≥ 8 this plate's contours are
//! as convoluted as a press image's" and "the gap is confined to the finest two
//! octaves". Both are false against the table above, and the error was a range
//! compared to a range — `kernel32`'s 0.200–0.216 across scales 8–32 against the
//! references' 0.235–0.338 across the same scales, read as "inside" when the two
//! intervals are disjoint and ours is wholly below. §11.8.1 rule 1's row 25.
//!
//! It is blind to posterisation (round 1's camouflage disc scores *better* than
//! round 5), so it and condition C are a pair and neither is usable alone.
//!
//! ## Perspective — built, argued into the rules, and rejected by the picture
//!
//! Rounds 2–5 marched eight **parallel** slabs, so a pixel sampled the same point
//! of the disc at every depth and the sheet was one medium at one scale.
//! [`CONVERGENCE`] makes the bundle a pinhole one; §7.16.3's amendment argues it
//! is inside the "one field at several depths" limit, and the marks do not move
//! because a mark's reference plane is its own plane. At zero convergence the
//! render is round 5's **bit-identical**, asserted by the `converge` mode.
//!
//! **It is a zoom blur, and the reason is round 3's spacing finding in the radial
//! direction.** The stack's layers are 0.983 correlated (0.955–0.983 over the four
//! subjects) — that is what makes eight
//! of them read as one medium — and perspective displaces near-identical layers
//! radially by `r·c/(L−1)`, which is **26 px at the corner of a 1024² frame** at a
//! convergence of 0.25 over eight slabs. Eight near-copies summed along a radial
//! line is a comb; 32 slabs turn the comb into a continuous radial smear and
//! destroy the tangential structure instead. Keeping the offset under a filament
//! needs of the order of eighty slabs, at ten times the per-pixel cost of a plate
//! already an order of magnitude over budget.
//!
//! **Both image statistics preferred the blur** — at 1024² condition C went from
//! 16.12% to 11.28%, and at 2048² the new statistic's summary slope went from
//! +0.24 to +0.02, *toward* the references, while its `s` = 2 median rose **+48%**
//! and its `s` = 32 median fell below the reference band. The new statistic's
//! **ladder** was right (fine curvature up, coarse curvature down, which is what
//! a radial smear is); the number summarising the ladder was not. That is §11.8.1
//! rule 1's row 23 and rule 6's third catch on this plate.
//!
//! ## Supersampling — built, measured, and not worth its cost
//!
//! [`SUPERSAMPLE`] resolves the field four times per pixel per slab. It moves the
//! sheet by a **median of 0 sRGB codes** at 1024² and at 2048². The aliasing is
//! *between* pixels, not inside them, and the transport grid is bilinear over
//! two-pixel cells, so there is no sub-pixel structure in the position map to
//! sample. **Sampling more finely cannot recover structure the sampling never
//! had.**
//!
//! ## The verdict the round exists to produce
//!
//! Four mechanisms were measured against the fine-scale deficit, which is a
//! shortfall of **1.7× to 3.5×** at `s` = 2 depending on subject — and, corrected
//! per scale, a shortfall present at *every* scale on both strong subjects. Three
//! of them move it by at most **+21%**; the fourth moves it **+48%** and does so
//! by destroying the
//! coarse octaves. At `s` = 2, from the shipped sheet:
//!
//! | mechanism | change at s = 2 | what else it does |
//! |---|---|---|
//! | 4× supersampling | **0%** | nothing — a median of 0 sRGB codes |
//! | the haze rebalanced to 0.86/0.34 | **+4.7%** | flat@top 78.6% → 73.1% |
//! | the seeded field, shipped amplitude | **+1.2% to +19.8%** by subject | slope moves on three of four |
//! | the seeded field, best amplitude (1.4) | +17.0% (`kernel32`), +20.9% (`ls`) | no overshoot at any scale |
//! | perspective, `c` = 0.55 minified | **+48%** | s = 32 falls 0.216 → 0.181, **below** the band |
//!
//! **The claim this table replaces said "none moves it by more than 5%", which
//! was `kernel32`'s +4.7% read as a summary of the range and perspective's +48%
//! left out of the group it belongs to.** The conclusion is unchanged and the
//! arithmetic it was stated in was wrong; the review's blocker 3 is that
//! distinction, and it is the right one to insist on, because a rejection that
//! quotes the friendliest member of a range is invisible when it is wrong.
//!
//! The plate's coarse structure and its fine structure are bought with the same
//! knob: the flow must stir far enough to make filaments at all, and that same
//! stirring pushes the finest octave below the pixel. It is the same shape of
//! finding as round 5's "the references are narrow in tone *and* rich in
//! structure and this plate cannot be both", one level down, and it is the
//! plate's honest identity rather than a tuning problem.

// ===========================================================================
// A note on the sweep modes — and on which of them is checked
// ===========================================================================
//
// **The criterion, because five review passes produced four instances of one
// defect**: a mode whose figures `docs/DESIGN.md` quotes, or which a doc comment in
// this file states as current, is asserted — by a recorded digest per render, or by
// the document's own cells recorded here and compared at the precision the document
// prints them at, or both. Everything else prints numbers a reader is free to
// re-measure and nothing claims otherwise. Where a mode is guarded it says so at
// runtime; where it is not, it prints `**unguarded**` rather than passing silently,
// so this list cannot be the only place a future reader learns the difference.
//
// Blocker 32 is why the criterion is spelled out: §7.16.6's join-gate calibration
// sat 41–50% stale for two rounds because `driver` was the one number-printing mode
// nobody had put on the list, and the line below said "on round 4's ramp" while the
// code swept the shipped one.
//
//   mode           produces                                    quoted   checked by
//   ---------------------------------------------------------------------------
// `flow`           the advection and `det J` measurements       D        nothing —
//                  §7.8's straight-run instrument                        and it is
//                                                                        the only
//                                                                        D-quoted
//                                                                        mode no
//                                                                        one has
//                                                                        re-run
// `stack`          layer spacing against separation and         D        nothing;
//                  correlation                                           re-run in
//                                                                        the R4
//                                                                        review and
//                                                                        corrected
//                                                                        (row 29)
// `r4`             round 4's ladder, one change at a time       S        18 digests
//                  (`round4_ladder` states the walk as current)
// `dose`           the tone chain against the reference         N        nothing
//                  percentiles
// `mix`            the sharp/haze/chroma balance                N        nothing
// `dust`           the extinction depth                         N        nothing
// `psf`            the star profile                             N        nothing
// `grain`          the grain, with rule 6's control on it       N        nothing
// `crop`           the full-bleed sweep and what each crop      D        nothing;
//                  costs in data                                         its 56.6%
//                                                                        is a closed
//                                                                        form
// `tone`           the ordering, stage by stage                 D        `TONE_LADDER`
// `driver`         §7.16.6's calibration table on **the         D        21 digests +
//   (alias `sweep`) shipped ramp**, whatever that currently is            `CALIBRATION`
// `one`            one sheet at the requested canvas, with      D        `accepted_digest`
//                  the stretch, the palette, the stack and               — the sheet's
//                  condition C's downscale ladder                        own digest
// `gate` (default) A, B and C on the plate and both             D        6 digests
//                  controls, both lanes
//
// Round 5's:
// `intermit`       the emission transfer's steepness and floor  S        nothing —
//                                                                        deferred,
//                                                                        see below
// `dustexp`        the absorption transfer's shape              S        nothing —
//                                                                        deferred,
//                                                                        see below
// `spectra`        the transport's spectrum, folding measured   D        nothing;
//                  before rendering                                     1.780 px
//                                                                       re-run and
//                                                                       exact
// `hue`            the ramp's cool end against the mid-ramp     S        5 digests
//                  chroma
// `wisp`           the seeded field's amplitude                 D        nothing;
//                                                                       +17.0%
//                                                                       confirmed
//                                                                       independently
// `decide`         the four configurations, every instrument    D        16 digests
//                  on each
//
// Round 6's:
// `converge`       the ray bundle's convergence and reference   D        sheet digest
//                  plane                                                + two
//                                                                        bit-compares
// `combs`          the comb's amplitude against convergence     N        nothing
//                  and slab count
// `resolve`        field samples per pixel, against round 5     D        nothing;
//                  bit for bit                                          27.52 /
//                                                                       27.74 /
//                                                                       27.94
//                                                                       confirmed
// `score`/`scoreb` re-scores existing PNGs — no render          N        n/a
// `digest`         prints digests for re-recording              —        n/a
// `look`           one line about one look                      —        n/a
//
// D = a figure of its output appears in `docs/DESIGN.md`; N = in the PR notes;
// S = in a doc comment in this file. **The column shows the strongest marking that
// applies, in the order D > S > N, so a D-marked mode may also be quoted in a doc
// comment or in the notes and the column will not say so** — the marking exists to
// place a mode against the criterion above, which turns on D or S, and not to
// inventory every place a figure is repeated. Twenty-seven entry points; sixty-six
// digests in [`PRESERVED_PANELS`], twenty-one calibration rows in [`CALIBRATION`]
// and five in [`TONE_LADDER`].
//
// **Three modes meet the criterion and are knowingly deferred, which is stated here
// because the column above would otherwise be read as saying the criterion does not
// reach them.** `intermit` and `dustexp` each have a doc comment that states their
// figures as current — [`BRIGHT_EXPONENT`]'s table and [`DUST_EXPONENT`]'s
// condition-C chain — and neither is guarded; `flow` is quoted in `docs/DESIGN.md`
// and nobody has re-run it. Those three and no others: every other mode marked `N`
// was checked for the same condition and has no figures in a comment, or defers them
// explicitly to the notes and the mode, as [`GRAIN_AMPLITUDE`]'s does. Deferring is
// acceptable in a prototype and would not be in a plate — blocker 32 and rule 1's
// row 29 are both what happens when a mode's figures go un-re-run, and the
// difference between those and these is only that these are written down.
//
// The level-set statistic is `gallery/shape.py`, which reads finished PNGs.

use exeviz_core::features::{
    BinaryFormat, ByteClass, CallTarget, ClassRun, EntropyCurve, Features, Function, Thunk,
};
use exeviz_render::field::hilbert;
use exeviz_render::field::light::{srgb_to_linear, Rgb, SrgbEncoder};
use exeviz_render::field::noise::{fold_unit, Curl, Noise};
use exeviz_render::flatness;
use exeviz_render::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
    REFERENCE_SIZE,
};
use exeviz_render::seed::{LayerNoise, PlateSeeds};
use exeviz_render::AddressMap;
use palette::convert::FromColorUnclamped;
use tiny_skia::Pixmap;

// ===========================================================================
// Stages 1–4: the projection, copied from `plates/orrery/project.rs`
// ===========================================================================

/// Hilbert order of the fold (§7.8 stage 2): a 4096² lattice.
const FOLD_ORDER: u32 = 12;

/// Lattice side, `2^FOLD_ORDER`.
const FOLD_SIDE: u64 = 1 << FOLD_ORDER;

/// Weight of one byte of code on the offset axis (§7.8 stage 1).
const WEIGHT_CODE: f64 = 1.0;

/// Weight of one byte of table, string or padding (§7.8 stage 1).
const WEIGHT_OTHER: f64 = 0.34;

/// §7.8 stage 3's ladder, declared here rather than imported: the astrograph
/// draws the same *construction* on its own field (§7.16.1).
const WARP: Curl = Curl {
    displacement: 0.06,
    frequency: 2.30,
    lacunarity: 3.0,
    persistence: 0.62,
    octaves: 4,
    steps: 8,
};

/// Layers in the depth stack.
///
/// Eight, chosen by the `stack` mode's measurement rather than by taste: the
/// consecutive-layer correlation table is in the notes, and eight at
/// [`LAYER_STEP`] spans the stir times round 2 rendered one at a time.
const LAYERS: usize = 8;

/// Stir-time spacing between layers, in flow units.
///
/// **Small, and that is the measurement of this round.** The `stack` mode
/// reports what a step buys: at 0.75 units consecutive layers are **46.4 px**
/// apart at 2048² on `kernel32` (23.2 px at 1024²), which is far wider than a
/// filament, so eight of them are eight independent pictures averaged — the sum
/// keeps the coarse structure, loses the fine, and because the hue channel
/// averages too it comes out pastel. At the shipped 0.1 they are **6.2 px** apart
/// at 2048² (3.1 px at 1024²) and **0.983** correlated in brightness — 0.955 to
/// 0.983 over the four subjects: neighbouring depths resemble each other, distant
/// ones less so, which is what a ray through a real medium meets.
///
/// **These three figures were 21.6 px, 2.9 px and 0.985 until the fourth review
/// pass re-ran the mode**, and both separations were labelled "at 2048²" while
/// being 2.15× smaller than the mode's 2048² output and 7% off its 1024² output —
/// round 3's numbers, at round 3's stir times, at a canvas the comment misnamed.
/// Found by taking the review's blocker-32 question to the whole mode list rather
/// than to the one mode it named. The claim they support is unaffected: the layers
/// are near-identical at the shipped step either way, which is what makes a
/// perspective bundle over them a zoom blur. §11.8.1 rule 1's row 29.
const LAYER_STEP: f64 = 0.10;

/// Stir time of the **front** layer, in flow units.
///
/// Reached in coarse hops before the fine layer steps begin, so the stack sits
/// in well-stirred material without paying for the whole depth at the layer
/// step. Every layer is filamentary; none of them is the Hilbert-blocked field
/// at zero.
const FRONT_DEPTH: f64 = 4.5;

/// Coarse hop used to reach [`FRONT_DEPTH`], in flow units.
const APPROACH_STEP: f64 = 0.75;

/// Resolution reduction for the transport maps.
///
/// The flow's position map is a diffeomorphism and smooth at the pixel, so
/// interpolating *it* costs nothing visible, where interpolating the field it
/// carries would cost everything. This is what makes eight layers affordable:
/// the marching cost falls by four and the picture does not (measured — the
/// same sheet at full-resolution transports differs by a median of 0 codes and
/// a p99 of 1 code, in the notes).
const TRANSPORT_STEP: u32 = 2;

/// Octaves, frequency and amplitude of the seeded fallback's fractal
/// modulation, and the per-layer phase shift that makes the stack a volume.
const WISP_OCTAVES: u32 = 6;
const WISP_FREQUENCY: f64 = 5.0;
const WISP_AMPLITUDE: f64 = 2.8;
const WISP_EXPONENT: f64 = 2.0;
const WISP_LAYER_SHIFT: f64 = 3.1;

/// Units of time the **marks** are advected: the plate's warp, unchanged.
///
/// The stars are where the addresses are; the gas has moved. That is the one
/// place this plate departs from §7.8's "every mark passes through all four
/// stages" and it is declared rather than hidden — see the notes, and the
/// honesty row it owes.
const MARK_ADVECTION: u32 = 1;

/// Is this byte class "code" for the purpose of stage 1's weighting?
fn is_code_class(class: ByteClass) -> bool {
    matches!(
        class,
        ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub
    )
}

/// §7.8 stage 1: the monotone piecewise-linear offset → sky map.
#[derive(Debug, Clone)]
struct Axis {
    edges: Vec<u64>,
    axis: Vec<f64>,
    code: Vec<bool>,
    file_size: u64,
}

impl Axis {
    fn build(runs: &[ClassRun], file_size: u64) -> Self {
        let file_size = file_size.max(1);
        let mut edges = Vec::with_capacity(runs.len() + 2);
        let mut code = Vec::with_capacity(runs.len() + 1);
        let mut offset = 0_u64;
        for run in runs {
            if offset >= file_size {
                break;
            }
            let len = u64::from(run.len).min(file_size - offset);
            if len == 0 {
                continue;
            }
            edges.push(offset);
            code.push(is_code_class(run.class));
            offset += len;
        }
        if offset < file_size {
            edges.push(offset);
            code.push(false);
        }
        edges.push(file_size);

        let mut cumulative = Vec::with_capacity(edges.len());
        let mut total = 0.0_f64;
        cumulative.push(0.0);
        for (index, is_code) in code.iter().enumerate() {
            let span = (edges[index + 1] - edges[index]) as f64;
            total += if *is_code { WEIGHT_CODE } else { WEIGHT_OTHER } * span;
            cumulative.push(total);
        }
        let scale = if total > 0.0 { 1.0 / total } else { 0.0 };
        let axis: Vec<f64> = cumulative.iter().map(|value| value * scale).collect();

        Axis {
            edges,
            axis,
            code,
            file_size,
        }
    }

    fn file_size(&self) -> u64 {
        self.file_size
    }

    /// Stage 1 forward: file offset → axis position in `[0, 1]`.
    fn at(&self, offset: u64) -> f64 {
        let offset = offset.min(self.file_size);
        let index = self
            .edges
            .partition_point(|edge| *edge <= offset)
            .clamp(1, self.edges.len() - 1)
            - 1;
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        if hi <= lo {
            return a;
        }
        let fraction = (offset - lo) as f64 / (hi - lo) as f64;
        (a + (b - a) * fraction).clamp(0.0, 1.0)
    }

    /// Stage 1 inverse: axis position → the file offset under it.
    fn offset_of(&self, t: f64) -> u64 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let index = self
            .axis
            .partition_point(|value| *value <= t)
            .clamp(1, self.axis.len() - 1)
            - 1;
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        if b <= a {
            return lo;
        }
        let fraction = ((t - a) / (b - a)).clamp(0.0, 1.0);
        let span = (hi - lo) as f64;
        let step = (fraction * span) as u64;
        (lo + step).min(self.file_size.saturating_sub(1))
    }

    /// How much of the sky the three code classes earned.
    fn code_share(&self) -> f64 {
        self.code
            .iter()
            .enumerate()
            .filter(|(_, is_code)| **is_code)
            .map(|(index, _)| self.axis[index + 1] - self.axis[index])
            .sum()
    }
}

/// Stage 4: Shirley–Chiu concentric square → disc.
fn to_disc(u: f64, v: f64) -> (f64, f64) {
    let a = 2.0 * u.clamp(0.0, 1.0) - 1.0;
    let b = 2.0 * v.clamp(0.0, 1.0) - 1.0;
    if a == 0.0 && b == 0.0 {
        return (0.0, 0.0);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let (radius, phi) = if a * a > b * b {
        (a, quarter * (b / a))
    } else {
        (b, 2.0 * quarter - quarter * (a / b))
    };
    (radius * libm::cos(phi), radius * libm::sin(phi))
}

/// Stage 4 inverted: a point of the unit disc → its square coordinates.
///
/// Derived from [`to_disc`]'s own four cases rather than lifted from a paper:
/// the published inverse assumes the opposite sign convention in the third
/// quadrant, which is the kind of detail that shows up as a reflected quarter
/// of the sky.
fn from_disc(x: f64, y: f64) -> (f64, f64) {
    let radius = (x * x + y * y).sqrt();
    if radius <= 0.0 {
        return (0.5, 0.5);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let theta = libm::atan2(y, x);
    let (a, b) = if theta.abs() <= quarter {
        (radius, radius * theta / quarter)
    } else if theta > quarter && theta <= 3.0 * quarter {
        (
            radius * (core::f64::consts::FRAC_PI_2 - theta) / quarter,
            radius,
        )
    } else if theta < -quarter && theta >= -3.0 * quarter {
        (
            radius * (theta + core::f64::consts::FRAC_PI_2) / quarter,
            -radius,
        )
    } else {
        let phi = if theta > 0.0 {
            theta - core::f64::consts::PI
        } else {
            theta + core::f64::consts::PI
        };
        (-radius, -radius * phi / quarter)
    };
    (0.5 * (a + 1.0), 0.5 * (b + 1.0))
}

/// Stages 2–4, forward and backward, at a declared number of flow units.
#[derive(Debug, Clone, Copy)]
struct Projection {
    noise: Noise,
    warp: Curl,
}

impl Projection {
    /// Stage 2: axis position → unit square, before the warp.
    fn fold(t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cells = FOLD_SIDE * FOLD_SIDE;
        let scaled = t * (cells as f64);
        let index = (scaled as u64).min(cells - 1);
        let (x, y) = hilbert::d2xy(FOLD_ORDER, index);
        let side = FOLD_SIDE as f64;
        (
            (f64::from(x) + jitter.0.clamp(0.0, 1.0)) / side,
            (f64::from(y) + jitter.1.clamp(0.0, 1.0)) / side,
        )
    }

    /// The flow, run forward for `units` units of time.
    ///
    /// `Curl::advect` integrates one unit in eight midpoint steps, so `units`
    /// calls is `units` of time at the ladder's own step size — the residual
    /// per unit is the one §7.8 measured and it is not being stretched by
    /// taking longer steps.
    fn flow(&self, units: u32, x: f64, y: f64) -> (f64, f64) {
        let (mut px, mut py) = (x, y);
        for _ in 0..units {
            let (nx, ny) = self.warp.advect(self.noise, px, py);
            px = nx;
            py = ny;
        }
        (px, py)
    }

    /// The same ladder run backwards for `units` units — the inverse map.
    fn flow_back(&self, units: u32, x: f64, y: f64) -> (f64, f64) {
        let reversed = self.warp.reversed();
        let (mut px, mut py) = (x, y);
        for _ in 0..units {
            let (nx, ny) = reversed.advect(self.noise, px, py);
            px = nx;
            py = ny;
        }
        (px, py)
    }

    /// All four stages: axis position → a point on the unit disc.
    fn place(&self, units: u32, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = Projection::fold(t, jitter);
        let (wx, wy) = self.flow(units, u, v);
        to_disc(fold_unit(wx), fold_unit(wy))
    }
}

// ===========================================================================
// The tone field, copied from `plates/orrery/tone.rs`
// ===========================================================================

/// Bins the field is sampled into along the axis (`4^9`).
const TONE_BINS: usize = 1 << 18;

/// Peak tone of the nebulosity over data bytes (§7.8).
const NEBULA_PEAK: f64 = 0.66;

/// Floor of the nebulosity.
const NEBULA_FLOOR: f64 = 0.055;

/// Exponent on normalised entropy in the nebulosity term.
const NEBULA_EXPONENT: f64 = 1.35;

/// Tone of the veil over unclaimed executable bytes.
const VEIL_TONE: f64 = 0.115;

/// Tone of the cloud over claimed code at the loosest instruction packing.
const CLOUD_LOW: f64 = 0.062;

/// Tone of the cloud over claimed code at the tightest packing.
const CLOUD_HIGH: f64 = 0.275;

/// Mean decoded instruction length that reads as loose packing, in bytes.
const PACKING_LOOSE_LEN: f64 = 6.0;

/// Mean decoded instruction length that reads as tight packing, in bytes.
const PACKING_TIGHT_LEN: f64 = 2.4;

/// Tone of an import-stub run.
const STUB_TONE: f64 = 0.03;

/// Tone of padding — zero runs and pad runs.
const PAD_TONE: f64 = 0.012;

/// One span of claimed code with a known instruction packing.
#[derive(Debug, Clone, Copy)]
struct PackingSpan {
    start: u64,
    end: u64,
    packing: f32,
}

/// The tone one byte class earns (§7.8's three signals).
fn tone_for(class: ByteClass, entropy: f64, packing: f64) -> f64 {
    match class {
        ByteClass::CodeUnclaimed => VEIL_TONE,
        ByteClass::Code => CLOUD_LOW + (CLOUD_HIGH - CLOUD_LOW) * packing.clamp(0.0, 1.0),
        ByteClass::ImportStub => STUB_TONE,
        ByteClass::ZeroRun | ByteClass::PadRun => PAD_TONE,
        _ => {
            let lift = libm::pow(entropy.clamp(0.0, 1.0), NEBULA_EXPONENT);
            NEBULA_FLOOR + (NEBULA_PEAK - NEBULA_FLOOR) * lift
        }
    }
}

/// Instruction packing in `[0, 1]` from a span's mean decoded length.
fn packing_from_mean_len(mean_len: f64) -> f64 {
    if !mean_len.is_finite() || mean_len <= 0.0 {
        return 0.5;
    }
    ((PACKING_LOOSE_LEN - mean_len) / (PACKING_LOOSE_LEN - PACKING_TIGHT_LEN)).clamp(0.0, 1.0)
}

/// The entropy curve's own p5/p95, which the *nebulosity* is stretched
/// against — the orrery's, unchanged. The hue channel has its own, different
/// stretch (§7.16.2), which is [`CodeStretch`].
fn entropy_range(entropy: &EntropyCurve) -> (f64, f64) {
    if entropy.values_q.is_empty() {
        return (0.0, 4_096.0);
    }
    let mut sorted: Vec<u16> = entropy.values_q.clone();
    sorted.sort_unstable();
    let pick = |percentile: f64| -> f64 {
        let position = percentile * (sorted.len() - 1) as f64;
        let index = (position.round() as usize).min(sorted.len() - 1);
        f64::from(sorted[index])
    };
    let lo = pick(0.05);
    let hi = pick(0.95);
    if hi - lo < 64.0 {
        (0.0, 4_096.0)
    } else {
        (lo, hi)
    }
}

/// Raw window entropy at a file offset, interpolated between window centres.
fn entropy_at(entropy: &EntropyCurve, file_size: u64, offset: u64) -> f64 {
    let values = &entropy.values_q;
    if values.is_empty() {
        return 2_048.0;
    }
    let width = f64::from(entropy.window.max(1));
    let position = (offset.min(file_size.saturating_sub(1)) as f64) / width - 0.5;
    let base = position.floor();
    let fraction = position - base;
    let index = base as i64;
    let last = values.len() as i64 - 1;
    let a = f64::from(values[index.clamp(0, last) as usize]);
    let b = f64::from(values[(index + 1).clamp(0, last) as usize]);
    a + (b - a) * fraction
}

/// The two channels, sampled along the axis, plus the tone's photographic
/// stretch.
#[derive(Debug, Clone)]
struct Field {
    /// The orrery's tone, unchanged, per bin.
    tone: Vec<f32>,
    /// That tone through [`stretch_tone`] — monotone, so the ordering the
    /// orrery draws is preserved exactly, and the contrast is spent where the
    /// data lives.
    bright: Vec<f32>,
    /// Raw window entropy per bin, in quanta.
    entropy: Vec<f32>,
    claimed_code: Vec<bool>,
    mean_tone: f64,
}

/// Percentile of the tone distribution that sets the `asinh` knee
/// (`archive/proto-nebula`).
const SOFT_PCT: f64 = 0.55;

/// Percentile that maps to full scale.
const FULL_PCT: f64 = 0.999;

/// Weight of the log-histogram equalisation in the blend.
const EQ_MIX: f64 = 0.45;

/// Bins in the log-histogram equalisation.
const EQ_BINS: usize = 2048;

/// Exponent applied after the stretch.
///
/// The stretch spends contrast where the tone actually lives, which is what
/// makes the code region's packing texture visible; this puts the darkness
/// back underneath it, so the sheet runs from a blazing core to a faint wisp
/// rather than sitting in the middle. Monotone, like everything else in the
/// chain.
///
/// **Round 3 held this at 5.60 and that is the single number the round-4
/// measurement indicts.** At 5.60 the sheet's Oklab lightness runs p5 0.067 /
/// p50 0.237 / p95 0.956 — a fifth of the disc at literally zero chroma
/// because it is black, and a bright tail against the top of the scale — where
/// three Hubble press images measured the same way run p5 0.24–0.35 / p50
/// 0.43–0.53 / p95 0.54–0.80. **A press image is mid-toned with no black and
/// no white in it**; round 3 is a high-contrast sheet with the colour confined
/// to the narrow band where there is any light at all, which is most of why
/// the colour reads as two territories of paint. The `dose` mode sweeps the
/// exponent against the gain, because they are one decision: the exponent says
/// where the field's own distribution sits and the gain says how far into the
/// shoulder it is driven.
///
/// **Round 4 chose 2.40 to match the references' lightness percentiles and round
/// 5 raises it to 5.00, which is a correction to round 4 rather than a
/// refinement of it.** Matching the percentiles was the wrong target *on its
/// own*: the references are simultaneously **narrow in tone and rich in fine
/// structure**, and this plate cannot be both, because its only source of local
/// contrast is its global contrast — the field is smooth, so a narrow tonal band
/// is a flat one. Measured, on the `intermit` sweep with the gain compensating to
/// hold the median:
///
/// | exponent | 2.40 | 3.60 | **5.00** | 6.50 | 8.00 |
/// |---|---|---|---|---|---|
/// | condition C, `kernel32` | 21.40 | 18.28 | **16.18** | 14.56 | 13.85 |
/// | condition C, `ls` | 19.17 | 13.91 | **9.97** | 7.27 | 5.57 |
/// | median luminance, `ls` | 96 | 86 | **72** | 58 | 48 |
///
/// C improves monotonically and the median falls monotonically, so the choice is
/// where to stop: 5.00 is the last point at which both subjects' medians are
/// still inside the references' 70–103, and it buys **a quarter of `kernel32`'s
/// flatness and half of `ls`'s**. What it costs is the 95th percentile, 218
/// against the references' 99–188 — a brighter top end than a press image has.
/// That trade is argued in the notes rather than hidden: it is the round's
/// central finding that this plate can have the references' tonal *distribution*
/// or their *structure* and not both.
const BRIGHT_EXPONENT: f64 = 5.00;

/// Round 3's exponent, kept as the control the sweep is read against.
const ROUND3_EXPONENT: f64 = 5.60;

/// Round 4's, kept for the same reason: round 5 sweeps *past* it, and a sweep
/// whose starting point cannot be re-rendered is a sweep with a remembered
/// origin (§11.8.1 rule 1).
const ROUND4_EXPONENT: f64 = 2.40;

/// Where the emission floor sits after the stretch, as a fraction of full
/// scale.
///
/// **Round 5's intermittency pair, and this is the half that keeps the faint sky
/// faint rather than absent.** A steeper exponent concentrates the bright
/// material into knots, which is what the references look like — but a power law
/// takes the *low* end to zero as well, and the references' faint sky is not
/// zero: the 2015 Pillars' 5th percentile of lightness is Oklab **0.286**, a
/// slate-blue you can see stars against, not black. So the transfer is
/// `floor + (1 − floor) · x^k` and not `x^k`.
///
/// **Adding a constant is the one operation that cannot cost §7.16.4 anything**:
/// it is strictly increasing with slope 1, so the field→luminance ordering is
/// preserved exactly and the Spearman correlation does not move at all. It is
/// also arguably more faithful than crushing to zero, because the tone field
/// itself has a floor — `NEBULA_FLOOR` 0.055 and `PAD_TONE` 0.012 — and a
/// transfer that renders 0.012 as pure black is claiming an absence the data
/// does not report. It carries no spatial claim: one number everywhere.
///
/// **It is nevertheless zero, because its own measurement rejected it.** A
/// pedestal under the field compresses the *relative* contrast of everything
/// standing on it, so the local span in sRGB codes shrinks and more of the disc
/// falls inside condition C's two-code neighbourhood: at exponent 5.00 a floor of
/// 0.055 takes C from **16.18% to 26.96%** on `kernel32` and from **9.97% to
/// 27.42%** on `ls`, and 0.10 takes them to 35.33%. The picture goes with the
/// number — hazier, and less like a photograph, not more. The two floors stay in
/// the `intermit` sweep as the control for a change this round proposed and its
/// own instrument declined.
const EMISSION_FLOOR: f64 = 0.0;

/// The tone chain's swept parameters, so the sweep is one process.
#[derive(Debug, Clone, Copy)]
struct Chain {
    /// [`BRIGHT_EXPONENT`], or round 3's, or a sweep point between them.
    exponent: f64,
    /// [`EMISSION_FLOOR`].
    floor: f64,
}

impl Chain {
    const SHIPPED: Chain = Chain {
        exponent: BRIGHT_EXPONENT,
        floor: EMISSION_FLOOR,
    };

    /// Round 4's chain, which had no floor — the control for round 5's pair.
    const ROUND4: Chain = Chain {
        exponent: ROUND4_EXPONENT,
        floor: 0.0,
    };
}

/// Every step of the tone chain is monotone in the measured tone.
///
/// **And that does not make the composite monotone, which is the inference this
/// comment carried for two rounds and §11.8.1 rule 1's row 20 exists to record as
/// false.** The haze is a spatial average, not a step of this chain, so a brighter
/// place on the orrery is a brighter place here only to a rank correlation of
/// **0.9285** with every term of the chain on — 0.9640 over the emission field
/// alone, and 0.92578 once the sheet is encoded to eight bits, which the `tone`
/// mode prints as two columns. §7.16.4's row says the ordering and not the
/// equality, and it now says it with a figure and a stage rather than with the
/// word "monotone".
fn stretch_tone(tone: &[f32], chain: Chain) -> Vec<f32> {
    let (exponent, floor) = (chain.exponent, chain.floor.clamp(0.0, 0.5));
    let mut sorted: Vec<f32> = tone.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    if sorted.is_empty() {
        return Vec::new();
    }
    let pick = |percentile: f64| -> f64 {
        let position = percentile * (sorted.len() - 1) as f64;
        let index = (position.round() as usize).min(sorted.len() - 1);
        f64::from(sorted[index])
    };
    let soft = pick(SOFT_PCT).max(1e-4);
    let full = pick(FULL_PCT).max(2.0 * soft);
    let denominator = libm::asinh(full / soft).max(1e-9);

    let log_max = libm::log1p(f64::from(*sorted.last().unwrap_or(&1.0))).max(1e-9);
    let mut histogram = vec![0_u64; EQ_BINS];
    for value in &sorted {
        let bin = ((libm::log1p(f64::from(*value)) / log_max) * (EQ_BINS as f64 - 1.0)).floor();
        let bin = (bin.max(0.0) as usize).min(EQ_BINS - 1);
        histogram[bin] += 1;
    }
    let total = sorted.len() as f64;
    let mut cdf = vec![0.0_f64; EQ_BINS + 1];
    let mut running = 0_u64;
    for (bin, count) in histogram.iter().enumerate() {
        running += count;
        cdf[bin + 1] = running as f64 / total;
    }

    tone.iter()
        .map(|value| {
            let value = f64::from(*value);
            let stretched = (libm::asinh(value / soft) / denominator).clamp(0.0, 1.0);
            let position = (libm::log1p(value) / log_max).clamp(0.0, 1.0) * (EQ_BINS as f64 - 1.0);
            let bin = position.floor();
            let fraction = position - bin;
            let bin = (bin as usize).min(EQ_BINS - 1);
            let equalised = cdf[bin] + fraction * (cdf[bin + 1] - cdf[bin]);
            let mixed = (1.0 - EQ_MIX) * stretched + EQ_MIX * equalised;
            (floor + (1.0 - floor) * libm::pow(mixed.clamp(0.0, 1.0), exponent)) as f32
        })
        .collect()
}

impl Field {
    fn build(
        axis: &Axis,
        runs: &[ClassRun],
        entropy: &EntropyCurve,
        packing: &[PackingSpan],
        dither: LayerNoise,
        chain: Chain,
    ) -> Self {
        let file_size = axis.file_size();
        let (entropy_lo, entropy_hi) = entropy_range(entropy);
        let mut tone = vec![0.0_f32; TONE_BINS];
        let mut raw = vec![0.0_f32; TONE_BINS];
        let mut claimed_code = vec![false; TONE_BINS];

        let mut run_cursor = 0_usize;
        let mut run_end = runs.first().map_or(file_size, |run| u64::from(run.len));
        let mut packing_cursor = 0_usize;

        for index in 0..TONE_BINS {
            let t = (index as f64 + 0.5) / (TONE_BINS as f64);
            let offset = axis.offset_of(t);

            while run_cursor + 1 < runs.len() && offset >= run_end {
                run_cursor += 1;
                run_end = run_end.saturating_add(u64::from(runs[run_cursor].len));
            }
            let class = runs
                .get(run_cursor)
                .map_or(ByteClass::Data, |run| run.class);

            while packing_cursor < packing.len() && packing[packing_cursor].end <= offset {
                packing_cursor += 1;
            }
            let packed = packing
                .get(packing_cursor)
                .filter(|span| offset >= span.start && offset < span.end)
                .map_or(0.5_f32, |span| span.packing);

            // The curve is quantised to 4,096 levels per window and read at
            // window resolution, so a plateau in `values_q` is a plateau in
            // hue with a hard edge at its border — round 1's flat colour
            // regions, and a defect §7.16 never accounted for. A centred
            // dither of **half a quantum**, indexed by the bin so it is a pure
            // function of position (§6.3), spreads that step across the
            // boundary without moving the field's mean or its ordering at any
            // scale a patch can see.
            let quantum = entropy_at(entropy, file_size, offset)
                + HUE_DITHER_QUANTA * (dither.unit(index as u64) - 0.5);
            let normalised = ((quantum - entropy_lo) / (entropy_hi - entropy_lo)).clamp(0.0, 1.0);
            tone[index] = tone_for(class, normalised, f64::from(packed)) as f32;
            raw[index] = quantum as f32;
            claimed_code[index] = matches!(class, ByteClass::Code);
        }

        let total: f64 = tone.iter().map(|value| f64::from(*value)).sum();
        let mean_tone = total / (TONE_BINS as f64);
        let bright = stretch_tone(&tone, chain);
        Field {
            tone,
            bright,
            entropy: raw,
            claimed_code,
            mean_tone,
        }
    }

    /// A bin-interpolated read of one channel.
    fn sample(values: &[f32], t: f64) -> f64 {
        if values.is_empty() || !t.is_finite() {
            return 0.0;
        }
        let scaled = t.clamp(0.0, 1.0) * (values.len() as f64) - 0.5;
        let base = scaled.floor();
        let fraction = scaled - base;
        let index = base as i64;
        let last = values.len() as i64 - 1;
        let lo = f64::from(values[index.clamp(0, last) as usize]);
        let hi = f64::from(values[(index + 1).clamp(0, last) as usize]);
        lo + (hi - lo) * fraction
    }

    fn bright_at(&self, t: f64) -> f64 {
        Field::sample(&self.bright, t)
    }

    fn entropy_at_axis(&self, t: f64) -> f64 {
        Field::sample(&self.entropy, t)
    }

    /// Share of the sky the claimed-code class holds.
    fn claimed_code_share(&self) -> f64 {
        let count = self.claimed_code.iter().filter(|flag| **flag).count();
        count as f64 / (TONE_BINS as f64)
    }

    /// The dynamic range the tone chain buys, as `(p05, p50, p95)` of the
    /// engraved tone and of the stretched brightness, plus the ratio of the
    /// two spreads.
    ///
    /// The number the round-1 picture was short of: an engraver's tone field
    /// runs over a factor of about ten between its 5th and 95th percentile,
    /// which is a flat sheet in light.
    fn range(&self) -> ([f64; 3], [f64; 3], f64) {
        let quantiles = |values: &[f32]| -> [f64; 3] {
            let mut sorted = values.to_vec();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
            let pick = |p: f64| {
                f64::from(sorted[((p * (sorted.len() - 1) as f64) as usize).min(sorted.len() - 1)])
            };
            [pick(0.05), pick(0.50), pick(0.95)]
        };
        let tone = quantiles(&self.tone);
        let bright = quantiles(&self.bright);
        let before = tone[2] / tone[0].max(1e-9);
        let after = bright[2] / bright[0].max(1e-9);
        (tone, bright, after / before.max(1e-9))
    }
}

// ===========================================================================
// §7.16.2's hue: one monotone map, stretched against the code region
// ===========================================================================

/// Lightness of the emission ramp, in Oklch (§7.16.6's own figure).
///
/// **It is very nearly inert on this plate and the reason is worth stating,
/// because it is what makes round 4's palette change cost nothing under
/// §7.16.4.** Every entry of the ramp LUT is divided by its own luminance
/// ([`HueRamp::shaped`]), so the emission's luminance is the *field* and the
/// ramp contributes only a direction in colour. Changing the ramp's lightness
/// therefore cannot change how bright any pixel is; it changes only which
/// colours the gamut mapper can reach at a given chroma. Measured: the shipped
/// sheet re-rendered at ramp lightness 0.50 and 0.74 differs from 0.62 by a
/// median of 0 sRGB codes.
const RAMP_LIGHTNESS: f64 = 0.62;

/// Chroma of the emission ramp, in Oklch. **Authored** (§7.16.5).
///
/// Round 3 held one chroma for both ends. Round 4 gives the two authored
/// colours their own chroma — see [`Palette`] — and this is the warm end's.
const RAMP_CHROMA: f64 = 0.11;

/// Hue of the ramp's low end — a deep red, in the manner of Hα.
const RAMP_HUE_LOW: f64 = 25.0;

/// Hue of the ramp's high end — a teal.
const RAMP_HUE_HIGH: f64 = 195.0;

/// One end of the emission ramp: an authored Oklch colour (§7.16.5).
#[derive(Debug, Clone, Copy)]
struct RampEnd {
    lightness: f64,
    chroma: f64,
    hue: f64,
}

/// The two authored colours the ramp runs between.
///
/// **Round 4 gives the two ends different chroma, and that is a decision that
/// has to be argued rather than taken.** §7.16.5 permits "two chosen colours
/// and a stretch between them"; round 3 read that as two *hues* at one chroma,
/// which is a narrower reading than the words, and the straight-Oklab mix it
/// then shipped already varies chroma along the ramp anyway — from 0.11 at
/// each end down to 0.004 in the middle, because a segment between two nearly
/// opposite hues passes close to the neutral axis. So chroma was never
/// constant on this plate; round 3's constant was the constant at the *ends*.
///
/// What round 4 changes is that the two ends are no longer required to be
/// equally colourful. The licence for that is narrow and specific: **chroma
/// carries no measurement on this plate.** Brightness is the tone field
/// (§7.16.4) and hue is the entropy field (§7.16.2); chroma is authored
/// throughout, which is exactly why §7.16.5 declares the palette authored. A
/// viewer who reads "more colourful" as "more of something" is reading
/// something the plate never claimed at either end, and the *ordering* of the
/// two channels that do carry measurements is untouched — hue is still one
/// monotone map of window entropy, and the ramp is still one straight line in
/// Oklab between two fixed colours.
///
/// The numbers come from the reference photographs rather than from taste.
/// Three Hubble press images (the 2015 Pillars, the Carina panorama, the
/// Lagoon) measured in Oklab have **mean chroma 0.041–0.110 with a p95 of
/// 0.069–0.129**, and the warm end of every one of them is more colourful than
/// the cool end: the pillars are rust and ochre at 20–60° and the surrounding
/// gas is a *pale* blue-green whose chroma is a third of that. Round 3's
/// constant 0.11 is above the p95 of two of the three references at both ends,
/// which is why its teal reads as poster paint.
#[derive(Debug, Clone, Copy)]
struct Palette {
    low: RampEnd,
    high: RampEnd,
}

impl Palette {
    /// The shipped ramp: a deep rust at the cold end, a pale cyan-white at the
    /// hot one. Hue 34° rather than round 3's 25° because the references' warm
    /// tone is ochre rather than crimson, and a third of the chroma at the cool
    /// end because theirs is a pale gas and not a dye.
    ///
    /// The cool end is **172°** and was 197° in round 4; see the comment on the
    /// field and [`Palette::ROUND4`], which preserves the earlier value because
    /// a checkpoint that cannot be re-rendered is a remembered one.
    const SHIPPED: Palette = Palette {
        low: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.132,
            hue: 34.0,
        },
        high: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.045,
            // **Round 5: 172° rather than round 4's 197°, and the reason is the
            // *middle* of the ramp rather than this end of it.** Measured
            // against the references, this plate's chroma distribution is
            // sharply peaked near neutral with a thin tail: `kernel32` reads
            // p25/p50/p95 of 0.019/0.028/0.081 where the Pillars read
            // 0.030/0.043/0.077 and Carina 0.029/0.050/0.107, and our *maximum*
            // is 0.092 against their 0.154–0.171. So the top end never
            // overshot; the middle undershot, and a saturated pixel against a
            // near-neutral surround is what reads as electric.
            //
            // The straight Oklab segment's closest approach to the neutral axis
            // is set by how nearly opposite the two hues are: at 163° apart it
            // passes 0.010 from neutral and two thirds of the ramp is nearly
            // grey. At 138° apart it passes **0.024**, and the sheet's median
            // chroma rises from 0.020 to 0.023 on `kernel32` and from 0.013 to
            // 0.019 on `ls`. It is still exactly two authored colours and one
            // straight stretch, so §7.16.5 needs nothing new; the swept
            // alternatives (197 / 185 / 172 / 160 / 148) are in the `hue` mode
            // and 148° drifts to sage before the rust has anything to sit
            // against. Condition A costs one code of its 28 (bar: 6).
            hue: 172.0,
        },
    };

    /// **Round 4's, kept because round 5 moved the cool end and round 4 is a
    /// checkpoint the user accepted.**
    ///
    /// Its absence was the review's first blocker and it is the same defect
    /// round 4 found in its own round-3 control one level down: `Look::ROUND4`
    /// was spelled `{ gain, dust_exponent, ..Look::SHIPPED }`, so it inherited
    /// round *5*'s palette, and the "round 4" column of the round-5 decision
    /// table was a hybrid that was never accepted — 93.3% of its pixels
    /// differing from the archived sheet by a median of 8 sRGB codes. The
    /// lesson round 4 wrote down after the grain frequency ("until the
    /// frequency was carried in the look too the control was *nearly* round 3
    /// and the notes said 'exactly'") applies verbatim, and the check that
    /// enforces it is [`accepted_panel`], asserted in the `decide` mode over
    /// **every** panel including this one. The first version of this comment
    /// named [`accepted_digest`], which holds only the round-5 sheets and never
    /// looked at the r4 panel at all — a guard claimed and not built, which is
    /// what the review's finding 19 is.
    const ROUND4: Palette = Palette {
        low: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.132,
            hue: 34.0,
        },
        high: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.045,
            hue: 197.0,
        },
    };

    /// Round 3's, kept as the control every palette figure is read against.
    const ROUND3: Palette = Palette {
        low: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: RAMP_CHROMA,
            hue: RAMP_HUE_LOW,
        },
        high: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: RAMP_CHROMA,
            hue: RAMP_HUE_HIGH,
        },
    };

    /// The same two hues at a scaled chroma — §7.16.6's driver table sweeps
    /// this, and the gate's calibration is quoted against it.
    fn scaled(self, factor: f64) -> Palette {
        Palette {
            low: RampEnd {
                chroma: self.low.chroma * factor,
                ..self.low
            },
            high: RampEnd {
                chroma: self.high.chroma * factor,
                ..self.high
            },
        }
    }
}

/// Width of the hue dither, in entropy quanta (the curve's own step is 1).
const HUE_DITHER_QUANTA: f64 = 0.5;

/// Entries in the hue lookup table.
const HUE_LUT_LEN: usize = 512;

/// Interpolate the ramp **straight through Oklab** rather than along the hue
/// arc at constant chroma.
///
/// §7.16.6 specifies "an Oklch ramp from a deep red to a teal at lightness
/// 0.62" and measures its calibration table at constant chroma, which walks
/// the hue circle through a saturated yellow and a saturated green: at every
/// chroma the middle of the ramp is as colourful as its ends, and the render
/// reads as an oil slick rather than as a sky. A straight line between the two
/// authored endpoints in Oklab is the same two colours and the same monotone
/// map — §7.16.5's own words are "two chosen colours and a stretch between
/// them" — and it passes through *neutral* instead, which is what a two-line
/// emission palette does and what the reference images look like. The cost is
/// measured rather than assumed: the `plate-arc` row of every run is the same
/// sheet on the hue arc.
const RAMP_STRAIGHT: bool = true;

/// Bisection steps for gamut mapping — `palette::convert`'s, copied.
const GAMUT_SEARCH_STEPS: u32 = 12;

/// Slack allowed on a channel before a colour counts as out of gamut.
const GAMUT_EPSILON: f64 = 1e-9;

/// The low and high percentiles the hue is stretched against (§7.16.2).
const STRETCH_LOW: f64 = 0.02;
const STRETCH_HIGH: f64 = 0.98;

/// The hue stretch, fitted to the claimed-code region (§7.16.2).
#[derive(Debug, Clone, Copy)]
struct CodeStretch {
    low: f64,
    high: f64,
    code_clipped: f64,
    sky_clipped: f64,
    code_occupancy: f64,
}

impl CodeStretch {
    fn fit(field: &Field) -> Self {
        let mut code: Vec<f32> = field
            .entropy
            .iter()
            .zip(&field.claimed_code)
            .filter(|(_, is_code)| **is_code)
            .map(|(value, _)| *value)
            .collect();
        if code.is_empty() {
            code = field.entropy.clone();
        }
        code.sort_by(|left, right| {
            left.partial_cmp(right)
                .unwrap_or(core::cmp::Ordering::Equal)
        });
        let pick = |percentile: f64| -> f64 {
            let position = percentile * (code.len() - 1) as f64;
            let index = (position.round() as usize).min(code.len() - 1);
            f64::from(code[index])
        };
        let (mut low, mut high) = (pick(STRETCH_LOW), pick(STRETCH_HIGH));
        if high - low < 1.0 {
            low = 0.0;
            high = 4_096.0;
        }
        let clipped = |values: &[f32]| -> f64 {
            let outside = values
                .iter()
                .filter(|value| f64::from(**value) < low || f64::from(**value) > high)
                .count();
            outside as f64 / values.len().max(1) as f64
        };
        let occupancy = ((pick(0.95) - pick(0.05)) / (high - low)).clamp(0.0, 1.0);
        CodeStretch {
            low,
            high,
            code_clipped: clipped(&code),
            sky_clipped: clipped(&field.entropy),
            code_occupancy: occupancy,
        }
    }

    /// Where a window entropy lands on the ramp, in `[0, 1]`.
    fn position(&self, quantum: f64) -> f64 {
        ((quantum - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// The ramp, as linear-light RGB, gamut-mapped by chroma reduction exactly as
/// `palette::convert` maps a colour — never a channel clamp, because clamping
/// shifts the hue and hue is the channel this plate is about.
#[derive(Debug, Clone)]
struct HueRamp {
    lut: Vec<Rgb>,
    realised: Vec<f64>,
}

impl HueRamp {
    fn new(palette: Palette) -> Self {
        HueRamp::shaped(palette, RAMP_STRAIGHT)
    }

    fn shaped(palette: Palette, straight: bool) -> Self {
        let radians = core::f64::consts::PI / 180.0;
        let (a_low, b_low) = (
            palette.low.chroma * libm::cos(palette.low.hue * radians),
            palette.low.chroma * libm::sin(palette.low.hue * radians),
        );
        let (a_high, b_high) = (
            palette.high.chroma * libm::cos(palette.high.hue * radians),
            palette.high.chroma * libm::sin(palette.high.hue * radians),
        );
        let mut lut = Vec::with_capacity(HUE_LUT_LEN);
        let mut realised = Vec::with_capacity(HUE_LUT_LEN);
        for index in 0..HUE_LUT_LEN {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            let lightness =
                palette.low.lightness + (palette.high.lightness - palette.low.lightness) * position;
            let (chroma, hue) = if straight {
                let a = a_low + (a_high - a_low) * position;
                let b = b_low + (b_high - b_low) * position;
                ((a * a + b * b).sqrt(), libm::atan2(b, a) / radians)
            } else {
                (
                    palette.low.chroma + (palette.high.chroma - palette.low.chroma) * position,
                    palette.low.hue + (palette.high.hue - palette.low.hue) * position,
                )
            };
            let (rgb, scale) = gamut_mapped(lightness, chroma, hue);
            // Normalised to unit luminance so the ramp carries *colour* and
            // the emission field carries *brightness*; without this the ramp's
            // own lightness variation across the hue arc would read as
            // structure that no measurement put there.
            let luma = rgb.luma().max(1e-6);
            lut.push(rgb.scale(1.0 / luma));
            realised.push(chroma * scale);
        }
        HueRamp { lut, realised }
    }

    fn at(&self, position: f64) -> Rgb {
        let scaled = position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64;
        let index = (scaled as usize).min(HUE_LUT_LEN - 1);
        self.lut[index]
    }

    /// The chroma actually realised at each end of the ramp and at its
    /// **thinnest** point — the minimum rather than the midpoint, because with
    /// two ends of different chroma the straight Oklab segment no longer passes
    /// closest to neutral at the middle, and the number this reports is meant
    /// to be the one that says how near-neutral the ramp's crossing is.
    fn realised_chroma(&self) -> (f64, f64, f64) {
        let least = self
            .realised
            .iter()
            .copied()
            .fold(f64::MAX, |best, value| best.min(value));
        (self.realised[0], least, self.realised[HUE_LUT_LEN - 1])
    }
}

/// One Oklch colour as linear-light sRGB, with the chroma scale the gamut
/// mapper had to apply to get it there.
fn gamut_mapped(lightness: f64, chroma: f64, hue: f64) -> (Rgb, f64) {
    let srgb_of = |scale: f64| -> palette::Srgb<f64> {
        palette::Srgb::from_color_unclamped(palette::Oklch::new(lightness, chroma * scale, hue))
    };
    let in_gamut = |rgb: &palette::Srgb<f64>| -> bool {
        let range = -GAMUT_EPSILON..=(1.0 + GAMUT_EPSILON);
        range.contains(&rgb.red) && range.contains(&rgb.green) && range.contains(&rgb.blue)
    };
    let direct = srgb_of(1.0);
    let (rgb, scale) = if in_gamut(&direct) {
        (direct, 1.0)
    } else {
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        for _ in 0..GAMUT_SEARCH_STEPS {
            let mid = 0.5 * (lo + hi);
            if in_gamut(&srgb_of(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (srgb_of(lo), lo)
    };
    (
        Rgb::new(
            srgb_to_linear(rgb.red),
            srgb_to_linear(rgb.green),
            srgb_to_linear(rgb.blue),
        ),
        scale,
    )
}

// ===========================================================================
// The sky: stars, spikes, glow
// ===========================================================================

/// §12.3's cap, inherited: `stars ≤ 65,536`, selected in function order.
const MAX_STARS: usize = 65_536;

/// Weight of `log2(1 + callers_in)` in a star's brightness (§7.8).
const CALLERS_WEIGHT: f64 = 0.55;

/// Sub-cell jitter, as a fraction of one order-12 lattice cell (§7.8).
const CELL_JITTER: f64 = 0.9;

/// Share of the star population that carries diffraction vanes.
///
/// §7.16.7 fixes this at 256 stars, which is 6% of `bat` and **78% of `ls`**:
/// a fixed count on a population §7.2.3 tier 1 requires to be gauged, and on
/// the two ~310-star subjects it turned the sheet into a lattice of crosses.
/// Gauged, with the design's 256 kept as the ceiling it was written as.
const SPIKED_FRACTION: f64 = 0.004;

/// Ceiling and floor on the vaned population.
const SPIKED_MAX: usize = 64;
const SPIKED_MIN: usize = 6;

/// §7.8's brightness statistic, unquantised here (§7.16.2's third measurement).
fn brightness(instr_count: u32, callers_in: u32) -> f64 {
    libm::log2(1.0 + f64::from(instr_count))
        + CALLERS_WEIGHT * libm::log2(1.0 + f64::from(callers_in))
}

/// Sub-cell jitter for an element, from the `"jitter"` layer (§6.3).
fn cell_jitter(noise: LayerNoise, index: u64) -> (f64, f64) {
    (
        0.5 + CELL_JITTER * (noise.unit(2 * index) - 0.5),
        0.5 + CELL_JITTER * (noise.unit(2 * index + 1) - 0.5),
    )
}

/// The file offset a function is placed at (§7.8: entry first, ranges after).
fn function_offset(
    function: &Function,
    map: &AddressMap,
    scratch: &mut Vec<(u64, u64)>,
) -> Option<u64> {
    if let Some(offset) = map.file_off(function.entry_va) {
        return Some(offset);
    }
    for (start, length) in &function.ranges {
        scratch.clear();
        map.map_range(*start, *length, scratch);
        if let Some((first, _)) = scratch.first() {
            return Some(*first);
        }
    }
    None
}

/// One star: the statistic, its rank, and where the projection put it.
#[derive(Debug, Clone, Copy)]
struct Star {
    function: u32,
    statistic: f64,
    /// The statistic as a **rank** in `[0, 1]` over this sky's own population,
    /// brightest at 1.0 — continuous where the orrery's ladder has seven
    /// steps, strictly monotone in the statistic, and a rank rather than a
    /// min–max stretch because on a subject whose functions are all much of a
    /// size the statistic spans 1.58–4.19 (the sparse fixture, against `ls`'s
    /// 1.00–13.25) and a stretch puts the median star at level 0.85.
    level: f64,
    /// The star's own axis position, which is its depth in the stack.
    depth: f64,
    at: (f64, f64),
}

fn stars(
    features: &Features,
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> (Vec<Star>, bool) {
    let functions = &features.code.functions;
    let capped = functions.len() > MAX_STARS;
    let mut stars: Vec<Star> = Vec::with_capacity(functions.len().min(MAX_STARS));
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    for function in functions.iter().take(MAX_STARS) {
        let Some(offset) = function_offset(function, map, &mut intervals) else {
            continue;
        };
        let t = axis.at(offset);
        let at = projection.place(
            MARK_ADVECTION,
            t,
            cell_jitter(jitter, u64::from(function.index)),
        );
        stars.push(Star {
            function: function.index,
            statistic: brightness(function.instr_count, function.callers_in),
            level: 0.0,
            depth: t,
            at,
        });
    }
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|left, right| {
        stars[*left]
            .statistic
            .partial_cmp(&stars[*right].statistic)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| stars[*left].function.cmp(&stars[*right].function))
    });
    let last = (stars.len().max(2) - 1) as f64;
    for (rank, slot) in order.into_iter().enumerate() {
        stars[slot].level = (rank as f64 / last).clamp(0.0, 1.0);
    }
    (stars, capped)
}

/// Thunk points, as the orrery draws them — one per file-backed `Thunk`.
fn thunk_positions(
    thunks: &[Thunk],
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> Vec<(f64, (f64, f64))> {
    thunks
        .iter()
        .enumerate()
        .filter_map(|(index, thunk)| {
            let offset = map.file_off(thunk.va)?;
            let t = axis.at(offset);
            let identity = MAX_STARS as u64 + index as u64;
            Some((
                t,
                projection.place(MARK_ADVECTION, t, cell_jitter(jitter, identity)),
            ))
        })
        .collect()
}

// ===========================================================================
// Clustering, copied from `plates/orrery/figures.rs` — reported, never drawn
// ===========================================================================

/// §7.8: fourteen sweeps, fixed rather than converged.
const SWEEPS: usize = 14;

/// Weighted label propagation over the undirected call graph.
fn propagate(features: &Features) -> Vec<u32> {
    let count = features.code.functions.len();
    let mut labels: Vec<u32> = (0..count)
        .map(|index| u32::try_from(index).unwrap_or(u32::MAX))
        .collect();
    if count == 0 {
        return labels;
    }
    let mut degree = vec![0_u32; count];
    let mut edges: Vec<(u32, u32, u32)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Function(to) = edge.to else {
            continue;
        };
        let (from, to) = (edge.from as usize, to as usize);
        if from >= count || to >= count || from == to {
            continue;
        }
        degree[from] += 1;
        degree[to] += 1;
        edges.push((from as u32, to as u32, edge.count.max(1)));
    }
    let mut offsets = vec![0_usize; count + 1];
    for index in 0..count {
        offsets[index + 1] = offsets[index] + degree[index] as usize;
    }
    let mut cursor = offsets.clone();
    let mut neighbours = vec![(0_u32, 0_u32); offsets[count]];
    for (from, to, weight) in edges {
        neighbours[cursor[from as usize]] = (to, weight);
        cursor[from as usize] += 1;
        neighbours[cursor[to as usize]] = (from, weight);
        cursor[to as usize] += 1;
    }
    for slot in 0..count {
        neighbours[offsets[slot]..offsets[slot + 1]].sort_unstable();
    }

    let mut tally: Vec<(u32, u64)> = Vec::new();
    for _ in 0..SWEEPS {
        for node in 0..count {
            let span = &neighbours[offsets[node]..offsets[node + 1]];
            if span.is_empty() {
                continue;
            }
            tally.clear();
            for (neighbour, weight) in span {
                let label = labels[*neighbour as usize];
                match tally.binary_search_by_key(&label, |(key, _)| *key) {
                    Ok(slot) => tally[slot].1 += u64::from(*weight),
                    Err(slot) => tally.insert(slot, (label, u64::from(*weight))),
                }
            }
            let mut best = tally[0];
            for entry in &tally[1..] {
                if entry.1 > best.1 {
                    best = *entry;
                }
            }
            labels[node] = best.0;
        }
    }
    labels
}

/// What the clustering says about a subject, without drawing any of it.
#[derive(Debug, Clone, Copy)]
struct Communities {
    total: usize,
    drawn_size: usize,
    median_rms: f64,
}

fn communities(features: &Features, stars: &[Star]) -> Communities {
    let labels = propagate(features);
    let mut position = vec![None; features.code.functions.len()];
    for star in stars {
        let index = star.function as usize;
        if index < position.len() {
            position[index] = Some(star.at);
        }
    }
    let mut order: Vec<(u32, usize)> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| (*label, index))
        .collect();
    order.sort_unstable();
    let mut radii: Vec<f64> = Vec::new();
    let mut total = 0_usize;
    let mut start = 0_usize;
    while start < order.len() {
        let label = order[start].0;
        let mut end = start;
        while end < order.len() && order[end].0 == label {
            end += 1;
        }
        total += 1;
        let members: Vec<(f64, f64)> = order[start..end]
            .iter()
            .filter_map(|(_, index)| position[*index])
            .collect();
        if members.len() >= 3 {
            let count = members.len() as f64;
            let centre = members.iter().fold((0.0, 0.0), |sum, point| {
                (sum.0 + point.0 / count, sum.1 + point.1 / count)
            });
            let variance: f64 = members
                .iter()
                .map(|point| {
                    let (dx, dy) = (point.0 - centre.0, point.1 - centre.1);
                    dx * dx + dy * dy
                })
                .sum::<f64>()
                / count;
            radii.push(variance.sqrt());
        }
        start = end;
    }
    let drawn_size = radii.len();
    radii.sort_by(|left, right| {
        left.partial_cmp(right)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let median_rms = if radii.is_empty() {
        0.0
    } else {
        radii[radii.len() / 2]
    };
    Communities {
        total,
        drawn_size,
        median_rms,
    }
}

// ===========================================================================
// The photograph
// ===========================================================================

/// Radius of the star field, as a fraction of the canvas edge.
///
/// **Round 4's crop, and it is the change that stops the sheet reading as a
/// specimen.** Round 3 held this at 0.43 — 881 px at 2048² — so the disc sat
/// inside the frame with a black margin all the way round and a soft circular
/// edge, which reads as a petri dish and not as a photograph. §7.16.7's
/// *Authored* list has said "photograph the disc broadside and **full-bleed**"
/// since the section was written, and §7.17's row says "black ground, full
/// bleed"; round 3 was neither. At 0.75 the frame is entirely inside the disc
/// — the corner of the canvas is at `0.5·√2/0.75 = 0.943` of the disc radius —
/// so the gas runs off all four edges and there is no rim in the picture at
/// all.
///
/// **What it costs is data, and the cost is measured rather than waved
/// through**: the frame retains `4·(0.5/0.75)²/π = 56.6%` of the disc's area,
/// and the stars and thunks outside it are not drawn. The sweep that chose it
/// is in the notes, with the retained share and the retained star count at
/// every point.
const DISC_RADIUS: f64 = 0.75;

/// Round 3's disc radius, kept as the control (and as the geometry §7.16.6's
/// 64-patch partition was calibrated on).
const ROUND3_DISC_RADIUS: f64 = 0.43;

/// Multiplier on the emission field's linear light.
///
/// Round 3 held 3.20 and round 4 dropped it to 0.75 because round 4's shallow
/// [`BRIGHT_EXPONENT`] no longer crushed the field into the floor. Round 5 raises
/// the exponent again and the gain follows it: the two are one decision, and 1.75
/// is what holds the median where the exponent of 5.00 would otherwise drop it.
const EMISSION_GAIN: f64 = 1.75;

/// Round 3's gain, for the control.
const ROUND3_GAIN: f64 = 3.20;

/// Round 4's gain, for the control round 5 sweeps past.
const ROUND4_GAIN: f64 = 0.75;

/// Weight of the un-blurred volume integral in the composite; the haze is
/// added on top of it.
///
/// **Round 3 held this at 0.35 against haze weights of 0.62 and 0.38, so its
/// sheet was two thirds blurred emission** — and a blur mixes hue across
/// space, which is the second half of why round 3's colour reads as two
/// territories of paint with a smooth boundary rather than as gas. Round 4
/// keeps the same two blurs and inverts the balance.
const CORE_WEIGHT: f64 = 0.70;

/// Round 3's core weight and haze multiplier, for the control.
const ROUND3_CORE_WEIGHT: f64 = 0.35;
const ROUND3_HAZE_WEIGHT: f64 = 1.0;

/// Multiplier applied to both [`HAZE`] weights.
const HAZE_WEIGHT: f64 = 0.60;

/// The two haze blurs, as `(sigma in reference pixels, weight)`.
///
/// `archive/proto-nebula`'s pair, in this plate's units: the near one is the
/// glow immediately around bright gas and the far one is the atmosphere over
/// a whole region. They are blurs **of the emission itself**, so they add no
/// structure — they spread measured light, which is what an emission nebula
/// does to the sky around it and what makes a dust lane readable as a
/// silhouette.
const HAZE: [(f64, f64); 2] = [(4.0, 0.62), (26.0, 0.38)];

/// Optical depth at the dustiest point of the sky.
///
/// Absorption, not occlusion: `exp(−k · dust)` over a single emissive layer is
/// a product and needs no depth order, which is why it is not the extinction
/// §7.16.3 cut for want of one.
///
/// **Raised in round 4 from 3.6, and it is the change that buys the reference
/// photographs' one unmistakable feature.** In every frame in the Hubble
/// catalogue the dense cold material is *dark* and silhouetted against the hot
/// gas behind it — the Pillars are a black-brown shape against a slate glow,
/// the Cosmic Cliffs are an opaque ridge against a lit sky. Round 3's 3.6 over
/// eight slabs transmits half the light through the dustiest column, so its cold
/// material came out as a *bright warm* region instead of a silhouette, which is
/// the single largest reason its sheet reads as a broad band of salmon paint.
/// This is not an authored contrast curve: it is the same measured field's low
/// end, at a larger optical depth, and it is the one lever on this plate that
/// makes brightness and hue **covary** the way they do in the references.
const DUST_DEPTH: f64 = 7.5;

/// Round 3's optical depth, for the control.
const ROUND3_DUST_DEPTH: f64 = 3.6;

/// Round 3's grain amplitude and frequency, for the control.
const ROUND3_GRAIN_AMPLITUDE: f64 = 0.0016;
const ROUND3_GRAIN_FREQUENCY: f64 = 220.0;

/// Exponent that decides how much of the low-entropy end counts as dust.
///
/// **Round 5's lever, and it is the shape of the absorption rather than its
/// amount.** Round 4 swept the *depth* and rejected 14.0 for crushing the
/// mid-tones; that was the wrong knob, because depth acts on the dustiest column
/// and on the middle of the ramp alike. The transmission per slab is
/// `exp(−k·(1−p)^e)`, so at the dusty end (`p → 0`) the exponent does nothing at
/// all — `1^e = 1` — and in the middle it does everything: at `p = 0.5`,
/// `(1−p)^e` is 0.19 at `e = 2.4` and 0.031 at `e = 5.0`. The hypothesis was that
/// a steeper exponent would confine the absorption to the genuinely cold material
/// and leave the mid-entropy gas transparent, giving the hard-edged silhouette
/// with an intact interior that the references are made of.
///
/// **Swept in the `dustexp` mode, and the hypothesis is false.** Raising the
/// exponent makes every number worse and the picture marginally worse with it:
/// on `kernel32` at depth 7.5, condition C goes 16.18 → 17.32 → 18.67 → 19.62 at
/// exponents 2.4 / 3.5 / 5.0 / 7.0 and the flat share of the brightest decile
/// goes **57.58% → 80.91%**; on `ls`, C goes 9.97 → 11.06. Raising the depth to
/// compensate (12/5.0, 18/7.0, 30/9.0) recovers none of it. The reason is the
/// arithmetic above read the other way round: at the dusty end the exponent does
/// nothing, so *all* a steeper transfer can do is remove absorption from the
/// middle of the ramp — and the middle of the ramp is where the structure is.
/// **The absorption earns its place by acting on the mid-entropy gas**, which is
/// the opposite of what the silhouette argument assumed. It stays at 2.4.
const DUST_EXPONENT: f64 = 2.4;

/// Round 3's and round 4's dust exponent, for the controls.
const ROUND3_DUST_EXPONENT: f64 = 2.4;
const ROUND4_DUST_EXPONENT: f64 = 2.4;

/// Convergence of the ray bundle through the depth stack.
///
/// **Round 6's one structural idea, and the last one available inside the
/// rules.** Rounds 2–5 marched eight **parallel** slabs, so every ray sampled
/// the same point of the disc at every depth and the whole sheet was one medium
/// at one scale. A real line of sight through a real volume diverges: near
/// material subtends a large angle and far material a small one, which is why a
/// press image has a foreground, a midground and a background at visibly
/// different scales and rounds 2–5 have none.
///
/// Slab `i` of `L` is sampled at the screen point scaled about the optical axis
/// by `s_i = 1 + c·(i − (L−1)/2)/(L−1)`, so the middle of the stack is the
/// reference plane, near slabs sample a *smaller* patch of the disc (magnified
/// in the image) and far slabs a larger one (minified). At `c = 0` every `s_i` is
/// 1 and the render is round 5's, **bit for bit** — asserted by the `converge`
/// mode rather than assumed.
///
/// **Why this is inside §7.16.3's limit.** The rule that section states is *one
/// field at several depths, never two fields at one*, and the amendment's own
/// reasoning is that the depth axis "is **not a measurement**, it asserts nothing
/// about the binary". A perspective scale is a property of that same synthetic
/// axis: it says how a ray spreads with depth, which is a fact about the imagined
/// instrument and not about the file. It is still one measured field, sampled at
/// several depths, with nothing stacked on it. What it does add — and this is
/// stated because it is new — is that a pixel no longer samples the same *place*
/// at every depth, so the composite is an integral along a cone rather than along
/// a line. That costs §7.16.4's ordering, measured below, and it costs nothing in
/// what the sheet claims.
///
/// **The marks do not move**, which is the constraint that shaped the design: a
/// star's position is the orrery's, by construction (§7.16.1), so the reference
/// plane for a mark is its *own* plane and its scale is exactly 1.0. Perspective
/// applies to the medium only. Stars are still attenuated by the transmission of
/// the column in front of them, so their depth still does the one thing the depth
/// axis is allowed to do.
/// **Zero: built, measured, and rejected.** The `converge` and `combs` modes
/// render it, §7.16.3's amendment argues that it is inside the rule, and the
/// notes carry the sweep. A perspective bundle displaces eight *near-identical*
/// slabs radially with respect to one another and the sum is a zoom blur; at any
/// convergence a viewer can see, the offset between consecutive slabs is far
/// wider than a filament, which is round 3's spacing finding in the radial
/// direction. Keeping it under a filament needs of the order of eighty slabs.
const CONVERGENCE: f64 = 0.0;

/// Where the reference plane sits in the stack: 0.0 is the front slab, 1.0 the
/// back one.
///
/// **1.0, so that every medium slab is magnified and none is minified, and the
/// reason is a measured cost rather than a preference.** The disc is the whole
/// medium: there is no field outside radius 1, and the outer 4.5% is §7.16.3's
/// two-to-one boundary fold, which that section forbids drawing. A *minified*
/// slab reaches past both — at the middle reference plane and convergence 0.55,
/// **9.4% of the frame** in the far slab has no material under it, rising to
/// 44.3% at convergence 1.40, and the sheet simply loses that slab's light in
/// the corners. With the reference plane at the back every slab samples a patch
/// *inside* the frame, the off-disc share is exactly zero at every convergence,
/// and the range of apparent scales is the same range.
const REFERENCE_PLANE: f64 = 1.0;

/// Field samples per pixel per slab.
///
/// **The move round 6's own instrument pointed at, and the only one in six rounds
/// that adds detail rather than redistributing it.** The level-set statistic
/// (`gallery/shape.py`) puts this plate's structural deficit **deepest** in the
/// finest two octaves — `kernel32` and `bat` reach only **55% and 58%** of the
/// reference band's lower edge at `s` = 2 — but it does not confine it there.
/// The deficit narrows to 85% and 99% at `s` = 8 and then **re-opens**, to 77%
/// and 93% at `s` = 32, and neither subject is inside the band at any scale; the
/// module docs carry the per-scale table. An earlier version of this comment said
/// the contours are "as convoluted as a press image's" at `s` ≥ 8, which the
/// table falsifies (§11.8.1 rule 1's row 25).
///
/// What justifies this knob is that the *fine* end has a measured cause and the
/// coarse end does not. Round 5 measured it from the other side: the median
/// source separation between horizontally adjacent pixels is 1.78 px at 2048², so
/// the field is sampled below its own structure and the finest octave arrives as
/// aliasing (round 4's "corduroy sheen") rather than as filaments.
///
/// Four rotated-grid samples per pixel per slab resolve what is already there.
/// **It invents nothing**: every sample is the same measured field at a slightly
/// different point, and the average is a better estimate of the same integral.
/// One sample is round 5's render, bit for bit.
///
/// It is affordable for a reason worth writing down, because the arithmetic is
/// not obvious: the expensive half of this plate is the **transport grid**, which
/// marches `(size/2)²` points through 13 hops of 8 substeps, and supersampling
/// does not touch it — it multiplies only the per-pixel field lookups, which are
/// a fifth of the work. Measured, four samples cost about 1.6× a sheet and not 4×.
/// **One: built, measured, and not worth its cost.** Four rotated-grid samples
/// move the finished sheet by a **median of 0 sRGB codes** at both 1024² and
/// 2048², and condition C by +0.4 points, for 1.6× the render time. The reason is
/// worth recording because it looked like the round's best idea: the aliasing
/// this was meant to cure is *between* pixels, not inside them, and averaging
/// four samples inside a pixel is correct band-limiting rather than added detail.
/// The transport grid is also held at half resolution and bilinearly
/// interpolated, so the position map has no structure below two pixels to sample
/// in the first place — round 3 measured full-resolution transports at a median
/// of 0 codes and a p99 of 1 for the same reason. **Sampling more finely cannot
/// recover structure the sampling never had.**
const SUPERSAMPLE: u32 = 1;

/// Rotated-grid offsets for [`SUPERSAMPLE`] samples, in pixels.
///
/// A rotated grid rather than a regular one, for the usual reason: a regular 2 × 2
/// grid samples two distinct positions along a horizontal or vertical edge and
/// four along a diagonal, so it band-limits anisotropically. These four are the
/// standard 4× rotated-grid positions.
fn subsample_offsets(count: u32) -> &'static [(f64, f64)] {
    const ONE: [(f64, f64); 1] = [(0.5, 0.5)];
    const TWO: [(f64, f64); 2] = [(0.25, 0.75), (0.75, 0.25)];
    const FOUR: [(f64, f64); 4] = [
        (0.125, 0.625),
        (0.375, 0.125),
        (0.625, 0.875),
        (0.875, 0.375),
    ];
    match count {
        0 | 1 => &ONE,
        2 => &TWO,
        _ => &FOUR,
    }
}

/// The transport grid a look needs: widened exactly as far as its widest ray
/// reaches, and not at all when the bundle is parallel.
fn volume_for(sky: &Sky, size: u32, look: Look) -> Volume {
    Volume::spread(
        sky,
        size,
        look.disc,
        ray_spread(LAYERS, look.converge, look.plane),
    )
}

/// Which sampler draws the medium.
///
/// **Two paths on purpose, and the reason is the review's second blocker.** The
/// branch claimed that "at zero convergence the render is round 5's bit for bit,
/// asserted rather than assumed", and it was neither: the comparison was a
/// `println!` between a control and a sweep row whose `Look` values were
/// *field-identical*, so both sides went through the same arithmetic and any
/// error in it cancelled. The reviewer proved it by patching [`slab_scale`]'s
/// zero-convergence return to `1.0 + 1e-9`: the render changed, the check still
/// printed "bit-identical", and the process still exited 0.
///
/// So the parallel sampler is now round 5's coordinate arithmetic **written out
/// separately** — no scale factor, no fold clip — and the `converge` mode
/// renders both and byte-compares with a nonzero exit. The equality is between
/// two expressions rather than between one expression and itself.
///
/// **What that covers, stated as narrowly as the mutations verify it.** A
/// mutation to [`slab_scale`] or to the multiplication is caught at the shipped
/// crop. **A mutation to the clip is not**, and the reason is arithmetic the
/// review supplied: at [`DISC_RADIUS`] 0.75 the largest in-frame normalised
/// radius is `0.5·√2 / 0.75 = 0.9428`, below both `1.0` and [`FOLD_RIM`], so
/// neither clip term can fire anywhere in frame and the whole `outside`
/// computation is dead on the path the cross-check exercises. So the mode runs
/// the comparison **twice**: once at the shipped crop and once at round 3's
/// `disc` 0.43, where the frame's corner reaches 1.645 of the disc radius and
/// both clip terms are live. With that second row a mutation to either clip
/// fails too, which is what the first version of this comment claimed without
/// having built it.
///
/// **And the clip is kept rather than deleted for the same reason it can be
/// tested:** [`ROUND3_DISC_RADIUS`] is a geometry this prototype still renders —
/// round 3's control panels, and every condition-C figure round 4 quotes twice —
/// and at 0.43 the frame reaches past the disc, where §7.16.3 forbids drawing the
/// two-to-one boundary fold. Unreachable at the *shipped* crop is not unreachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bundle {
    /// Rounds 2–5: every ray samples the same point of the disc at every depth.
    Parallel,
    /// Round 6's rejected pinhole bundle.
    Pinhole,
}

/// The screen-space scale of slab `index` of `count` at convergence `c`.
fn slab_scale(index: usize, count: usize, converge: f64, plane: f64) -> f64 {
    if count < 2 || converge == 0.0 {
        return 1.0;
    }
    // Clamped away from zero and below. At convergence 1.40 with the reference
    // plane at the back the unclamped formula returns **−0.400** for the near
    // slab — a mirrored slab, which is a pinhole behind the film rather than in
    // front of it — and the sweep printed that row without comment. The path is
    // rejected, so this is a guard on a rejected path rather than a fix to a
    // shipped one, but a sweep that prints a nonsensical row is a sweep whose
    // other rows are harder to trust.
    let scale = 1.0 + converge * (index as f64 / (count - 1) as f64 - plane.clamp(0.0, 1.0));
    scale.max(MIN_SLAB_SCALE)
}

/// The smallest screen-space scale a slab may have.
///
/// A slab magnified past this is sampling a patch of the disc smaller than
/// [`MIN_SLAB_SCALE`] of the frame, which is a blur and not a picture; at zero or
/// below it is a mirrored slab and is meaningless. See [`slab_scale`].
const MIN_SLAB_SCALE: f64 = 0.05;

/// How far outside the canvas the widest slab reaches, as a factor.
fn ray_spread(count: usize, converge: f64, plane: f64) -> f64 {
    slab_scale(count.saturating_sub(1), count, converge, plane).max(1.0)
}

/// Where the sky begins to fade, as a fraction of the disc radius.
///
/// The orrery ends its sky at a graduated limb; this plate cut the limb, and
/// something still has to happen at the edge of a disc that is the whole
/// picture. A hard circle reads as an orb — a photographed *object* rather
/// than a photographed *sky* — so the emission is faded to nothing over the
/// outer tenth with a smoothstep. Authored composition, like the vignette and
/// the ground, and it carries no measurement: it is a uniform dimming per
/// patch, which condition A's luminance renormalisation removes exactly.
///
/// **Round 4 retires it on the shipped crop, which is one authored element
/// fewer.** The fade exists only so that a *visible* rim is not a hard circle;
/// at [`DISC_RADIUS`] 0.75 the rim is off-frame entirely, so the fade would be a
/// dimming of the frame's corners and nothing else. It is therefore applied only
/// when the rim is in the picture — [`rim_visible`] — and the control render at
/// round 3's geometry still gets it.
const RIM_FADE: f64 = 0.88;

/// Radius, as a fraction of the disc's, at which §7.16.3's boundary fold begins:
/// the outer 4.5% that the projection makes two-to-one on purpose.
///
/// The crop is chosen so that this is off-frame. It is the reason the shipped
/// crop is 0.75 and not the 0.7071 that first fills the frame: at 0.7071 the
/// canvas corner sits at exactly the disc's rim, so the corners of the picture
/// would be the boundary fold — a mirrored sliver of sky — and §7.16.3 is
/// explicit that drawing the fold draws the projection rather than the binary.
/// `0.5·√2 / 0.955 = 0.7405`, so 0.75 is the smallest round radius that both
/// fills the frame and keeps the fold out of it.
const FOLD_RIM: f64 = 0.955;

/// Is any part of the disc's rim inside a square frame at this disc radius?
fn rim_visible(disc: f64) -> bool {
    0.5 * core::f64::consts::SQRT_2 / disc.max(1e-6) > 1.0
}

/// Ground grain amplitude, in linear light.
///
/// **Round 3's 0.0016 is invisible and round 4 raises it to a grain you can
/// see, which needs both halves of §7.2.1 corollary 1 said out loud.** The
/// corollary "explicitly **exempts** uniform ground texture — the tapestry's
/// ±3% pixel grain, orrery's paper noise, manuscript's pigment grain … Those
/// are *material*, the way paper tooth is material: they are uniform by
/// construction, carry no spatial claim, and would be dishonest only if they
/// pretended to vary with the binary." This grain is exactly that: one
/// amplitude everywhere, additive in linear light, a pure function of canvas
/// position, drawn from the plate's own `"grain"` layer. It is not the plate's
/// finest *structural* band and it makes no claim.
///
/// It earns its raise because **a photograph has noise in it**, and the
/// smooth flat interior of a bright region is one of the strongest remaining
/// "this was computed" cues on the sheet — at 2048² the plate's own structure
/// is two pixels wider than at 1024², so the pale regions arrive airbrushed.
///
/// **And it is exactly the case §11.8.1 rule 6 warns about, so the number is
/// reported both ways.** Grain adds local variation at the same scale as the
/// defect condition C is looking for, so it *improves* C without removing
/// anything: the honest figure is the one taken with the grain suppressed, and
/// both are in the notes and in the `grain` mode's own output.
const GRAIN_AMPLITUDE: f64 = 0.0075;

/// Grain frequency, in periods across the canvas.
///
/// 1,100 at 2048² is a lattice cell just under two pixels wide, with the second
/// fbm octave at one — a sensor grain rather than round 3's nine-pixel mottle.
const GRAIN_FREQUENCY: f64 = 1_100.0;

/// Cubic vignette depth at the corner of the frame.
const VIGNETTE_DEPTH: f64 = 0.34;

/// Star core sigma at the reference canvas, in pixels — a fixed-population
/// family (§7.2.3 tier 1): a star is a point, and the halo carries the gauge.
///
/// **Round 3's 0.72 is smaller than the instrument it is imitating.** A star in
/// an HST frame is a point source spread by the optics into a profile two to
/// three pixels across at half maximum, which is a sigma near 1.1 px, and a
/// sigma of 0.72 px is a sub-pixel dot that survives a downscale as one aliased
/// speck — which is exactly what round 3's star field looks like at viewing
/// size. This is not the *magnitude* gauge (that is the halo, below); it is the
/// width of the instrument's own PSF, which is the same for every star, so it
/// stays a fixed-population quantity in canvas units.
const CORE_RADIUS_PX: f64 = 1.15;

/// Peak linear luminance of the faintest and brightest star cores.
///
/// The range is round 3's. What round 3 could not do with it was *show* it: the
/// per-channel shoulder took everything above its knee to the same white, so a
/// magnitude range of 60:1 in linear light arrived as a field of identical dots.
/// Under [`Shoulder::Luminance`] the same range is visible as a range, and the
/// exponent below is what shapes the population inside it.
const CORE_LIGHT_LOW: f64 = 0.10;
const CORE_LIGHT_HIGH: f64 = 6.0;

/// Exponent on the star's rank in its core light.
///
/// **A real star field is overwhelmingly faint**: the magnitude distribution
/// puts most of its population near the noise floor and a handful of decades
/// above it, and round 3's 1.9 on a *rank* (which is uniform on `[0, 1]` by
/// construction) put the median star at 27% of the range. **4.2 puts it at 5%**,
/// which is what the reference frames look like — a few dozen stars you would
/// point at, and a dust of them you would not. 5.0 was swept and rejected: it is
/// marginally cleaner and costs more of the population its visibility, and the
/// population is data.
const CORE_EXPONENT: f64 = 4.2;

/// Halo radius as a fraction of the mean on-screen star separation.
const HALO_SPACING_LOW: f64 = 0.015;
const HALO_SPACING_HIGH: f64 = 0.16;

/// Exponent on the star's level in the halo radius: a halo's area grows as the
/// square of its radius, so a ladder linear in a rank floods the sheet.
const HALO_EXPONENT: f64 = 2.6;

/// Legibility floor and ceiling on the halo radius, in reference pixels.
const HALO_MIN_PX: f64 = 1.2;
const HALO_MAX_PX: f64 = 26.0;

/// Fraction of a star's light that goes into its halo.
const HALO_SHARE: f64 = 0.085;

/// Moffat exponent and reach of the halo — see [`splat_halo`].
const HALO_BETA: f64 = 1.22;
const HALO_REACH: f64 = 4.2;

/// Vane length as a multiple of the star's own halo radius, and the vane's
/// half-width in reference pixels.
const SPIKE_REACH: f64 = 4.2;
const SPIKE_WIDTH_PX: f64 = 0.80;

/// Fraction of a spiked star's core light carried by its four vanes.
const SPIKE_SHARE: f64 = 0.10;

/// Radius of a thunk's point, in reference pixels, and its light.
const THUNK_RADIUS_PX: f64 = 1.0;
const THUNK_LIGHT: f64 = 0.22;

/// The entry accent: eight rays, the orrery's own gate (§7.16.4).
const ENTRY_RAY_PX: f64 = 17.0;
const ENTRY_LIGHT: f64 = 3.2;

/// Exposure of the filmic shoulder, `1 − exp(−exposure · x)`.
const EXPOSURE: f64 = 1.0;

/// Where the filmic shoulder is applied.
///
/// **Round 3 applied it per channel and that is the round's central defect.**
/// `1 − exp(−x)` is concave, so it compresses a large channel harder than a
/// small one: at linear `(0.2, 1.0, 1.2)` the green/red ratio falls from 5.0 to
/// 3.5, and five times brighter it falls to 1.6. A bright coloured pixel is
/// therefore driven toward white *by the tone curve itself*, whichever channel
/// is largest saturating first — measured on round 3's `kernel32` sheet, the
/// brightest luminance decile has mean sRGB saturation **0.032** against
/// **0.547** in the median decile, and 88.8% of that decile is flat to within
/// two codes. On `bat` the same curve does the opposite and it is the same
/// defect: the cyan end pins two channels at maximum while the third is still
/// climbing, so 2.76% of the disc is within one code of maximum in some channel
/// and the upper lobe is a slab of one saturated colour.
///
/// [`Shoulder::Luminance`] applies the curve to Rec. 709 luminance and puts the
/// chroma back at the ratio the curve changed — see [`shoulder`]. Both
/// variants are kept, because a control that cannot be rendered is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shoulder {
    /// Round 4: on luminance, chroma re-applied, gamut handled by the minimum
    /// mix toward white that the display can hold.
    Luminance,
    /// Round 3: independently per channel.
    PerChannel,
}

/// Weight of the veiling glare — the broad faint halo every real telescope
/// throws around a bright region, from scatter in the optics (§7.2.1: this is a
/// property of the *instrument* and not of the binary, and it is declared as
/// authored composition in §7.16, not as a datum).
const GLARE_WEIGHT: f64 = 0.085;

/// Sigma of the glare, in reference pixels — deliberately far wider than
/// either [`HAZE`] blur, because glare is the whole-frame veil and the haze is
/// the gas's own glow.
const GLARE_SIGMA: f64 = 105.0;

/// Luminance above which light contributes to the glare, in linear light.
///
/// A knee rather than the whole frame: scatter is proportional to the light
/// that fell on the optics, and taking only the bright end keeps the glare from
/// becoming a uniform lift of the black ground.
const GLARE_KNEE: f64 = 0.30;

/// How much of a star's colour comes from the ramp rather than from white.
///
/// **Measured, not authored, in *direction*; authored in *amplitude*, and both
/// halves are declared.** A star's hue is the ramp read at the entropy of the
/// star's own file offset — the same monotone map of the same measured field
/// that colours the gas, so hue on this sheet still means exactly one thing
/// (§7.16.4). What is authored is how far toward it a star is taken: 0.55 of
/// the way from white, which is about the tint spread of the reference frames'
/// star fields, where most stars are near-white with a salmon or pale-blue
/// cast and none is a saturated dot.
///
/// It costs nothing in luminance and that is why it is available: the ramp LUT
/// is normalised to unit luminance, so a tinted star and a white star of the
/// same rank have **identical** Rec. 709 luminance, and §7.16.4's ordering row
/// is untouched.
const STAR_TINT: f64 = 0.55;

/// Which entropy curve the render is built from — the plate, and §7.16.6's two
/// controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entropy {
    Measured,
    Flattened,
    Permuted,
}

impl Entropy {
    fn tag(self) -> &'static str {
        match self {
            Entropy::Measured => "plate",
            Entropy::Flattened => "flat",
            Entropy::Permuted => "permuted",
        }
    }

    /// The curve this variant renders from. Both controls are built **before
    /// anything reads the curve**, so they travel through the hue stretch, the
    /// percentiles and the nebulosity exactly as a real sidecar would.
    fn apply(self, curve: &EntropyCurve, noise: LayerNoise) -> EntropyCurve {
        match self {
            Entropy::Measured => curve.clone(),
            Entropy::Flattened => {
                let mut sorted = curve.values_q.clone();
                sorted.sort_unstable();
                let median = sorted.get(sorted.len() / 2).copied().unwrap_or(2_048);
                EntropyCurve {
                    window: curve.window,
                    values_q: vec![median; curve.values_q.len()],
                }
            }
            Entropy::Permuted => {
                let mut values = curve.values_q.clone();
                for index in (1..values.len()).rev() {
                    let pick = noise.below(index as u64, index as u64 + 1) as usize;
                    values.swap(index, pick);
                }
                EntropyCurve {
                    window: curve.window,
                    values_q: values,
                }
            }
        }
    }
}

/// Everything the binary decides, before it is drawn at any size.
struct Sky {
    field: Field,
    stretch: CodeStretch,
    projection: Projection,
    stars: Vec<Star>,
    stars_capped: bool,
    thunks: Vec<(f64, (f64, f64))>,
    entry: Option<f64>,
    grain: Noise,
    /// The seeded fallback's field, from its own layer (§6.1).
    wisp: Noise,
    communities: Communities,
    code_share: f64,
}

impl Sky {
    fn build(features: &Features, entropy: Entropy, chain: Chain) -> Result<Self, RenderError> {
        Sky::warped(features, entropy, chain, WARP)
    }

    /// The same, with the transport's own spectrum chosen — round 5's item 3.
    ///
    /// §7.16.1 is explicit that this plate **inherits §7.8's construction** and
    /// draws its own field, so a spectrum other than [`WARP`]'s is a deviation
    /// that would need its own argument and its own re-measurement (the
    /// layer-coupling table that chose [`LAYER_STEP`] is measured on this flow).
    /// It is renderable here so that the question can be answered by looking
    /// rather than by arithmetic alone, and the answer is in the notes.
    fn warped(
        features: &Features,
        entropy: Entropy,
        chain: Chain,
        warp: Curl,
    ) -> Result<Self, RenderError> {
        let seeds = PlateSeeds::from_features(ID, features)?;
        let runs = features.bytes.class_map.runs().map_err(|error| {
            RenderError::malformed("bytes.class_map.runs_b64", format!("{error}"))
        })?;
        let map = AddressMap::from_sections(&features.container.sections);
        let axis = Axis::build(&runs, features.input.file_size);
        // §7.16.1: the astrograph draws its own warp, from its own `"warp"`
        // layer of its own plate id. The name is the orrery's; the field is
        // not.
        let projection = Projection {
            noise: Noise::from_seed(&seeds.layer_seed("warp")),
            warp,
        };
        let packing = packing_spans(features, &map)?;
        let curve = entropy.apply(&features.bytes.entropy, seeds.noise("permute"));
        let field = Field::build(&axis, &runs, &curve, &packing, seeds.noise("dither"), chain);
        let stretch = CodeStretch::fit(&field);
        let jitter = seeds.noise("jitter");
        let (stars, stars_capped) = stars(features, &map, &axis, &projection, jitter);
        let thunks = thunk_positions(&features.code.thunks, &map, &axis, &projection, jitter);
        let entry = (!matches!(features.input.format, BinaryFormat::Raw)
            && features.input.entry_va != 0)
            .then(|| {
                map.file_off(features.input.entry_va)
                    .map(|off| axis.at(off))
            })
            .flatten();
        let communities = communities(features, &stars);
        Ok(Sky {
            field,
            stretch,
            projection,
            stars,
            stars_capped,
            thunks,
            entry,
            grain: Noise::from_seed(&seeds.layer_seed("grain")),
            wisp: Noise::from_seed(&seeds.layer_seed("churn")),
            communities,
            code_share: axis.code_share(),
        })
    }

    /// Mean on-screen star separation, in unit-disc units — §7.16.7's gauge.
    fn spacing(&self) -> f64 {
        let count = self.stars.len().max(1) as f64;
        2.0 / count.sqrt()
    }

    /// Share of the star population inside a square crop of half-width `half`
    /// in disc units — the crop's price in *marks*, which is the price §7.2.4's
    /// bandwidth line is about.
    fn stars_in_frame(&self, half: f64) -> f64 {
        let inside = self
            .stars
            .iter()
            .filter(|star| star.at.0.abs() <= half && star.at.1.abs() <= half)
            .count();
        inside as f64 / self.stars.len().max(1) as f64
    }

    /// How many stars carry vanes on this subject (§7.2.3 tier 1).
    ///
    /// A genuine handful. §7.16.7 fixes it at 256, which is 78% of a 327-star
    /// sky; round 2 gauged it at 3%, which still put crosses on a tenth of the
    /// field. A diffraction spike is what a *bright foreground star* does to a
    /// telescope, and there are a few of those in a frame, not a hundred.
    fn spiked(&self) -> usize {
        let gauged = (SPIKED_FRACTION * self.stars.len() as f64).round() as usize;
        gauged.clamp(SPIKED_MIN.min(self.stars.len()), SPIKED_MAX)
    }
}

/// Claimed-code spans with their instruction packing, copied from the orrery.
fn packing_spans(features: &Features, map: &AddressMap) -> Result<Vec<PackingSpan>, RenderError> {
    let mut spans = Vec::new();
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    let width = u64::from(features.code.texture.span_bytes.max(1));
    for run in &features.code.texture.runs {
        let counts = run.instr_counts().map_err(|error| {
            RenderError::malformed("code.texture.instr_count_b64", format!("{error}"))
        })?;
        let sums = run.len_sums().map_err(|error| {
            RenderError::malformed("code.texture.len_sum_b64", format!("{error}"))
        })?;
        for (index, (count, sum)) in counts.iter().zip(&sums).enumerate() {
            if *count == 0 {
                continue;
            }
            let mean_len = f64::from(*sum) / f64::from(*count);
            let packing = packing_from_mean_len(mean_len) as f32;
            let va = run
                .start_va
                .saturating_add((index as u64).saturating_mul(width));
            intervals.clear();
            map.map_range(va, width, &mut intervals);
            for (start, end) in &intervals {
                spans.push(PackingSpan {
                    start: *start,
                    end: *end,
                    packing,
                });
            }
        }
    }
    spans.sort_by_key(|span| (span.start, span.end));
    Ok(spans)
}

/// The depth stack: the measured emission field transported to several stir
/// times, front to back.
///
/// **Why a stack is not a second field.** §7.16.3 rules that nothing is behind
/// anything because the projection is injective, so "no two data are ever
/// stacked". That rule is about stacking two *different* quantities, where a
/// viewer cannot tell which one a bright patch belongs to. This is one
/// quantity at several stir depths: every layer is the same measured emission
/// field carried by the same area-preserving flow, a bright filament is
/// genuinely high-emission bytes at every depth it appears, and the one
/// ambiguity introduced is the ambiguity a telescope has — in a photograph of
/// a real nebula you cannot tell how far along the ray a bright patch lies
/// either. §7.16.3 is amended in this round with that reasoning and with its
/// limit: **one field at several depths, never two fields at one.**
///
/// Built **once per subject and canvas**, because it depends only on the
/// fingerprint's `"warp"` field and the class map — never on the entropy
/// curve. The plate and both of §7.16.6's controls share one stack, which is
/// what makes them a control pair rather than three programs.
///
/// Held at [`TRANSPORT_STEP`]-reduced resolution and bilinearly interpolated,
/// which is the cost that makes the stack affordable and costs nothing
/// visible: what is interpolated is the flow's **position** map, which is a
/// diffeomorphism and smooth at the pixel, rather than the field itself, which
/// is not.
struct Volume {
    size: u32,
    /// Reduced-resolution edge.
    edge: usize,
    /// Pixel coordinate of the grid's first sample, which is 0.0 unless the grid
    /// has been widened for a perspective ray bundle.
    origin: f64,
    /// Per layer, the source `(u, v)` in the unit square, interleaved.
    layers: Vec<Vec<f32>>,
    /// The stir time of each layer, front to back.
    depths: Vec<f64>,
}

impl Volume {
    fn build(sky: &Sky, size: u32, disc: f64) -> Self {
        Volume::spread(sky, size, disc, 1.0)
    }

    /// The same, with the transport grid widened by `spread` so that a
    /// perspective ray leaving the canvas still lands on a sampled point.
    fn spread(sky: &Sky, size: u32, disc: f64, spread: f64) -> Self {
        Volume::at(sky, size, LAYERS, LAYER_STEP, FRONT_DEPTH, disc, spread)
    }

    #[allow(clippy::too_many_arguments)]
    fn at(
        sky: &Sky,
        size: u32,
        count: usize,
        step: f64,
        front: f64,
        disc: f64,
        spread: f64,
    ) -> Self {
        let spread = spread.max(1.0);
        // At spread 1.0 this is `size / TRANSPORT_STEP` exactly, which is what
        // keeps the parallel render bit-identical.
        let edge = ((f64::from(size) * spread / f64::from(TRANSPORT_STEP)).ceil() as usize).max(2);
        let origin = 0.5 * f64::from(size) * (1.0 - spread);
        let radius_px = disc * f64::from(size);
        let centre = 0.5 * f64::from(size);
        let stride = f64::from(TRANSPORT_STEP);

        // Every sample of the reduced grid, including the ones outside the
        // disc: the interpolation at the rim needs its neighbours, so a point
        // beyond the limb is answered with the disc point it projects onto.
        let mut position: Vec<(f64, f64)> = Vec::with_capacity(edge * edge);
        for y in 0..edge {
            let py = ((y as f64 + 0.5) * stride + origin - centre) / radius_px;
            for x in 0..edge {
                let px = ((x as f64 + 0.5) * stride + origin - centre) / radius_px;
                let radius = (px * px + py * py).sqrt();
                let (px, py) = if radius > 1.0 {
                    (px / radius, py / radius)
                } else {
                    (px, py)
                };
                position.push(from_disc(px, py));
            }
        }

        // One reversed ladder, applied repeatedly: the flow is autonomous, so
        // marching the whole stack costs what the depth costs and not what the
        // layer count costs. That is the difference between a stack being
        // affordable and not.
        let reversed = |units: f64| Curl {
            displacement: -sky.projection.warp.displacement * units,
            ..sky.projection.warp
        };
        let approach = reversed(APPROACH_STEP);
        let back = reversed(step);
        let mut layers = Vec::with_capacity(count);
        let mut depths = Vec::with_capacity(count);
        let mut travelled = 0.0_f64;
        let approach_hops = (front / APPROACH_STEP).round().max(0.0) as usize;
        for layer in 0..count {
            let (hops, curl, units) = if layer == 0 {
                (approach_hops, approach, APPROACH_STEP)
            } else {
                (1, back, step)
            };
            for _ in 0..hops {
                for slot in &mut position {
                    *slot = curl.advect(sky.projection.noise, slot.0, slot.1);
                }
                travelled += units;
            }
            let mut plane = Vec::with_capacity(edge * edge * 2);
            for (u, v) in &position {
                plane.push(*u as f32);
                plane.push(*v as f32);
            }
            layers.push(plane);
            depths.push(travelled);
        }
        Volume {
            size,
            edge,
            origin,
            layers,
            depths,
        }
    }

    /// The source point under a full-resolution pixel, bilinear in the reduced
    /// grid.
    fn source(&self, layer: usize, x: f64, y: f64) -> (f64, f64) {
        let stride = f64::from(TRANSPORT_STEP);
        let gx = ((x - self.origin) / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let gy = ((y - self.origin) / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
        let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);
        let x1 = (x0 + 1).min(self.edge - 1);
        let y1 = (y0 + 1).min(self.edge - 1);
        let plane = &self.layers[layer];
        let at = |x: usize, y: usize| -> (f64, f64) {
            let base = 2 * (y * self.edge + x);
            (f64::from(plane[base]), f64::from(plane[base + 1]))
        };
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let top = (a.0 + (b.0 - a.0) * fx, a.1 + (b.1 - a.1) * fx);
        let bottom = (c.0 + (d.0 - c.0) * fx, c.1 + (d.1 - c.1) * fx);
        (
            top.0 + (bottom.0 - top.0) * fy,
            top.1 + (bottom.1 - top.1) * fy,
        )
    }
}

/// The axis position at a point of the unit square, through the fold.
fn axis_at(u: f64, v: f64) -> f64 {
    let side = FOLD_SIDE as f64;
    let ix = ((fold_unit(u) * side) as u64).min(FOLD_SIDE - 1) as u32;
    let iy = ((fold_unit(v) * side) as u64).min(FOLD_SIDE - 1) as u32;
    let index = hilbert::xy2d(FOLD_ORDER, ix, iy);
    (index as f64 + 0.5) / ((FOLD_SIDE * FOLD_SIDE) as f64)
}

/// What the prototype was asked to draw.
#[derive(Debug, Clone, Copy)]
struct Look {
    /// The ramp's two authored ends.
    palette: Palette,
    /// Straight through Oklab, or along the hue arc (§[`RAMP_STRAIGHT`]).
    straight: bool,
    /// Radius of the disc as a fraction of the canvas edge — the crop.
    disc: f64,
    /// Convergence of the ray bundle — [`CONVERGENCE`]. Zero is round 5's
    /// parallel stack and must reproduce it bit for bit.
    converge: f64,
    /// Where the reference plane sits in the stack — [`REFERENCE_PLANE`].
    plane: f64,
    /// Which of the two independently written samplers draws the medium.
    bundle: Bundle,
    /// Field samples per pixel per slab — [`SUPERSAMPLE`]. One is round 5.
    supersample: u32,
    /// Where the filmic shoulder is applied: to luminance, or per channel.
    tone: Shoulder,
    /// Weight of the unblurred volume integral against the haze.
    core_weight: f64,
    /// Multiplier on both [`HAZE`] weights.
    haze_weight: f64,
    /// Multiplier on the emission field's linear light.
    gain: f64,
    /// Optical depth at the dustiest point — [`DUST_DEPTH`].
    dust: f64,
    /// Shape of the absorption transfer — [`DUST_EXPONENT`].
    dust_exponent: f64,
    /// Ground-grain amplitude — [`GRAIN_AMPLITUDE`], or zero for the control
    /// every condition-C figure is also quoted on.
    grain: f64,
    /// Ground-grain frequency — [`GRAIN_FREQUENCY`]. Carried in the look rather
    /// than read from the constant so that [`Look::ROUND3`] is round 3's sheet
    /// exactly rather than nearly: round 4 changed the frequency as well as the
    /// amplitude, and a control that differs from what it controls in a way the
    /// notes do not mention is the thing §11.8.1 rule 1 is about.
    grain_frequency: f64,
    /// Weight of the veiling glare, 0.0 for none.
    glare: f64,
    /// The point-spread function and the star tint.
    stars: Stars,
    /// Draw the marks — stars, vanes, thunks, the entry accent.
    marks: bool,
    /// Draw the emission field.
    field: bool,
    /// Hold the emission field at one brightness, so the picture is the hue
    /// channel and nothing else — the driver §7.16.6's table is measured on.
    driver: bool,
    /// Modulate every layer by seeded fractal noise in material coordinates —
    /// the fallback, and the one thing in this program that is **not a
    /// measurement**. Declared under §7.2.1 corollary 1.
    seeded: bool,
    /// Amplitude of that modulation — [`WISP_AMPLITUDE`]. Swept, so that "the
    /// noise buys no picture" is a statement about the noise and not about one
    /// setting of it.
    wisp: f64,
    /// Layers of the depth stack actually composited.
    layers: usize,
}

/// The star family's shape — round 4's, and round 3's beside it.
///
/// Every field here is a function of the star's own rank in §7.8's brightness
/// statistic and of the mean on-screen star separation, and of nothing else, so
/// §7.16.4's glow row ("the halo radius is a function of luminance alone, so it
/// cannot smuggle in a second variable") holds for both.
#[derive(Debug, Clone, Copy)]
struct Stars {
    /// Core sigma at the reference canvas, in pixels.
    core_px: f64,
    core_exponent: f64,
    halo_share: f64,
    halo_beta: f64,
    halo_reach: f64,
    spacing_high: f64,
    max_px: f64,
    /// How far a star's colour is taken toward the ramp — see [`STAR_TINT`].
    tint: f64,
}

impl Stars {
    const SHIPPED: Stars = Stars {
        core_px: CORE_RADIUS_PX,
        core_exponent: CORE_EXPONENT,
        halo_share: HALO_SHARE,
        halo_beta: HALO_BETA,
        halo_reach: HALO_REACH,
        spacing_high: HALO_SPACING_HIGH,
        max_px: HALO_MAX_PX,
        tint: STAR_TINT,
    };

    const ROUND3: Stars = Stars {
        core_px: 0.72,
        core_exponent: 1.9,
        halo_share: 0.030,
        halo_beta: 1.5,
        halo_reach: 2.6,
        spacing_high: 0.10,
        max_px: 16.0,
        tint: 0.0,
    };
}

impl Look {
    const SHIPPED: Look = Look {
        palette: Palette::SHIPPED,
        straight: RAMP_STRAIGHT,
        disc: DISC_RADIUS,
        converge: CONVERGENCE,
        plane: REFERENCE_PLANE,
        bundle: Bundle::Parallel,
        supersample: SUPERSAMPLE,
        tone: Shoulder::Luminance,
        core_weight: CORE_WEIGHT,
        haze_weight: HAZE_WEIGHT,
        gain: EMISSION_GAIN,
        dust: DUST_DEPTH,
        dust_exponent: DUST_EXPONENT,
        grain: GRAIN_AMPLITUDE,
        grain_frequency: GRAIN_FREQUENCY,
        glare: GLARE_WEIGHT,
        stars: Stars::SHIPPED,
        marks: true,
        field: true,
        driver: false,
        seeded: false,
        wisp: WISP_AMPLITUDE,
        layers: LAYERS,
    };

    /// Round 3's sheet, exactly: its palette, its exponent (through
    /// [`Chain`]), its per-channel shoulder, its crop, its haze, its gain, its
    /// point-spread function, no glare and white stars. The control every
    /// round-4 figure is quoted against, and it is a *render* rather than an
    /// archived PNG so that this rung is re-measured on every run rather than
    /// remembered (§11.8.1 rule 1). **Not "every number in the notes", which is
    /// what this sentence used to say:** only this rung and `r1-luminance` are
    /// round 3's chain, and [`round4_ladder`] carries the retraction and both
    /// columns of figures. The review's finding 37 is that a reader arriving here
    /// could not see it.
    ///
    /// **"Exactly" is the word that produced blocker 1 one layer up, and the
    /// re-review's finding 29 is that it was still unbacked here.** Two of the
    /// fields this constant inherited were live drift channels — `supersample`,
    /// which round 6 built a mode for and considered setting to 4, and `bundle`,
    /// which round 6 added to [`Look`] — and both are now pinned as
    /// [`Look::ROUND4`] and [`Look::ROUND5`] pin them. Pinning is the cheap half;
    /// the complete half is that every rung of [`round4_ladder`] now has a
    /// recorded digest in [`PRESERVED_PANELS`] and the `r4` mode asserts it, so a
    /// drift arriving through *any* inherited field — including one nobody
    /// thought to pin — stops the run instead of moving a quoted number. The
    /// mutation that proves it moves [`RAMP_STRAIGHT`], which this constant
    /// inherits, which nothing pins, and which the `r4` ladder now rejects at its
    /// zero point (C 15.88% → 15.65%, exit 1).
    ///
    /// *A mutation that did **not** prove it, recorded because the near-miss is
    /// the finding-24 lesson repeating:* [`WISP_AMPLITUDE`] is inherited here too
    /// and moving it changes nothing on this path, because `look.wisp` is read
    /// only when `look.seeded` is set. It is a dead field for all three preserved
    /// looks and a live one for the two seeded decision panels, where the same
    /// mutation does fail (exit 1). **A mutation on a dead path is not evidence
    /// about a guard**, and the only way to tell the two apart is to run it.
    const ROUND3: Look = Look {
        palette: Palette::ROUND3,
        disc: ROUND3_DISC_RADIUS,
        converge: 0.0,
        supersample: 1,
        bundle: Bundle::Parallel,
        tone: Shoulder::PerChannel,
        core_weight: ROUND3_CORE_WEIGHT,
        haze_weight: ROUND3_HAZE_WEIGHT,
        gain: ROUND3_GAIN,
        dust: ROUND3_DUST_DEPTH,
        dust_exponent: ROUND3_DUST_EXPONENT,
        grain: ROUND3_GRAIN_AMPLITUDE,
        grain_frequency: ROUND3_GRAIN_FREQUENCY,
        glare: 0.0,
        stars: Stars::ROUND3,
        ..Look::SHIPPED
    };

    /// **Round 4's accepted sheet, exactly**, and the first panel of every
    /// round-5 decision sheet. Round 4 is a checkpoint the user accepted; a
    /// round that sweeps past it owes a re-renderable origin and not a
    /// remembered one.
    ///
    /// The palette is named explicitly and not inherited, which is the whole
    /// point: inheriting it from [`Look::SHIPPED`] is what made this control
    /// wrong for a whole round. Anything a later round moves has to be pinned
    /// here as well, and [`accepted_panel`] — asserted over every panel in the
    /// `decide` mode — is the check that says so.
    const ROUND4: Look = Look {
        palette: Palette::ROUND4,
        gain: ROUND4_GAIN,
        dust_exponent: ROUND4_DUST_EXPONENT,
        converge: 0.0,
        supersample: 1,
        ..Look::SHIPPED
    };

    /// Round 5's accepted sheet: round 6's chain with the ray bundle parallel.
    const ROUND5: Look = Look {
        converge: 0.0,
        supersample: 1,
        ..Look::SHIPPED
    };

    const SEEDED: Look = Look {
        seeded: true,
        ..Look::SHIPPED
    };

    fn driver(palette: Palette) -> Look {
        Look {
            palette,
            marks: false,
            driver: true,
            ..Look::SHIPPED
        }
    }
}

/// The render: a march through the depth stack, front to back, in linear
/// light, encoded once at the end.
fn render_look(sky: &Sky, volume: &Volume, opts: RenderOpts, look: Look) -> Pixmap {
    let (light, size) = compose(sky, volume, opts, look);
    encode(&light, sky, size, look)
}

/// Everything up to the encode: the composited linear light of the whole
/// sheet, so a mode can measure the light rather than the pixels.
fn compose(sky: &Sky, volume: &Volume, opts: RenderOpts, look: Look) -> ([Vec<f32>; 3], u32) {
    let size = opts.size.min(volume.size);
    let edge = size as usize;
    let ramp = HueRamp::shaped(look.palette, look.straight);
    let radius_px = look.disc * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let scale = f64::from(size) / f64::from(REFERENCE_SIZE);
    let pixels = edge * edge;
    let layers = look.layers.min(volume.layers.len()).max(1);

    let mut light = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // Starlight is three planes rather than one from round 4 on, because a
    // star now carries the ramp read at **its own** offset's entropy
    // ([`STAR_TINT`]) — the same measured field and the same monotone map as
    // the gas, at an authored amplitude, and at no cost in luminance.
    let mut starlight = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // Transmission of everything in front of the current layer: 1.0 is clear.
    let mut clear = vec![1.0_f32; pixels];

    // Which stars sit in which slab. A star's depth is **its own axis
    // position** — the coordinate every other mark on this plate already uses
    // — so front-to-back is file order and means that and nothing else. The
    // alternative, depth by brightness, would assert that bright is near,
    // which is not a fact about a binary.
    let mut by_layer: Vec<Vec<usize>> = vec![Vec::new(); layers];
    let mut spiked = vec![false; sky.stars.len()];
    if look.marks {
        let mut order: Vec<usize> = (0..sky.stars.len()).collect();
        order.sort_by(|left, right| {
            sky.stars[*right]
                .level
                .partial_cmp(&sky.stars[*left].level)
                .unwrap_or(core::cmp::Ordering::Equal)
                .then_with(|| sky.stars[*left].function.cmp(&sky.stars[*right].function))
        });
        for slot in order.iter().take(sky.spiked()) {
            spiked[*slot] = true;
        }
        for (index, star) in sky.stars.iter().enumerate() {
            let slab = ((star.depth * layers as f64) as usize).min(layers - 1);
            by_layer[slab].push(index);
        }
    }

    let weight = 1.0 / layers as f64;
    let per_layer_dust = look.dust / layers as f64;
    // One slab's transmission as a function of ramp position, tabulated at the
    // ramp's own resolution: `exp(−k·(1−p)^e)` is two transcendentals per pixel
    // per layer, which at eight layers over 2.44 M disc pixels is 39 M calls a
    // render and was 20% of the frame.
    let transmission: Vec<f64> = (0..HUE_LUT_LEN)
        .map(|index| {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            libm::exp(-per_layer_dust * libm::pow(1.0 - position, look.dust_exponent))
        })
        .collect();
    let spacing_px = sky.spacing() * radius_px;
    // The rim fade only exists to keep a *visible* rim from being a hard
    // circle; at the shipped crop there is no rim in the frame.
    let faded = rim_visible(look.disc);

    // The index is the depth, and it selects from three things — the volume's
    // transports, the slab's stars and the layer count — so it stays an index.
    #[allow(clippy::needless_range_loop)]
    for layer in 0..layers {
        // The ray bundle's scale at this depth. 1.0 for every slab when the
        // bundle is parallel, which is what makes round 5 reproducible.
        let ray = slab_scale(layer, layers, look.converge, look.plane);
        if look.field {
            let taps = subsample_offsets(look.supersample);
            let share = 1.0 / taps.len() as f64;
            for slot in 0..pixels {
                let (x, y) = (slot % edge, slot / edge);
                // The two samplers, written out rather than sharing a scale
                // factor of 1.0 — see [`Bundle`]. **Beyond the disc there is no
                // medium, and beyond `FOLD_RIM` there is a two-to-one
                // projection §7.16.3 forbids drawing**: a minified far slab can
                // reach past both, and where it does it contributes nothing,
                // which is what "no material there" means. Clamping to the rim
                // instead would draw the boundary fold.
                let (px, py, outside) = match look.bundle {
                    Bundle::Parallel => {
                        let px = (x as f64 + 0.5 - centre) / radius_px;
                        let py = (y as f64 + 0.5 - centre) / radius_px;
                        let radius = (px * px + py * py).sqrt();
                        (px, py, radius > 1.0)
                    }
                    Bundle::Pinhole => {
                        let px = (x as f64 + 0.5 - centre) * ray / radius_px;
                        let py = (y as f64 + 0.5 - centre) * ray / radius_px;
                        let radius = (px * px + py * py).sqrt();
                        (px, py, radius > 1.0 || (ray > 1.0 && radius > FOLD_RIM))
                    }
                };
                if outside {
                    continue;
                }
                let radius = (px * px + py * py).sqrt();
                // The slab's emission at this pixel, averaged over the taps: the
                // same measured field at four points inside one pixel, which is
                // an estimate of the same integral and not a new field.
                let mut emit = Rgb::new(0.0, 0.0, 0.0);
                let mut mean_position = 0.0_f64;
                for (ox, oy) in taps {
                    let (u, v) = match look.bundle {
                        Bundle::Parallel => volume.source(layer, x as f64 + ox, y as f64 + oy),
                        Bundle::Pinhole => volume.source(
                            layer,
                            centre + (x as f64 + ox - centre) * ray,
                            centre + (y as f64 + oy - centre) * ray,
                        ),
                    };
                    let t = axis_at(u, v);
                    let mut bright = if look.driver {
                        0.5
                    } else {
                        sky.field.bright_at(t)
                    };
                    if look.seeded {
                        bright *= seeded_wisp(sky.wisp, u, v, layer, look.wisp);
                    }
                    let position = sky.stretch.position(sky.field.entropy_at_axis(t));
                    mean_position += share * position;
                    emit = emit + ramp.at(position).scale(share * bright);
                }
                let position = mean_position;
                let fade = if faded { rim_fade(radius) } else { 1.0 };
                let emit = emit.scale(weight * look.gain * fade);
                let transmitted = f64::from(clear[slot]);
                light[0][slot] += (emit.r * transmitted) as f32;
                light[1][slot] += (emit.g * transmitted) as f32;
                light[2][slot] += (emit.b * transmitted) as f32;
                if !look.driver {
                    // Dust is the low-entropy end of the same field: cold,
                    // dense material that absorbs rather than emits. With a
                    // depth order in hand it attenuates what is *behind* it,
                    // which is the extinction §7.16.3 cut for want of one.
                    let index = ((position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64) as usize)
                        .min(HUE_LUT_LEN - 1);
                    clear[slot] = (transmitted * transmission[index]) as f32;
                }
            }
        }
        if look.marks {
            // A mark's colour: white taken `star_tint` of the way toward the
            // ramp at **its own** axis position's entropy. Unit luminance
            // either way, so this cannot move a magnitude (§7.16.4).
            let tint = |t: f64| -> Rgb {
                if look.stars.tint <= 0.0 {
                    return Rgb::new(1.0, 1.0, 1.0);
                }
                let position = sky.stretch.position(sky.field.entropy_at_axis(t));
                Rgb::new(1.0, 1.0, 1.0).mix(ramp.at(position), look.stars.tint)
            };
            // The thunk cluster and the entry accent sit in the volume too,
            // at their own axis positions — an import table is a regular
            // table, and it reads as an open cluster wherever the depth order
            // puts it (§7.8's mark row, inherited).
            for (t, point) in &sky.thunks {
                if ((t * layers as f64) as usize).min(layers - 1) != layer {
                    continue;
                }
                splat_core(
                    &mut starlight,
                    edge,
                    centre + point.0 * radius_px,
                    centre + point.1 * radius_px,
                    THUNK_RADIUS_PX * scale,
                    tint(*t).scale(THUNK_LIGHT),
                    &clear,
                );
            }
            if let Some(t) = sky.entry {
                if ((t * layers as f64) as usize).min(layers - 1) == layer {
                    let (x, y) = sky.projection.place(MARK_ADVECTION, t, (0.5, 0.5));
                    let (cx, cy) = (centre + x * radius_px, centre + y * radius_px);
                    let colour = tint(t);
                    splat_core(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        CORE_RADIUS_PX * scale,
                        colour.scale(ENTRY_LIGHT),
                        &clear,
                    );
                    for ray in 0..8 {
                        let angle = core::f64::consts::PI * f64::from(ray) / 4.0;
                        splat_ray(
                            &mut starlight,
                            edge,
                            cx,
                            cy,
                            angle,
                            ENTRY_RAY_PX * scale,
                            SPIKE_WIDTH_PX * scale,
                            colour.scale(ENTRY_LIGHT * 0.35),
                            &clear,
                        );
                    }
                }
            }
            for index in &by_layer[layer] {
                let star = sky.stars[*index];
                let cx = centre + star.at.0 * radius_px;
                let cy = centre + star.at.1 * radius_px;
                let colour = tint(star.depth);
                let core_light = CORE_LIGHT_LOW
                    + (CORE_LIGHT_HIGH - CORE_LIGHT_LOW)
                        * libm::pow(star.level, look.stars.core_exponent);
                let halo_px = (spacing_px
                    * (HALO_SPACING_LOW
                        + (look.stars.spacing_high - HALO_SPACING_LOW)
                            * libm::pow(star.level, HALO_EXPONENT)))
                .clamp(HALO_MIN_PX * scale, look.stars.max_px * scale);
                splat_core(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    look.stars.core_px * scale,
                    colour.scale(core_light),
                    &clear,
                );
                splat_halo(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    halo_px,
                    colour.scale(core_light * look.stars.halo_share),
                    &clear,
                    look.stars,
                );
                if spiked[*index] {
                    splat_vanes(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        halo_px * SPIKE_REACH,
                        SPIKE_WIDTH_PX * scale,
                        colour.scale(core_light * SPIKE_SHARE),
                        &clear,
                    );
                }
            }
        }
    }

    // The haze: two blurs of the composited gas, spreading light that has
    // already been absorbed on its way out. Marks are added after it, so a
    // star stays a point.
    if look.field {
        for lane in &mut light {
            let mut summed: Vec<f32> = lane.iter().map(|v| (look.core_weight as f32) * v).collect();
            for (sigma, weight) in HAZE {
                let mut blurred = lane.clone();
                blur(&mut blurred, edge, sigma * scale);
                let weight = (weight * look.haze_weight) as f32;
                for slot in 0..pixels {
                    summed[slot] += weight * blurred[slot];
                }
            }
            *lane = summed;
        }
    }

    if look.marks {
        for (lane, plane) in light.iter_mut().zip(&starlight) {
            for slot in 0..pixels {
                lane[slot] += plane[slot];
            }
        }
    }

    if look.glare > 0.0 {
        add_glare(&mut light, edge, scale, look.glare);
    }

    (light, size)
}

/// The veiling glare: a broad, faint halo around everything bright, from
/// scatter in the optics.
///
/// **This is a photographic effect and not a datum, and §7.2.1 is the reason it
/// has to be said out loud**: every real telescope image has one, and its
/// absence is a strong "this was computed" cue, but nothing about the binary is
/// in it. It is declared in §7.16's *Authored* list beside the black ground and
/// the vignette. It is a blur of the sheet's *own* light above a knee, so like
/// the haze it spreads measured light and adds no structure of its own — and it
/// is kept faint enough to move no ordering, which is measured rather than
/// asserted: the Spearman rank correlation between the field and the final
/// luminance is reported with the glare and without it.
fn add_glare(light: &mut [Vec<f32>; 3], edge: usize, scale: f64, weight: f64) {
    let pixels = edge * edge;
    let mut excess = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // The knee is taken on **luminance** and applied as a scale to the colour,
    // so the glare of a rust-coloured region is rust-coloured and the knee
    // itself introduces no hue shift.
    for slot in 0..pixels {
        let colour = Rgb::new(
            f64::from(light[0][slot]),
            f64::from(light[1][slot]),
            f64::from(light[2][slot]),
        );
        let luma = colour.luma();
        if luma <= GLARE_KNEE {
            continue;
        }
        let share = (luma - GLARE_KNEE) / luma;
        excess[0][slot] = (colour.r * share) as f32;
        excess[1][slot] = (colour.g * share) as f32;
        excess[2][slot] = (colour.b * share) as f32;
    }
    for (lane, plane) in light.iter_mut().zip(&mut excess) {
        blur(plane, edge, GLARE_SIGMA * scale);
        for slot in 0..pixels {
            lane[slot] += (weight as f32) * plane[slot];
        }
    }
}

/// The rim fade, as a fraction of the disc radius.
fn rim_fade(radius: f64) -> f64 {
    if radius <= RIM_FADE {
        return 1.0;
    }
    let t = ((1.0 - radius) / (1.0 - RIM_FADE)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The seeded fallback: fractal value noise in **material** coordinates, so it
/// is carried by the flow rather than pinned to the canvas, with a different
/// phase per layer so the stack reads as a volume.
///
/// **This is not a measurement and the document says so** (§7.2.1 corollary 1,
/// and the declaration written into §7.16 this round). It is multiplicative
/// and clamped at zero, so like the orrery's `"churn"` it can shade a cloud
/// and cannot invent one: where the bytes are dark it stays dark. What it
/// changes is the *finest structural band*, which is exactly the band the
/// corollary is about, and that is why it is declared rather than merely
/// disclosed in a comment.
fn seeded_wisp(noise: Noise, u: f64, v: f64, layer: usize, amplitude: f64) -> f64 {
    let shift = WISP_LAYER_SHIFT * layer as f64;
    let sum = noise.fbm(u + shift, v - shift, WISP_FREQUENCY, WISP_OCTAVES);
    let lifted = (0.5 + amplitude * sum).clamp(0.0, 2.0);
    libm::pow(lifted, WISP_EXPONENT)
}

/// The plate's own ground (§11.11.5): the black sky, its grain and its
/// vignette, with every mark and the whole emission field suppressed.
fn render_ground(sky: &Sky, opts: RenderOpts, look: Look) -> Pixmap {
    let edge = opts.size as usize;
    let light = [
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
    ];
    encode(&light, sky, opts.size, look)
}

/// The filmic shoulder, `1 − exp(−exposure · x)`, applied the way round 4
/// applies it.
///
/// [`Shoulder::Luminance`] is the round-4 chain and the argument for it is
/// arithmetic rather than taste. The curve is applied **once**, to Rec. 709
/// luminance; the chroma is then re-applied at full strength by scaling the
/// colour's own unit-luminance direction back up to the new luminance. Two
/// properties follow and both matter here:
///
/// * **The output luminance is exactly `shoulder(input luminance)`.** So the
///   final luminance is a strictly monotone function of the composited light,
///   and — because the ramp LUT is normalised to unit luminance — of the
///   emission field itself, whatever hue the pixel has. Round 3's per-channel
///   curve did **not** have this property: a cyan pixel and a rust pixel
///   carrying the same field value came out at different luminance, because the
///   curve is nonlinear and their channel splits differ. So this change
///   *strengthens* §7.16.4's ordering rather than costing anything against it,
///   which the measured Spearman correlations confirm.
/// * **Hue is preserved until the display cannot hold it.** A unit-luminance
///   colour whose largest channel is `c` can be shown at luminance `y` only
///   while `y·c ≤ 1`; past that something must give. The minimum concession is
///   taken — mix toward equal-energy white by exactly the amount that brings
///   the largest channel to 1.0, in closed form, one division — so a bright
///   pixel desaturates only as far as the gamut forces and not as far as a
///   concave curve happens to push it. At the very top of the scale the sRGB
///   gamut *is* a single white point, so a fully exposed pixel is still white;
///   what changes is that this is now the last resort instead of the default.
fn shoulder(colour: Rgb, mode: Shoulder) -> Rgb {
    match mode {
        Shoulder::PerChannel => {
            let curve = |channel: f64| 1.0 - libm::exp(-EXPOSURE * channel.max(0.0));
            Rgb::new(curve(colour.r), curve(colour.g), curve(colour.b))
        }
        Shoulder::Luminance => {
            let luma = colour.luma();
            if !luma.is_finite() || luma <= 1e-9 {
                return Rgb::new(0.0, 0.0, 0.0);
            }
            let exposed = 1.0 - libm::exp(-EXPOSURE * luma);
            let unit = colour.scale(1.0 / luma);
            let peak = unit.r.max(unit.g).max(unit.b);
            let keep = if peak > 1.0 + 1e-12 {
                ((1.0 / exposed - 1.0) / (peak - 1.0)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let mix = |channel: f64| exposed * (1.0 - keep + keep * channel);
            Rgb::new(mix(unit.r), mix(unit.g), mix(unit.b))
        }
    }
}

/// Add the ground, apply the shoulder, encode once (§7.4.4).
fn encode(light: &[Vec<f32>; 3], sky: &Sky, size: u32, look: Look) -> Pixmap {
    let edge = size as usize;
    let encoder = SrgbEncoder::new();
    let mut pixmap = Pixmap::new(size, size).expect("a square canvas");
    let pixels = pixmap.pixels_mut();
    let centre = 0.5 * f64::from(size);
    let half = 0.5 * f64::from(size);
    for y in 0..edge {
        let py = (y as f64 + 0.5 - centre) / half;
        for x in 0..edge {
            let px = (x as f64 + 0.5 - centre) / half;
            let grain = look.grain
                * (0.5
                    + 0.5
                        * sky.grain.fbm(
                            (x as f64) / f64::from(size),
                            (y as f64) / f64::from(size),
                            look.grain_frequency,
                            2,
                        ));
            let vignette = vignette_at(px, py);
            let slot = y * edge + x;
            let ground = grain * vignette;
            let lit = Rgb::new(
                f64::from(light[0][slot]).max(0.0) * vignette + ground,
                f64::from(light[1][slot]).max(0.0) * vignette + ground,
                f64::from(light[2][slot]).max(0.0) * vignette + ground,
            );
            let [r, g, b] = encoder.encode_rgb(shoulder(lit, look.tone));
            pixels[slot] = tiny_skia::ColorU8::from_rgba(r, g, b, 255).premultiply();
        }
    }
    pixmap
}

/// The cubic vignette, in canvas coordinates where 1.0 is half the edge.
fn vignette_at(x: f64, y: f64) -> f64 {
    let radius = ((x * x + y * y) / 2.0).sqrt().clamp(0.0, 1.0);
    1.0 - VIGNETTE_DEPTH * radius * radius * radius
}

/// Three box passes, which is a Gaussian to within a percent and is `O(1)` per
/// pixel whatever the radius — the wide haze is 46 px at the reference canvas
/// and a direct kernel there is 277 taps.
///
/// Accumulated through an `f64` prefix sum per row and per column rather than
/// a running add-and-subtract, so the result does not depend on how far along
/// the row the window has travelled (§10 mechanism 3).
fn blur(plane: &mut [f32], edge: usize, sigma: f64) {
    if sigma <= 0.0 || !sigma.is_finite() || edge == 0 {
        return;
    }
    // Radius of the three box passes whose composition has this sigma.
    let radius = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) * 0.5)
        .round()
        .max(1.0) as usize;
    let mut scratch = vec![0.0_f32; plane.len()];
    for _ in 0..3 {
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
    }
}

/// One box pass along the rows, edges extended.
fn box_pass_rows(source: &[f32], target: &mut [f32], edge: usize, radius: usize) {
    let mut prefix = vec![0.0_f64; edge + 1];
    for y in 0..edge {
        let row = &source[y * edge..(y + 1) * edge];
        prefix[0] = 0.0;
        for x in 0..edge {
            prefix[x + 1] = prefix[x] + f64::from(row[x]);
        }
        let total = prefix[edge];
        for x in 0..edge {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(edge);
            // Edge extension: the samples off each end repeat the end value.
            let left = (radius - (x - lo)) as f64 * f64::from(row[0]);
            let right = ((x + radius + 1) - hi) as f64 * f64::from(row[edge - 1]);
            let inside = prefix[hi] - prefix[lo];
            let _ = total;
            target[y * edge + x] = ((left + inside + right) / (2 * radius + 1) as f64) as f32;
        }
    }
}

fn transpose(source: &[f32], target: &mut [f32], edge: usize) {
    for y in 0..edge {
        for x in 0..edge {
            target[x * edge + y] = source[y * edge + x];
        }
    }
}

/// A star core: an analytic Gaussian, written into the additive plane and
/// **attenuated by the column of dust in front of it** — which is what makes a
/// star sit *in* the volume rather than on top of it.
fn splat_core(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: Rgb,
    clear: &[f32],
) {
    let reach = (radius * 3.0).max(1.0);
    let sigma = radius.max(0.35);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let gain = libm::exp(-square / (2.0 * sigma * sigma)) * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// A halo: the point-spread function's wings, as a **Moffat** profile
/// `(1 + r²/σ²)^−β`, clipped to a circle and tapered to zero at its own reach —
/// the first cut stopped at 1.2% of its peak, which several hundred overlapping
/// halos turn into a visible rectangular tiling.
///
/// **The exponent is what makes a star look photographed, and round 3's was too
/// steep for the reach it was given.** A Gaussian core alone is a dot; what the
/// eye reads as a star is the broad power-law skirt around it, and the reason
/// astronomers fit Moffat rather than Gaussian is that a real PSF has far more
/// light in the wings than a Gaussian allows. Round 3 used β = 1.5 out to 2.6 σ
/// with 3% of the star's light in the halo, so at viewing size the wings were
/// under the visibility floor and every star was the same near-uniform dot.
/// Round 4 flattens β to [`HALO_BETA`], reaches to [`HALO_REACH`] σ and puts
/// [`HALO_SHARE`] of the light there. The profile is still a function of the
/// star's own statistic and of nothing else (§7.16.4's glow row).
#[allow(clippy::too_many_arguments)]
fn splat_halo(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: Rgb,
    clear: &[f32],
    shape: Stars,
) {
    let reach = radius * shape.halo_reach;
    let sigma = radius.max(0.5);
    let floor = libm::pow(1.0 + (reach * reach) / (sigma * sigma), -shape.halo_beta);
    let scale = 1.0 / (1.0 - floor);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let falloff = libm::pow(1.0 + square / (sigma * sigma), -shape.halo_beta);
        let gain = scale * (falloff - floor) * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// Four diffraction vanes — a cross, as a four-vane spider throws it.
#[allow(clippy::too_many_arguments)]
fn splat_vanes(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    width: f64,
    light: Rgb,
    clear: &[f32],
) {
    for vane in 0..4 {
        let angle = core::f64::consts::FRAC_PI_2 * f64::from(vane);
        splat_ray(plane, edge, cx, cy, angle, reach, width, light, clear);
    }
}

/// One ray: a line of light that fades along its length and across its width.
#[allow(clippy::too_many_arguments)]
fn splat_ray(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    angle: f64,
    reach: f64,
    width: f64,
    light: Rgb,
    clear: &[f32],
) {
    let (ux, uy) = (libm::cos(angle), libm::sin(angle));
    let sigma = width.max(0.4);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let along = dx * ux + dy * uy;
        if along < 0.0 || along > reach {
            return;
        }
        let across = dx * -uy + dy * ux;
        let slot = y * edge + x;
        let taper = 1.0 - along / reach;
        let falloff = libm::exp(-(across * across) / (2.0 * sigma * sigma));
        let gain = falloff * taper * taper * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// Walk the pixels of a box around a centre, handing each its offset.
fn for_box(
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    mut visit: impl FnMut(usize, usize, f64, f64),
) {
    if !cx.is_finite() || !cy.is_finite() || !reach.is_finite() {
        return;
    }
    let low_x = (cx - reach).floor().max(0.0) as usize;
    let low_y = (cy - reach).floor().max(0.0) as usize;
    let high_x = ((cx + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    let high_y = ((cy + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    for y in low_y..=high_y.max(low_y) {
        if y >= edge {
            break;
        }
        for x in low_x..=high_x.max(low_x) {
            if x >= edge {
                break;
            }
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            visit(x, y, dx, dy);
        }
    }
}

// ===========================================================================
// §7.16.6's join test, and the third condition round 1 needed
// ===========================================================================

/// Patches the disc is partitioned into (§7.16.6).
const PATCHES: usize = 64;

/// Patches across the square the disc is unrolled onto — 8 × 8 = 64, equal in
/// area because Shirley–Chiu is (§7.8 stage 4).
const PATCH_SIDE: usize = 8;

/// The bar condition A has to clear, in sRGB code values (§7.16.6).
const JOIN_BAR: f64 = 6.0;

/// The margin condition B has to clear, in points of variance share.
const WIRING_MARGIN: f64 = 25.0;

/// The ceiling condition C has to stay under, in percent of the disc.
///
/// **Placed after measuring both populations, which is stated rather than
/// hidden**: the four rejected round-1 emission fields score 59.88 / 72.80 /
/// 83.36 / 90.49% and this round's score 27–35%, so 45 is the midpoint of a
/// gap with nothing in it. A bar chosen before either measurement would have
/// been a guess, and the round-1 renders are exactly the control that makes
/// the choice checkable — the condition has to fail them, and does, by 15 to
/// 45 points.
const PLATEAU_CEILING: f64 = 45.0;

/// A pixel carrying at least this many sRGB codes of luminance is lit.
///
/// Four times the two-code floor: a pixel a reader can see *and* see into.
const LIT_CODES: f64 = 8.0;

/// A neighbourhood spanning less than this many sRGB codes is flat.
///
/// The project's own visibility floor, twice over: §11.11.1's ink definition
/// and §7.7's optics comparison both count a pixel as moved at **2 codes**.
const PLATEAU_CODES: f64 = 2.0;

/// Reference luminance every patch is renormalised to, in linear light — the
/// light the ramp's own Oklch lightness sits at, so the render's numbers are
/// on the scale §7.16.6's calibration table was measured on.
const PATCH_LUMINANCE: f64 = RAMP_LIGHTNESS * RAMP_LIGHTNESS * RAMP_LIGHTNESS;

/// Which patch each pixel belongs to, or `-1` outside the disc.
///
/// **Round 4's crop changes what this can see, and it is reported rather than
/// absorbed.** §7.16.6 partitions *the disc* into 64 equal-area patches, and
/// round 3's disc was wholly inside the frame, so all 64 were measurable. At
/// [`DISC_RADIUS`] 0.75 the frame is inside the disc instead, so the patches
/// near the rim are partly or wholly off-canvas: the conditions are computed
/// over the patches that survive, and condition A's `patches` column is the
/// count. Every round-4 gate figure is therefore quoted twice — once on the
/// shipped crop and once at round 3's geometry — so the crop's effect on the
/// instrument is separable from its effect on the picture.
fn patch_map(size: u32, disc: f64) -> Vec<i16> {
    let edge = size as usize;
    let radius_px = disc * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let mut map = vec![-1_i16; edge * edge];
    for y in 0..edge {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        for x in 0..edge {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            if px * px + py * py > 1.0 {
                continue;
            }
            let (u, v) = from_disc(px, py);
            let cell_u = ((u * PATCH_SIDE as f64) as usize).min(PATCH_SIDE - 1);
            let cell_v = ((v * PATCH_SIDE as f64) as usize).min(PATCH_SIDE - 1);
            map[y * edge + x] = (cell_v * PATCH_SIDE + cell_u) as i16;
        }
    }
    map
}

/// The inked mask: §11.11.5's definition, two sRGB codes of Rec.709 luminance
/// from the plate's own ground at the same pixel.
fn inked(plate: &Pixmap, ground: &Pixmap) -> Vec<bool> {
    let left = flatness::luma_plane(plate);
    let right = flatness::luma_plane(ground);
    left.iter()
        .zip(&right)
        .map(|(a, b)| (a - b).abs() >= flatness::INK_CODES)
        .collect()
}

/// Condition A: the decider.
#[derive(Debug, Clone, Copy)]
struct ConditionA {
    median: f64,
    median_code_space: f64,
    patches: usize,
    ink: f64,
}

fn condition_a(plate: &Pixmap, ground: &Pixmap, patches: &[i16]) -> ConditionA {
    let pixels = plate.pixels();
    let mask = inked(plate, ground);
    let mut linear = vec![[0.0_f64; 3]; PATCHES];
    let mut coded = vec![[0.0_f64; 3]; PATCHES];
    let mut counts = vec![0_u64; PATCHES];
    let mut disc = 0_u64;
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 {
            continue;
        }
        disc += 1;
        if !mask[slot] {
            continue;
        }
        let pixel = pixels[slot].demultiply();
        let index = *patch as usize;
        let channels = [
            f64::from(pixel.red()) / 255.0,
            f64::from(pixel.green()) / 255.0,
            f64::from(pixel.blue()) / 255.0,
        ];
        for lane in 0..3 {
            linear[index][lane] += srgb_to_linear(channels[lane]);
            coded[index][lane] += channels[lane] * 255.0;
        }
        counts[index] += 1;
    }

    let mut colours: Vec<[f64; 3]> = Vec::new();
    let mut coded_colours: Vec<[f64; 3]> = Vec::new();
    for index in 0..PATCHES {
        if counts[index] == 0 {
            continue;
        }
        let count = counts[index] as f64;
        let mean = Rgb::new(
            linear[index][0] / count,
            linear[index][1] / count,
            linear[index][2] / count,
        );
        let luminance = mean.luma();
        if luminance > 0.0 {
            let scaled = mean.scale(PATCH_LUMINANCE / luminance).to_srgb();
            colours.push([
                255.0 * scaled.r.clamp(0.0, 1.0),
                255.0 * scaled.g.clamp(0.0, 1.0),
                255.0 * scaled.b.clamp(0.0, 1.0),
            ]);
        }
        let mean_code = Rgb::new(
            coded[index][0] / count,
            coded[index][1] / count,
            coded[index][2] / count,
        );
        let code_luma = mean_code.luma();
        if code_luma > 0.0 {
            let reference = 255.0
                * Rgb::new(PATCH_LUMINANCE, PATCH_LUMINANCE, PATCH_LUMINANCE)
                    .to_srgb()
                    .r;
            let factor = reference / code_luma;
            coded_colours.push([
                (mean_code.r * factor).clamp(0.0, 255.0),
                (mean_code.g * factor).clamp(0.0, 255.0),
                (mean_code.b * factor).clamp(0.0, 255.0),
            ]);
        }
    }

    ConditionA {
        median: median_pairwise(&colours),
        median_code_space: median_pairwise(&coded_colours),
        patches: colours.len(),
        ink: if disc == 0 {
            0.0
        } else {
            mask.iter()
                .zip(patches)
                .filter(|(is_ink, patch)| **is_ink && **patch >= 0)
                .count() as f64
                / disc as f64
        },
    }
}

/// The median of every pairwise Euclidean distance in a set of colours.
fn median_pairwise(colours: &[[f64; 3]]) -> f64 {
    if colours.len() < 2 {
        return 0.0;
    }
    let mut distances = Vec::with_capacity(colours.len() * (colours.len() - 1) / 2);
    for (index, left) in colours.iter().enumerate() {
        for right in &colours[index + 1..] {
            let (dr, dg, db) = (left[0] - right[0], left[1] - right[1], left[2] - right[2]);
            distances.push((dr * dr + dg * dg + db * db).sqrt());
        }
    }
    distances.sort_by(|left, right| {
        left.partial_cmp(right)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let middle = distances.len() / 2;
    if distances.len() % 2 == 0 {
        0.5 * (distances[middle - 1] + distances[middle])
    } else {
        distances[middle]
    }
}

/// The chroma below which a pixel's **hue is not a measurement of anything**,
/// in Oklch.
///
/// Round 4's palette is a third of round 3's at its cool end and its tone chain
/// puts far more of the disc in the shadows, and condition B reads the hue of
/// every inked pixel off the finished 8-bit sheet. A pixel at chroma 0.005 has
/// its hue decided by the last bit of two sRGB channels: the statistic is still
/// computed, and what it measures there is quantisation. §11.8.1 rule 5's
/// instruction is to **state the metric's domain and then measure inside it**
/// rather than to widen the bar, so B is reported twice — as §7.16.6 defines it
/// over every inked pixel, and over the pixels where hue exists — with the
/// permuted control measured the same way both times.
///
/// 0.02 is a quarter of the reference photographs' median chroma and a seventh
/// of this ramp's warm end.
const HUE_FLOOR: f64 = 0.02;

/// Condition B: the between-patch variance share of the hue channel, read as a
/// signed delta from the ramp's red end so the ramp's 170° arc is a monotone
/// scalar with no wrap in it.
fn condition_b(plate: &Pixmap, ground: &Pixmap, patches: &[i16]) -> f64 {
    condition_b_above(plate, ground, patches, 0.0)
}

/// Condition B restricted to pixels of at least `floor` Oklch chroma — see
/// [`HUE_FLOOR`].
fn condition_b_above(plate: &Pixmap, ground: &Pixmap, patches: &[i16], floor: f64) -> f64 {
    let pixels = plate.pixels();
    let mask = inked(plate, ground);
    let mut sums = vec![0.0_f64; PATCHES];
    let mut counts = vec![0.0_f64; PATCHES];
    let mut values: Vec<(usize, f64)> = Vec::new();
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 || !mask[slot] {
            continue;
        }
        let pixel = pixels[slot].demultiply();
        let srgb = palette::Srgb::new(
            f64::from(pixel.red()) / 255.0,
            f64::from(pixel.green()) / 255.0,
            f64::from(pixel.blue()) / 255.0,
        );
        let oklch = palette::Oklch::<f64>::from_color_unclamped(srgb);
        if oklch.chroma < floor {
            continue;
        }
        let hue = exeviz_render::palette::signed_hue_delta(RAMP_HUE_LOW, oklch.hue.into_degrees());
        let index = *patch as usize;
        sums[index] += hue;
        counts[index] += 1.0;
        values.push((index, hue));
    }
    if values.len() < 2 {
        return 0.0;
    }
    let grand: f64 = sums.iter().sum::<f64>() / counts.iter().sum::<f64>();
    let between: f64 = (0..PATCHES)
        .filter(|index| counts[*index] > 0.0)
        .map(|index| {
            let mean = sums[index] / counts[index];
            counts[index] * (mean - grand) * (mean - grand)
        })
        .sum();
    let total: f64 = values
        .iter()
        .map(|(_, value)| (value - grand) * (value - grand))
        .sum();
    if total <= 0.0 {
        return 0.0;
    }
    100.0 * between / total
}

/// Condition C: the share of the **lit** disc lying in flat plateaus.
///
/// A pixel is flat when the span of Rec.709 luminance over its 3 × 3
/// neighbourhood is under [`PLATEAU_CODES`], which is the difference this
/// document already treats as the boundary of what a reader can see. A span
/// rather than a gradient magnitude on purpose: a smooth ramp has a small
/// gradient and is not posterised, and posterisation *is* a neighbourhood in
/// which nothing happens next to an edge where everything does.
///
/// Two choices in it, and both were forced by measuring the first version:
///
/// * **Measured on the emission field alone**, with every mark suppressed. A
///   star field adds local variation over the whole sheet, and on the round-1
///   renders it masked the defect the condition exists to catch — the same
///   four sheets score 33–59% with their marks on and 60–90% with them off.
///   Marks cannot cure a posterised field and are not allowed to hide it.
/// * **Over lit pixels only**, a pixel counting as lit at [`LIT_CODES`]. Dark
///   sky is flat in *every* render, posterised or not, so counting it measures
///   the exposure rather than the picture; and §11.11.3's finding is exactly
///   that the defect is "a flat field **where the plate claimed data was**".
///
/// Returns `(lit share, whole-disc share, lit fraction)`, all in percent, so
/// the restriction can be read as well as applied.
fn condition_c(plate: &Pixmap, patches: &[i16]) -> (f64, f64, f64) {
    let luminance = flatness::luma_plane(plate);
    let edge = plate.width() as usize;
    let (mut flat_lit, mut lit) = (0_u64, 0_u64);
    let (mut flat_all, mut counted) = (0_u64, 0_u64);
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 {
            continue;
        }
        let (x, y) = (slot % edge, slot / edge);
        if x == 0 || y == 0 || x + 1 >= edge || y + 1 >= edge {
            continue;
        }
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for dy in 0..3 {
            for dx in 0..3 {
                let value = luminance[(y + dy - 1) * edge + (x + dx - 1)];
                low = low.min(value);
                high = high.max(value);
            }
        }
        let flat = high - low < PLATEAU_CODES;
        counted += 1;
        if flat {
            flat_all += 1;
        }
        if luminance[slot] >= LIT_CODES {
            lit += 1;
            if flat {
                flat_lit += 1;
            }
        }
    }
    if counted == 0 {
        return (0.0, 0.0, 0.0);
    }
    (
        100.0 * flat_lit as f64 / lit.max(1) as f64,
        100.0 * flat_all as f64 / counted as f64,
        100.0 * lit as f64 / counted as f64,
    )
}

// ===========================================================================
// Round 4's own instruments: the ordering, the highlight, and the crop's cost
// ===========================================================================

/// Round 4's ladder: one change at a time from round 3's sheet to **whatever is
/// shipped**, which was round 4's sheet when it was written and is round 6's now.
///
/// It exists because the round's whole method is that the later changes may be
/// unnecessary once the earlier ones land, and the only way to know is to look
/// at each rung. Every rung is a render, so the notes' claims about which
/// change did what are re-measurable rather than remembered.
///
/// **And that last sentence was half false, which building finding 29's guard is
/// what found.** Only `r0-round3` and `r1-luminance` are round 3's chain; every
/// rung above them is assembled from the *current* constants — `Chain::SHIPPED`,
/// `Palette::SHIPPED`, [`CORE_WEIGHT`], [`DISC_RADIUS`], [`Stars::SHIPPED`],
/// [`GRAIN_AMPLITUDE`] — so rounds 5 and 6 moved them, and at 1024² on `kernel32`
/// the walk now reads 15.88 / 15.49 / 14.91 / 14.36 / 12.98 / 27.01 / 23.64 /
/// 17.62 / **16.12** where round 4's notes recorded 15.88 / 15.49 / 16.93 / 16.52
/// / 15.22 / 30.14 / 27.29 / 23.66 / **21.40**. Neither set is wrong: the last
/// rung is the shipped sheet, and 21.40 → 16.12 at 1024² is round 5's
/// intermittency, the same move [`Chain`] documents. What was wrong is the claim
/// that the archived figures are the ones this mode re-measures. The two
/// preserved rungs reproduce exactly, which is how the drift is visible at all,
/// and all nine are now in [`PRESERVED_PANELS`] with the two failure messages
/// distinguished: `r0` must never move, r2–r8 move when the plate does and oblige
/// a re-recording.
fn round4_ladder() -> Vec<(&'static str, Chain, Look)> {
    let r3 = Chain {
        exponent: ROUND3_EXPONENT,
        floor: 0.0,
    };
    let lifted = Chain::SHIPPED;
    let step1 = Look {
        tone: Shoulder::Luminance,
        ..Look::ROUND3
    };
    // The exponent and the gain are **one** decision and go on one rung: the
    // exponent decides where the field's own distribution sits and the gain
    // decides how far into the shoulder it is driven, and changing either alone
    // measures nothing about the picture.
    let step2 = Look {
        gain: EMISSION_GAIN,
        ..step1
    };
    let step3 = Look {
        palette: Palette::SHIPPED,
        ..step2
    };
    let step4 = Look {
        core_weight: CORE_WEIGHT,
        haze_weight: HAZE_WEIGHT,
        ..step3
    };
    let step5 = Look {
        disc: DISC_RADIUS,
        ..step4
    };
    let step6 = Look {
        stars: Stars::SHIPPED,
        ..step5
    };
    let step7 = Look {
        grain: GRAIN_AMPLITUDE,
        grain_frequency: GRAIN_FREQUENCY,
        ..step6
    };
    vec![
        ("r0-round3", r3, Look::ROUND3),
        ("r1-luminance", r3, step1),
        ("r2-midtones", lifted, step2),
        ("r3-palette", lifted, step3),
        ("r4-sharper", lifted, step4),
        ("r5-fullbleed", lifted, step5),
        ("r6-stars", lifted, step6),
        ("r7-grain", lifted, step7),
        ("r8-glare", lifted, Look::SHIPPED),
    ]
}

/// Rec. 709 luminance of a composed linear-light frame.
fn luma_of(light: &[Vec<f32>; 3]) -> Vec<f64> {
    (0..light[0].len())
        .map(|slot| {
            Rgb::new(
                f64::from(light[0][slot]),
                f64::from(light[1][slot]),
                f64::from(light[2][slot]),
            )
            .luma()
        })
        .collect()
}

/// A strided sample of the pixels inside the disc *and* inside the canvas.
///
/// Strided because the statistic taken on it is a rank correlation, which wants
/// a sort: every third pixel each way is 271 k samples at 2048², which is a
/// distribution and not a picture.
fn disc_pixels(size: u32, disc: f64) -> Vec<usize> {
    let edge = size as usize;
    let radius_px = disc * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let mut out = Vec::new();
    let mut y = 1_usize;
    while y + 1 < edge {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        let mut x = 1_usize;
        while x + 1 < edge {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            if px * px + py * py <= 1.0 {
                out.push(y * edge + x);
            }
            x += 3;
        }
        y += 3;
    }
    out
}

/// Fractional ranks of a sample, ties averaged.
fn ranks(values: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| {
        values[*a]
            .partial_cmp(&values[*b])
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let mut out = vec![0.0_f64; values.len()];
    let mut index = 0_usize;
    while index < order.len() {
        let mut end = index + 1;
        while end < order.len()
            && values[order[end]].total_cmp(&values[order[index]]) == core::cmp::Ordering::Equal
        {
            end += 1;
        }
        let mean = 0.5 * ((index + end - 1) as f64);
        for slot in &order[index..end] {
            out[*slot] = mean;
        }
        index = end;
    }
    out
}

/// **The measurement §7.16.4's surviving claim asks for**: the Spearman rank
/// correlation between the volume integral and the sheet's luminance.
///
/// §7.16.4's brightness row says brightness is the orrery's tone field, and
/// round 2 corrected "bin for bin" to *the ordering*. Round 3 asserted that
/// every step of its chain was monotone and did not measure the composite,
/// which is rule 1's own lesson one level down — the per-pixel steps are
/// monotone and **the haze is not**, because a blur is a spatial average and a
/// dark pixel beside a bright filament comes out brighter than a dark pixel in
/// the middle of a dark region. So the number was never 1.000 and this reports
/// what it actually is, stage by stage, with round 4's glare among the stages
/// so that its cost is visible beside the haze's rather than argued about.
fn spearman_at(left: &[f64], right: &[f64], slots: &[usize]) -> f64 {
    let a: Vec<f64> = slots.iter().map(|slot| left[*slot]).collect();
    let b: Vec<f64> = slots.iter().map(|slot| right[*slot]).collect();
    pearson(&ranks(&a), &ranks(&b))
}

/// The highlight's colour and structure: mean sRGB saturation of the brightest
/// luminance decile, and the share of that decile whose 3 × 3 luminance
/// neighbourhood spans under [`PLATEAU_CODES`].
///
/// The pair that identifies a bleached highlight, and the reason round 4 needed
/// its own instrument: the literal share of the disc at 254 or above is **0.00 –
/// 0.01%** on three of round 3's four subjects, so a clipping counter would have
/// reported no defect at all on the sheet whose right lobe is a featureless
/// white slab. What is wrong there is not that the codes ran out; it is that a
/// concave curve applied per channel took the colour out (`sat@top` 0.032
/// against 0.547 at the median) and compressed the structure below visibility
/// (88.8% of the decile flat) while staying under the maximum.
fn highlight_colour(plate: &Pixmap, slots: &[usize]) -> (f64, f64) {
    let luminance = flatness::luma_plane(plate);
    let edge = plate.width() as usize;
    let mut sorted: Vec<f64> = slots.iter().map(|slot| luminance[*slot]).collect();
    if sorted.is_empty() {
        return (0.0, 0.0);
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let knee = sorted[((0.90 * (sorted.len() - 1) as f64) as usize).min(sorted.len() - 1)];
    let pixels = plate.pixels();
    let (mut saturation, mut flat, mut count) = (0.0_f64, 0_u64, 0_u64);
    for slot in slots {
        if luminance[*slot] < knee {
            continue;
        }
        count += 1;
        let pixel = pixels[*slot].demultiply();
        let top = pixel.red().max(pixel.green()).max(pixel.blue());
        let bottom = pixel.red().min(pixel.green()).min(pixel.blue());
        if top > 0 {
            saturation += f64::from(top - bottom) / f64::from(top);
        }
        let (x, y) = (slot % edge, slot / edge);
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for dy in 0..3 {
            for dx in 0..3 {
                let value = luminance[(y + dy - 1) * edge + (x + dx - 1)];
                low = low.min(value);
                high = high.max(value);
            }
        }
        if high - low < PLATEAU_CODES {
            flat += 1;
        }
    }
    let count = count.max(1) as f64;
    (saturation / count, 100.0 * flat as f64 / count)
}

/// The share of the unit disc a square crop of half-width `half` retains.
///
/// The crop's price in data, in closed form where there is one and by
/// quadrature where the corners cut the rim: `4·∫₀^min(half,1) min(half,
/// √(1−x²)) dx / π`.
fn disc_kept(half: f64) -> f64 {
    if half <= 0.0 {
        return 0.0;
    }
    let limit = half.min(1.0);
    let steps = 200_000_usize;
    let mut area = 0.0_f64;
    for step in 0..steps {
        let x = limit * (step as f64 + 0.5) / steps as f64;
        area += (1.0 - x * x).max(0.0).sqrt().min(half);
    }
    area *= 4.0 * limit / steps as f64;
    (area / core::f64::consts::PI).min(1.0)
}

/// The digest of each subject's **accepted round-5 sheet** at the reference
/// canvas, as a committed constant.
///
/// The second half of the review's blocker 2. The old check compared a render
/// against an in-process re-render, so it could only have caught in-process
/// nondeterminism; it never compared against round 5 at all, and the substantive
/// claim rested on a human comparing hashes outside the code. These are that
/// comparison, in the program, with a nonzero exit behind it.
///
/// They are [`digest_of`] over the archived sheets in `gallery/v2/` — which is
/// scratch and untracked, so the *numbers* are committed here and the pictures
/// are not. Regenerate with the `digest` mode if a later round intends to move
/// them, and if a later round moves them **without** intending to, this is what
/// says so.
const ACCEPTED_2048: [(&str, u64); 4] = [
    ("ls", 0xd678_d6af_19c4_ca05),
    ("kernel32", 0xe81d_71f9_ce1c_960f),
    ("bat", 0xa731_847c_d043_38a8),
    ("sparse", 0xccfb_c668_72e7_96c6),
];

/// The digest of **every preserved render this prototype quotes a number from**,
/// keyed `(subject, configuration, canvas, digest)`.
///
/// **The rule, because three rounds of repairing this one instance at a time did
/// not hold.** Blocker 1 was a preserved `Look` that had drifted; finding 19 was
/// the same defect one layer out — the repair pinned the palette and then claimed
/// a guard it had not built, so the reviewer's mutation moved condition A by two
/// codes with every mode exiting 0; finding 29 was the same defect one layer out
/// again — `Look::ROUND3` documented itself as round 3's sheet "exactly", was
/// covered by nothing, and a mutation to round 3's cool end moved the `r4`
/// ladder's zero point silently. So the rule is stated once and mechanised once:
///
/// 1. a `Look` that documents itself as reproducing a preserved sheet **pins every
///    field a later round can move** (`Look::{ROUND3, ROUND4, ROUND5}` all pin
///    `supersample` and `bundle` for this reason);
/// 2. every preserved render has a **recorded digest here**;
/// 3. every mode that prints a number from one **asserts it** — `decide` over the
///    sixteen decision panels, `r4` over the nine ladder rungs, `one` and
///    `converge` over the accepted sheet through [`ACCEPTED_2048`];
/// 4. an entry that is absent prints as **unguarded**, because "no entry" and
///    "matches" must not print the same thing.
///
/// Rule 1 is the cheap half and cannot be complete — it is a list, and the defect
/// class is a field nobody thought of. Rule 2–3 is the complete half: a drift
/// arriving through any inherited field stops the run. The mutation that shows the
/// difference moves [`WISP_AMPLITUDE`], which is inherited by all three preserved
/// looks and pinned by none of them.
///
/// The ladder's canvas is 1024², which is the size its figures are quoted at
/// (`IMPL_SUMMARY.md`'s nine-rung table); the decision panels are at 2048².
const PRESERVED_PANELS: [(&str, &str, u32, u64); 66] = [
    ("ls", "r4", 2048, 0xb711_3820_87e2_38f0),
    ("ls", "r5-honest", 2048, 0xd678_d6af_19c4_ca05),
    ("ls", "r4-seeded", 2048, 0xf455_61df_0d6d_5201),
    ("ls", "r5-seeded", 2048, 0x7250_a853_a1c7_a376),
    ("kernel32", "r4", 2048, 0x7fef_4ec5_af82_861f),
    ("kernel32", "r5-honest", 2048, 0xe81d_71f9_ce1c_960f),
    ("kernel32", "r4-seeded", 2048, 0x1e00_d5ff_9059_a812),
    ("kernel32", "r5-seeded", 2048, 0x632c_2b62_b39d_51e0),
    ("bat", "r4", 2048, 0x1881_ed9c_a3ff_7f2a),
    ("bat", "r5-honest", 2048, 0xa731_847c_d043_38a8),
    ("bat", "r4-seeded", 2048, 0xbb86_46ae_3645_6c36),
    ("bat", "r5-seeded", 2048, 0xf3c6_0f77_5832_6104),
    ("sparse", "r4", 2048, 0x9b32_848e_dbd7_4c5b),
    ("sparse", "r5-honest", 2048, 0xccfb_c668_72e7_96c6),
    ("sparse", "r4-seeded", 2048, 0x1e52_ac2b_8e08_df75),
    ("sparse", "r5-seeded", 2048, 0x9035_073d_6852_a239),
    // The nine rungs of [`round4_ladder`], at the canvas its figures are
    // quoted at. `r0-round3` and `r1-luminance` are round 3's chain and are
    // preserved; r2 upward are built from the *shipped* constants and walk to
    // whatever is shipped, so they moved when rounds 5 and 6 did — see
    // [`round4_ladder`].
    ("kernel32", "r0-round3", 1024, 0x801d_927c_b18e_5871),
    ("kernel32", "r1-luminance", 1024, 0x87b1_23de_1d18_38e4),
    ("kernel32", "r2-midtones", 1024, 0x4d0c_ae18_0f48_7fed),
    ("kernel32", "r3-palette", 1024, 0x6094_be7a_9240_4014),
    ("kernel32", "r4-sharper", 1024, 0xa997_cb60_469c_1197),
    ("kernel32", "r5-fullbleed", 1024, 0x51b7_4f80_ef24_38c7),
    ("kernel32", "r6-stars", 1024, 0x3d38_70e9_e8cf_9e73),
    ("kernel32", "r7-grain", 1024, 0xf1ae_52a6_a575_44f5),
    ("kernel32", "r8-glare", 1024, 0x9c90_7b87_d2f4_9750),
    ("bat", "r0-round3", 1024, 0x2ede_8b02_d337_9ba2),
    ("bat", "r1-luminance", 1024, 0xf7f0_2f36_2aff_046d),
    ("bat", "r2-midtones", 1024, 0x26a4_1849_d390_eab5),
    ("bat", "r3-palette", 1024, 0x1b2f_1669_7760_b4f7),
    ("bat", "r4-sharper", 1024, 0x1590_c1ca_15ce_8990),
    ("bat", "r5-fullbleed", 1024, 0x5976_1e2b_a8a1_d4b3),
    ("bat", "r6-stars", 1024, 0x8af0_5838_f616_caba),
    ("bat", "r7-grain", 1024, 0x6332_7245_1d3f_0e75),
    ("bat", "r8-glare", 1024, 0x0d00_6515_b633_6636),
    // The seven rungs of the `driver` calibration sweep, on the three subjects
    // §7.16.6 quotes. The numbers that sweep prints are checked against
    // [`CALIBRATION`] as well: a digest says the pixels have not moved and the
    // calibration says the *document* still agrees with them, and blocker 32 was
    // the second of those failing while nothing checked either.
    ("ls", "driver-c0", 2048, 0x6d17_02ed_1655_b0df),
    ("ls", "driver-c90", 2048, 0x7e47_7a41_e891_d81e),
    ("ls", "driver-c180", 2048, 0xb74a_b08d_464a_cd8b),
    ("ls", "driver-c360", 2048, 0x2637_f185_6aa2_081c),
    ("ls", "driver-c720", 2048, 0x50c2_452d_83f2_bb67),
    ("ls", "driver-c1000", 2048, 0x9c4b_6db4_1813_6683),
    ("ls", "driver-c1400", 2048, 0x9b8b_1a93_2074_240a),
    ("kernel32", "driver-c0", 2048, 0xfa1a_bb02_ce0c_9dd9),
    ("kernel32", "driver-c90", 2048, 0xc865_9b51_483a_cf7e),
    ("kernel32", "driver-c180", 2048, 0xabb7_9b12_3313_dbb2),
    ("kernel32", "driver-c360", 2048, 0x5d22_7bd4_57ba_26e4),
    ("kernel32", "driver-c720", 2048, 0xec08_2c4b_3e24_d9ec),
    ("kernel32", "driver-c1000", 2048, 0x7f4f_6ca6_3911_5f84),
    ("kernel32", "driver-c1400", 2048, 0x2b29_f5ac_68d9_4232),
    ("bat", "driver-c0", 2048, 0x0fad_0451_2226_84ba),
    ("bat", "driver-c90", 2048, 0x99fc_3a9c_476a_9403),
    ("bat", "driver-c180", 2048, 0x5a9e_c5f9_e4a8_4961),
    ("bat", "driver-c360", 2048, 0xe88c_4c03_abc5_5be1),
    ("bat", "driver-c720", 2048, 0x08d4_875f_0973_054b),
    ("bat", "driver-c1000", 2048, 0x9e72_3ffb_fb81_8ba4),
    ("bat", "driver-c1400", 2048, 0x6e19_ffd1_4aed_86f4),
    // The five rungs of the `hue` ramp sweep, which `Palette::SHIPPED`'s own doc
    // comment quotes four figures from. The 172° rung is the shipped ramp and its
    // digest is `ACCEPTED_2048`'s kernel32 entry to the bit, which is the sweep and
    // the accepted sheet agreeing about what "shipped" means.
    ("kernel32", "h197", 2048, 0x9dad_a532_8d53_6a56),
    ("kernel32", "h185", 2048, 0x2156_eaff_3f90_3dbd),
    ("kernel32", "h172", 2048, 0xe81d_71f9_ce1c_960f),
    ("kernel32", "h160", 2048, 0xf217_ea72_8203_750d),
    ("kernel32", "h148", 2048, 0xb876_2ffb_ceca_ecd8), // The gate's six panels — the plate, both controls, with and without the
    // marks. This is the measurement §7.16.6 ships or does not ship the plate on
    // and it was the sixth number-printing mode with nothing checking it. The
    // `plate` panel's digest is `ACCEPTED_2048`'s kernel32 entry, so the gate and
    // the accepted sheet are the same render.
    ("kernel32", "plate", 2048, 0xe81d_71f9_ce1c_960f),
    ("kernel32", "flat", 2048, 0x62d8_b446_646d_bc24),
    ("kernel32", "permuted", 2048, 0x80d9_d1d4_c0c4_6584),
    ("kernel32", "plate-field", 2048, 0xd50d_4c4f_fa76_f647),
    ("kernel32", "flat-field", 2048, 0x2ba6_1503_8054_87d3),
    ("kernel32", "permuted-field", 2048, 0x3462_6205_d3e8_127d),
];

/// The accepted digest for a subject at this canvas, if one is recorded.
fn accepted_digest(stem: &str, size: u32) -> Option<u64> {
    if size != REFERENCE_SIZE {
        return None;
    }
    ACCEPTED_2048
        .iter()
        .find(|(name, _)| *name == stem)
        .map(|(_, digest)| *digest)
}

/// §7.16.6's condition-A calibration table, as the **document** prints it:
/// `(subject, factor, canvas, A in codes, B unrestricted)`.
///
/// **The other half of the rule the review's blocker 32 asked for.** A digest says
/// the pixels have not moved; it does not say the *document* still agrees with
/// them, and the defect was exactly that — §7.16.6 quoted a column the mode had
/// stopped producing, for two rounds, in the plate's ship/no-ship procedure. So
/// the numbers the design prints live here too and the `driver` mode compares them
/// at the precision the design prints them at. A mismatch means one of two things
/// and both need a human: the ramp moved, or the table was edited without
/// re-measuring.
///
/// Condition B is recorded on every row, though the document quotes only the
/// factor-0.00 cell — the achromatic floor that is rule 1 row 21's headline. The
/// rest are recorded because they are measured anyway and a recorded number
/// cannot rot silently, which is the whole argument of this table.
const CALIBRATION: [(&str, f64, u32, f64, f64); 21] = [
    ("ls", 0.00, 2048, 0.00, 44.21),
    ("ls", 0.09, 2048, 1.99, 37.49),
    ("ls", 0.18, 2048, 3.95, 38.46),
    ("ls", 0.36, 2048, 7.84, 38.74),
    ("ls", 0.72, 2048, 10.78, 39.65),
    ("ls", 1.00, 2048, 11.70, 40.25),
    ("ls", 1.40, 2048, 13.18, 40.73),
    ("kernel32", 0.00, 2048, 0.00, 44.20),
    ("kernel32", 0.09, 2048, 3.08, 76.66),
    ("kernel32", 0.18, 2048, 6.11, 77.37),
    ("kernel32", 0.36, 2048, 11.94, 77.58),
    ("kernel32", 0.72, 2048, 16.61, 77.48),
    ("kernel32", 1.00, 2048, 20.87, 77.39),
    ("kernel32", 1.40, 2048, 26.12, 77.43),
    ("bat", 0.00, 2048, 0.00, 44.21),
    ("bat", 0.09, 2048, 2.04, 37.50),
    ("bat", 0.18, 2048, 4.06, 38.25),
    ("bat", 0.36, 2048, 8.06, 38.47),
    ("bat", 0.72, 2048, 11.75, 39.07),
    ("bat", 1.00, 2048, 13.42, 39.38),
    ("bat", 1.40, 2048, 15.68, 39.73),
];

/// §7.16.4's ordering ladder, as the **document** prints it: `(subject, stage,
/// canvas, ρ against the composited light, ρ against the encoded sheet)`.
///
/// The same rule as [`CALIBRATION`], applied to the other table §7.16 quotes from a
/// mode. §7.16.4's amended row is stated in these numbers — "0.9640 over the
/// emission field and 0.9285 with every term of the chain on (0.92578 once the
/// sheet is encoded)" — and the fourth review pass found `driver`'s copy of the same
/// arrangement 41% stale, so this one is checked too rather than trusted for being
/// younger.
const TONE_LADDER: [(&str, &str, u32, f64, f64); 5] = [
    ("kernel32", "integral only", 2048, 1.00000, 0.99588),
    ("kernel32", "+ haze", 2048, 0.96400, 0.96160),
    ("kernel32", "+ glare", 2048, 0.95263, 0.95014),
    ("kernel32", "+ marks (shipped)", 2048, 0.92850, 0.92578),
    ("kernel32", "round 3's chain", 2048, 0.92850, 0.92576),
];

/// The ordering figures the document records for one stage, if there are any.
fn tone_stage(stem: &str, stage: &str, size: u32) -> Option<(f64, f64)> {
    TONE_LADDER
        .iter()
        .find(|(name, which, canvas, _, _)| *name == stem && *which == stage && *canvas == size)
        .map(|(_, _, _, light, sheet)| (*light, *sheet))
}

/// The calibration the document records for one row of the sweep, if there is one.
fn calibration(stem: &str, factor: f64, size: u32) -> Option<(f64, f64)> {
    CALIBRATION
        .iter()
        .find(|(name, at, canvas, _, _)| {
            *name == stem && (*at - factor).abs() < 1e-9 && *canvas == size
        })
        .map(|(_, _, _, a, b)| (*a, *b))
}

/// Whether a measurement and a figure the document prints are **the same number at
/// the precision the document prints it**.
///
/// Formatted rather than arithmetic, for two reasons that agree: §10's wall bans
/// both strict float comparison and `powi`, and the claim being checked is
/// literally about printed cells — §7.16.6 prints 2 decimals and §7.16.4 prints 5,
/// and a check tighter than the claim would fail on a change the document cannot
/// express.
fn prints_as(value: f64, quoted: f64, places: usize) -> bool {
    format!("{value:.places$}") == format!("{quoted:.places$}")
}

/// The recorded digest for one preserved render, if there is one.
///
/// Keyed on the canvas as well as the subject and the configuration, because a
/// digest is a claim about one canvas and a lookup that ignored the size would
/// answer a question nobody asked — the failure §11.8.1 rule 5 is about.
fn accepted_panel(stem: &str, panel: &str, size: u32) -> Option<u64> {
    PRESERVED_PANELS
        .iter()
        .find(|(name, which, canvas, _)| *name == stem && *which == panel && *canvas == size)
        .map(|(_, _, _, digest)| *digest)
}

/// A cheap order-sensitive digest of a pixmap, for equality claims.
///
/// Not a cryptographic hash and not asked to be: it is used to assert that two
/// renders are the same render, and a 64-bit mix over every byte in order is
/// enough for that. The sweep prints the comparison rather than the digest.
fn digest_of(plate: &Pixmap) -> u64 {
    let mut state = 0xcbf2_9ce4_8422_2325_u64;
    for pixel in plate.pixels() {
        let pixel = pixel.demultiply();
        for byte in [pixel.red(), pixel.green(), pixel.blue()] {
            state ^= u64::from(byte);
            state = state.wrapping_mul(0x100_0000_01b3);
        }
    }
    state
}

/// The share of the frame that a perspective bundle's **far** slab pushes off the
/// medium — past the disc, or past [`FOLD_RIM`] into the two-to-one boundary.
///
/// The price of convergence, and it is reported with every sweep row rather than
/// discovered afterwards: where a minified slab reaches beyond the disc there is
/// no material, so that slab contributes nothing there, and the sheet loses one
/// eighth of its light in the corners.
fn off_disc_share(look: Look, size: u32) -> f64 {
    let ray = slab_scale(LAYERS - 1, LAYERS, look.converge, look.plane);
    let edge = size as usize;
    let centre = 0.5 * f64::from(size);
    let radius_px = look.disc * f64::from(size);
    let (mut off, mut total) = (0_u64, 0_u64);
    let mut y = 0_usize;
    while y < edge {
        let py = (y as f64 + 0.5 - centre) * ray / radius_px;
        let mut x = 0_usize;
        while x < edge {
            let px = (x as f64 + 0.5 - centre) * ray / radius_px;
            let radius = (px * px + py * py).sqrt();
            total += 1;
            if radius > 1.0 || (ray > 1.0 && radius > FOLD_RIM) {
                off += 1;
            }
            x += 4;
        }
        y += 4;
    }
    off as f64 / total.max(1) as f64
}

/// The four configurations round 5 puts in front of the user.
///
/// Two axes, crossed: round 4's tone chain against round 5's honest structural
/// one, and the honest field against the seeded one. The seeded pair is measured
/// on **both** tone chains because round 3's decline was taken on a chain that no
/// longer exists, and a re-run on one chain would answer a narrower question than
/// the one that was asked.
fn round5_panels() -> Vec<(&'static str, Chain, Look)> {
    vec![
        ("r4", Chain::ROUND4, Look::ROUND4),
        ("r5-honest", Chain::SHIPPED, Look::SHIPPED),
        (
            "r4-seeded",
            Chain::ROUND4,
            Look {
                seeded: true,
                ..Look::ROUND4
            },
        ),
        (
            "r5-seeded",
            Chain::SHIPPED,
            Look {
                seeded: true,
                ..Look::SHIPPED
            },
        ),
    ]
}

/// How far apart two sheets are, in sRGB code values: `(median, p99, max, share
/// moving two codes or more)` over the maximum channel difference.
///
/// Round 3's own measurement of the seeded twin, kept in the same form so the two
/// rounds' figures are comparable.
fn difference(left: &Pixmap, right: &Pixmap) -> (f64, f64, f64, f64) {
    let (a, b) = (left.pixels(), right.pixels());
    let mut deltas: Vec<f64> = Vec::with_capacity(a.len());
    let mut moved = 0_u64;
    for (one, two) in a.iter().zip(b) {
        let (one, two) = (one.demultiply(), two.demultiply());
        let delta = [
            (i32::from(one.red()) - i32::from(two.red())).abs(),
            (i32::from(one.green()) - i32::from(two.green())).abs(),
            (i32::from(one.blue()) - i32::from(two.blue())).abs(),
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        if delta >= 2 {
            moved += 1;
        }
        deltas.push(f64::from(delta));
    }
    deltas.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    let pick = |p: f64| deltas[((p * (deltas.len() - 1) as f64) as usize).min(deltas.len() - 1)];
    (
        pick(0.50),
        pick(0.99),
        deltas.last().copied().unwrap_or(0.0),
        100.0 * moved as f64 / deltas.len().max(1) as f64,
    )
}

/// The shape of a finished sheet, in the terms the reference photographs were
/// measured in.
///
/// Round 5's brief asks three questions of every intermittency sweep point —
/// what happened to condition C, to the share of the disc below the
/// star-visibility floor, and to the *whole* chroma distribution rather than its
/// median — so they are taken together, on the disc, in one pass.
#[derive(Debug, Clone, Copy)]
struct Shape {
    /// sRGB code luminance at p5 / p50 / p95.
    luma: [f64; 3],
    /// Oklch chroma at p5 / p50 / p95 / p99.
    chroma: [f64; 4],
    /// Share of the disc under [`LIT_CODES`] — sky a star could be seen in.
    dark: f64,
}

fn sheet_shape(plate: &Pixmap, slots: &[usize]) -> Shape {
    let luminance = flatness::luma_plane(plate);
    let pixels = plate.pixels();
    let mut lumas: Vec<f64> = Vec::with_capacity(slots.len());
    let mut chromas: Vec<f64> = Vec::with_capacity(slots.len());
    let mut dark = 0_u64;
    for slot in slots {
        let value = luminance[*slot];
        lumas.push(value);
        if value < LIT_CODES {
            dark += 1;
        }
        let pixel = pixels[*slot].demultiply();
        let srgb = palette::Srgb::new(
            f64::from(pixel.red()) / 255.0,
            f64::from(pixel.green()) / 255.0,
            f64::from(pixel.blue()) / 255.0,
        );
        chromas.push(palette::Oklch::<f64>::from_color_unclamped(srgb).chroma);
    }
    let sort = |values: &mut Vec<f64>| {
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    };
    sort(&mut lumas);
    sort(&mut chromas);
    let pick = |values: &[f64], p: f64| -> f64 {
        if values.is_empty() {
            return 0.0;
        }
        values[((p * (values.len() - 1) as f64) as usize).min(values.len() - 1)]
    };
    Shape {
        luma: [pick(&lumas, 0.05), pick(&lumas, 0.50), pick(&lumas, 0.95)],
        chroma: [
            pick(&chromas, 0.05),
            pick(&chromas, 0.50),
            pick(&chromas, 0.95),
            pick(&chromas, 0.99),
        ],
        dark: 100.0 * dark as f64 / slots.len().max(1) as f64,
    }
}

/// Condition C on a **box-averaged** copy of the sheet, at 1/`factor` the side.
///
/// The confound this round is asked to keep flagging: condition C is
/// resolution-dependent, so a figure at 2048² and a figure at the size a press
/// image is published at are different numbers about the same picture. Averaging
/// 2 × 2 blocks is the honest band-limiting step — it is what a downscale is —
/// and reporting both from one render makes the dependence visible in every
/// sweep row instead of in a footnote.
fn condition_c_at(plate: &Pixmap, disc: f64, factor: u32) -> f64 {
    let small = box_average(plate, factor);
    let map = patch_map(small.width(), disc);
    condition_c(&small, &map).0
}

/// Average `factor` × `factor` blocks of sRGB codes into one pixel.
fn box_average(plate: &Pixmap, factor: u32) -> Pixmap {
    let factor = factor.max(1);
    let side = (plate.width() / factor).max(1);
    let mut out = Pixmap::new(side, side).expect("a square canvas");
    let source = plate.pixels();
    let edge = plate.width() as usize;
    let target = out.pixels_mut();
    for y in 0..side as usize {
        for x in 0..side as usize {
            let mut sums = [0_u32; 3];
            let mut count = 0_u32;
            for dy in 0..factor as usize {
                for dx in 0..factor as usize {
                    let (sx, sy) = (x * factor as usize + dx, y * factor as usize + dy);
                    if sx >= edge || sy >= edge {
                        continue;
                    }
                    let pixel = source[sy * edge + sx].demultiply();
                    sums[0] += u32::from(pixel.red());
                    sums[1] += u32::from(pixel.green());
                    sums[2] += u32::from(pixel.blue());
                    count += 1;
                }
            }
            let count = count.max(1);
            target[y * side as usize + x] = tiny_skia::ColorU8::from_rgba(
                (sums[0] / count) as u8,
                (sums[1] / count) as u8,
                (sums[2] / count) as u8,
                255,
            )
            .premultiply();
        }
    }
    out
}

// ===========================================================================
// The flow, measured the way §7.8 measures it
// ===========================================================================

/// Grid the fold measurement is taken on.
const FLOW_GRID: usize = 320;

/// Central-difference step, §7.8's own: 1/4096 of the square.
const FLOW_H: f64 = 1.0 / 4096.0;

/// What a given integration time does to the square.
#[derive(Debug, Clone, Copy)]
struct FlowReport {
    units: u32,
    folded: f64,
    min_det: f64,
    rms_residual: f64,
    peak_displacement: f64,
    median_displacement: f64,
    fold_window: f64,
}

/// `det J` and the boundary excursion of the flow at `units` of time,
/// measured **before** the boundary reflection — `fold_unit` is a deliberate
/// two-to-one map at the rim and a determinant taken through it would report
/// the plate's own intent as a defect (§7.8).
///
/// `step` is the central difference's own step and it is not a detail: a flow
/// that has stretched the square by a factor of a hundred has structure below
/// any fixed `h`, and a difference taken across it measures the sampling
/// rather than the map.
fn measure_flow_at(projection: &Projection, units: u32, step: f64) -> FlowReport {
    let mut folded = 0_u64;
    let mut min_det = f64::MAX;
    let mut residual = 0.0_f64;
    for gy in 0..FLOW_GRID {
        let v = (gy as f64 + 0.5) / FLOW_GRID as f64;
        for gx in 0..FLOW_GRID {
            let u = (gx as f64 + 0.5) / FLOW_GRID as f64;
            let (xr, yr) = projection.flow(units, u + step, v);
            let (xl, yl) = projection.flow(units, u - step, v);
            let (xu, yu) = projection.flow(units, u, v + step);
            let (xd, yd) = projection.flow(units, u, v - step);
            let dxdu = (xr - xl) / (2.0 * step);
            let dydu = (yr - yl) / (2.0 * step);
            let dxdv = (xu - xd) / (2.0 * step);
            let dydv = (yu - yd) / (2.0 * step);
            let det = dxdu * dydv - dxdv * dydu;
            if det < 0.0 {
                folded += 1;
            }
            min_det = min_det.min(det);
            residual += (det - 1.0) * (det - 1.0);
        }
    }
    let cells = (FLOW_GRID * FLOW_GRID) as f64;
    FlowReport {
        units,
        folded: 100.0 * folded as f64 / cells,
        min_det,
        rms_residual: (residual / cells).sqrt(),
        peak_displacement: 0.0,
        median_displacement: 0.0,
        fold_window: 0.0,
    }
}

/// The same, at §7.8's own step, plus the displacement statistics.
fn measure_flow(projection: &Projection, units: u32) -> FlowReport {
    let mut folded = 0_u64;
    let mut min_det = f64::MAX;
    let mut residual = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut window = 0.0_f64;
    let mut displacements: Vec<f64> = Vec::with_capacity(FLOW_GRID * FLOW_GRID);
    for gy in 0..FLOW_GRID {
        let v = (gy as f64 + 0.5) / FLOW_GRID as f64;
        for gx in 0..FLOW_GRID {
            let u = (gx as f64 + 0.5) / FLOW_GRID as f64;
            let (x0, y0) = projection.flow(units, u, v);
            let (xr, yr) = projection.flow(units, u + FLOW_H, v);
            let (xl, yl) = projection.flow(units, u - FLOW_H, v);
            let (xu, yu) = projection.flow(units, u, v + FLOW_H);
            let (xd, yd) = projection.flow(units, u, v - FLOW_H);
            let dxdu = (xr - xl) / (2.0 * FLOW_H);
            let dydu = (yr - yl) / (2.0 * FLOW_H);
            let dxdv = (xu - xd) / (2.0 * FLOW_H);
            let dydv = (yu - yd) / (2.0 * FLOW_H);
            let det = dxdu * dydv - dxdv * dydu;
            if det < 0.0 {
                folded += 1;
            }
            min_det = min_det.min(det);
            residual += (det - 1.0) * (det - 1.0);
            let travel = ((x0 - u) * (x0 - u) + (y0 - v) * (y0 - v)).sqrt();
            displacements.push(travel);
            peak = peak.max(travel);
            window = window
                .max((-x0).max(x0 - 1.0).max(0.0))
                .max((-y0).max(y0 - 1.0).max(0.0));
        }
    }
    displacements.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let cells = (FLOW_GRID * FLOW_GRID) as f64;
    FlowReport {
        units,
        folded: 100.0 * folded as f64 / cells,
        min_det,
        rms_residual: (residual / cells).sqrt(),
        peak_displacement: peak,
        median_displacement: displacements[displacements.len() / 2],
        fold_window: window,
    }
}

/// How correlated two layers of the stack are, and how far the material moved
/// between them.
///
/// The measurement that chooses the spacing. A stack whose layers are
/// *uncorrelated* is not a volume — it is N independent pictures averaged,
/// which flattens the contrast and, because the hue channel averages too,
/// desaturates the one thing this plate is for. A stack whose layers are
/// *identical* is one picture at N times the cost. What a real medium looks
/// like along a ray is neither: neighbouring depths resemble each other and
/// distant ones do not.
///
/// Returns `(median source separation in px at this canvas, Pearson
/// correlation of the two layers' brightness, correlation of their hue)`.
fn layer_coupling(sky: &Sky, size: u32, step: f64) -> (f64, f64, f64) {
    let volume = Volume::at(sky, size, 2, step, FRONT_DEPTH, DISC_RADIUS, 1.0);
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let stride = (size / 96).max(1) as usize;
    let side = 2.0 * radius_px;
    let mut separations: Vec<f64> = Vec::new();
    let (mut near, mut far) = (Vec::new(), Vec::new());
    let (mut hue_near, mut hue_far) = (Vec::new(), Vec::new());
    let mut y = 0_usize;
    while y < size as usize {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        let mut x = 0_usize;
        while x < size as usize {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            if px * px + py * py <= 1.0 {
                let a = volume.source(0, x as f64 + 0.5, y as f64 + 0.5);
                let b = volume.source(1, x as f64 + 0.5, y as f64 + 0.5);
                separations
                    .push(((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt() * side);
                let (ta, tb) = (axis_at(a.0, a.1), axis_at(b.0, b.1));
                near.push(sky.field.bright_at(ta));
                far.push(sky.field.bright_at(tb));
                hue_near.push(sky.stretch.position(sky.field.entropy_at_axis(ta)));
                hue_far.push(sky.stretch.position(sky.field.entropy_at_axis(tb)));
            }
            x += stride;
        }
        y += stride;
    }
    separations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    (
        separations[separations.len() / 2],
        pearson(&near, &far),
        pearson(&hue_near, &hue_far),
    )
}

fn pearson(left: &[f64], right: &[f64]) -> f64 {
    let count = left.len() as f64;
    if count < 2.0 {
        return 0.0;
    }
    let mean_l = left.iter().sum::<f64>() / count;
    let mean_r = right.iter().sum::<f64>() / count;
    let mut cov = 0.0;
    let mut var_l = 0.0;
    let mut var_r = 0.0;
    for (a, b) in left.iter().zip(right) {
        cov += (a - mean_l) * (b - mean_r);
        var_l += (a - mean_l) * (a - mean_l);
        var_r += (b - mean_r) * (b - mean_r);
    }
    if var_l <= 0.0 || var_r <= 0.0 {
        return 0.0;
    }
    cov / (var_l * var_r).sqrt()
}

/// How far apart the preimages of two adjacent pixels are, in pixels.
///
/// One is the point where the flow has stretched the field to exactly the
/// sampling rate; far above it the render is sampling material that is no
/// longer neighbouring, which is aliasing and not structure. Measured on a
/// stride through the disc rather than on every pixel, because it is a
/// distribution and not a picture.
fn source_separation(projection: &Projection, units: u32, size: u32) -> (f64, f64, f64) {
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let stride = (size / 128).max(1) as usize;
    let mut separations: Vec<f64> = Vec::new();
    let mut y = 0_usize;
    while y < size as usize {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        let mut x = 0_usize;
        while x + 1 < size as usize {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            let qx = (x as f64 + 1.5 - centre) / radius_px;
            if px * px + py * py <= 1.0 && qx * qx + py * py <= 1.0 {
                let (u0, v0) = from_disc(px, py);
                let (u1, v1) = from_disc(qx, py);
                let (a, b) = projection.flow_back(units, u0, v0);
                let (c, d) = projection.flow_back(units, u1, v1);
                // The square's side is `2 · radius_px` pixels wide on screen.
                let side = 2.0 * radius_px;
                separations.push(((c - a) * (c - a) + (d - b) * (d - b)).sqrt() * side);
            }
            x += stride;
        }
        y += stride;
    }
    if separations.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let over = separations.iter().filter(|value| **value > 1.0).count() as f64;
    let total = separations.len() as f64;
    separations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    (
        separations[separations.len() / 2],
        separations[(0.99 * (separations.len() - 1) as f64) as usize],
        100.0 * over / total,
    )
}

// ===========================================================================
// The plate face — for the PNG's provenance chunks only. Nothing registers it.
// ===========================================================================

/// The prototype's id. Deliberately not `astrograph`: nothing here is the
/// plate, and a PNG from this program must not claim to be one.
const ID: &str = "astrograph-proto";

/// The prototype's version. **Zero**: `PLATE_VERSION` 1 is PR 33c's to spend.
const PROTO_VERSION: u32 = 0;

#[derive(Debug, Clone, Copy, Default)]
struct AstrographProto;

impl Plate for AstrographProto {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PROTO_VERSION
    }

    fn description(&self) -> &'static str {
        "PROTOTYPE (§7.16, PR 33a): the orrery's sky photographed rather than engraved"
    }

    fn requires(&self) -> Tier {
        Tier::Code
    }

    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    fn cost(&self) -> CostClass {
        // **`Slow`, not the `Medium` §7.16 declared**, because three prototype
        // rounds measured 31–39 s a sheet against the ≈ 3.7 s §7.16.7 priced and
        // the design now says `Slow` in three places (§7.16, §7.16.7, §7.17).
        // Nothing consumes this — no plate is registered — but the only code in
        // the PR that declares a class should not contradict the document that
        // corrected it. §11.8.1 rule 1's row 24 records the budget as falsified.
        CostClass::Slow
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let sky = Sky::build(features, Entropy::Measured, Chain::SHIPPED)?;
        let volume = Volume::spread(
            &sky,
            opts.size,
            Look::SHIPPED.disc,
            ray_spread(LAYERS, Look::SHIPPED.converge, Look::SHIPPED.plane),
        );
        let mut caps = CapReport::none();
        caps.record_if(sky.stars_capped, "astrograph_stars");
        Ok(RenderOutput {
            pixmap: render_look(&sky, &volume, *opts, Look::SHIPPED),
            caps,
        })
    }

    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let sky = Sky::build(features, Entropy::Measured, Chain::SHIPPED)?;
        Ok(RenderOutput::new(render_ground(&sky, *opts, Look::SHIPPED)))
    }
}

// ===========================================================================
// main
// ===========================================================================

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!(
            "usage: astrograph_proto <sidecar.json> <outdir> [size] [flow|sweep|one|score …]"
        );
        std::process::exit(2);
    };
    let size: u32 = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2048);
    let extra = args.get(3).cloned().unwrap_or_default();
    let text = std::fs::read_to_string(sidecar).unwrap_or_else(|error| {
        eprintln!("reading {sidecar}: {error}");
        std::process::exit(2);
    });
    let features = Features::from_json_str(&text).unwrap_or_else(|error| {
        eprintln!("parsing {sidecar}: {error}");
        std::process::exit(2);
    });
    std::fs::create_dir_all(outdir).expect("output directory");
    let stem = std::path::Path::new(sidecar).file_stem().map_or_else(
        || "subject".to_owned(),
        |value| value.to_string_lossy().into_owned(),
    );

    let opts = RenderOpts::new(size, true);
    let patches = patch_map(size, Look::SHIPPED.disc);
    let sky = Sky::build(&features, Entropy::Measured, Chain::SHIPPED).expect("the sky builds");

    // Scoring somebody else's PNGs — round 1's, under round 2's condition C.
    if extra == "score" {
        for path in args.iter().skip(4) {
            match read_png(path) {
                Ok(pixmap) => {
                    let map = patch_map(pixmap.width(), Look::SHIPPED.disc);
                    let (lit, all, share) = condition_c(&pixmap, &map);
                    println!(
                        "{:<34} C = {lit:6.2}% of the lit disc ({share:5.2}% lit), {all:6.2}% of \
                         the whole disc",
                        short(path)
                    );
                }
                Err(error) => eprintln!("{path}: {error}"),
            }
        }
        return;
    }

    // Condition B, re-scored on sheets that already exist, inside and outside
    // its own domain — see `HUE_FLOOR`. No render: the argument is
    // `<plate.png> <permuted.png> [disc radius]`, and the mask is the disc
    // rather than §11.11.5's ink because at the shipped crop the two agree to
    // 0.03% of the frame.
    if extra == "scoreb" {
        let (Some(left), Some(right)) = (args.get(4), args.get(5)) else {
            eprintln!("scoreb needs <plate.png> <permuted.png> [disc]");
            std::process::exit(2);
        };
        let disc: f64 = args
            .get(6)
            .and_then(|value| value.parse().ok())
            .unwrap_or(Look::SHIPPED.disc);
        let plate = read_png(left).expect("the plate PNG reads");
        let permuted = read_png(right).expect("the control PNG reads");
        let map = patch_map(plate.width(), disc);
        let dark = Pixmap::new(plate.width(), plate.height()).expect("a square canvas");
        for floor in [0.0_f64, HUE_FLOOR] {
            let a = condition_b_above(&plate, &dark, &map, floor);
            let b = condition_b_above(&permuted, &dark, &map, floor);
            println!(
                "{:<26} chroma floor {floor:.3}: B = {a:6.2}% against {b:6.2}%, margin {:6.2}",
                short(left),
                a - b
            );
        }
        return;
    }

    if extra == "stack" {
        // The spacing measurement: what a layer step buys, and where the
        // layers stop being a medium and start being an average.
        println!(
            "{:<8} {:>12} {:>14} {:>12}",
            "step", "sep (px)", "bright corr", "hue corr"
        );
        for step in [0.05_f64, 0.1, 0.15, 0.25, 0.375, 0.5, 0.75, 1.5] {
            let (sep, bright, hue) = layer_coupling(&sky, size, step);
            println!("{step:<8.3} {sep:>12.2} {bright:>14.3} {hue:>12.3}");
        }
        return;
    }

    if extra == "flow" {
        // The advection measurement §7.8 would ask for, at every integration
        // time this prototype might use.
        println!(
            "{:<6} {:>9} {:>9} {:>11} {:>11} {:>11} {:>11}",
            "units", "folded%", "min detJ", "rms|detJ-1|", "peak displ", "med displ", "fold window"
        );
        for units in [1_u32, 2, 4, 6, 8, 12, 16] {
            let report = measure_flow(&sky.projection, units);
            println!(
                "{:<6} {:>9.4} {:>9.4} {:>11.5} {:>11.4} {:>11.4} {:>11.4}",
                report.units,
                report.folded,
                report.min_det,
                report.rms_residual,
                report.peak_displacement,
                report.median_displacement,
                report.fold_window,
            );
        }
        // Is that folding the *map's* or the *measurement's*? A stretching
        // flow has structure below any fixed central-difference step, so the
        // same map is re-measured at four steps: a fold that is real does not
        // go away as `h` shrinks, and one that is the estimator's does.
        println!(
            "\n{:<6} {:>10} {:>9} {:>9} {:>11}",
            "units", "h", "folded%", "min detJ", "rms|detJ-1|"
        );
        for units in [1_u32, 2, 4, 6] {
            for step in [1.0 / 4096.0, 1.0 / 16384.0, 1.0 / 65536.0, 1.0 / 262144.0] {
                let report = measure_flow_at(&sky.projection, units, step);
                println!(
                    "{:<6} {:>10.2e} {:>9.4} {:>9.4} {:>11.5}",
                    units, step, report.folded, report.min_det, report.rms_residual,
                );
            }
        }
        // And the limit that actually decides the integration time: once the
        // flow has stretched the field below the pixel, neighbouring pixels
        // stop sampling neighbouring material and the picture is aliasing
        // rather than filaments. Reported in pixels of source separation
        // between horizontally adjacent pixels, at this canvas.
        println!(
            "\n{:<6} {:>12} {:>12} {:>12}",
            "units", "median sep", "p99 sep", "over 1 px %"
        );
        for units in [1_u32, 2, 3, 4, 6, 8] {
            let (median, p99, aliased) = source_separation(&sky.projection, units, size);
            println!("{units:<6} {median:>12.3} {p99:>12.3} {aliased:>12.2}");
        }
        return;
    }

    let ramp = HueRamp::new(Palette::SHIPPED);
    let (low, mid, high) = ramp.realised_chroma();
    println!(
        "{stem}: {} stars ({} vaned), {} thunks, code share {:.1}% (all three classes), claimed \
         code {:.1}% of the sky, mean tone {:.4}",
        sky.stars.len(),
        sky.spiked(),
        sky.thunks.len(),
        100.0 * sky.code_share,
        100.0 * sky.field.claimed_code_share(),
        sky.field.mean_tone,
    );
    println!(
        "{stem}: hue stretch p2 {:.0} p98 {:.0} of 4096; clips {:.1}% of the code region and \
         {:.1}% of the sky; the code region occupies {:.1}% of the ramp",
        sky.stretch.low,
        sky.stretch.high,
        100.0 * sky.stretch.code_clipped,
        100.0 * sky.stretch.sky_clipped,
        100.0 * sky.stretch.code_occupancy,
    );
    println!(
        "{stem}: authored chroma {:.3} (rust) → {:.3} (pale cyan); realised after gamut mapping \
         {low:.3} (rust) {mid:.3} (thinnest) {high:.3} (cyan)",
        Palette::SHIPPED.low.chroma,
        Palette::SHIPPED.high.chroma,
    );
    println!(
        "{stem}: {} communities, {} with three or more placed members, median rms radius {:.3} \
         of the disc — reported, not drawn (§7.16.3)",
        sky.communities.total, sky.communities.drawn_size, sky.communities.median_rms,
    );
    let volume = volume_for(&sky, size, Look::SHIPPED);
    let (tone_q, bright_q, widened) = sky.field.range();
    println!(
        "{stem}: engraved tone p5/p50/p95 {:.4} / {:.4} / {:.4} (a factor of {:.1}); stretched \
         brightness {:.5} / {:.4} / {:.4} (a factor of {:.0}), so the chain widens the field's own \
         range {widened:.0}-fold before the haze and the shoulder",
        tone_q[0],
        tone_q[1],
        tone_q[2],
        tone_q[2] / tone_q[0].max(1e-9),
        bright_q[0],
        bright_q[1],
        bright_q[2],
        bright_q[2] / bright_q[0].max(1e-9),
    );
    println!(
        "{stem}: the stack is {} layers at stir times {:.2}…{:.2}, transports at 1/{} resolution",
        volume.depths.len(),
        volume.depths.first().copied().unwrap_or_default(),
        volume.depths.last().copied().unwrap_or_default(),
        TRANSPORT_STEP,
    );
    println!(
        "{stem}: {} entropy windows of {} bytes — {:.1} windows per patch at {PATCHES} patches",
        features.bytes.entropy.values_q.len(),
        features.bytes.entropy.window,
        features.bytes.entropy.values_q.len() as f64 / PATCHES as f64,
    );

    let volume = volume_for(&sky, size, Look::SHIPPED);

    if extra == "look" {
        // The stack sweep, as pictures: how many layers, and how far apart.
        // The `stack` mode says which are legal; this one says which reads.
        let map = patch_map(size, Look::SHIPPED.disc);
        for (count, step) in [
            (1_usize, 0.10_f64),
            (4, 0.10),
            (8, 0.05),
            (8, 0.10),
            (8, 0.20),
            (16, 0.10),
            (8, 0.75),
        ] {
            let volume = Volume::at(
                &sky,
                size,
                count,
                step,
                FRONT_DEPTH,
                Look::SHIPPED.disc,
                1.0,
            );
            let look = Look {
                layers: count,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            println!(
                "{count:>2} layers at {step:.3}: C = {:.2}%",
                condition_c(&pixmap, &map).0
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-L{count}-s{:.0}.png", step * 1000.0),
            );
        }
        return;
    }

    if extra == "one" {
        let pixmap = render_look(&sky, &volume, opts, Look::SHIPPED);
        write_png(&pixmap, &features, &format!("{outdir}/{stem}-one.png"));
        // Condition C's **downscale** ladder from the tool itself, so that the
        // figure quoted for it is the one the program prints rather than a
        // reviewer's rounding of it. The *render* ladder — condition C on sheets
        // drawn at 2048 / 1024 / 512 — is 27.52 / 16.12 / 7.89 on `kernel32` and
        // comes from three runs of the `resolve` mode; the two ladders answer
        // different questions and finding 21 is that the document quoted three
        // different triples for them between three files.
        let map = patch_map(size, Look::SHIPPED.disc);
        println!(
            "{stem}: condition C over box-average factors 1 / 2 / 4 — {:.2} / {:.2} / {:.2}",
            condition_c(&pixmap, &map).0,
            condition_c_at(&pixmap, Look::SHIPPED.disc, 2),
            condition_c_at(&pixmap, Look::SHIPPED.disc, 4),
        );
        // The cheapest place the checkpoint assertion can live, so that the
        // default single-sheet render checks it: the shipped look must still
        // draw the sheet the user accepted.
        if let Some(expected) = accepted_digest(&stem, size) {
            let digest = digest_of(&pixmap);
            if digest != expected {
                eprintln!(
                    "FAIL: {stem} at {size}\u{b2} renders 0x{digest:016x} and the accepted sheet \
                     is 0x{expected:016x}"
                );
                std::process::exit(1);
            }
            println!("{stem}: reproduces the accepted sheet, 0x{expected:016x}");
        }
        return;
    }

    if extra == "driver" || extra == "sweep" {
        // §7.16.6's condition-A calibration table — the join gate's own
        // calibration — swept over a **factor** on both authored chromas rather
        // than over one chroma, because the two ends no longer share one (see
        // [`Palette`]). Factor 1.0 is `Palette::SHIPPED`, whatever that
        // currently is: this mode always measures the *shipped* ramp and never
        // a particular round's.
        //
        // **That sentence is the whole of the review's blocker 32 and the reason
        // this mode now asserts.** Its previous comment said "re-measured on
        // round 4's ramp" one line above `Palette::SHIPPED.scaled(factor)`, and
        // round 5 moved the ramp's cool end 197° → 172°, which compressed the
        // authored ends from 163° apart to 138° and took A at factor 1.00 from
        // 35.6 to 20.87 codes on `kernel32` — 41% — while §7.16.6 went on
        // quoting round 4's column. It was the one number-printing mode the
        // third repair pass left out of [`PRESERVED_PANELS`]' assertion list,
        // and it is the mode that produces the gate's calibration and rule 1
        // row 21's headline figure. Both halves of the rule now apply: the
        // renders have digests, and the **numbers the design prints** are
        // checked against [`CALIBRATION`] here, so the document and the mode
        // cannot disagree silently again.
        println!(
            "{:<10} {:>10} {:>10} {:>10} {:>12} {:>20}",
            "factor", "rust C", "A (codes)", "B (%)", "B\u{2265}0.02", "digest"
        );
        let mut checked = 0_usize;
        for factor in [0.0, 0.09, 0.18, 0.36, 0.72, 1.0, 1.4] {
            let palette = Palette::SHIPPED.scaled(factor);
            let look = Look::driver(palette);
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            let restricted = condition_b_above(&pixmap, &ground, &patches, HUE_FLOOR);
            let digest = digest_of(&pixmap);
            let hex = format!("0x{digest:016x}");
            println!(
                "{factor:<10.2} {:>10.3} {:>10.2} {b:>10.2} {restricted:>12.2} {hex:>20}",
                palette.low.chroma, a.median,
            );
            if let Some((quoted_a, quoted_b)) = calibration(&stem, factor, size) {
                // Compared at the precision the document prints, because that is
                // the claim: §7.16.6's cell and this row are the same number.
                if !prints_as(a.median, quoted_a, 2) || !prints_as(b, quoted_b, 2) {
                    eprintln!(
                        "FAIL: {stem} at factor {factor:.2} measures A {:.2}, B {b:.2} and \
                         \u{a7}7.16.6's table says A {quoted_a:.2}, B {quoted_b:.2} — the join \
                         gate's calibration and the mode that produces it disagree",
                        a.median
                    );
                    std::process::exit(1);
                }
                checked += 1;
            }
            let name = format!("driver-c{:.0}", factor * 1000.0);
            match accepted_panel(&stem, &name, size) {
                Some(expected) if expected != digest => {
                    eprintln!(
                        "FAIL: {stem}'s {name} render is 0x{digest:016x} and the archived one is \
                         0x{expected:016x} — the calibration sweep's pixels have drifted"
                    );
                    std::process::exit(1);
                }
                Some(_) => {}
                None => println!("  {name}: **unguarded** — no archived render at {size}\u{b2}"),
            }
            if extra == "driver" {
                let path = format!("{outdir}/{stem}-driver-c{:.0}.png", factor * 1000.0);
                write_png(&pixmap, &features, &path);
            }
        }
        if checked == 0 {
            println!(
                "  no calibration is recorded for {stem} at {size}\u{b2} — \u{a7}7.16.6's table is \
                 quoted at 2048\u{b2} on ls, kernel32 and bat"
            );
        } else {
            println!("  {checked} rows agree with \u{a7}7.16.6's calibration table");
        }
        return;
    }

    // Round 4's picture sweep: one change at a time, from round 3's sheet to
    // round 4's, each written out so the choice is by eye and not by argument.
    if extra == "r4" {
        // Keyed on the bit pattern: the disc radii in the ladder are literals
        // carried through unchanged, so this is an identity test and not a
        // tolerance question.
        let mut done: Vec<(u64, Volume)> = Vec::new();
        for (name, chain, look) in round4_ladder() {
            let sky = Sky::build(&features, Entropy::Measured, chain).expect("the sky builds");
            let key = look.disc.to_bits();
            if !done.iter().any(|(disc, _)| *disc == key) {
                done.push((key, volume_for(&sky, size, look)));
            }
            let volume = &done
                .iter()
                .find(|(disc, _)| *disc == key)
                .expect("the volume was just built")
                .1;
            let pixmap = render_look(&sky, volume, opts, look);
            let map = patch_map(size, look.disc);
            let (c, _, lit) = condition_c(&pixmap, &map);
            let digest = digest_of(&pixmap);
            println!("{name:<22} C {c:6.2}% of a {lit:5.1}%-lit disc  0x{digest:016x}");
            // **The zero point of this ladder is a preserved checkpoint and had
            // no guard at all** — finding 29. Every rung is asserted, and the
            // two mismatches mean different things, so they say different
            // things: `r0-round3` is round 3's sheet and must never move, while
            // r1–r8 are built from the *shipped* constants and move when the
            // plate does, in which case the nine numbers the notes quote have to
            // be re-recorded rather than left to rot. Either way the run stops
            // instead of printing a number nobody will re-check.
            match accepted_panel(&stem, name, size) {
                Some(expected) if expected != digest => {
                    if name == "r0-round3" {
                        eprintln!(
                            "FAIL: {stem}'s round-3 control renders 0x{digest:016x} and the \
                             archived rung is 0x{expected:016x} — the checkpoint every round-4 \
                             figure is quoted against has drifted"
                        );
                    } else {
                        eprintln!(
                            "FAIL: {stem}'s {name} rung renders 0x{digest:016x} and the archived \
                             rung is 0x{expected:016x} — this rung is built from the shipped \
                             constants, so either that change was not intended or the ladder's \
                             nine figures need re-recording"
                        );
                    }
                    std::process::exit(1);
                }
                Some(_) => println!("  {name}: reproduces its archived rung"),
                None => {
                    println!("  {name}: **unguarded** — no archived rung at {size}\u{b2}");
                }
            }
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
        }
        return;
    }

    // The crop sweep (§7.16.7's "full-bleed", finally obeyed): what each disc
    // radius costs in sky and in stars, and what it looks like.
    if extra == "crop" {
        println!(
            "{:<8} {:>10} {:>12} {:>12} {:>10} {:>10} {:>10}",
            "disc",
            "diam/edge",
            "disc kept %",
            "stars kept %",
            "patches",
            "rim shown",
            "fold shown"
        );
        // `FRAC_1_SQRT_2` is the radius at which the frame's corner first
        // reaches the rim, and is in the sweep because that is the interesting
        // point rather than because it is a round number.
        for disc in [
            0.43_f64,
            0.50,
            0.575,
            0.675,
            core::f64::consts::FRAC_1_SQRT_2,
            0.75,
            0.85,
        ] {
            let look = Look {
                disc,
                ..Look::SHIPPED
            };
            let volume = volume_for(&sky, size, look);
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, disc);
            let ground = render_ground(&sky, opts, look);
            let a = condition_a(&pixmap, &ground, &map);
            let half = 0.5 / disc;
            let corner = 0.5 * core::f64::consts::SQRT_2 / disc;
            println!(
                "{disc:<8.4} {:>10.3} {:>12.2} {:>12.2} {:>10} {:>10} {:>10}",
                2.0 * disc,
                100.0 * disc_kept(half),
                100.0 * sky.stars_in_frame(half),
                a.patches,
                rim_visible(disc),
                corner > FOLD_RIM,
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-crop{:.0}.png", disc * 1000.0),
            );
        }
        return;
    }

    // The grain, and **rule 6's control on it**: the same sheet with the grain
    // suppressed, so that the share of condition C's improvement which is the
    // grain covering the defect rather than the picture removing it is visible
    // rather than inferred.
    if extra == "grain" {
        println!(
            "{:<12} {:>7} {:>9} {:>8}",
            "amplitude", "C%", "flat@top", "M"
        );
        for grain in [
            0.0_f64,
            ROUND3_GRAIN_AMPLITUDE,
            0.0045,
            GRAIN_AMPLITUDE,
            0.012,
        ] {
            let look = Look {
                grain,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            println!(
                "{grain:<12.4} {:>7.2} {:>9.2} {:>8.2}",
                condition_c(&pixmap, &map).0,
                highlight_colour(&pixmap, &inside).1,
                flatness::measure_plate(&pixmap, opts, FurnitureMode::None).median_sigma,
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-grain{:.0}.png", grain * 10_000.0),
            );
        }
        return;
    }

    // The extinction sweep. §7.16.3's amendment made this available in round 3
    // and round 3 then spent almost none of it.
    if extra == "dust" {
        println!(
            "{:<10} {:>7} {:>7} {:>7} {:>7} {:>8}",
            "dust", "p5", "p50", "p95", "C%", "flat@top"
        );
        for dust in [3.6_f64, 5.5, 7.5, 10.0, 14.0] {
            let look = Look {
                dust,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let luminance = flatness::luma_plane(&pixmap);
            let mut sorted: Vec<f64> = inside.iter().map(|slot| luminance[*slot]).collect();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
            let pick =
                |p: f64| sorted[((p * (sorted.len() - 1) as f64) as usize).min(sorted.len() - 1)];
            println!(
                "{dust:<10.1} {:>7.0} {:>7.0} {:>7.0} {:>7.2} {:>8.2}",
                pick(0.05),
                pick(0.50),
                pick(0.95),
                condition_c(&pixmap, &map).0,
                highlight_colour(&pixmap, &inside).1,
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-dust{:.0}.png", dust * 10.0),
            );
        }
        return;
    }

    // The point-spread sweep. Judged on 1:1 crops rather than on the whole
    // sheet, because a star is a few pixels wide and a 900 px view of a 2048²
    // sheet cannot show one.
    if extra == "psf" {
        println!(
            "{:<28} {:>7} {:>8}",
            "core px, share, beta, exp", "C%", "flat@top"
        );
        for (core_px, halo_share, halo_beta, core_exponent) in [
            (0.72_f64, 0.030_f64, 1.50_f64, 1.9_f64),
            (1.15, 0.085, 1.22, 3.4),
            (1.15, 0.170, 1.22, 3.4),
            (1.15, 0.085, 1.05, 3.4),
            (1.50, 0.085, 1.22, 3.4),
            (1.15, 0.085, 1.22, 5.0),
        ] {
            let look = Look {
                stars: Stars {
                    core_px,
                    halo_share,
                    halo_beta,
                    core_exponent,
                    ..Stars::SHIPPED
                },
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            println!(
                "{core_px:<8.2} {halo_share:<7.3} {halo_beta:<6.2} {core_exponent:<5.1} \
                 {:>7.2} {:>8.2}",
                condition_c(&pixmap, &map).0,
                highlight_colour(&pixmap, &inside).1,
            );
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-p{:.0}-s{:.0}-b{:.0}-x{:.0}.png",
                    core_px * 100.0,
                    halo_share * 1000.0,
                    halo_beta * 100.0,
                    core_exponent * 10.0
                ),
            );
        }
        return;
    }

    // The balance sweep: how much of the sheet is the sharp volume integral and
    // how much is its own glow, and how colourful the ramp is.
    //
    // These three are swept together because they trade against each other in
    // the same defect. Round 3's sheet was 74% blurred emission, which smooths
    // the *hue* field as well as the luminance and is half of why its colour
    // reads as two territories of paint; but the blur is also the only thing on
    // the sheet that makes bright gas **glow**, and a sheet with none of it
    // reads as flat paint of a different kind. And the chroma decides whether
    // the eye reads the swirl as gas or as ink: §7.16.6's bar is 6 code values
    // and round 3 cleared it by a factor of six, so there is room to spend.
    if extra == "mix" {
        println!(
            "{:<22} {:>7} {:>8} {:>9} {:>7} {:>7}",
            "core, haze, chroma", "C%", "sat@top", "flat@top", "A", "B%"
        );
        for (core, haze, chroma) in [
            (0.86_f64, 0.34_f64, 1.00_f64),
            (0.70, 0.60, 1.00),
            (0.55, 0.85, 1.00),
            (0.86, 0.34, 0.60),
            (0.70, 0.60, 0.60),
            (0.55, 0.85, 0.60),
            (0.86, 0.34, 0.35),
            (0.70, 0.60, 0.35),
            (0.55, 0.85, 0.35),
        ] {
            let look = Look {
                core_weight: core,
                haze_weight: haze,
                palette: Palette::SHIPPED.scaled(chroma),
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let (sat, flat) = highlight_colour(&pixmap, &inside);
            println!(
                "{core:<6.2} {haze:<7.2} {chroma:<7.2} {:>7.2} {:>8.3} {:>9.2} {:>7.2} {:>7.2}",
                condition_c(&pixmap, &map).0,
                sat,
                flat,
                condition_a(&pixmap, &ground, &map).median,
                condition_b(&pixmap, &ground, &map),
            );
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-c{:.0}-h{:.0}-k{:.0}.png",
                    core * 100.0,
                    haze * 100.0,
                    chroma * 100.0
                ),
            );
        }
        return;
    }

    // Round 5's deliverable: the four configurations the user decides between,
    // each measured with every instrument this prototype has, and each written
    // out so the decision is by eye with the numbers beside it.
    //
    // **Round 3 declined the seeded field on a measurement that round 4 voided.**
    // It moved a median of 10 sRGB codes and changed the gate almost nothing — on
    // a sheet whose median Oklab chroma was 0.006–0.012 with a fifth of its disc
    // at literally zero chroma. There was almost no picture there for noise to
    // move. This re-runs it against a tone chain that has one.
    if extra == "decide" {
        println!(
            "{:<22} {:>7} {:>8} {:>7} {:>7} {:>7} {:>8} {:>8} {:>8} {:>7}",
            "configuration", "C%", "C@half", "p5", "p50", "p95", "C p50", "flat@top", "rho", "A"
        );
        let mut sheets: Vec<(String, Pixmap)> = Vec::new();
        for (name, chain, look) in round5_panels() {
            let sky = Sky::build(&features, Entropy::Measured, chain).expect("the sky builds");
            let volume = volume_for(&sky, size, look);
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            // The ordering, on this configuration's own field: the integral with
            // no haze, no glare and no marks, against the finished luminance.
            let bare = Look {
                core_weight: 1.0,
                haze_weight: 0.0,
                glare: 0.0,
                marks: false,
                ..look
            };
            let (integral, _) = compose(&sky, &volume, opts, bare);
            let field = luma_of(&integral);
            let sheet: Vec<f64> = flatness::luma_plane(&pixmap);
            println!(
                "{name:<22} {:>7.2} {:>8.2} {:>7.0} {:>7.0} {:>7.0} {:>8.4} {:>8.2} {:>8.5} \
                 {:>7.2}",
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                shape.luma[0],
                shape.luma[1],
                shape.luma[2],
                shape.chroma[1],
                highlight_colour(&pixmap, &inside).1,
                spearman_at(&field, &sheet, &inside),
                condition_a(&pixmap, &ground, &map).median,
            );
            // **Every panel is checked, and an unrecorded panel says so.** This is
            // finding 19: the first repair of blocker 1 pinned the round-4
            // palette and then claimed a guard it had not built, so a drift in
            // `Palette::ROUND4` moved condition A by two codes with every mode
            // exiting 0. `decide` is the mode that draws the panels and produces
            // every number in the decision table, so the assertion belongs here.
            match accepted_panel(&stem, name, size) {
                Some(expected) if expected != digest_of(&pixmap) => {
                    eprintln!(
                        "FAIL: {stem}'s {name} panel renders 0x{:016x} and the archived panel is \
                         0x{expected:016x} — a preserved configuration has drifted",
                        digest_of(&pixmap)
                    );
                    std::process::exit(1);
                }
                Some(_) => println!("  {name}: reproduces its archived panel"),
                None => println!("  {name}: **unguarded** — no archived digest at {size}\u{b2}"),
            }
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
            sheets.push((name.to_owned(), pixmap));
        }
        // Round 3's own measurement of the seeded twin, re-run: how far does the
        // noise actually move the pixels, now that there are pixels to move?
        for (honest, seeded) in [(0_usize, 2_usize), (1, 3)] {
            let (median, p99, max, moved) = difference(&sheets[honest].1, &sheets[seeded].1);
            println!(
                "{} → {}: the seeded field moves a median of {median:.0} sRGB codes, p99 {p99:.0}, \
                 max {max:.0}, with {moved:.1}% of the disc moving 2 codes or more",
                sheets[honest].0, sheets[seeded].0,
            );
        }
        return;
    }

    // Round 5, half one, item 1: **intermittency**. A steeper monotone transfer
    // concentrates the bright material into knots and leaves the rest faint,
    // which is what the reference frames look like; a floor keeps "faint" from
    // becoming "absent", which is what they also look like. Both are monotone,
    // and the floor is additive so it cannot move the ordering at all.
    //
    // Reported with the three things the brief asks for — condition C, the share
    // of the disc below the star-visibility floor, and the chroma distribution —
    // plus the luminance percentiles, because a sweep that improves C by going
    // dark is not an improvement.
    if extra == "intermit" {
        println!(
            "{:<16} {:>6} {:>6} {:>6} {:>7} {:>7} {:>8} {:>8} {:>8}",
            "exponent, floor, gain", "p5", "p50", "p95", "dark%", "C%", "C@1280", "C p50", "C p99"
        );
        for (exponent, floor, gain) in [
            (ROUND4_EXPONENT, 0.0, ROUND4_GAIN),
            (3.60, 0.0, 1.15),
            (5.00, 0.0, 1.75),
            (6.50, 0.0, 2.45),
            (8.00, 0.0, 3.30),
            // The floor, kept in the sweep as the control for a change round 5
            // proposed and its own measurement rejected.
            (5.00, EMISSION_FLOOR, 1.75),
            (5.00, 0.10, 1.75),
        ] {
            let chain = Chain { exponent, floor };
            let sky = Sky::build(&features, Entropy::Measured, chain).expect("the sky builds");
            let look = Look {
                gain,
                ..Look::SHIPPED
            };
            let volume = volume_for(&sky, size, look);
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            println!(
                "{exponent:<5.2} {floor:<5.3} {gain:<5.2} {:>6.0} {:>6.0} {:>6.0} {:>7.2} \
                 {:>7.2} {:>8.2} {:>8.4} {:>8.4}",
                shape.luma[0],
                shape.luma[1],
                shape.luma[2],
                shape.dark,
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                shape.chroma[1],
                shape.chroma[3],
            );
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-i{:.0}-f{:.0}-g{:.0}.png",
                    exponent * 100.0,
                    floor * 1000.0,
                    gain * 100.0
                ),
            );
        }
        return;
    }

    // Is the seeded answer a fact about the noise or about one setting of it?
    // Round 3's amplitude was chosen against round 3's tone chain, so it is swept
    // here rather than inherited.
    if extra == "wisp" {
        println!(
            "{:<12} {:>7} {:>8} {:>7} {:>7} {:>8} {:>8} {:>8} {:>10}",
            "amplitude", "C%", "C@half", "p50", "p95", "C p50", "flat@top", "rho", "moves(med)"
        );
        let honest = render_look(&sky, &volume, opts, Look::SHIPPED);
        for wisp in [0.0_f64, 1.40, WISP_AMPLITUDE, 4.50, 7.00] {
            let look = Look {
                seeded: wisp > 0.0,
                wisp,
                ..Look::SHIPPED
            };
            let bare = Look {
                core_weight: 1.0,
                haze_weight: 0.0,
                glare: 0.0,
                marks: false,
                ..look
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let (integral, _) = compose(&sky, &volume, opts, bare);
            let field = luma_of(&integral);
            let sheet: Vec<f64> = flatness::luma_plane(&pixmap);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            println!(
                "{wisp:<12.2} {:>7.2} {:>8.2} {:>7.0} {:>7.0} {:>8.4} {:>8.2} {:>8.5} {:>10.0}",
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                shape.luma[1],
                shape.luma[2],
                shape.chroma[1],
                highlight_colour(&pixmap, &inside).1,
                spearman_at(&field, &sheet, &inside),
                difference(&honest, &pixmap).0,
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-w{:.0}.png", wisp * 100.0),
            );
        }
        return;
    }

    // Print [`digest_of`] for finished PNGs, so that `ACCEPTED_2048` is
    // regenerated rather than transcribed.
    if extra == "digest" {
        for path in args.iter().skip(4) {
            match read_png(path) {
                Ok(pixmap) => println!(
                    "0x{:016x}  {}x{}  {}",
                    digest_of(&pixmap),
                    pixmap.width(),
                    pixmap.height(),
                    short(path)
                ),
                Err(error) => {
                    eprintln!("{path}: {error}");
                    std::process::exit(2);
                }
            }
        }
        return;
    }

    // Round 6's second move: **resolve the field instead of moving it**. One
    // sample per pixel must reproduce round 5 bit for bit; four should raise the
    // level-set statistic at the scales where it is short and nowhere else.
    if extra == "resolve" {
        let control = {
            let narrow = volume_for(&sky, size, Look::ROUND5);
            render_look(&sky, &narrow, opts, Look::ROUND5)
        };
        let digest = digest_of(&control);
        println!(
            "{:<8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7}",
            "samples", "C%", "C@half", "p50", "p95", "rho", "moves"
        );
        for samples in [1_u32, 2, 4] {
            let look = Look {
                converge: 0.0,
                supersample: samples,
                ..Look::SHIPPED
            };
            let volume = volume_for(&sky, size, look);
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            let bare = Look {
                core_weight: 1.0,
                haze_weight: 0.0,
                glare: 0.0,
                marks: false,
                ..look
            };
            let (integral, _) = compose(&sky, &volume, opts, bare);
            let field = luma_of(&integral);
            let sheet: Vec<f64> = flatness::luma_plane(&pixmap);
            println!(
                "{samples:<8} {:>8.2} {:>8.2} {:>8.0} {:>8.0} {:>8.5} {:>7.0}",
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                shape.luma[1],
                shape.luma[2],
                spearman_at(&field, &sheet, &inside),
                difference(&control, &pixmap).0,
            );
            if samples == 1 {
                println!(
                    "  one sample against round 5: {}",
                    if digest_of(&pixmap) == digest {
                        "**bit-identical**"
                    } else {
                        "DIFFERENT"
                    }
                );
            }
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-s{samples}.png"),
            );
        }
        return;
    }

    // Round 6's diagnosis: **the comb**. A perspective bundle offsets consecutive
    // slabs radially by `r · c / (L − 1)` on screen, and round 3's spacing
    // measurement already established the rule this breaks — consecutive slabs
    // must land closer together than a filament or the stack is N pictures
    // averaged rather than a volume. At the frame corner of a 1024² sheet,
    // `r ≈ 700 px`, so at `c = 0.25` over eight slabs the offset is **25 px**,
    // which is a radial smear.
    //
    // If that is the mechanism, the comb's amplitude must fall as `c/(L−1)` falls,
    // and it must fall the same way whether `c` shrinks or `L` grows. The stack's
    // *depth span* is held at round 3's 0.70 units throughout, so only the sample
    // count changes.
    if extra == "combs" {
        println!(
            "{:<16} {:>10} {:>9} {:>8} {:>8} {:>9}",
            "converge, layers", "offset px", "C%", "C@half", "rho", "moves"
        );
        let control = {
            let narrow = volume_for(&sky, size, Look::ROUND5);
            render_look(&sky, &narrow, opts, Look::ROUND5)
        };
        for (converge, count) in [
            (0.06_f64, LAYERS),
            (0.12, LAYERS),
            (0.25, LAYERS),
            (0.25, 16_usize),
            (0.25, 32),
            (0.55, 32),
        ] {
            let look = Look {
                converge,
                layers: count,
                ..Look::SHIPPED
            };
            // Hold the stack's depth span at round 3's, so the only thing the
            // layer count changes is how finely the ray is sampled.
            let step = LAYER_STEP * (LAYERS - 1) as f64 / (count.max(2) - 1) as f64;
            let volume = Volume::at(
                &sky,
                size,
                count,
                step,
                FRONT_DEPTH,
                look.disc,
                ray_spread(count, converge, look.plane),
            );
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let bare = Look {
                core_weight: 1.0,
                haze_weight: 0.0,
                glare: 0.0,
                marks: false,
                ..look
            };
            let (integral, _) = compose(&sky, &volume, opts, bare);
            let field = luma_of(&integral);
            let sheet: Vec<f64> = flatness::luma_plane(&pixmap);
            let corner = 0.5 * core::f64::consts::SQRT_2 * f64::from(size);
            println!(
                "{converge:<6.2} {count:<9} {:>10.1} {:>9.2} {:>8.2} {:>8.5} {:>9.0}",
                corner * converge / (count.max(2) - 1) as f64,
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                spearman_at(&field, &sheet, &inside),
                difference(&control, &pixmap).0,
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-v{:.0}-L{count}.png", converge * 100.0),
            );
        }
        return;
    }

    // Round 6: the ray bundle's convergence, swept — and the first thing it does
    // is prove that a parallel bundle is round 5's sheet **bit for bit**, because
    // a sweep whose zero point is not the accepted render is a sweep of something
    // else.
    if extra == "converge" {
        // The control's grid must be the **narrow** one: widening the transport
        // grid moves every sample position, so a parallel render on a widened
        // grid is not bit-identical to round 5 either.
        //
        // And it is built through [`Volume::build`] — round 5's own constructor,
        // whose spread is a literal 1.0 — rather than through `volume_for`,
        // which asks [`ray_spread`] and therefore [`slab_scale`]. That
        // distinction is not fussiness: running the reviewer's mutation against
        // the first version of this check found a **second** shared-input
        // channel that neither of us had listed. Perturbing `slab_scale`'s
        // zero-convergence return by 1e-9 changes `ray_spread` to
        // 1.000_000_000_1, which changes the *grid's* edge from 256 to 257 at
        // 512² and shifts its origin — for the control as much as for the
        // treatment, so both moved together and the comparison passed while the
        // sheet changed. A cross-check is only as independent as its most shared
        // input, and the way to find the shared one is to run the mutation.
        let narrow = Volume::build(&sky, size, Look::ROUND5.disc);
        let control = render_look(&sky, &narrow, opts, Look::ROUND5);
        let digest = digest_of(&control);
        // **The first of the two assertions, and it is an assertion.** The
        // control is drawn by the parallel sampler; where a committed digest
        // exists for this subject and canvas it must reproduce round 5's
        // accepted sheet, or the process fails.
        match accepted_digest(&stem, size) {
            Some(expected) if expected != digest => {
                eprintln!(
                    "FAIL: {stem} at {size}\u{b2} renders 0x{digest:016x} and round 5's accepted \
                     sheet is 0x{expected:016x}"
                );
                std::process::exit(1);
            }
            Some(expected) => println!(
                "the parallel sampler reproduces round 5's accepted sheet: 0x{expected:016x}"
            ),
            None => println!(
                "no accepted digest is recorded for {stem} at {size}\u{b2} \u{2014} the \
                 cross-check below is the whole of the assertion at this canvas"
            ),
        }
        write_png(
            &control,
            &features,
            &format!("{outdir}/{stem}-c0-control.png"),
        );
        println!(
            "{:<10} {:>7} {:>9} {:>9} {:>9} {:>8} {:>8} {:>7} {:>9}",
            "conv, plane", "spread", "near s", "far s", "off-disc%", "C%", "C@half", "rho", "moves"
        );
        for (converge, plane) in [
            (0.0_f64, REFERENCE_PLANE),
            (0.25, REFERENCE_PLANE),
            (0.55, REFERENCE_PLANE),
            (0.90, REFERENCE_PLANE),
            (1.40, REFERENCE_PLANE),
            // The two arrangements that minify, kept in the sweep because the
            // cost of minification is the reason the reference plane is where it
            // is, and a cost nobody can re-measure is a cost nobody can check.
            (0.55, 0.5),
            (0.55, 0.0),
        ] {
            let look = Look {
                converge,
                plane,
                bundle: Bundle::Pinhole,
                ..Look::SHIPPED
            };
            let volume = volume_for(&sky, size, look);
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let bare = Look {
                core_weight: 1.0,
                haze_weight: 0.0,
                glare: 0.0,
                marks: false,
                ..look
            };
            let (integral, _) = compose(&sky, &volume, opts, bare);
            let field = luma_of(&integral);
            let sheet: Vec<f64> = flatness::luma_plane(&pixmap);
            let (median, _, _, _) = difference(&control, &pixmap);
            println!(
                "{converge:<5.2} {plane:<4.1} {:>7.3} {:>9.3} {:>9.3} {:>9.2} {:>8.2} {:>8.2} \
                 {:>7.5} {:>9.0}",
                ray_spread(LAYERS, converge, look.plane),
                slab_scale(0, LAYERS, converge, look.plane),
                slab_scale(LAYERS - 1, LAYERS, converge, look.plane),
                100.0 * off_disc_share(look, size),
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                spearman_at(&field, &sheet, &inside),
                median,
            );
            if converge == 0.0 && plane == REFERENCE_PLANE {
                // **The second assertion, and the non-vacuous one.** `pixmap` is
                // drawn here by the *pinhole* sampler at zero convergence and
                // `control` by the *parallel* one; the two are separately written
                // expressions (see [`Bundle`]), so this equality is falsified by
                // any error in the perspective arithmetic — `slab_scale`, the
                // multiplication, or the fold clip.
                if digest_of(&pixmap) != digest || pixmap.data() != control.data() {
                    let (median, p99, max, moved) = difference(&control, &pixmap);
                    eprintln!(
                        "FAIL: the pinhole sampler at zero convergence is not the parallel \
                         sampler — median {median:.0} codes, p99 {p99:.0}, max {max:.0}, \
                         {moved:.2}% of the frame moved 2 codes or more"
                    );
                    std::process::exit(1);
                }
                println!(
                    "  the pinhole sampler at zero convergence is bit-identical to the \
                     parallel one, at the shipped crop"
                );
                // The same comparison at a crop where the clip is **live**: at
                // `disc` 0.43 the frame's corner reaches 1.645 of the disc
                // radius, so both terms of the pinhole `outside` test fire. At
                // the shipped crop they cannot fire at all (max in-frame radius
                // 0.9428), so without this row no mutation to the clip is
                // detectable — see [`Bundle`].
                let rimmed = Look {
                    disc: ROUND3_DISC_RADIUS,
                    ..look
                };
                let rimmed_control = Look {
                    disc: ROUND3_DISC_RADIUS,
                    ..Look::ROUND5
                };
                let wide = Volume::build(&sky, size, ROUND3_DISC_RADIUS);
                let a = render_look(&sky, &wide, opts, rimmed_control);
                let b = render_look(&sky, &wide, opts, rimmed);
                if a.data() != b.data() {
                    let (median, p99, max, moved) = difference(&a, &b);
                    eprintln!(
                        "FAIL: with the rim in frame the two samplers disagree — median \
                         {median:.0} codes, p99 {p99:.0}, max {max:.0}, {moved:.2}% of the frame \
                         moved 2 codes or more"
                    );
                    std::process::exit(1);
                }
                println!(
                    "  and with the rim in frame (disc {ROUND3_DISC_RADIUS}), where both clip \
                     terms are live"
                );
            }
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-v{:.0}-p{:.0}.png",
                    converge * 100.0,
                    plane * 10.0
                ),
            );
        }
        return;
    }

    // Round 5's answer to "our teal reads electric": it is not the top of the
    // chroma distribution, it is the middle.
    //
    // Measured against the references, this plate's chroma distribution is
    // sharply peaked near neutral with a thin tail — p50/p95 of 0.028/0.081 on
    // `kernel32` against the Pillars' 0.043/0.077 and Carina's 0.050/0.107, and a
    // maximum of 0.092 against their 0.154–0.171. **Our top end does not
    // overshoot theirs; our middle undershoots it**, so a saturated pixel sits
    // against a near-neutral surround and reads as electric on local contrast.
    //
    // The lever that raises the middle **without** a third anchor, and therefore
    // without amending §7.16.5's "two chosen colours and a stretch between them":
    // the straight Oklab segment's closest approach to the neutral axis is set by
    // how nearly *opposite* the two hues are. At 34° and 197° — 163° apart — it
    // passes 0.010 from neutral, so two thirds of the ramp is nearly grey. Moving
    // the cool end round bows the same segment away from the axis.
    if extra == "hue" {
        println!(
            "{:<10} {:>9} {:>8} {:>8} {:>8} {:>8} {:>7}",
            "cool hue", "min C", "C p25", "C p50", "C p95", "A", "C%"
        );
        for hue in [197.0_f64, 185.0, 172.0, 160.0, 148.0] {
            let palette = Palette {
                high: RampEnd {
                    hue,
                    ..Palette::SHIPPED.high
                },
                ..Palette::SHIPPED
            };
            let look = Look {
                palette,
                ..Look::SHIPPED
            };
            let ramp = HueRamp::new(palette);
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            println!(
                "{hue:<10.0} {:>9.4} {:>8.4} {:>8.4} {:>8.4} {:>8.2} {:>7.2}",
                ramp.realised_chroma().1,
                shape.chroma[0],
                shape.chroma[1],
                shape.chroma[2],
                condition_a(&pixmap, &ground, &map).median,
                condition_c(&pixmap, &map).0,
            );
            // The fifth number-printing mode, found by asking the review's
            // question of the whole list rather than of one mode: `Palette::SHIPPED`'s
            // own doc comment quotes this sweep ("it passes 0.024", "median chroma
            // rises from 0.020 to 0.023", "condition A costs one code of its 28"),
            // and nothing checked it. All four figures reproduced when this pass
            // re-ran them — 0.0099 → 0.0236 min chroma, 0.0198 → 0.0227 median,
            // A 28.33 → 27.23 — so the guard records what is right rather than
            // repairing what was wrong, which is the cheaper of the two orders.
            let digest = digest_of(&pixmap);
            let name = format!("h{hue:.0}");
            match accepted_panel(&stem, &name, size) {
                Some(expected) if expected != digest => {
                    eprintln!(
                        "FAIL: {stem}'s {name} sweep row is 0x{digest:016x} and the archived \
                         one is 0x{expected:016x} — the ramp sweep behind the shipped \
                         palette's own quoted figures has drifted"
                    );
                    std::process::exit(1);
                }
                Some(_) => {}
                None => {
                    let hex = format!("0x{digest:016x}");
                    println!("  {name}: **unguarded** at {size}\u{b2}, digest {hex}");
                }
            }
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-h{hue:.0}.png"),
            );
        }
        return;
    }

    // Round 5, half one, item 2: the **shape** of the absorption, not its
    // amount. See `DUST_EXPONENT`.
    if extra == "dustexp" {
        println!(
            "{:<14} {:>6} {:>6} {:>6} {:>7} {:>7} {:>8} {:>9}",
            "depth, exponent", "p5", "p50", "p95", "dark%", "C%", "C@1280", "flat@top"
        );
        for (dust, exponent) in [
            (DUST_DEPTH, ROUND4_DUST_EXPONENT),
            (DUST_DEPTH, 3.50),
            (DUST_DEPTH, 5.00),
            (DUST_DEPTH, 7.00),
            (12.0, 5.00),
            (18.0, 7.00),
            (30.0, 9.00),
        ] {
            let look = Look {
                dust,
                dust_exponent: exponent,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let map = patch_map(size, look.disc);
            let inside = disc_pixels(size, look.disc);
            let shape = sheet_shape(&pixmap, &inside);
            println!(
                "{dust:<6.1} {exponent:<7.2} {:>6.0} {:>6.0} {:>6.0} {:>7.2} {:>7.2} {:>8.2} \
                 {:>9.2}",
                shape.luma[0],
                shape.luma[1],
                shape.luma[2],
                shape.dark,
                condition_c(&pixmap, &map).0,
                condition_c_at(&pixmap, look.disc, 2),
                highlight_colour(&pixmap, &inside).1,
            );
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-k{:.0}-e{:.0}.png",
                    dust * 10.0,
                    exponent * 100.0
                ),
            );
        }
        return;
    }

    // Round 5, half one, item 3: **does the transport fold at fine scales, and
    // may it?** No render — the answer is arithmetic, and if a spectrum folds it
    // is rejected before anything is drawn.
    if extra == "spectra" {
        println!(
            "{:<26} {:>9} {:>9} {:>10} {:>12} {:>10} {:>9} {:>9}",
            "persistence, lacunarity, oct",
            "fold@h",
            "fold@h/64",
            "min detJ",
            "rms|detJ-1|",
            "med sep px",
            "p99 sep",
            "over 1px%"
        );
        for (persistence, lacunarity, octaves) in [
            (WARP.persistence, WARP.lacunarity, WARP.octaves),
            (0.62, 2.0, 4),
            (0.80, 3.0, 4),
            (0.90, 3.0, 4),
            (0.62, 3.0, 6),
            (0.80, 2.0, 6),
        ] {
            let curl = Curl {
                persistence,
                lacunarity,
                octaves,
                ..WARP
            };
            let probe = Projection {
                noise: sky.projection.noise,
                warp: curl,
            };
            let report = measure_flow(&probe, 4);
            let fine = measure_flow_at(&probe, 4, 1.0 / 262_144.0);
            let (median, p99, over) = source_separation(&probe, 4, size);
            println!(
                "{persistence:<12.2} {lacunarity:<11.2} {octaves:<2} {:>9.4} {:>9.4} {:>10.4} \
                 {:>12.5} {:>10.3} {:>9.3} {:>9.2}",
                report.folded, fine.folded, report.min_det, report.rms_residual, median, p99, over,
            );
            let probe_sky = Sky::warped(&features, Entropy::Measured, Chain::SHIPPED, curl)
                .expect("the sky builds");
            let probe_volume = volume_for(&probe_sky, size, Look::SHIPPED);
            let pixmap = render_look(&probe_sky, &probe_volume, opts, Look::SHIPPED);
            write_png(
                &pixmap,
                &features,
                &format!(
                    "{outdir}/{stem}-p{:.0}-l{:.0}-o{octaves}.png",
                    persistence * 100.0,
                    lacunarity * 100.0
                ),
            );
        }
        return;
    }

    // The exposure sweep. The target is not a taste: three Hubble press images
    // measured in sRGB code luminance run p5/p50/p95 of **39/81/128** (the 2015
    // Pillars), **53/103/188** (the Carina panorama) and **26/70/99** (the
    // Lagoon), and round 3's sheet runs 4/85/243 — the same median through a
    // range four times as wide, which is what "no black and no white in a press
    // image" means in numbers.
    if extra == "dose" {
        println!(
            "{:<18} {:>6} {:>6} {:>6} {:>7} {:>8} {:>9} {:>7}",
            "exponent, gain", "p5", "p50", "p95", "C%", "sat@top", "flat@top", "hot%"
        );
        for exponent in [1.45_f64, 1.85, 2.40, 3.20] {
            let chain = Chain {
                exponent,
                floor: Chain::SHIPPED.floor,
            };
            let sky = Sky::build(&features, Entropy::Measured, chain).expect("the sky builds");
            let volume = Volume::build(&sky, size, Look::SHIPPED.disc);
            for gain in [0.55_f64, 0.75, 1.05] {
                let look = Look {
                    gain,
                    ..Look::SHIPPED
                };
                let pixmap = render_look(&sky, &volume, opts, look);
                let map = patch_map(size, look.disc);
                let inside = disc_pixels(size, look.disc);
                let (sat, flat) = highlight_colour(&pixmap, &inside);
                let luminance = flatness::luma_plane(&pixmap);
                let mut sorted: Vec<f64> = inside.iter().map(|slot| luminance[*slot]).collect();
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
                let pick = |p: f64| {
                    sorted[((p * (sorted.len() - 1) as f64) as usize).min(sorted.len() - 1)]
                };
                let hot = 100.0
                    * inside
                        .iter()
                        .filter(|slot| {
                            let pixel = pixmap.pixels()[**slot].demultiply();
                            pixel.red().max(pixel.green()).max(pixel.blue()) >= 254
                        })
                        .count() as f64
                    / inside.len().max(1) as f64;
                println!(
                    "{exponent:<6.2} {gain:<11.2} {:>6.0} {:>6.0} {:>6.0} {:>7.2} {:>8.3} {:>9.2} {:>7.2}",
                    pick(0.05),
                    pick(0.50),
                    pick(0.95),
                    condition_c(&pixmap, &map).0,
                    sat,
                    flat,
                    hot,
                );
                write_png(
                    &pixmap,
                    &features,
                    &format!(
                        "{outdir}/{stem}-e{:.0}-g{:.0}.png",
                        exponent * 100.0,
                        gain * 100.0
                    ),
                );
            }
        }
        return;
    }

    // The ordering measurement §7.16.4's surviving claim needs, and the one
    // round 3 asserted without taking: the Spearman rank correlation between
    // the volume integral and the sheet's own luminance, stage by stage.
    if extra == "tone" {
        let bare = Look {
            core_weight: 1.0,
            haze_weight: 0.0,
            glare: 0.0,
            marks: false,
            ..Look::SHIPPED
        };
        let (integral, _) = compose(&sky, &volume, opts, bare);
        let field = luma_of(&integral);
        let inside = disc_pixels(size, Look::SHIPPED.disc);
        println!(
            "{:<26} {:>12} {:>12} {:>12} {:>12}",
            "stage", "rho(light)", "rho(sheet)", "sat@top", "flat@top%"
        );
        for (name, look) in [
            ("integral only", bare),
            (
                "+ haze",
                Look {
                    marks: false,
                    glare: 0.0,
                    ..Look::SHIPPED
                },
            ),
            (
                "+ glare",
                Look {
                    marks: false,
                    ..Look::SHIPPED
                },
            ),
            ("+ marks (shipped)", Look::SHIPPED),
            (
                "round 3's chain",
                Look {
                    tone: Shoulder::PerChannel,
                    ..Look::SHIPPED
                },
            ),
        ] {
            let (light, _) = compose(&sky, &volume, opts, look);
            let composed = luma_of(&light);
            let pixmap = render_look(&sky, &volume, opts, look);
            let sheet = flatness::luma_plane(&pixmap);
            let (sat, flat) = highlight_colour(&pixmap, &inside);
            let (light_rho, sheet_rho) = (
                spearman_at(&field, &composed, &inside),
                spearman_at(&field, &sheet, &inside),
            );
            println!("{name:<26} {light_rho:>12.5} {sheet_rho:>12.5} {sat:>12.3} {flat:>12.2}");
            // §7.16.4's row is stated in these two columns, so they are checked
            // against the document at the precision the document prints —
            // blocker 32's lesson applied to the other table §7.16 quotes from a
            // mode rather than from an archive.
            if let Some((quoted_light, quoted_sheet)) = tone_stage(&stem, name, size) {
                if !prints_as(light_rho, quoted_light, 5) || !prints_as(sheet_rho, quoted_sheet, 5)
                {
                    eprintln!(
                        "FAIL: {stem}'s {name} stage measures {light_rho:.5} / {sheet_rho:.5} \
                         and \u{a7}7.16.4's ladder says {quoted_light:.5} / {quoted_sheet:.5} — \
                         the ordering claim and the mode that measures it disagree"
                    );
                    std::process::exit(1);
                }
            } else {
                println!("  {name}: **unguarded** at {size}\u{b2}");
            }
        }
        return;
    }

    // The gate. §7.16.6's two conditions plus round 2's third, on the plate
    // and on both controls, with and without the marks.
    //
    // **Two geometries, and the second is not decoration.** Round 4 crops the
    // disc, so the 64-patch partition §7.16.6 defines on the *disc* loses the
    // patches that fall outside the frame; every figure is therefore taken
    // twice, once on the shipped crop and once at round 3's disc radius, so
    // that a change in the number can be attributed to the picture or to the
    // instrument but not left ambiguous between them. Pass `full` as the fifth
    // argument for the uncropped geometry.
    //
    // The seeded twin is **not** rendered here. Round 3 built it, measured it
    // and declined it, and that decision stands (§7.16's seed list); it is
    // still one argument away — `seeded` — so the decision remains checkable
    // rather than merely recorded.
    let disc = if args.iter().any(|arg| arg == "full") {
        ROUND3_DISC_RADIUS
    } else {
        Look::SHIPPED.disc
    };
    let with_seeded = args.iter().any(|arg| arg == "seeded");
    let patches = patch_map(size, disc);
    let volume = volume_for(
        &sky,
        size,
        Look {
            disc,
            ..Look::SHIPPED
        },
    );
    println!(
        "disc radius {disc:.4} of the canvas edge — {:.1}% of the disc in frame, {:.1}% of the \
         stars",
        100.0 * disc_kept(0.5 / disc),
        100.0 * sky.stars_in_frame(0.5 / disc),
    );
    println!(
        "{:<16} {:>9} {:>9} {:>7} {:>7} {:>8} {:>8} {:>7} {:>7}",
        "variant", "A", "A(code)", "B%", "C%", "patches", "ink%", "M", "F%"
    );
    let mut plate_a = [0.0_f64; 2];
    let mut plate_b = [0.0_f64; 2];
    let mut plate_c = [0.0_f64; 2];
    let mut flat_a = [0.0_f64; 2];
    let mut permuted_b = [0.0_f64; 2];
    let mut seeded_a = [0.0_f64; 2];
    let mut seeded_b = [0.0_f64; 2];
    let mut seeded_c = [0.0_f64; 2];
    for (lane, marks) in [(0_usize, true), (1_usize, false)] {
        for variant in [Entropy::Measured, Entropy::Flattened, Entropy::Permuted] {
            let sky = Sky::build(&features, variant, Chain::SHIPPED).expect("the sky builds");
            let look = Look {
                marks,
                disc,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            let c = condition_c(&pixmap, &patches).0;
            let measured = flatness::measure_plate(&pixmap, opts, FurnitureMode::None);
            let suffix = if marks { "" } else { "-field" };
            let name = format!("{}{suffix}", variant.tag());
            // **The gate is the plate's ship/no-ship measurement, and it was the
            // sixth number-printing mode with no assertion** — found by asking
            // the review's blocker-32 question of the whole list instead of one
            // mode. Guarded on the same terms as everything else: a recorded
            // digest per panel, an explicit "unguarded" when there is none.
            let digest = digest_of(&pixmap);
            match accepted_panel(&stem, &name, size) {
                Some(expected) if expected != digest => {
                    eprintln!(
                        "FAIL: {stem}'s {name} gate panel is 0x{digest:016x} and the archived one \
                         is 0x{expected:016x} — the measurement this plate ships or does not ship \
                         on has drifted"
                    );
                    std::process::exit(1);
                }
                Some(_) => {}
                None => {
                    let hex = format!("0x{digest:016x}");
                    println!("  {name}: **unguarded** at {size}\u{b2}, digest {hex}");
                }
            }
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
            if variant == Entropy::Measured {
                plate_a[lane] = a.median;
                plate_b[lane] = b;
                plate_c[lane] = c;
            }
            if variant == Entropy::Flattened {
                flat_a[lane] = a.median;
            }
            if variant == Entropy::Permuted {
                permuted_b[lane] = b;
            }
            println!(
                "{name:<16} {:>9.2} {:>9.2} {:>7.2} {:>7.2} {:>8} {:>8.2} {:>7.2} {:>7.2}",
                a.median,
                a.median_code_space,
                b,
                c,
                a.patches,
                100.0 * a.ink,
                measured.median_sigma,
                measured.flat_percent,
            );
        }
        if !with_seeded {
            continue;
        }
        // The fallback, rendered beside the honest one so the choice is by eye
        // and not by argument: the same stack, modulated by seeded fractal
        // noise in material coordinates. Its own controls are rendered too,
        // because a fallback that cannot be measured is not an option.
        for variant in [Entropy::Measured, Entropy::Permuted] {
            let sky = Sky::build(&features, variant, Chain::SHIPPED).expect("the sky builds");
            let look = Look {
                marks,
                disc,
                ..Look::SEEDED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts, look);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            let c = condition_c(&pixmap, &patches).0;
            let measured = flatness::measure_plate(&pixmap, opts, FurnitureMode::None);
            let suffix = if marks { "" } else { "-field" };
            let name = format!("seeded-{}{suffix}", variant.tag());
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
            if variant == Entropy::Measured {
                seeded_a[lane] = a.median;
                seeded_b[lane] = b;
                seeded_c[lane] = c;
            } else {
                seeded_b[lane] -= b;
            }
            println!(
                "{name:<16} {:>9.2} {:>9.2} {:>7.2} {:>7.2} {:>8} {:>8.2} {:>7.2} {:>7.2}",
                a.median,
                a.median_code_space,
                b,
                c,
                a.patches,
                100.0 * a.ink,
                measured.median_sigma,
                measured.flat_percent,
            );
        }
    }
    for (lane, what) in [(0_usize, "sheet"), (1_usize, "field")] {
        if with_seeded {
            println!(
                "{stem} seeded ({what}): A = {:.2}, B margin = {:.2}, C = {:.2}% — the fallback, \
                 whose finest structural band is not a measurement",
                seeded_a[lane], seeded_b[lane], seeded_c[lane],
            );
        }
        println!(
            "{stem} ({what}): A = {:.2} of {JOIN_BAR:.0} (flattened control {:.2}) — {}; B = \
             {:.2}% against {:.2}%, margin {:.2} of {WIRING_MARGIN:.0} — {}; C = {:.2}% of \
             {PLATEAU_CEILING:.0}% — {}",
            plate_a[lane],
            flat_a[lane],
            verdict(plate_a[lane] >= JOIN_BAR),
            plate_b[lane],
            permuted_b[lane],
            plate_b[lane] - permuted_b[lane],
            verdict(plate_b[lane] - permuted_b[lane] > WIRING_MARGIN),
            plate_c[lane],
            verdict(plate_c[lane] <= PLATEAU_CEILING),
        );
    }
}

fn verdict(passed: bool) -> &'static str {
    if passed {
        "clears"
    } else {
        "FAILS"
    }
}

fn short(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Read a finished PNG back, so a render from an earlier round can be scored
/// under a condition that did not exist when it was made.
fn read_png(path: &str) -> Result<Pixmap, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{error}"))?;
    let mut reader = png::Decoder::new(file)
        .read_info()
        .map_err(|error| format!("{error}"))?;
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("{error}"))?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "{:?}/{:?}, wanted 8-bit RGBA",
            info.color_type, info.bit_depth
        ));
    }
    let mut pixmap = Pixmap::new(info.width, info.height).ok_or("a square canvas")?;
    for (slot, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        let base = slot * 4;
        // The renders are opaque, so straight and premultiplied agree.
        *pixel = tiny_skia::ColorU8::from_rgba(
            buffer[base],
            buffer[base + 1],
            buffer[base + 2],
            buffer[base + 3],
        )
        .premultiply();
    }
    Ok(pixmap)
}

/// Writing files is the example's job, not the library's (invariant B1).
fn write_png(pixmap: &Pixmap, features: &Features, path: &str) {
    let metadata =
        exeviz_render::png::PngMetadata::new(features, &AstrographProto, &CapReport::none());
    let encoded = exeviz_render::png::encode(pixmap, &metadata).expect("the PNG encodes");
    std::fs::write(path, encoded).expect("writing the render");
}

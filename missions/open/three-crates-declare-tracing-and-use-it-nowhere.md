---
name: three-crates-declare-tracing-and-use-it-nowhere
description: "Two workspace crates declare the tracing dependency and reference it nowhere in the crate: octo-adapter-wechat and octo-core, each with zero references in any .rs file including tests and no feature gate that could use one. A third, octo-ident-storage, declared tracing.workspace = true and used it nowhere when this was found; it now uses it for RFC-0957-A2's R19 unattributed-revocation report channel, so its declaration is no longer part of this finding. Cargo does not warn about an unused dependency, so no gate in this tree can see the remaining two. A declared dependency is a statement about what a crate needs, and an unused one makes that statement false. Found 2026-12-06 while scoping RFC-0957-A2's AC11 report sink, whose mission asserted the opposite — that octo-ident-storage has no dependency that could carry an operator channel."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0206
---

# Mission `three-crates-declare-tracing-and-use-it-nowhere` v1.0

## Status

Open. Found 2026-12-06 while scoping RFC-0957-A2's AC11's report sink. The
sibling mission `an-unattributed-revocation-has-no-report-sink` asserted that
`octo-ident-storage` "has no dependency that could carry one", and the manifest
says otherwise — which is how this surfaced.

## Correction — what has landed since this was filed (2026-12-09)

The audit asked for this count specifically, and **it is wrong in both
directions**: the title says three, the file says two remain, and the tree says
**six**.

**Claims that no longer hold.**

- "Two still do" / the table listing only `octo-adapter-wechat` and `octo-core`.
  Six crates declare `tracing` as a plain dependency and reference it in **no**
  `.rs` file anywhere in the crate — `src`, `tests`, `benches` and `examples`
  included:

  | Crate                          | Declaration                       |
  | ------------------------------ | --------------------------------- |
  | `crates/octo-adapter-wechat`   | `tracing = "0.1"` (Cargo.toml:23) |
  | `crates/octo-adapter-qq`       | `tracing = "0.1"` (Cargo.toml:23) |
  | `crates/octo-adapter-dingtalk` | `tracing = "0.1"` (Cargo.toml:23) |
  | `crates/octo-adapter-lark`     | `tracing = "0.1"` (Cargo.toml:23) |
  | `crates/octo-core`             | `tracing = "0.1"` (Cargo.toml:13) |
  | `crates/octo-registry`         | `tracing = "0.1"` (Cargo.toml:13) |

  None of the six has a `[features]` entry that could gate a use. 38 crates
  declare `tracing` in total; the other 32 reference it somewhere.

- "no script among the ten doc lints that reads a manifest's dependency list
  against its source", and "it is invisible to every gate this repository runs".
  `scripts/lint-unused-deps.py` does exactly that — it reads `cargo metadata`,
  walks each crate's Rust sources and reports declared dependencies no source
  names. It is a **report, not a gate**, and it is **unwired** (no
  `.github/workflows/` reference), so the substance of the claim survives: no
  gate reports it. But the claim that no script looks is now false.

**Claim that still holds.** `octo-ident-storage` left the finding, as the file
says: the rationale comment is at `crates/octo-ident-storage/Cargo.toml:67-71`
and the use is `crates/octo-ident-storage/src/unattributed_report.rs`
(`tracing::warn!` at `:163`, `:176`, `:210`, `:222`).

**What remains open.** The per-crate decision the mission asks for — intended or
vestigial — for six crates rather than two. The file's rule still applies: this
mission records, it does not remove.

**Not verified.** I did not run `scripts/lint-unused-deps.py` or
`cargo metadata`; the count above is a direct manifest-plus-source scan, which
over-counts use only if a crate names `tracing` in a comment or string literal —
none of the six names it at all.

## The finding

**As found, three crates declared `tracing` and referenced it nowhere. Two
still do** — `octo-ident-storage` left this finding on 2026-12-06, when the
report channel for RFC-0957-A2's R19 was implemented over it
(`crates/octo-ident-storage/src/unattributed_report.rs`), so its declaration is
now justified by a use and carries a rationale comment in the manifest.

| Crate                 | Declaration       | References in the crate |
| --------------------- | ----------------- | ----------------------- |
| `octo-adapter-wechat` | `tracing = "0.1"` | 0                       |
| `octo-core`           | `tracing = "0.1"` | 0                       |

| Left this finding    | Declaration                | Now used by                                      |
| -------------------- | -------------------------- | ------------------------------------------------ |
| `octo-ident-storage` | `tracing.workspace = true` | `src/unattributed_report.rs` (RFC-0957-A2's R19) |

Each count is over the **whole crate**, tests and benches included, and neither
of the remaining two has a `[features]` section that could gate a use.

## Why no gate reports it

**Cargo does not warn about an unused dependency.** There is no compiler
diagnostic, no clippy lint in the tree's `-D warnings` run, and no script among
the ten doc lints that reads a manifest's dependency list against its source. So
this is invisible to every gate this repository runs — which is a different kind
of finding from a failing gate: it is a class of defect **no gate looks for**.

## Why it matters

**A declared dependency is a statement about what a crate needs, and an unused
one makes that statement false.** Three consequences follow, and the third is
the one that bit this session:

1. **The dependency surface is larger than the crate's real needs.** A Layer C
   crate that declares a diagnostics framework it never calls is carrying an
   edge its code does not justify, and CLAUDE.md's rule is that a non-trivial
   dependency entry carries a comment saying why it is there — `octo-ident-storage`'s
   entry sits under `# Standard workspace deps.` with no rationale, which is
   exactly the shape that rule exists to prevent.
2. **It is a false signal to a reader.** A maintainer reading the manifest
   concludes the crate emits diagnostics, and a reviewer looking for an operator
   channel finds none — the manifest and the source disagree, and the manifest is
   the document a reader trusts first.
3. **It misled a mission into a false claim.** The report-sink mission concluded
   that no dependency could carry an operator channel, and therefore that the
   destination was "an architecture decision among options that do not exist".
   The dependency was already declared. The decision is real — what the channel
   carries and how it is bounded — but it is not a new dependency edge.

## What this mission must do

1. **Decide, per crate, whether the dependency is intended or vestigial.** An
   unused dependency that was never used is a manifest defect; one that was
   removed from the source while the manifest kept it is a different record.
2. **Do not delete on inference.** Whether an unused dependency should be
   removed is a maintainer's decision, not a side effect of finding it — the
   same rule this tree applies to unused helpers, which are retained rather than
   deleted. This mission records; it does not remove.
3. **Decide whether a gate should exist.** A check that reads each manifest's
   dependencies against its source is cheap to write and would catch this class.
   Whether it should be blocking depends on the answer to 1: a tree with a
   handful of intentional declarations cannot adopt a gate that reports them.

## Acceptance

- Each of the remaining two declarations is classified as intended or
  vestigial, with the reason recorded in the manifest's own comment.
  `octo-ident-storage`'s is settled: it is intended, and its manifest entry now
  says what it is for.
- A decision is recorded on whether a manifest-versus-source check is worth
  having, and if it is, whether it is blocking.
- No dependency is removed without the maintainer's approval.

## References

- `crates/octo-ident-storage/Cargo.toml` — `tracing.workspace = true`
- `crates/octo-adapter-wechat/Cargo.toml` — `tracing = "0.1"`
- `crates/octo-core/Cargo.toml` — `tracing = "0.1"`
- The sibling mission `an-unattributed-revocation-has-no-report-sink`, whose
  item 3 this finding corrected

## The check now exists, and it found far more than this mission did

`scripts/lint-unused-deps.py` is a **report**, not a blocking gate. It reads
`cargo metadata --no-deps`, takes each dependency's identifier — the `rename`
when there is one, otherwise the package name, with hyphens as underscores —
and counts word-bounded occurrences across every `.rs` file in the package:
`src`, `tests`, `benches`, `examples` and `build.rs`. It reports a declaration
whose count is **zero**, and exits non-zero when it finds any, so a caller can
tell "clean" from "findings". It never edits a manifest.

**Operational note, learned by losing a cycle.** `lint-mission-paths.py`
resolves a path against **tracked** files, so a mission that names a script
created in the same change reports that path as dead until the script is staged.
`git add` the new script before running the battery; the finding is not a real
dead path.

**Measured against the tree:**

| Measure                                       | Value                     |
| --------------------------------------------- | ------------------------- |
| Workspace packages                            | 95                        |
| Rust files scanned                            | 1400                      |
| Declared dependencies                         | 1244                      |
| **Declarations no source in the crate names** | **120**, across 44 crates |

**This mission's own ground truth is confirmed in both directions.** It reports
`tracing` for `octo-adapter-wechat` and for `octo-core`, the two crates this
mission was filed for, and it does **not** report `tracing` for
`octo-ident-storage`, which left the finding when the R19 report channel landed.
A check that reproduced the known answer and the known non-answer is at least
measuring the thing it claims to measure.

**120 is an upper bound on the defect, not a defect count.** The script
documents three false-positive classes — link-only and `-sys` crates, an API
reached through another crate's re-export, and a dependency declared for a
feature nobody has implemented — and none of them is classified yet. It also
documents the opposite error: the match is word-bounded anywhere in the file, so
a crate named only in a comment or a string counts as **used**, which makes a
zero count strong and a non-zero count weak.

**What the shape of the findings says.** 50 of the 120 sit in 15 crates that
have a **single** `.rs` file — the adapter stubs, each carrying a full
dependency set. The rest are in real crates: `quota-router-core` has 174 files
and about 98 000 lines and still has 5 unreferenced declarations, and
`octo-whatsapp` has 245 files and 7. So this is not only a stub-crate
phenomenon, and a gate that assumed it was would be wrong.

## Two manifest rationales in `octo-ident-storage` are false

This is the mission's thesis in its sharpest form, and it was found by the
check rather than by reading. `octo-ident-storage` carries rationale comments
on both of its unreferenced dev-dependencies, and **both name a test that
exists and does not use the dependency**.

1. **`serde_json`** — the manifest says "`cargo metadata` over the workspace,
   for the one-package proof (TV-0977-13)". TV-0977-13 exists, in
   `tests/revocation_proofs.rs`, and it reads `Cargo.lock` with
   `std::fs::read_to_string` and counts `name = "stoolap"` with `str::matches`.
   Its own comment says the count is made on the lock file "so that the proof
   does not need the network". **It never touches JSON.** The identifier
   `serde_json` appears in no `.rs` file in the crate.
2. **`octo-storage`** — the manifest says "`octo-storage` facade for the
   per-adapter `register_roundtrip` fixture (RFC-0206 §Format Bypass Defense)".
   `tests/register_roundtrip.rs` exists and its only import is
   `octo_ident_storage::StoolapDidRegistry`; its own doc says it exercises the
   substrate's `open_in_memory` + `apply_pending` path. **It does not use the
   facade**, and the identifier `octo_storage` appears in no `.rs` file in the
   crate.

**A rationale comment that is false is worse than no comment.** The tree's rule
is that a non-trivial dependency entry carries a comment saying why it is
there; a comment that names a use which does not exist satisfies the rule's
form and defeats its purpose, because it stops the next reader from asking. The
two crates this mission was filed for have **no** rationale comment, and were
caught by a grep. These two have one, and were caught only by the check.

## What this changes about the mission

1. **Item 1 is no longer two declarations.** It is 120 candidates across 44
   crates, each needing the same judgement this mission made for `tracing`:
   intended, or vestigial. The two `octo-ident-storage` rationales show that
   "the manifest explains it" is not evidence — the explanation has to be
   checked against the source, exactly as a citation does.
2. **Item 3 is answered, with a measurement.** A manifest-versus-source check is
   **worth having**: it found 120 candidates in one run, including two whose
   stated rationale is false, and it reproduced this mission's own finding. It is
   **not ready to block**, because the false-positive classes are unclassified
   and a gate that reports link-only crates and re-exports will be disabled
   rather than fixed. Whether it blocks is a separate decision from whether it
   runs.
3. **The mission's framing is narrower than its finding.** It was filed as three
   crates declaring `tracing`. It is a slice of a tree-wide condition, and its
   own name now understates it. That is recorded here rather than corrected in
   the title, because the title is what the tree's other documents cite.

## Classifying the 120 — the false-positive rate, measured rather than assumed

The check now reports whether a declaration is **optional**, because an optional
dependency that no source names is usually a **declared feature surface with no
implementation**, which is a different finding from a vestigial one and must not
be counted with it.

| Class                                                    | Count |
| -------------------------------------------------------- | ----- |
| Unreferenced declarations                                | 120   |
| — of which **optional** (feature-gated)                  | 12    |
| — of which **not optional**                              | 108   |
| Non-optional findings in crates with a single `.rs` file | 47    |
| Non-optional findings in crates with more than one       | 61    |
| `-sys` crates among all findings                         | **0** |

**The obvious link-only class is empty**: no finding is a `-sys` crate, so the
false-positive class the script documents first does not appear in this tree's
results at all. What remains unclassified is the re-export class, which cannot
be detected by counting.

**`octo-whatsapp` is the clearest case of the optional class, and its manifest
is honest about it.** Five of its seven findings — `candle-core`, `candle-nn`,
`candle-transformers`, `tokenizers` and `hf-hub` — are declared `optional` and
activated by the `query` feature, under a comment that says "All optional, gated
by `query` feature so default builds stay slim". The `query` feature is **half
built**: its FTS half is real, with `tantivy` referenced 148 times across seven
files including `src/query/`, and its **embedding half has no implementation at
all**. So the declaration is a forward statement the manifest makes openly, and
the finding is "the feature is half implemented", not "the dependency is
vestigial".

**`quota-router-core` separates the two classes in one crate.** `axum` — under a
comment reading "HTTP framework (for litellm-mode)" — and `rustls-pemfile` are
optional and unreferenced, so they are declared surfaces. `anyhow`,
`tracing-subscriber` and `futures-core` are **not** optional and are named by no
source in a crate of 174 files and about 98 000 lines.

**And `futures-core` is a third shape of misleading rationale, subtler than the
two in `octo-ident-storage`.** Its manifest comment reads "For async streaming
(`futures::StreamExt`)" and sits directly above **two** entries, `futures-core`
and `futures`. `futures::StreamExt` is imported in five files under
`src/native_http/`, so the comment is true of the **neighbour** and false of the
entry it appears to cover. A reader checking the comment against the entry above
it would conclude the dependency is used.

**What this means for item 3.** Excluding optional declarations is mechanical,
so a blocking gate could refuse on the 108 and report the 12 separately — the
two classes have different owners and different fixes. The residual risk is the
re-export class, which no count can see, so the honest position is that 108 is a
**defect count for the non-optional class** and 12 is a **half-implemented
feature count**, with re-exports as the named unknown.

## An unused dependency can be the fossil of a capability a doc still claims

Two of the 14 single-file crates were read in full rather than counted, and one
of them turned the finding into something sharper than a manifest defect. The
other is the control that says the check is measuring correctly.

**The control: `octo-registry`.** It has 63 lines in a single `src/lib.rs` and
six unreferenced declarations — `serde`, `serde_json`, `sha2`, `thiserror`,
`tokio` and `tracing`. Its source does use `anyhow::Result`, `sled::Db` and
`uuid::Uuid`, and **none of those three appears among its findings**. So the
check distinguishes a used dependency from an unused one inside a small crate,
which is the property that makes the rest of the numbers worth reading. Its own
doc says "In full implementation, this becomes blockchain state".

**The finding: `octo-adapter-wechat`, the crate this mission was filed for.**
Its module doc states, in its first paragraph:

> Uses access_token authentication with AES-256-CBC message encryption.

And the crate **has no AES code**. Verified four ways rather than inferred from
the dependency list:

- the identifiers `aes` and `ecb` occur **zero** times in the crate's source, so
  the two declared cipher dependencies are unreferenced;
- the configuration still carries `encoding_aes_key: Option<String>`, and both
  places that construct a config set it to `None`;
- the adapter's own capability report answers `supports_encryption: false`;
- the crate is otherwise real code — it uses `async_trait`, `base64`,
  `parking_lot`, `serde` and `octo_network` — so this is not a stub.

**So the two unused cipher dependencies are the residue of an encryption path
that was never implemented, and the module doc still advertises it.** That is a
doc stating a false model, which this tree treats as a defect in its own right,
and it is a different finding from the one this mission was filed for: the
dependency is not vestigial by accident, it is the fossil of a capability the
documentation claims.

**What this mission records and does not do.** Whether the doc should stop
claiming AES-256-CBC or the encryption should be implemented is a maintainer's
decision, and this mission's standing rule is that it records rather than
removes. What it can state is that the check found it, and that a manifest-only
reading of "unused dependency" would have missed why.

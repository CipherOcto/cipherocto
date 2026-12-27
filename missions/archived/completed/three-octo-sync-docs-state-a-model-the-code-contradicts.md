---
name: three-octo-sync-docs-state-a-model-the-code-contradicts
description: "Three documents in the octo-sync staleness-gate work state a model the code in the same tree contradicts. octo-sync/src/lib.rs says the DatabaseSyncAdapter trait has 11 methods when it has 22. octo-sync/src/freshness.rs's module doc says the advertisement is not in the writer's number space and that contiguity is not observable, while the same file compares WriterLsn::from_held_position against the advertisement and calls held_writer_is_contiguous. missions/archived/completed/0977c-the-staleness-gate.md still lists expiry as owed while its own criterion records it landed. All three corrected 2026-12-06."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
---

# Mission `three-octo-sync-docs-state-a-model-the-code-contradicts` v1.0

## Status

**Closed (2026-12-06) — all three corrected.** This was flagged low priority on
2026-12-05; it was taken up while RFC-0978's R31 work was in flight, because
R31 added a method to the same trait and made the first claim staler still.

A document that states a false model is itself the defect: a reader who trusts
it reaches a wrong conclusion about the code without touching the code.

**What was corrected, and how each claim was checked.** The counts are read
from the trait's own method list rather than from the doc-comment, because the
doc-comment was itself wrong (it said twenty methods and six refusals where the
trait had twenty-one and seven before R31, and twenty-two and eight after).

**1. `octo-sync/src/lib.rs` said the trait has 11 methods.** It now names 22 —
13 required and 9 with defaults, one no-op and eight refusals. The old breakdown
("7 RFC-0862 ops + 1 RFC-0978 writer-LSN accessor + 1 backpressure + 2
auxiliary") summed to 11 and was wrong in every part, so it is not restated.

**2. `octo-sync/src/freshness.rs`'s module doc described a tree that no longer
exists.** It said the advertisement is not in the writer's number space and that
contiguity is not observable, while the same file compares
`WriterLsn::from_held_position` against `advertisement.writer_lsn` and calls
`held_writer_is_contiguous` per writer. Both paragraphs now say what landed and
what remains true — a node holding **no** admissible advertisement still answers
`Unknown`, and `holds_state` must still not be read as a torn signal, because it
is `is_contiguous && opening_is_attested` and is false at every ordinary node
until an opening is attested.

**3. `0977c-the-staleness-gate.md` listed expiry as owed while its own criterion
records it landed.** `with_advertisements_expiring` answers `Unknown` for an
advertisement past the caller's maximum age and `AdvertisementStore::get_live`
will not hand one back, so the "Still owed" paragraph now names only the wiring.
That mission's five prohibited fleet-language instances — "in production",
"a production node", "no production registry", "the only production caller" —
were corrected in the same pass, since the file was already being edited.

## The three

**1. `octo-sync/src/lib.rs:57` undercounts the trait.** It reads:

> the [`DatabaseSyncAdapter`] trait (11 methods: 7 RFC-0862 ops + 1 RFC-0978
> writer-LSN accessor + 1 backpressure + 2 auxiliary)

The trait at `octo-sync/src/adapter.rs:94` has **21** methods, 8 of them with a
refusing default body. The stated breakdown sums to 11 and is wrong in every
part.

**2. `octo-sync/src/freshness.rs:22-33` describes a tree that no longer
exists.** The module doc says:

> The advertisement is not in the writer's number space. … Until the writer
> advertises its own writer-LSN, there is nothing to compare against.
> Contiguity is not observable. … nothing in the tree ever attests an opening

The same file computes verdicts against `WriterLsn::from_held_position`
(`freshness.rs:261`, `:276`, `:317`), and the contiguity limb landed —
`missions/archived/completed/0977c-the-staleness-gate.md` records it as "Tree limb landed
(2026-12-04)", RFC-0862 v1.19.0 adding `held_writer_is_contiguous`. The doc
still says the opposite.

**3. `missions/archived/completed/0977c-the-staleness-gate.md:213-215` lists as owed what its
own criterion records as landed.** The text reads "**Still owed:** an
advertisement does not **expire**, so a watermark recorded once is trusted for
as long as the node runs", while the acceptance criterion at `:406-420` is
checked and reads "**Landed (2026-12-05)** … `get_live` will not hand back one
older than the caller's maximum age".

## Scope

1. Correct `lib.rs`'s method count and breakdown against `adapter.rs`.
2. Rewrite the `freshness.rs` module doc's two claims to match the code, or
   state precisely what remains true of them.
3. Reconcile 0977c's "Still owed" paragraph with its own checked criterion.

## Acceptance criteria

- No document in this set states a count, a capability or an obligation that
  the tree contradicts.
- 0977c's "What is still open" section and its checked criteria agree.

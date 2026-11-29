---
name: 0975f-rfc-amendments
description: "RFC-0975 changes what four other RFCs say — RFC-0873's Rule F5, its Rule F8, its migration mechanism, RFC-0862's no-DID-validation convention and RFC-0957's mint — and the house rule is that an amendment set is stated once, consistently, with replacement text. This mission applies the replacements those two RFCs already carry, so the documents and the code stop disagreeing."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0975
    - RFC-0976
---

# Mission `0975f-rfc-amendments`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 3
(the amendments)**.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the substrate
  half, which amends RFC-0873's §A1.1 in its own right.
- Every other RFC-0975 mission, whose behaviour the amendments describe.

## Scope

### In Scope

- The in-place amendments to **RFC-0873** (Rule F5, Rule F8, §Data Migration Mechanism
  item 5, and the FW-4 closure), **RFC-0862** (§No-DID-validation convention) and
  **RFC-0957** (§Mint), in the replacement text RFC-0975 states once, in its §Status.
- The version-history rows and the status headers that carry them.

### Out of Scope

- **RFC-0873 §A1.1** and the non-32-byte-key audit row. Those are **RFC-0976's**
  amendment, and RFC-0976 states them once in its own §Status.
- RFC-0874, which is **not** amended: it governs how the DID forms are
  _discriminated_, and these RFCs change what a boundary is _given_.
- RFC-0009, which is **not** amended: the algorithm registry is used, not changed.

## Acceptance Criteria

- [x] Each amended document carries its replacement text **verbatim** as RFC-0975
      states it, and the text is stated **once** — the RFC-0862 row refers to the
      RFC-0873 row rather than repeating it, so the two cannot drift apart.
- [x] Each amended document's version history gains a row naming the amendment, and its
      status header's version is bumped.
- [x] RFC-0873 FW-4 is marked **closed**, with the closing RFC named.
- [x] **No other RFC is amended**, and the mission's notes say which documents were
      deliberately left alone and why.
- [x] A cite check finds no document citing an amended rule's **old** text as current.

### Type Coverage

| RFC type                 | Implemented by |
| ------------------------ | -------------- |
| RFC-0873's amendments    | This mission   |
| RFC-0862's amendment     | This mission   |
| RFC-0957's amendment     | This mission   |
| The version-history rows | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

**RFC-0873 → v1.11.** Four amendment sites, carried from RFC-0975's §Status table,
plus the cite-check corrections that keep the document from contradicting them.

- **Rule F5** — the deferral sentence is **removed**. The rule now reads: a
  spend-ledger row's holder DID MUST be the canonical DID **derived from the
  holder's key**, and the holder's key is carried by the paid-query payload and
  proven by a key-holder proof (RFC-0975 Rule P1).
- **Rule F8** — the boundary that cannot distinguish the accepted value from another
  form has the mechanism now: it receives the key, derives the DID, and verifies the
  holder's proof of possession (RFC-0975 Rule P1).
- **§Data Migration Mechanism item 5** — a row the migration cannot canonicalize is
  **marked** and the migration continues: the record is kept, marked unverified,
  excluded from verified aggregates, and reported (RFC-0976 Rule G7). The migration
  aborts as a whole only on a row it cannot **read**.
- **FW-4** — **closed by RFC-0975**: the paid-query payload carries the holder's key
  and a key-holder proof, and the caller-supplied hint is gone rather than
  deprecated. **FW-1** is closed as not needed by RFC-0976 (see the deviations).

The cite check found and fixed ten places that cited the old rule as current: the
lifecycle mermaid diagram (a **Marked** state now exists), the artifact table's
spend-ledger row, the §Implicit Assumptions Audit's platform-trust row, three
§Adversary Analysis rows, the §Security Considerations paragraph on the ledger's
holder, the §Implementation Phases paragraph on the wallet node's mint handler, and
two §Key Files rows.

**RFC-0862 → v2.0.16.** §No-DID-validation convention gains the amendment: the holder
DID is **derived** from the holder's key, which the paid-query payload carries, and
the holder's proof of possession is verified before the row is written; the write
path **refuses** a holder it cannot derive. The **abort-as-a-whole** rule (RFC-0862
v2.0.14, and TV-0862-14c/-14d with it) is **replaced** — and the replacement text is
**referred** to, not repeated (see the deviations). TV-0862-14 now pins that the write
path files the derived DID and takes no spelling from the caller; TV-0862-14c,
TV-0862-14d, TV-0862-14f and TV-0862-14g are amended in the text to match the
behaviour mission `0975e` already landed in the code.

**RFC-0957-A1 → v1.3.** §Mint carries the amendment: the mint request carries the
holder's public key and a key-holder proof; the issuer derives the holder's canonical
DID from the key. The request's `holder_did` becomes a non-authoritative echo
(RFC-0976 Rule G5). The `mint()` signature keeps its shape — `mint(root_secret,
holder, holder_did, initial_caveats)` — but the `holder_did` it is given is the
**derived** DID, and the asserted field survives only as the echo.

**The deviations, and why.**

- **Rule F8's store-refusal is kept.** RFC-0975's replacement text prints the rule's
  instruction without the clause "MUST NOT store it in an identity field", while its
  own row says the rule's _instruction_ is unchanged. The clause was kept: dropping it
  would soften a security claim, and the rule's next sentence ("MUST NOT record it as
  an identity") says the same thing in the same breath.
- **RFC-0862 refers; it does not repeat.** RFC-0975's RFC-0862 row points at "the
  RFC-0873 §Data Migration Mechanism row above" — a position in RFC-0975, not in
  RFC-0862. RFC-0862 therefore names the row instead: the RFC-0873 §Data Migration
  Mechanism row of RFC-0975's §Status amendment table. That is what keeps the two
  from drifting apart.
- **FW-1 is closed as well as FW-4.** The mission's in-scope list names FW-4, but
  RFC-0975's amendment table carries the FW-1 row too, and RFC-0976's own body says
  it closes FW-1 as not needed. Leaving FW-1 open in RFC-0873 would make the document
  contradict two accepted RFCs, so the closure was applied — and is recorded here.

**The baselines moved with the lines.** The anchor, table and version-history
baselines are keyed by line and by version signature, so the amended documents shifted
them. `scripts/lint-rfc-anchors-baseline.txt`,
`scripts/lint-markdown-tables-baseline.txt` and
`scripts/lint-version-history-order-baseline.txt` were regenerated; the only changes
are the shifted line numbers and RFC-0862's new `2.0.16` version. No finding was
added and none was removed.

## Pull Request

#

## Notes

**The house rule.** An amendment set is stated **once**, **consistently**, and with
**replacement text** — RFC-0874 set that for itself when it amended RFC-0873. An
amendment that says "this changes" without saying what it changes to leaves two
documents to disagree, and the reader cannot tell which is current.

**What must not happen.**

**Do not amend a document the amendment set does not name.** The set is closed, and
RFC-0874's discrimination mechanism and RFC-0009's algorithm registry are explicitly
outside it.

**Do not repeat the replacement text in two places.** State it once and refer to it,
or the two copies will drift.

**What was deliberately left alone.**

- **RFC-0873 §A1.1 and the non-32-byte-key audit row.** These are **RFC-0976's**
  amendment, and RFC-0976 states them once in its own §Status. They were **still
  unapplied** when this mission landed, and the gap is recorded here rather than
  silently closed by a mission that does not own it. **They are applied now**, by
  mission `0976d-rfc-0873-amendments`, which took the claim on 2026-11-28.
- **RFC-0874.** Not amended: it governs how the DID forms are _discriminated_, and
  RFC-0975 changes what a boundary is _given_.
- **RFC-0009.** Not amended: the algorithm registry is used, not changed.
- **RFC-0873's CLI mint-path paragraph.** The CLI still takes a `--holder-did` and
  still rejects one that is not a canonical identity DID (Rule F8), so the paragraph
  that discloses the re-mint break for that path stays as written. What changed is the
  **node's** mint handler, which now derives the holder's canonical DID from the key
  the request carries.
- **RFC-0862's v2.0.14 amendment note.** Left as the historical record of what
  v2.0.14 said; the v2.0.16 note is the one that is current.
- **RFC-0874.** Checked, and it does not carry the old rule: its only Rule F5
  citation is the role table's "Key holder → name the identity", which the
  amended Rule F5 still says.
- **`missions/claimed/0873c-keyed-index-and-primary-key-migrations.md`.** One
  acceptance criterion there says "the paid-query payload carries no holder
  today, so the derivation itself belongs to the RFC that gives the path one
  (RFC-0873 FW-4)". That was true when the mission landed and is no longer
  true, so a dated **supersession note** was added to that mission's notes
  rather than its acceptance criteria rewritten.
- **`docs/reviews/`.** Left alone: they are dated review records of what the
  documents said at the time, and a review that is rewritten after the fact is not
  a record. They are local scratchpads and are **not tracked**: the singular
  `docs/review/` spelling was untracked on 2026-11-29, and the 22 files that lived
  there moved into `docs/reviews/` unchanged.

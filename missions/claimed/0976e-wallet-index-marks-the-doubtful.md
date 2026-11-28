---
name: 0976e-wallet-index-marks-the-doubtful
description: "RFC-0873's §Data Migration Mechanism says a migration marks the rows it cannot canonicalize and continues, but the wallet index's own migration aborted over one doubtful record — which left every record in the index under its legacy spelling, over a doubt that was not even about an identity. This mission makes the wallet index mark, persist and report the record instead."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-28T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0976
    - RFC-0873
    - 0976a-derived-identity-and-key-holder-proof
    - 0976d-rfc-0873-amendments
---

# Mission `0976e-wallet-index-marks-the-doubtful`

> **CLAIMED 2026-11-28.**
>
> RFC-0976 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0976 was promoted to Accepted on 2026-11-28, which
cleared this mission's blocker.

This mission closes the last gap mission `0976d` named: RFC-0873's own §Data
Migration Mechanism says a migration **marks** the rows it cannot canonicalize and
continues — RFC-0975 amended that section — while the wallet index's migration still
**aborted**. The code was wrong where the text was right, and the text was amended
in mission `0975f`. This mission brings the code onto it.

## RFC

RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the substrate
  half: `Option<WireDid>`, the retirement of the fallback DID, and the unverified
  marker this mission uses.
- `missions/claimed/0976d-rfc-0873-amendments.md` — RFC-0976's first amendment set,
  which applied §A1.1 and the audit row to RFC-0873.

## Scope

### In Scope

- The wallet index's migration (`crates/octo-wallet/src/index_migration.rs`) and the
  index it writes (`crates/octo-wallet/src/identity_store.rs`): a record the
  migration cannot canonicalize is **marked**, kept, and reported; the migration
  continues.
- The operator surface: `octo identity list` reports the marked records.
- The RFC text: RFC-0976 v0.5 states the amendment set for RFC-0873's §A6 and its
  error-handling table, and RFC-0873 v1.13 carries it.

### Out of Scope

- **The spend ledger.** Mission `0975e` already made it mark.
- **The other artifacts** (the governance registry, the agent registry, the capability
  holder registry). Each has its own migration and its own doubts; this mission is
  the wallet index's.
- **The `UnverifiedMarkerSet` type.** It is the substrate's in-memory set, and the
  spend ledger's SQL store is its own. The wallet index stores its markers in the
  index file, because the file is the artifact and the marker has to survive a
  restart with it.

## Acceptance Criteria

- [x] The wallet index's migration **marks** a record it cannot canonicalize and
      **continues**: the record is kept, keeps its spelling, is marked unverified
      (RFC-0976 Rule G7), is excluded from the verified set, and is reported.
- [x] The migration aborts as a whole **only** on a row it cannot read.
- [x] The mark is **persisted** in the index file, so a reopen still knows the record
      is doubtful, and a reopened migrated index is not migrated again.
- [x] The marked records are **reported**: `WalletStore::unverified_identities` is the
      substrate surface, and `octo identity list` carries them.
- [x] A marked record cannot be **unlocked**, and the refusal names it.
- [x] The vectors that pinned the abort are rewritten to pin the marking.
- [x] RFC-0873 §A6 and its error-handling table carry RFC-0976's replacement text,
      and the amendment set is stated **once**, in RFC-0976's §Status.
- [x] **No other RFC is amended**, and the mission's notes say which documents were
      deliberately left alone and why.

### Type Coverage

| RFC type                                        | Implemented by |
| ----------------------------------------------- | -------------- |
| RFC-0873 §A6 (the wallet index migration)       | This mission   |
| RFC-0873 §Error Handling, the wallet-record row | This mission   |
| RFC-0976 Rule G7, applied to the wallet index   | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/derived-identity-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

**The migration marks instead of aborting.** `crates/octo-wallet/src/index_migration.rs`
now marks four cases and continues in all of them:

| Case                                        | Reason              | What happens                         |
| ------------------------------------------- | ------------------- | ------------------------------------ |
| The record's key is not 32 bytes wide       | `NoKeyAvailable`    | kept, spelling kept, not rewritten   |
| The record's DID contradicts its own key    | `ContradictsItsKey` | kept, spelling kept, not rewritten   |
| Two records would land on one canonical DID | `ContradictsItsKey` | **both** kept, **neither** rewritten |
| The active pointer names no record          | `NoKeyAvailable`    | kept, marked, not rewritten          |

The first is the case RFC-0873 §A1.1 named. The second is the integrity fault the
migration's abort used to protect: rewriting the record would have overwritten the
stored DID with the key's canonical form and made the "this record's DID and its key
disagree" check unable to fire again. The third is the same shape the spend ledger's
migration answers the same way (mission `0975e`): merging two records into one is
not the migration's decision to make, and the reader refuses an index that holds one
DID twice. The fourth is a pointer with no target and therefore no key to be
re-minted from.

**The mark rides in the index file.** `WalletIndex` gains an `unverified` field, a
`Vec<UnverifiedIdentity>` with `serde(default)`, so a version-1 index still parses.
A marker that lived only in memory would be a marker a restart forgot, and the doubt
is exactly the doubt an operator has to see on every open. The migration **carries
the markers forward**, for the same reason it carries the old-to-new mapping forward:
a migration must be idempotent, and a marker a second run dropped would be a doubt a
reopen forgot.

**The reader tolerates a marked record.** `lookup_bearing_dids_are_canonical` treats
a marked record as settled. Without that, every open of a migrated index would see a
non-canonical lookup-bearing DID, decide the index needed migrating again, and
re-run a migration that had already finished. `check_no_lookup_bearing_legacy_spelling`
was amended the same way, and it now refuses only a legacy spelling that **no**
marker covers.

**A marked record cannot be unlocked.** `WalletError::IdentityUnverified` is a new
variant, and `WalletStore::unlock` refuses a marked active record with it. The
record is kept — a doubt is not a licence to destroy it — but it is not an identity
the wallet signs under, and the refusal says so plainly instead of letting the
key-binding check report a mismatch that reads like corruption.

**The operator sees the marks.** `WalletStore::unverified_identities` is the substrate
surface. `octo identity list` carries them in a new `unverified` array, and its
envelope moves from `octo.identity.list.v1` to `octo.identity.list.v2` — the kind is
the version, and the shape changed.

**The RFC text.** RFC-0976 v0.5 states two more rows in its §Status amendment set:
RFC-0873 §A6 (the abort becomes a marking) and RFC-0873 §Error Handling (the
diagnostic names the marked record). RFC-0873 v1.13 carries them, and the
§Lifecycle Requirements row for the wallet index and the §Key Files row for the
wallet's identity store are corrected with them.

**The readings, and why.**

- **The mark carries no timestamp.** The migration has no clock, and RFC-0873's
  §Determinism Requirements make a migration "a deterministic function of the stored
  state". A wall clock in the output would make the same input state yield two
  different output states. The observation is stamped with the epoch, which reads as
  "not timed": what the operator acts on is the doubt, not the instant it was found.
- **The pointer that names nothing is marked, not dropped.** Clearing it would
  destroy the operator's pointer rather than record the doubt, and inventing a
  target for it would be a second change smuggled into a migration.

**What was deliberately left alone.**

- **The spend ledger.** Mission `0975e` already made it mark, and it stores its
  markers in a SQL table of its own. The wallet index has no table to put them in:
  the index file _is_ the artifact, and the marker has to survive a restart with it.
- **The `UnverifiedMarkerSet` type.** It is the substrate's in-memory set. Neither
  artifact uses it for persistence — the ledger has its SQL store and the index has
  its file — so the wallet uses the marker _type_ and not the set.
- **The other artifacts' migrations.** Each has its own doubts and its own rules;
  this mission is the wallet index's.
- **RFC-0873's §Key Files and §Lifecycle Requirements** were corrected where they
  described the abort, and not otherwise.

## Pull Request

#

## Notes

**The house rule.** An amendment set is stated **once**, **consistently**, and with
**replacement text**. The text is the oracle, and the code is wrong where the two
disagree — which is what this mission is: RFC-0873's §Data Migration Mechanism said
_mark and continue_ from the moment RFC-0975 amended it, and the wallet index's
migration went on aborting.

**What must not happen.**

**Do not amend a document the amendment set does not name.** The set is closed.

**Do not repeat the replacement text in two places.** State it once and refer to it,
or the two copies will drift.

**The one abort that remains, and why it is not a doubt.** The migration aborts as a
whole only on a row it cannot **read** — a file it cannot parse. A doubtful record is
not a row it cannot read: it is a row it cannot _canonicalize_, and the rule for that
one is _mark and continue_. The two failures are different in kind, and the rule now
says so in both places it appears.

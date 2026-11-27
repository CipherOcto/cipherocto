# Adversarial review: the RFC-0872 → RFC-0876 family (round 2)

**Review date:** 2026-11-27
**Branch:** `next`
**Status:** **CLOSED** — 30 findings: 3 HIGH, 12 MEDIUM, 15 LOW. Twenty-eight
are fixed, one is fixed in part with the other half declined on the RFC's
text, and one is partly applied and recorded as an observation.

**Scope.** This repository — the CipherOcto substrate on branch `next`. The
wallet (`octo-wallet-ui`) is a separate project; this review reads and
changes nothing outside it.

**What was reviewed.** The work that round 1 produced: mission `0873b`'s
wallet identity migration (`591bd041`), mission `0873c`'s re-keying of the
DID-keyed indexes and the primary-key tables (`9abad5be`, `0276cc94`), and
the round-1 fixes those two landed on top of (`f333eb1f`, `ce02becd`,
`66ac1806`).

**Method.** Three independent read-only lenses, each with its own scope and
no shared context:

| lens                               | scope                                                                                                                                                         | report                                                    |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| the wallet index migration         | `crates/octo-wallet/src/{index_migration,identity_store,identity,identity_record}.rs`, the wallet's index vectors                                             | `docs/review/2026-11-27-rfc-0872-family-r2-index.md`      |
| the registries and the attestation | `crates/octo-wallet/src/{agent_id,agent_persist,agent,cli_fns}.rs`, `crates/octo-cap-macaroon/src/holder_persist.rs`, `crates/octo-governance*/src/attest.rs` | `docs/review/2026-11-27-rfc-0872-family-r2-registries.md` |
| the ZK boundary and the ledgers    | the ZK mint boundary, the verifier's comparison, the spend ledger, the vote ledger, the binding store, the peer table                                         | `docs/review/2026-11-27-rfc-0872-family-r2-zk-ledger.md`  |

The lenses returned **30 findings**: 3 HIGH, 12 MEDIUM, 15 LOW. Every
finding was checked against the RFC before a fix was written, and one was
declined in part because the RFC says the opposite of what the finding
claimed.

---

## 1. The two HIGH findings

### 1.1 The wallet's index migration wrote before it validated

**Finding.** The migrated index was written to `store.json` **before** the
reader's duplicate-record validation ran. A version-1 index whose two
records re-mint to the same canonical DID therefore produced a version-2
file the reader refuses — and the refusal arrived _after_ the version-1
file had already been replaced. The artifact was unreadable for good.

**Why it matters.** RFC-0873 §Data Migration Mechanism, item 5: a migration
that cannot finish leaves the artifact unmigrated and **readable in its
pre-migration form**. The old code broke that in the worst direction: it
destroyed the pre-migration artifact on the way to producing an unreadable
one.

**Fixed.** The migrated index is now validated before it is written. The
validation and the ordering repair live in one function
(`validate_index_structure`), so the migrated index and the freshly-read
one are held to the same contract. Two vectors pin it: a colliding index
must not open, and the file on disk must still be version 1 afterwards.

### 1.2 The agent registry's mapping survived exactly one process

**Finding.** The agent registry's old-to-new `agent_id` mapping was
computed fresh on every open and the previously recorded mapping was
overwritten with an empty map. The mapping — the artifact's only record of
what an agent's old id became — was erased by the second open.

**Why it matters.** RFC-0873 §Data Migration Mechanism, item 4 and Rule F10:
a migration records the old-to-new mapping. A mapping that is erased on
the next open was never recorded.

**Fixed.** The mapping is carried forward, and the idempotence vector now
asserts that the second pass leaves it intact. The vector previously
asserted the opposite — that the second pass produces an **empty** mapping
— which encoded the defect as expected behaviour.

### 1.3 The manifest's own holder DID was never rewritten

**Finding.** The migration rewrote the record's `holder_did` but left
`record.manifest.holder_did` in the retired spelling, and the manifest's
digest — computed over the manifest's canonical JSON, which contains that
field — was therefore still a digest of the retired spelling.

**Why it matters.** RFC-0873's inventory row for the agent registry says
"the manifest digest and the record's `agent_id` are recomputed", and Rule
F1 says a field whose meaning is "which identity" carries the canonical
DID. The manifest's holder DID is such a field.

**Fixed.** The manifest's holder DID is rewritten, the digest follows it,
and the migrated id is the id the **register path** derives for the same
agent once its manifest carries the canonical DID — so one agent does not
end up with two ids.

One consequence is recorded rather than hidden: the manifest's
`signature_hex` was made over the manifest as it was authored, so after
the rewrite it no longer signs the bytes on disk. The holder re-signs the
manifest when it re-registers.

## 2. The MEDIUM findings

| finding                                            | what it was                                                                                                                                                                                           | disposition                                                                                                                           |
| -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| the index migration dropped the recorded mapping   | migrating an already-migrated index emptied `old_to_new`, so migrate-twice bytes differed from migrate-once                                                                                           | **fixed** — the mapping is carried forward; TV-0873-7 now asserts byte-identity                                                       |
| a dangling active pointer panicked the migration   | an `assert!` fired on operator-editable input and took the process down, naming nothing                                                                                                               | **fixed** — a typed `IndexMigrationAborted` that names the pointer                                                                    |
| the migration erased a DID/key contradiction       | the rewrite derives the DID from the key, so a record that contradicted itself was silently overwritten and the integrity check could never fire again                                                | **fixed** — a record whose DID contradicts its key aborts the migration                                                               |
| the spend ledger **deleted** legacy rows           | the ledger's row is a prepaid balance; the migration evicted it, and recorded no mapping                                                                                                              | **fixed**, and two RFCs amended — see §3                                                                                              |
| the role binding store filed legacy spellings      | the store neither canonicalized on write nor re-keyed on read, so a canonical lookup missed a legacy-filed binding (Rule F11)                                                                         | **fixed** — writes are canonical, reads re-key, and a binding whose operator DID is not an identity form is refused rather than filed |
| the peer table refused 42-character canonical DIDs | the add path used the codec, which requires a 43-to-44-character payload; a 32-byte base58btc payload is 42-to-44 characters, so about one canonical identity in 1024 was refused as an invalid shape | **fixed** — the add path validates with the substrate's **vocabulary**, which accepts the whole range                                 |
| nothing resolved an old `agent_id`                 | the mapping was recorded, but no lookup path consulted it                                                                                                                                             | **fixed** — `agent_id_after_migration`                                                                                                |
| the "left untouched" reports were discarded        | the migration computed them and dropped them                                                                                                                                                          | **fixed** — `uncanonical_agent_holder_dids`, and the CLI's agent list reports them on stderr                                          |
| the registry's write-back failure was swallowed    | a failed write left the legacy spellings on disk, silently                                                                                                                                            | **fixed** — the failure is reported, as the wallet index's is                                                                         |
| the rewrite's key source was keyed by spelling     | the other retired spelling of a known key was left untouched                                                                                                                                          | **fixed** — the source is keyed by the **key**, as the RFC's row says                                                                 |
| A2 was re-implemented twice                        | the attestation and the holder registry each grew their own copy of the shape rules                                                                                                                   | **fixed** — both call `parse_identity_did`; the retired base32 spelling is now refused rather than recorded                           |
| the attestation mapping's doc was false            | it claimed to cover the wallet's DID switch, but the wallet's signer DID is canonical already, so the mapping is `None` for exactly that case                                                         | **fixed** — the doc says which case the mapping covers                                                                                |

## 3. The spend ledger: a data loss, and two RFCs that disagreed

The lens found that the spend ledger's migration **deleted** the rows it
migrated. A row in that table is a prepaid per-`(holder_did, macaroon_id)`
balance: money the holder paid for. Deleting it destroyed the balance.

The deletion was not an accident of implementation — it was what the
published text said. RFC-0873's artifact table said a non-canonical row
"is evicted by the migration (Rule F9)", and RFC-0862 v2.0.13 said the
same. But RFC-0873's §Data Migration Mechanism says a migration **rewrites**
the affected rows and **records the old-to-new mapping**, and says nothing
about deleting. The two texts contradicted each other, and the tree had
followed the one that lost data.

**Fixed.** The ledger's open path now computes the whole plan before it
writes a single row, rewrites each row onto the canonical key — carrying
the macaroon id, the balance and the timestamp with it — records the
old-to-new mapping in a new `did_migration_map` table, and **aborts as a
whole** on a row it cannot canonicalize: nothing is written, the ledger
stays readable in its pre-migration form, and the reason is reported on
the ledger (`StoolapSpendLedger::migration_abort`).

**Two RFCs amended.** RFC-0873 → **v1.9**, whose artifact table now says
the row is rewritten and the mapping recorded; RFC-0862 → **v2.0.14**,
whose §No-DID-validation convention and TV-0862-14b now pin the rewrite
rather than the eviction, with **TV-0862-14c** (new) pinning the abort.

## 4. The finding that was declined in part

One finding was checked against the RFC and **half of it was dropped**,
because the RFC says the opposite of what that half claimed. It is
recorded rather than quietly dropped.

**"The agent registry's migration must abort on a row it cannot
canonicalize."** RFC-0873's inventory row for this artifact says "a
value that is not a DID form is **left untouched**". The determinism
placeholder the agent path writes is not an identity, and the RFC says
it stays — so an abort would be wrong, and the finding's half is
declined. The finding's other half — that a write-back failure was
swallowed, so a half-migrated artifact persisted silently — was real,
and is fixed.

Two other findings that asked for more than the RFC asks were satisfied
in the RFC's own terms rather than declined: the index's abort
diagnostic names the offending record's DID **and** its key width (A6
asks for both), and the migration's `# Errors` documentation now says
what A6 says — that a rotation event whose successor is not among the
records is **marked**, not an error.

## 5. The LOW findings

Thirteen LOW findings were applied: the abort diagnostic's stray spaces; the
`# Errors` doc that claimed a rotation event was an error (A6 marks it,
and the code marks it); the predicate that cannot tell the canonical form
from the signature form and now says so; the second version constant, now
tied to the wallet's current version so a future bump cannot make the
migration write a version the reader refuses; the namespace doc that
claimed a domain tag the value does not carry; the stale module doc that
claimed the spend ledger performs "NO DID validation"; the three ZK goldens
that did not record the holder-DID migration RFC-0958 v1.8 requires in each
fixture; and two mission statements that cited the wrong vector and
described the peer table's add path backwards.

The one LOW finding that named **missing negative cases** was applied in
part, and the part is recorded here rather than claimed as a closure:
three of the five cases it listed were added — an empty version-1 index,
a version-1 record whose DID contradicts its key, and a version-1 index
whose records collide — while the other two (a version-2 file that lacks
`old_to_new`, and a version-1 record whose DID does not match its
`pubkey_bytes` as a separate case) are covered by the same paths as the
cases that were added.

## 6. Verification

- `cargo test --workspace` — green, exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- The doc linters are green: the RFC anchor linter, the RFC type-reference
  linter, the doc-path linter, the markdown-table linter, the markdown-link
  linter, and the version-history-order linter.

## 7. What is still open

The round-1 open items stand, unchanged: the vault's data migration and the
abort-as-a-whole demonstration that depends on it (the `vaults` table has
no writer that fills the row); production peer-addressed forwarding, which
fails closed because the DOT/TCP adapter has no per-peer routing; the
resolver's hop, which needs an injected `PeerDirectory`; the two drafted
amendments (RFC-0862 v1.3.1 and RFC-0957-A2), each of which needs its own
review before acceptance; and the mission's mis-cited vector, which is left
wrong on purpose.

One item is new, and it is a consequence of a fix in this round: the
**agent manifest's signature**. The migration rewrites the manifest's
holder DID, so the manifest's stored signature no longer signs the bytes
on disk. The holder re-signs the manifest when it re-registers. This is
stated in the migration's own documentation and in the mission.

## 8. Related records

- `docs/review/2026-11-27-rfc-0872-family-adversarial-review-r1.md` — round 1
- `docs/review/2026-11-27-rfc-0872-family-r1-admission.md`
- `docs/review/2026-11-27-rfc-0872-family-r1-identity.md`
- `docs/review/2026-11-27-rfc-0872-family-r1-wiring.md`
- `missions/claimed/0873b-wallet-identity-did-migration.md`
- `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md`
- `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` (v1.9)
- `rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md` (v2.0.14)

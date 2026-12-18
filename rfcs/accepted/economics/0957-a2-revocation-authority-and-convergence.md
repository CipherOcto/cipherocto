# RFC-0957-A2 — Revocation Authority and Revocation Convergence

## Status

**Accepted (2026-12-18, A2.44).** Amendment to RFC-0957-A1 (the holder
registry). The revocation record's canonical encoding has one home, in
`crates/octo-protocol`, and the substrate reaches it. RFC-0977's Amendment 2 is
applied: the record carries the revoker's canonical DID and public key, its
identity is its content address, and the signature covers that address.

**What acceptance does and does not mean here.** The **authority** rule is
partly implemented — `check_authority` evaluates R1 and refuses R2 and R3 — and
the **propagation** model is specified by RFC-0977 and **not yet built**: no
composition root wires the row channel, no propagation is claimed (AC6), and
AC1 is unchecked. The missions own that work; they do not evidence it.
What this amendment still owes is the written rule for the branches the registry
cannot evaluate, **the report an unattributed revocation must reach** — the
withholding itself is implemented, and what is missing is the trigger and the
destination — and the bounds (growth, clock, key rotation) its own adversary
analysis names. **The caveat a delegate needs is no longer owed**: the variant
exists and `0x1A` is allocated (AC12), and only its _evaluation_ is left, which
R4a makes safe to defer. A revocation that no peer can check is not a ledger
fact, and a revoke that any caller may invoke is not an authority.

**Acceptance is not a claim that those gaps are closed.** It is a decision that
the rules are settled enough to build against, with the gaps recorded as open
and owned: D1 with D10 and R17 (a row is not bound to the writer's session, and
closing it needs an amendment to RFC-0978 and RFC-0862), D6 (nothing bounds
growth), D8 (a stolen revoker key revokes forever), and D12 (the snapshot
route). Every one is named in §10's Conditions 2 and 2a. **The R11 and R11a
enforcement question is no longer one of them**: it is settled by execution
against the pinned engine, and the doubt this line recorded is withdrawn. **D6 and D8 are owned by a mission but
were covered by no acceptance criterion of their own** — a gap no criterion
covers is a gap nothing checks, which is the standard rounds 3 and 4 applied to
R11a, R17, R18, R19, R9 and R10. **AC13 closes that**, so every open gap now
carries an **unchecked** criterion. This document does not claim the work is done; it claims
the work is specified, and says plainly what is left.

An earlier status line said the authority rule was "not written down anywhere,
and the substrate's own code says so". **The code no longer says that**: the
check exists and a stranger's revoke is refused. The correction is in §1 and
§8.

**The multi-round adversarial review is complete: round 8 returned zero
CRITICAL and zero HIGH, and the loop closes.** Rounds 1 to 7 are recorded as
FAIL and round 8 as PASS; the record is in §11, and each round's fix for the previous round's finding was
itself found wanting: round 2's CRITICAL is that a bound this amendment claimed
is not one the substrate provides, round 3's is that round 2's R11a contradicted
RFC-0977's Rule F2.1 while fixing a smaller finding, and round 4's is that the
per-capability bound may not be enforced at all, and round 5's is that round 4's
withdrawal of that bound did not reach three places still asserting it, and round
6's is that round 5 left two of its own finding's three named locations unfixed,
and round 7's is that each round's fix reached the places the previous round had
named and missed one more. Rounds 4 and 5 each had lenses returning zero CRITICAL
and zero HIGH, and each is recorded as FAIL on findings raised in review of those
results. **The loop closed at round 8**, which is the review condition §10 sets —
not a statement that the amendment is finished.

**Origin of the ask.** The specification that prompted this amendment is
the wallet's — `a-revocation-must-reach-the-peers` in the wallet
repository, at version 3.0, which was itself corrected by an adversarial
review. The wallet revoked **in the registry** rather than in a list of its
own, and that exposed the next question, which is the substrate's.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

This amendment gives a revocation two things, and states the bounds on both.

1. **An authority.** It states **who may revoke** a capability (R1–R4a) and
   makes the registry check it. The registry already evaluates the holder
   branch and refuses the rest; this amendment writes the rule down, states
   that an unevaluable branch MUST refuse rather than accept (R4a), and
   allocates the caveat a delegate needs (R9, R10). (§3.1, §3.3)
2. **A route.** It states that a revocation MUST travel to the peers that hold
   the record, as an **attributable** fact — signed by the revoker, and
   **terminal** in both directions of the sync (R14–R16). The row channel is
   the route; what is missing is a composition root, which is why AC1 is a code
   criterion. (§3.5)

It also amends RFC-0957-A1's own goals **G4** (sync convergence) and **G5**
(cross-node verifiability), which that RFC states and which no deployed path
meets today. This amendment's own goals are also numbered G1–G5; every
reference to RFC-0957-A1's is written out as "RFC-0957-A1's G4/G5" to keep the
two sets apart.

## Dependencies

**Requires:**

- RFC-0957-A1: Holder Registry + Catalog Storage (the `HolderRegistry`
  trait, the `HolderRecord`, and the revocation mechanism this amendment
  keeps)
- RFC-0871: Specialized Node Protocol Envelope (the envelope, and the
  authorization vector a revocation is carried in)
- RFC-0862: **Stoolap Data Sync Protocol** (the row channel: the WAL tail, the
  snapshot segments and the LSN order the fan-out runs over)
- RFC-0977: The Propagation Model (Rules F4, F5, F6 and F7, §Determinism
  Requirements, and Amendments 1, 2 and 5 — this amendment is one side of
  them)
- RFC-0978: The Replicated Apply Contract (Rule R18, the substrate's authority
  check, and Rule R12, the append-only refusal; **Rule R9**, whose key-conflict
  cause R11a and D5 turn on; **Rule R19**, whose establishing-peer session
  binding R17 turns on; and Rules R15 and R24, which D1 turns on)
- RFC-0873: DID String Forms and Migration (Rule F2 — the signature form is
  never stored; Rule F4 — how two DIDs are compared)
- RFC-0126 Part 3: the canonical encoding scheme `canonical_ser` names
- RFC-0965: Capability Extension Format (the caveat vocabulary). **Required,
  and amended:** Rule R10 allocates discriminator `0x1A` from its reserved
  range and records the allocation in its table. An earlier draft of this
  section listed RFC-0965 as optional and said this amendment allocated no
  discriminator, which contradicted R10 and §6.

**Optional:**

- RFC-0959: named only to record what is out of scope — the settlement of a
  revoked capability (§7).

**A note on the number 0862.** Four documents carry it, and RFC-0977 records
the collision as its Future Work F1. The fan-out this amendment specifies runs
over the **data-sync** document, which is the one that carries the peer set and
the sync — not the writer-election bootstrap. Every reference below names the
title as well as the number.

## Design Goals

| Goal                      | Target                                                                                               | Metric                                                                                                                                                                                                    |
| ------------------------- | ---------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **G1: Convergence**       | a revocation written on node A is refused by node B's `lookup_active` within RFC-0957-A1's G4 window | every peer in the configured peer set holds the revocation row within ≤ 30s of the writer's commit                                                                                                        |
| **G2: Attribution**       | node B can say which node revoked the capability, and can check the claim                            | the record carries the revoker's **canonical DID**, its **public key**, and a signature over the record's **content address** (R6). **The claim is only as trustworthy as the row's writer** — D1 and D10 |
| **G3: Authority**         | a caller that is not the holder (and holds no revocation authority) cannot revoke                    | a revoke request from an unauthorized signer is refused, and the capability stays active                                                                                                                  |
| **G4: Terminality**       | a revocation is never undone by a later record, in either direction of the sync                      | a stale active record applied after a revocation does not clear it                                                                                                                                        |
| **G5: Fail-closed apply** | a record a peer already holds is not overwritten, and a non-revocation row is never accepted as one  | the same revocation event applied twice **must be** a no-op — one row, no state change, no error (R11). **Demonstrated** — see the note below                                                             |

**G5 and R11 say the same thing.** An earlier metric read "the same record
applied twice is **refused** the second time", which contradicted R11's
no-op: a refusal reports an error, and an idempotent apply must not. The
**required** behaviour is R11's — the same event leaves one row, changes
nothing and returns no error — and the goal is restated to match it. **That
behaviour is now demonstrated rather than merely required** (settled 2026-12-06):
the substrate reports a unique-index collision as a structured
`UniqueConstraint` naming `idx_unique_revocation_cap`, and `revoke()` matches it
by variant and by index name, reads the existing row's `event_id` back, and
returns `Ok(())` when the content address matches.

## Motivation

> **Corrected in A2.5.** An earlier version of this section quoted a
> `sync_peers` stub, an `apply_gossip_record` method and four passages from the
> issuer node's revoke handler. **None of that code is in the tree any more**:
> the stub and the gossip methods were removed by RFC-0977's Amendment 1, and
> the handler's documentation was rewritten when the authority check landed.
> This section now describes the tree as it is. The correction is recorded in
> §8, and the withdrawn text is not restated.

### 1. The mechanism is right, and it is now gated

RFC-0957-A1 specifies the mechanism and the substrate implements it:
`revoke` marks the record revoked and is written to be idempotent;
`lookup_active` refuses a
revoked record; the revocation is **terminal** — there is no un-revoke. The
registry's tables are `APPEND ONLY`, so a revocation row cannot be updated or
deleted (`crates/octo-ident-storage/migrations/v002__create_revocation_events.sql`).
**That idempotence is demonstrated, not asserted** (settled 2026-12-06):
`tv_0977_7_the_same_revocation_written_twice_is_one_row` writes the same record
twice at the writer and leaves one row with no error, and
`tv_0977_2_the_same_entry_applied_twice_changes_nothing` replays the writer's
log at a peer and leaves one row, an unchanged watermark, and no refusal beyond
the reader's own tracker rows.

**The authority check is implemented too.** `check_authority` in
`crates/octo-ident-storage/src/holder_registry.rs` evaluates Rule R1 — the
revoker against the holder record's `holder_did`, through
`identity_dids_equal_checked` — and refuses with
`RegistryError::AuthorityNotEstablished` in **all three** of its branches: when
the registry holds no record for the capability at all, when the signer is not
the holder, and when the comparison **cannot be made**. **The branches are named
rather than cited by line**, because a line number in a file that changes is a
claim that silently rots — every number this paragraph used to give was already
wrong, and one of them (`:733`) named an unrelated unit test. A stranger's
revoke is refused in the registry's own tests: the unit test in
`holder_registry.rs` that asserts `AuthorityNotEstablished`, and
`tv_0977_6_an_unauthorized_revoke_writes_no_row` in
`crates/octo-ident-storage/tests/revocation_proofs.rs`.

So the sentence an earlier draft of this amendment was written against —
"revocation works, and it is not gated" — **is no longer true of the tree.**
What remains is narrower and is stated in §3.2: the issuer and delegate
branches cannot be evaluated with the data the registry holds, so both refuse.

### 2. The propagation is specified, and not composed

The fan-out is the row channel: a revocation is a row, the registry's file is
the synced file, and `revocation_events` is on the sync allowlist. RFC-0977
specifies the model and its missions have landed.

What is **not** there is a composition root. Nothing outside a test constructs
a sync session and hands it to the registry: `octo-sync` is a dev-dependency of
`octo-ident-storage`, and the staleness gate's own wiring function —
`freshness::for_session` — has no caller outside tests. So a revocation reaches a
peer in the proofs and in no non-test path — which is why AC1 below is written as
a code criterion and not as a documentation one.

### 3. The gossip path is retired, not merely unused

RFC-0977's Amendment 1 removed the gossip methods rather than leaving them
unwired, and the trait's own documentation records the removal
(`crates/octo-cap-macaroon/src/holder_registry.rs`, the module documentation's **"`sync_peers` is gone"** and **"`serialize_for_gossip` and `apply_gossip_record` are gone"** bullets):

> **`sync_peers` is gone.** The registry's rows travel over the row channel
> (RFC-0862), not over a gossip fan-out, and a stub that returned `Ok(())`
> claimed a propagation that did not happen.
>
> **`serialize_for_gossip` and `apply_gossip_record` are gone.** A plain
> holder record from a peer carries neither a signature nor an authority, and
> the channel that carried them is the one that is retired.

The reasoning that motivated that removal survives and is now a rule here: a
`HolderRecord` carries no signature, so an apply that accepted a **changed**
record would be an unauthenticated write, and **any peer could forge a
revocation of any capability**. Rule R15 keeps the channel to signed revocation
rows for exactly that reason.

### 4. What is still unsaid

Three things this amendment exists to write down, and none of them is a
missing mechanism:

1. **Who may revoke** — stated as rules (R1–R4a) rather than as a role
   sentence, and settled for the branch the registry can evaluate.
2. **What a peer may say about a revocation it did not author** — attribution,
   and what happens when the signature does not verify (R7, R8).
3. **The revocation authority caveat** — a third party revoking on a holder's
   behalf needs a caveat that does not exist, and its discriminator must be
   allocated in RFC-0965's table rather than in a code comment (R9, R10).

## Roles and Authorities

| Role                    | Identifier                                                                                      | Authority Scope                                       | Lifecycle            | Source/Ref                         |
| ----------------------- | ----------------------------------------------------------------------------------------------- | ----------------------------------------------------- | -------------------- | ---------------------------------- |
| **Holder**              | the `holder_did` in the `HolderRecord`                                                          | write — revoke **its own** capability                 | stateless — a row    | §3.1                               |
| **Issuer**              | the node that minted the capability (the record's `ask_id` holder)                              | write — revoke a capability it issued                 | stateless per record | RFC-0957-A1 §Roles and Authorities |
| **Revocation delegate** | the holder of a capability that carries a revocation authority (a `RevocationAuthority` caveat) | write — revoke the capabilities the authority names   | the caveat's expiry  | §3.2                               |
| **Registry**            | the `HolderRegistry` implementation                                                             | write — record and propagate revocations              | per-node process     | RFC-0957-A1                        |
| **Peer**                | a node in the configured peer set                                                               | none — a peer receives facts, it does not assert them | stateless            | §4                                 |

**Authorities.**

| Action                 | Granted by                                  | Scope               | Expiry                               | Audit trail            |
| ---------------------- | ------------------------------------------- | ------------------- | ------------------------------------ | ---------------------- |
| Revoke a capability    | the holder's own signature, or a delegation | one `cap_root_hash` | the delegation's expiry              | the revocation record  |
| Propagate a revocation | the revoker's signature on the record       | one record          | permanent — revocations are terminal | the record's signature |
| Apply a revocation     | the revoker's signature on the record       | one `cap_root_hash` | permanent                            | the record's signature |

**Role transitions.** None. A delegation is a capability with an expiry,
not a process state.

**Out of scope.** What a _revocation_ means for a capability that has
already been redeemed, and the settlement of a revoked capability's value.
Those are the settlement layer's (RFC-0959).

## Specification

### 3.1 Who may revoke

> **Rule R1 (the holder may revoke).** A revoke request MUST carry an
> authorization whose signer is the **holder** of the capability being
> revoked — the `holder_did` in the record. The registry MUST refuse a
> revoke whose signer is not the holder, and the capability MUST remain
> active.
>
> **Rule R2 (the issuer may revoke).** A revoke request MAY carry an
> authorization whose signer is the **issuer** of the capability — the node
> that minted it. The registry MUST accept it **once it can evaluate that
> the signer is the issuer**; while it cannot, it MUST refuse (R4a).
>
> **Rule R3 (a delegate may revoke).** A revoke request MAY carry an
> authorization under a capability that carries a **revocation authority**
> (§3.3) naming the `cap_root_hash` being revoked. The registry MUST accept
> it **once it can evaluate the authority and its caveats**; while it cannot,
> it MUST refuse (R4a).
>
> **Rule R4 (nobody else).** A revoke request that satisfies none of R1, R2
> or R3 MUST be refused, and the capability MUST remain active. This is the
> rule that closes the boundary the issuer node's handler documents.
>
> **Rule R4a (an unevaluable branch refuses).** A branch the registry cannot
> evaluate MUST be **refused**, never accepted and never assumed. R2 and R3
> are normative statements of who _may_ revoke; they are not statements that
> the registry can check it today. The registry holds no issuer column and no
> delegation caveats, so **both branches are refused today** — see §3.2, "What
> the writer can evaluate today". Accepting an unevaluable branch would accept
> every revoke.

**The consequence is stated rather than hidden.** While R2 and R3 are
unevaluable, **an issuer cannot revoke a capability it minted, and no delegate
path exists** — so the incident-response path for a holder whose key is
compromised is closed. That is an availability cost this amendment accepts
deliberately, because the alternative is an unauthenticated revoke. It is
recorded as residual risk in §4 (D3) and it is the reason the missions in §10
carry the issuer column and the caveat evaluation.

**Which identity is "the holder".** The record's `holder_did` is the
canonical DID (RFC-0873's identity form). The revoker's `signer_did` is in
the signature form. "The same identity" is decided by the substrate's own
comparison, `octo_ident::identity_dids_equal_checked` (RFC-0873 Rule F4);
a comparison that **cannot be made** is a refusal, not a `false`.

**Why the holder and the issuer, and not a governance capability.** RFC-0957-A1
§Roles and Authorities gives the Token Issuer the authority "mint + revoke +
register". That is a role statement: it says the issuer may revoke, not how
a request proves the sender is the issuer. Rule R2 makes it a request rule.
The governance path exists too, through R3 — but it needs a caveat that
does not exist yet, and §3.3 allocates one rather than pretending it does.

### 3.2 The revocation record

A revocation that reaches a peer MUST be **attributable**: the peer can say
which node revoked the capability, and can check the claim.

> **Rule R5 (the record).** A revocation is carried as a
> `RevocationRecord`, with this shape:
>
> ```rust
> // crates/octo-protocol/src/revocation.rs
> #[derive(Clone, Debug, PartialEq, Eq)]
> pub struct RevocationRecord {
>     /// The capability being revoked. This is **UNIQUE** in
>     /// `revocation_events`, not the primary key — the primary key is the
>     /// content address (`event_id`), and R11a requires that one capability
>     /// hold at most one revocation row — a bound the substrate's unique index
>     /// enforces, settled 2026-12-06 (AC8).
>     pub cap_root_hash: [u8; 32],
>     /// The revoker's **canonical** DID (RFC-0873 Rule F2: the signature
>     /// form MUST NOT be stored — it carries the key).
>     pub revoked_by_did: WireDid,
>     /// The revoker's public key. The canonical DID is a hash of the key
>     /// and cannot be inverted to it, so the key travels beside the DID:
>     /// a peer can check the signature with no lookup at all.
>     pub revoker_pub: [u8; 32],
>     /// When the revocation was made, in unix milliseconds.
>     pub revoked_at_millis_unix: u64,
>     /// The revoker's signature over the record's content address.
>     pub signature: Ed25519SignatureBytes,
> }
> ```
>
> The record's identity is its **content address**, and **the record carries
> no address field**. The address is derived, never stored: a carried address
> would be a second statement of the same fact, and the two could disagree.
> The row's **key** is the address — `event_id` is the table's primary key —
> so the address a peer checks against the derived one is the key it already
> holds, and no field has to be added to the record to carry it.
>
> **Rule R6 (the canonical bytes).** The signature covers the record's
> **content address**:
>
> ```text
> event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))
> ```
>
> where `record_unsigned` is the record's canonical encoding with the
> `signature` field **excluded** — not zeroed — and `canonical_ser` is the
> tree's canonical scheme (RFC-0126 Part 3). The content address is the
> digest that is signed.
>
> The signature field is excluded rather than zeroed because the address
> cannot live inside its own preimage: the address names the bytes, and the
> bytes cannot contain the address or the signature over it.
>
> **The encoding has one home, and the substrate reaches it.** The canonical
> encoding lives in `crates/octo-protocol`, and the substrate depends on that
> crate the way it depends on everything else the two trees share: by git.
> The reason is not tidiness. A peer that computed the signed bytes
> differently would compute a different content address for the same
> revocation and refuse it, and that failure looks exactly like a forgery.
> The holder registry's crate was not an option — it depends on the storage
> substrate, so a substrate that depended on it would close a cycle — and the
> capability crate was not an option either, because it carries the ZK
> library and a database has no business inheriting it to check a
> signature.
>
> **Rule R7 (the check).** A peer MUST verify the record's signature under
> `revoker_pub` before it attributes the revocation. A record whose
> signature does not verify MUST be treated as an **unattributed**
> revocation — the capability is revoked, and the revoker is not reported —
> and MUST NOT be used to attribute a revocation to any holder or issuer. A
> peer MUST NOT re-derive the revoker's authority: Rules R1–R4a are evaluated
> by the writer.
>
> **Where the check happens.** Not at apply. The capability is revoked **iff**
> a revocation event row exists for it (RFC-0977 Rule F6), and the registry
> verifies the record **when it reads the row**: the record is rebuilt from the
> row's own fields, the row's key is checked against the record's content
> address, and the signature and the DID binding are checked (RFC-0977 Rule F5
> and Amendment 5). An installed row is a fact the peer holds; a check that
> came after the install would come too late to prevent the revocation, and R7
> does not ask it to — it asks only that the **attribution** be withheld.

**The substrate's gate does not reach these rows.** RFC-0978's Rule R18
verifies the authority of a row that **carries** an `authority` column, and
RFC-0978 records that "the registry's rows do not carry the `authority` column,
so this check does not reach them; the registry verifies the record when it
reads the row instead". The registry's rows therefore never meet R18's refusal,
and no revocation is dropped by it.

An earlier version of this section described a **divergence**: that through the
substrate's gate a revocation would be refused outright, leaving the capability
active, and that this was "stricter than R7". That described a path RFC-0978
says does not exist for these rows, and the divergence was never reachable. It
is withdrawn rather than restated, and the version history records the
withdrawal.

**The trade-off that remains is the writer's authority, and it is stated rather
than hidden.** Because the peer checks only the signature and never re-derives
the authority, **any party that can get a row written can revoke any
capability** — the record's key is chosen by whoever writes the row, and a
signature over a self-chosen content address verifies.

What is supposed to bound that is not the signature: it is that **only the
writer writes rows**, with the writer authenticated by the mission key and
applying R1–R4a before it writes (RFC-0977's Rule F4). **That bound is only
partial, and this amendment does not claim it holds.** RFC-0978's Rule R24
binds an epoch to the peer that established it and refuses entries from another
peer, but RFC-0978's Rule R15 permits an integrity check "bound to the **peer's**
session key", and chain relay is a supported topology — so a peer that can
relay for a writer may be able to install a row as that writer's fact. R17
states the requirement the substrate does not yet meet, and the exposure is
therefore **wider than a compromised writer: any mission member able to relay
may be able to forge a revocation.** This is the amendment's most serious open
gap, recorded as D1 and D10 and owned by a mission against RFC-0862 and
RFC-0978.

An earlier version of this paragraph said the bound "is that only the writer
writes rows", cited RFC-0977's decision table as recording "the same residual
risk", and capped the exposure at "a compromised or malicious writer". Round 2
found that the substrate does not guarantee the bound, and that the recorded
residual risk is strictly weaker than this paragraph claimed. The claim is
withdrawn here rather than left standing beside D1, which says the opposite.

> **The bytes are pinned by a fixture, and both trees check it.** One signed
> revocation record is committed as bytes — `tests/fixtures/revocation_tv_0957a2.hex`
> — and the fixture is checked on both sides: the tree asserts that these
> bytes are what a signed record encodes to, and the substrate asserts that
> its own copy of the fixture is the bytes the shared crate publishes, that a
> row carrying them is accepted, and that a row carrying a tampered copy is
> refused. A change to the encoding therefore breaks **both** trees at once,
> and the fixture has to be regenerated on both sides deliberately.
>
> This is what makes "one home" a checkable claim rather than an assertion.
> Two encodings would not merely disagree — the substrate would refuse a
> genuine revocation, and the refusal would look exactly like a forgery.

> **Rule R8 (the authority is checked at the writer).** The authority check
> runs where the fact is authored: the writer MUST NOT write a revocation
> event that fails R1, R2, R3 or R4a. A peer MUST verify the signature over
> the record's **content address** — the digest R6 defines, and the message
> the shared crate actually signs — **when it reads the row** (R7), and MUST
> report the event as unattributed if the signature does not verify.
>
> **A peer MUST NOT verify at apply time and drop the row on failure.** An
> earlier wording of this rule said "a peer that **applies** the event MUST
> verify", which contradicted R7's read-time check and the architecture
> diagram. It also describes a behaviour the model forbids: a peer that
> dropped a non-verifying revocation row would leave the capability
> **active**, which is the dangerous state RFC-0977's Rule F5 exists to avoid.
> The verification decides the **attribution**, never the revocation.
>
> **What is signed, and why the wording matters.** The signed message is the
> **32-byte content address**, not the record's canonical bytes. R6 states it,
> and `crates/octo-protocol/src/revocation.rs` implements it: `verify` checks
> the signature over `self.content_address().as_bytes()`. An implementer who
> followed an earlier wording of this rule — "the signature over the record's
> canonical bytes" — would verify the wrong message and **reject every genuine
> revocation**, and that refusal would look exactly like a forgery. The
> canonical bytes are the address's _preimage_; they are not what the signature
> covers.
>
> The authority check is **not** re-derived by the peer, for two reasons: the
> delegation's caveats may live in a row the peer does not hold, and the check
> would otherwise require a wall clock — and a wall clock in the apply path
> breaks the tree's determinism requirements (RFC-0977 §Determinism
> Requirements).
>
> **What the writer can evaluate today.** Rule R1 (the holder may revoke) is
> evaluated: the record's revoker is compared with the holder record's
> `holder_did` through `identity_dids_equal_checked` (RFC-0873 Rule F4), and
> a comparison that cannot be made is a refusal. Rules R2 (the issuer may
> revoke) and R3 (a delegate may revoke) are **refused, not accepted**: the
> registry holds no issuer column and no delegation caveats, so neither
> branch is evaluable with the data the registry has, and accepting an
> unevaluable branch would accept every revoke.

### 3.3 The revocation authority caveat

> **Rule R9 (the caveat).** A delegation is a `Caveat` variant named
> `RevocationAuthority`, carrying the `cap_root_hash` (or the issuer's
> root, when the delegation covers every capability that issuer minted)
> that the delegation may revoke, and an `expires_at_unix_ms`.
>
> **Rule R10 (the discriminator).** The caveat's discriminator is
> **`0x1A`** — the first byte of RFC-0965's reserved range `0x1A-0xCF` for
> future extensions — and RFC-0965's discriminator table is amended to
> record it as allocated to `RevocationAuthority`.
>
> `0x1A` was named in the substrate's own code as a _reserved_ value that
> some documents treated as if it were allocated. **That comment is no longer
> in the tree**: the issuer node's handler was rewritten when the authority
> check landed (§1), and the sentence this rule quoted survives in no `.rs`
> file. The rule quoted it as though it were still there, so it is recorded
> as withdrawn rather than restated as current:
>
> > "**RFC-0965 does not mention revocation at all** — zero occurrences —
> > and discriminator `0x1A` is in its _reserved_ range, not allocated."
> > — formerly `crates/octo-capability-issuer-node/src/handlers/revoke.rs`
>
> The point stands without it: `0x1A` was reserved, and this amendment
> allocates it — **here**, where the caveat is specified, and not in a code
> comment. An allocation that lives in a comment is an allocation two
> documents can make. **RFC-0965's table now records it**, and the `payment.rs`
> comments that claimed the byte for `PaymentCaveat` are corrected (AC12).

The caveat is **not** required for revocation to work: R1 and R2 carry the
common cases. It is required for a third party to revoke on a holder's
behalf, and it is the shape the issuer node's handler already gestures at.

### 3.4 The apply path

> **Rule R11 (the apply is idempotent, and only a revocation event adds a
> revocation).** The registry MUST treat a duplicate `event_id` as a
> **no-op**: the row is not written twice, the state is unchanged, and **no
> error is returned**. The only paths that may add a revocation are the
> writer's `revoke` and the application of a revocation event row; a row that
> is not a revocation event MUST NOT be applied as one (R15).
>
> **R11's no-op is reached through `UNIQUE(cap_root_hash)`, not through the
> primary key — and the substrate question is SETTLED (2026-12-06).** R11 was
> written as though a duplicate `event_id` insert returns an error the writer
> can recognise. **It does not.** On the pinned engine a primary-key collision
> is **not reported**: `execute` returns `Ok(1)` and a second row is written.
> The unique **index** on `cap_root_hash` is enforced, and reports a structured
> `UniqueConstraint` naming `idx_unique_revocation_cap`.
>
> **R11's outcome nevertheless holds, and is now demonstrated.** The content
> address covers `cap_root_hash`, so two rows can share an `event_id` only if
> they also share a `cap_root_hash` — and that the unique index refuses. The
> writer reads the existing row's `event_id` back on that refusal and returns a
> no-op with no error when it matches (`tv_0977_7`). **So the PK's
> non-enforcement cannot produce a duplicate revocation row, and R11's
> requirement is met through a different constraint than R11 names.** The
> distinction is not cosmetic: a row whose `event_id` is not the content
> address of the record it carries is _unattributed_ under `attribution()`'s
> `address_matches()` check.
>
> **What is withdrawn is R11's stated mechanism, not its requirement.** R11
> requires the no-op; it does not require the primary key to be the thing that
> enforces it, and on this substrate it is not. An earlier version of this
> paragraph withdrew the claim that R11 was demonstrated; that withdrawal is
> itself now withdrawn.
>
> **Rule R11a (one revocation per capability).** A capability MAY hold **at
> most one** revocation event row. This is not a consequence of R11: the two
> are different constraints. R11's duplicate `event_id` is the _same_ record
> arriving twice; R11a's case is a **second revocation of a capability that is
> already revoked**.
>
> **The mechanism is RFC-0977's Rule F2.1, and this amendment follows it
> rather than the code.** F2.1 requires the writer to **reuse the first event
> row's `revoked_at_millis_unix` and its signature**, so the second write is
> **byte-identical** to the first and carries the same content address, and
> requires the insert to be **conflict-tolerant** (`INSERT … ON CONFLICT DO
NOTHING`). F2.1 states why: without the reuse, "the second revoke would
> carry a different wall clock, hash to a different address, and collide with
> the uniqueness constraint as a **violation** rather than a no-op". The
> uniqueness constraint itself is `UNIQUE(cap_root_hash)` on `revocation_events`
> (`crates/octo-ident-storage/migrations/v002__create_revocation_events.sql`).
>
> **The code did neither, and the divergence was recorded rather than blessed.**
> The writer's `revoke()` did not reuse the first row's timestamp or signature,
> did not issue a conflict-tolerant insert, and recognised a duplicate by
> pattern-matching the error **text** for `UNIQUE`/`unique`/`PRIMARY` and
> returning `Ok(())` — which swallowed a violation of **any** uniqueness
> constraint the same way. An earlier version of this rule described that
> swallow as the rule — "no row, no state change, **no error**" — which made
> the amendment weaker than the Accepted RFC it implements and blessed a
> non-compliant path. The rule is F2.1's. **Two of the three halves of the
> divergence are now closed, and the third is still owned by a §10 mission.**
>
> **Closed — the text match (2026-12-06).** `revoke()` now matches
> `octo_storage_core::stoolap::Error::UniqueConstraint { index, .. }` **by
> variant and by index name**, so the no-op means what it says rather than
> whatever the formatted message happened to contain. A primary-key collision
> is deliberately **not** treated as a no-op: `event_id` is the content
> address, so a PK collision is the case R11 is about and must be seen.
>
> **Closed — the silence (2026-12-06).** The two collisions are now told apart,
> which is what the next paragraph requires. On a unique-index collision the
> writer reads the existing row's `event_id` back: **equal** to the one being
> written is the byte-identical replay F2.1's reuse produces, and is a no-op
> with no error (R11); **different** is a second revocation with a different
> content address, and is returned as `RegistryError::RevocationKeyConflict`
> rather than reported as a success.
>
> **Open — the reuse.** The writer still does not reuse the first row's
> `revoked_at_millis_unix` and signature, so a second revoke does not become
> byte-identical to the first; and the conflict-tolerant insert F2.1 mandates
> still cannot be written, because `ON CONFLICT` does not parse on the pinned
> engine (`ON DUPLICATE KEY UPDATE` does). **Until the reuse lands, the conflict
> arm above is what R11a's reporting requirement is met by at the writer** —
> and the reuse, if implemented, would make a second revoke byte-identical and
> therefore reach the no-op arm instead, so the conflict cause must then be
> carried by the **peer apply path**, which is where R11a locates it.
>
> **At a peer, a key conflict is reported, not silent.** RFC-0978's Rule R9
> requires every failure to be reported with a **distinguishable cause**, and
> names **key conflict** among the causes the error surface MUST carry. A
> second revocation that reaches a peer with a _different_ content address is
> a key conflict and MUST be reported as one. R11a's no-op applies to the
> byte-identical replay that F2.1's reuse produces; it does not license silence
> about a conflicting row. (RFC-0978's own key-conflict cause is reached by a
> same row-key **and** same ordering key with different content; a second revoke
> differs in `event_id` and collides only on the `cap_root_hash` unique index,
> so the cause is **named** here for the surface R9 requires rather than
> claimed to be RFC-0978's own case.)
>
> **The substrate question this rule recorded is SETTLED (2026-12-06), and it
> was answerable in this tree all along.** The Stoolap fork's source is not
> here, but the engine is a **pinned dependency**, so this tree's tests compile
> and run it; `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs`
> pins all three facts against the real `revocation_events` DDL, on
> `stoolap v0.3.2`, `CipherOcto/stoolap@feat/blockchain-sql#a8f1fd74`. The
> answer comes from **executing**, not from reading.
>
> 1. **A PRIMARY KEY collision is NOT reported, and writes a second row.**
>    `execute` returns `Ok(1)`. The `octo-reputation` comment is confirmed.
> 2. **A UNIQUE INDEX collision IS reported, as a structured error** naming
>    `idx_unique_revocation_cap`. **So R11a's one-row-per-capability bound IS
>    substrate-enforced at the writer**, and the doubt D6, R11a and AC8 recorded is
>    withdrawn **there**. It is **not** enforced on the replicated apply path: a peer
>    installs a second event row for a capability it already holds, with no cause
>    reported (2026-12-06, mission
>    `a-peer-can-hold-two-revocation-rows-for-one-capability`).
> 3. **`ON CONFLICT` does not parse** — `expected DUPLICATE after ON, got
'CONFLICT'`. **The conflict-tolerant form F2.1 mandates cannot be written
>    at all**; MySQL's `ON DUPLICATE KEY UPDATE` does parse.
>
> **What follows for this rule.** The bound is real, so the failure mode this
> paragraph feared — a second revoke writing a second row — cannot occur. What
> is still missing is F2.1's **reuse** and a parseable conflict-tolerant
> insert, both still owned by the Condition 2a mission. **AC8 therefore stays
> unchecked**: the substrate half is settled and two of the writer's three
> halves are closed, but the reuse is not implemented.
>
> **Rule R12 (terminality, both directions).** A revocation is terminal.
> Applying a record that says a capability is **active** to a peer that holds
> it as **revoked** MUST NOT clear the revocation.
>
> A holder record arriving at a peer that holds **no** record for that
> capability is an ordinary replicated insert, not a refusal: the registry's
> rows travel over the row channel and a peer that is behind receives them. It
> cannot clear a revocation, because **the holder row carries no revocation
> state at all** — a revocation is a row in `revocation_events`, and there is
> no field on the holder row to clear. An earlier wording of this rule said
> such an insert "is refused as today (the primary key collides only if the
> record is present)", which contradicted itself: with no record present there
> is no collision, and the insert succeeds.
>
> **Rule R13 (a sync never clears a revocation).** A start-up sync that
> pulls a stale copy of a revoked record MUST NOT resurrect it. R12 covers
> it: the stale record is an active record, and an active record cannot
> clear a revocation.
>
> **Rule R13a (a revocation row is never removed).** `revocation_events` MUST
> be an **append-only** table, and a replicated `DELETE`, `TRUNCATE` or `DROP`
> against it MUST be refused — by the substrate, not by the writer's goodwill
> (RFC-0978's Rule R12, RFC-0977's Rule S8). A revocation that can be deleted
> is a revocation that can be replayed away. The registry's migrations already
> declare the table `APPEND ONLY`
> (`crates/octo-ident-storage/migrations/v002__create_revocation_events.sql`);
> this rule states the requirement so that a rebuilt schema cannot drop it
> silently.

### 3.5 The fan-out

> **Rule R14 (the fan-out is the row channel, and propagation is claimed only
> when it is composed).** The fan-out is the registry's own **row channel**: a
> revocation is a row, and the writer's WAL carries it to the peer set. The
> channel is implemented at the substrate level and the registry's file is the
> synced file, but **nothing outside a test composes a sync session with the
> registry**. A node MUST NOT claim propagation unless such a composition root
> exists and is what the node runs; where it does not, the absence MUST be
> stated in a way that cannot be read as done, and **no propagation is
> claimed**. Today none exists, so none is claimed.
>
> **Rule R15 (the fan-out carries revocations).** The channel carries
> revocation event rows — signed and attributable — and never bare holder
> records as a way of asserting a revocation, which carry neither a signature
> nor an authority.
>
> **Rule R16 (a node that answers must be a node that syncs).** A node that
> holds the registry and serves requests against it MUST open the registry's
> file with the sync. A node that cannot sync MUST NOT serve authoritative
> answers (RFC-0977's Rule F7).
>
> **No node satisfies R16 today.** There is no composition root, so every
> node that serves an answer today serves it without the sync and therefore
> violates this rule. That is stated here rather than left for a reader to
> discover, and it is recorded as D11 and AC7. An unconditional MUST that
> every node breaks is still the right requirement — the alternative, a
> conditional one, would make the rule vacuous the moment a composition root
> appeared.
>
> **Rule R17 (a revocation row is accepted only from the writer's session).**
> A peer MUST accept a revocation event row only from a session bound to the
> **writer** for that epoch, and the entry's integrity check MUST be bound to
> the **writer's** key. **This is not what the substrate guarantees today, and
> it is the amendment's most serious open gap** — see D1. RFC-0978's Rule R15
> permits an integrity check "bound to the peer's session key", and RFC-0862
> describes the transport key as per-mission in one place and per-peer in
> another. A check bound to a peer's key lets a peer that can relay for a
> writer install a revocation row as that writer's fact.
>
> **Meeting R17 requires amending an Accepted RFC, and that is stated here so
> the mission is scoped to what it actually is.** RFC-0978 records that the
> check landed as a keyed BLAKE3 MAC whose "key is the transport's session key
> — this tree's mission `transport_key`", and it states as a constraint that
> **"No new secret material is minted. R15's keyed check uses the session key
> the transport already holds; the contract requires the substrate to use a
> key that exists, not to create one."** A check bound to the **writer's** key
> is new key material, so R17 cannot be satisfied inside RFC-0978 as accepted.
> Nor does RFC-0978's own session binding reach the writer: its Rule R19 binds
> an epoch to "the **peer** that established that writer", and the first peer
> to deliver a writer's entries is the one that establishes it — which under
> relay is not the writer. **The mission this creates is an amendment to
> RFC-0978's no-new-key-material constraint and to its R19 binding, not a
> change to this amendment.**
>
> **Rule R18 (a snapshot row is verified like a WAL row).** A revocation row
> that arrives by **snapshot install** MUST be verified exactly as one that
> arrives over the WAL tail, and a snapshot MUST NOT remove or shadow a
> revocation row the reader already holds. R13a covers `DELETE`, `TRUNCATE`
> and `DROP`; it does not cover a snapshot-borne `INSERT`, which is a second
> route to the same row and needs the same rule.
>
> **Rule R19 (an unattributed revocation is reported, not shrugged off).** A
> peer that holds a revocation it cannot attribute MUST **report it to the
> operator**, and MUST NOT serve the capability as though the revocation were
> ordinary. Because a revocation row cannot be removed (R13a) and a
> revocation cannot be revoked (D8), an unattributed row is a **permanent**
> denial with no evidence — so the reporting obligation is what remains of the
> defence, and it is not optional.
>
> **The obligation is stated; its sink, trigger and bound are not, and that gap
> is recorded rather than assumed.** This rule names no destination, does not
> say whether the report is per read or once per row, and bounds nothing — and
> because D6 records that nothing bounds the number of **distinct**
> capabilities revoked, "report every unattributed revocation" is unbounded in
> both rows and reports. "MUST NOT serve the capability as though the
> revocation were ordinary" is likewise undefined: the only serve semantics in
> the tree is `lookup_active` refusing. **This is an open gap owned by a §10
> mission, and AC11 is unmet until the sink, the trigger and the bound are
> specified.** A MUST with no destination is not a defence, and this amendment
> does not claim it is one.
>
> **Superseded 2026-12-06 — the sink, the trigger and the bound now exist; the
> paragraph above is kept as the record of what was missing.** The destination is
> `tracing`, under the fixed target
> `octo_ident_storage::unattributed_revocation`, carrying only fixed-width
> fields. The trigger is **once per row, at first sight, per process**, from two
> call sites outside tests: `revoke()`, and the composition root at open in both
> constructors — the latter because rows that arrive over the row channel are
> applied by the substrate and never pass through `revoke()`. The bound is **by
> aggregation, not by refusal**: 64 distinct capabilities are reported
> individually, and past that a sighting is counted and one further event
> announces the full channel. **The bound is deliberately not a table in the
> registry's file**, because that file is the one the row channel replicates and
> a sink that replicates is not a sink. **"MUST NOT serve the capability as
> though the revocation were ordinary" is now expressible**: `LookupAnswer`
> carries `revoked`, so a revoked capability no longer answers the same shape as
> a capability that was never minted — and the field costs no signature
> verification, because presence remains the read predicate.
>
> **Rule R20 (a verified attribution is not evidence of an act).** A peer MUST
> NOT treat a verifying signature as evidence that the named DID performed the
> revocation. `revoker_pub` and `revoked_by_did` are chosen together by
> whoever writes the row, so a self-signed record verifies and can name any
> DID. Attribution is a claim about **the row's writer**, not about the DID it
> names.

### 3.6 System architecture

```mermaid
graph TB
    A[CAPABILITY_REVOKE request] --> B{Rule R1: is the signer the holder?}
    B -->|no| X[Refused - the capability stays active]
    B -->|cannot be compared| X
    B -->|yes| C[revoke: the record is marked revoked]
    B -.->|R2 issuer, R3 delegate| Y[Refused today - unevaluable, Rule R4a]
    C --> D[Rules R5/R6: a signed RevocationRecord is produced]
    D --> E[Rules R14/R15/R17: the row channel carries it, from the writer's session]
    E --> F[Rules R11/R11a/R12/R13a: the peer applies it, and it can never be cleared]
    F --> G[Rules R7/R8/R19: verified when the row is READ - attribution withheld, and reported if unattributed]
```

## 4. Adversary Analysis

> **Converted to the decision table in A2.5.** This section was a prose list
> (A1–A8, with A8 before A7). BLUEPRINT requires that every design decision
> with security implications answer five questions — who benefits from
> breaking it, what it costs them, what they gain, our defense and its cost,
> and the residual risk — and a decision that cannot answer all five is
> incomplete. The list answered one of the five. Two of its entries were also
> **wrong**: A1 claimed a forged revocation fails because "the signature does
> not verify under `revoker_pub`", which is false for a self-signed record, and
> A7 claimed an expired delegation is refused by R3, which is never evaluated.

### Decision Table

| #   | Decision                                                                                             | Who benefits from breaking it                                                                                                      | Cost to them                                               | What they gain                                                      | Our defense                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Cost to legitimate operation                                                         | Residual risk                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Acceptable?                                                                                 |
| --- | ---------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| D1  | **Only the writer writes a revocation row**; the peer checks the signature, never the authority      | anyone who wants a capability they do not hold denied everywhere                                                                   | they must get a row **accepted by a reader**               | a permanent, terminal denial of any capability at every peer        | **Partial, and weaker than this amendment first claimed.** RFC-0978's R24 binds an epoch to the peer that established it and refuses entries from another peer, **and that binding is implemented and executed** — `tv_0978_30_an_entry_from_another_peer_is_refused` refuses an entry from a peer that did not establish the writer, and `tv_0978_31_a_relay_of_the_same_entry_is_allowed` shows a relay of the same content is not a forgery. **So a relay cannot inject new content under another peer's epoch, and the exposure is the other half**: R15 permits an integrity check bound to the **peer's** session key, and the peer that first delivers a writer's entries establishes that epoch, so a **non-writer that reaches the reader first** may install a row as that writer's fact. R17 states the requirement the substrate does not yet meet                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | one writer per registry; the model does not scale to many writers                    | **Any mission member able to reach the reader first may be able to forge a revocation — not merely a compromised writer**, because establishing a writer's epoch is not reserved to the writer. **A relay is bounded**: it may only re-send content the reader already applied (R24, `tv_0978_30`, `tv_0978_31`). RFC-0862 describes the transport key as per-mission in one place and per-peer in another, so the key's scope is itself unsettled                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | **No — an open gap**, owned by a mission against RFC-0862 and RFC-0978. Stated, not assumed |
| D2  | **A revocation whose signature does not verify still revokes**, and only the attribution is withheld | an attacker who can get any row written at all                                                                                     | the same as D1                                             | denial of a capability, without being named as the revoker          | R7 and R8: the capability is revoked, the revoker is not reported, and an unattributed revocation MUST NOT be used to accuse a holder. R19 adds the reporting obligation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | a peer cannot distinguish a forged revocation from a genuine one it cannot attribute | an unattributed row is **permanent** — it cannot be removed (R13a) and cannot be revoked (D8)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Yes for the capability's state; the permanence is D8's gap                                  |
| D3  | **An unevaluable authority branch refuses** (R4a), so R2 and R3 refuse today                         | a **compromised issuer key**, or a forged or expired delegation — the parties who would gain if R4a accepted an unevaluable branch | none today — the branch refuses                            | an unauthorized revoke                                              | R4a: a branch the registry cannot evaluate MUST refuse; accepting it would accept every revoke                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | **an issuer cannot revoke a capability it minted, and no delegate path exists**      | **R4a leaves R1 as the only revoke path, so a stolen holder key is a permanent registry-wide weapon with no compensating issuer path** — the same exposure as D8, reached from the other side                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Yes, deliberately; the availability cost is owned by the §10 missions                       |
| D4  | **A revocation row is never updated or deleted** (R13a)                                              | anyone holding an older copy, or anyone who can issue a destructive replicated entry                                               | they must get a destructive entry past the substrate       | resurrecting a revoked capability                                   | the table is `APPEND ONLY`; the substrate refuses `DELETE`, `TRUNCATE` and `DROP` (RFC-0978's R12), and R13a states the requirement so a rebuilt schema cannot drop it. R18 extends it to the snapshot route                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | an operator cannot prune the table                                                   | growth — unbounded **across** capabilities (D6), and **the per-capability half IS substrate-enforced** by the unique index on `cap_root_hash` (settled 2026-12-06), so what remains is D6's growth **across** capabilities (AC8)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Yes for correctness; the growth cost is D6's                                                |
| D5  | **A duplicate revocation is a no-op** (R11, R11a)                                                    | nobody — this is the idempotence case                                                                                              | n/a                                                        | n/a                                                                 | R11 for a duplicate `event_id`. For a second revoke of the same capability, R11a follows RFC-0977's F2.1: the writer reuses the first row's timestamp and signature so the write is byte-identical, and the insert is conflict-tolerant. **The writer's text-matching and its silence are both closed (2026-12-06); its reuse is not. The bound itself IS substrate-enforced**: the unique index on `cap_root_hash` refuses the second row with a structured `UniqueConstraint` error, which `revoke()` now matches by variant and index name, reading the existing row's `event_id` back to tell a replay from a conflict. What is missing is the writer's reuse, not the constraint                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | none                                                                                 | **the text match used to hide a violation of any other uniqueness constraint the same way — that is closed**; and a re-dated second revoke is a key conflict that MUST be reported (RFC-0978's R9), and now is, at the writer. **The reuse half is still open**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Yes as a requirement; the enforcement is settled, and AC8's open gap is now only the reuse  |
| D6  | **Nothing bounds the number of _distinct capabilities_ revoked, and nothing rate-limits a peer**     | anyone who can get rows written, or who can make many capabilities be revoked                                                      | the cost of writing rows                                   | unbounded growth of a peer's registry; denial of service by storage | **Partial, and the per-capability half is SETTLED (2026-12-06).** The schema declares `UNIQUE(cap_root_hash)`, which bounds the table to **one row per capability** (R11a) and stops a single capability being flooded: `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs` establishes on the pinned engine that a unique-index collision **is** reported as a structured `UniqueConstraint` naming `idx_unique_revocation_cap`, so the index is enforced through this path and **a single capability cannot be flooded**. **The record size IS bounded (settled 2026-12-06).** Every field a revocation row carries is fixed-size by the Rust types that write it, and the one field that could vary — `revoked_by_did` — is pinned by `RevocationRecord::check`, which refuses a record whose DID is not the one its key derives. A canonical DID is ten characters of prefix and at most 44 of base58; the measured range over 20 000 derived keys is 53..54 characters, and `v002` now declares `CHECK (length(revoked_by_did) <= 54)`, so the bound is enforced by the substrate on every row and not only on the writer's own. **The BLOB columns are deliberately not constrained:** the pinned substrate cannot express a byte-length bound on a BLOB — `length()` on a 32-byte BLOB returns 41 and `octet_length()` does not exist — so a `CHECK` there would refuse every legitimate row. **What remains of D6 is the number of distinct capabilities revoked and the per-peer rate.** The per-peer rate is an RFC-level change, because a rate is a quantity per unit of time and RFC-0977 classifies the apply path as determinism class A, with no clock; and an admission cap on distinct capabilities is **rejected**, because the table is `APPEND ONLY` and a revocation is terminal, so a reached cap stays reached and an attacker who can write revocations would convert an unbounded-storage problem into a permanent denial-of-revocation | none yet                                                                             | **unbounded growth across capabilities and no rate limit; the per-capability bound is enforced by the unique index.** G1's "≤ 30s convergence" metric is not falsifiable while growth is unbounded                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | **No — an open gap**, owned by the §10 missions                                             |
| D7  | **No wall clock enters the apply path or the read predicate**                                        | a delegate whose authority has expired, once R3 is evaluable                                                                       | a writer whose clock is skewed                             | a revoke under an expired delegation                                | **None today, and none needed today:** R3 is refused outright by R4a, so no expiry is evaluated at all. RFC-0977 keeps every clock out of the apply path and the read predicate                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | none today                                                                           | **when R2 and R3 become evaluable, the writer's clock-skew tolerance is unspecified**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Yes today; **an open gap the moment R3 lands**                                              |
| D8  | **The revoker's key travels in the record and is never rotated out**                                 | anyone who steals a revoker's key                                                                                                  | key theft                                                  | a fraudulent revocation that verifies and cannot be undone          | **A publication route exists in the tree, but retention is not realized by a running node, and revocation cannot reach the rotation mechanism (corrected A2.44).** RFC-0979's operational keys rotate per `(epoch, purpose)` without moving the DID, and the dispatcher's `check_key_binding` already refuses a revoked method — so "a retired key stops being honoured" is a mechanism this tree has once a method is published. What the tree does not have is a running node that publishes one: `RegisterHandler::handle_publication` authorizes a root-key proof over the method-carrying document and `IDENTITY_PUBLISH_METHOD` carries `PublishMethodRequest` to it (RFC-0983), but no non-test caller constructs a derived method and the resolver node's `write_coordinator` defaults to `None`, so no running node retains a retired epoch and R3's retention has no carrier today. **Revocation structurally cannot use RFC-0979's rotation:** `RevocationRecord::check` requires the record's DID to be the one its own key derives, so the revoker is the **root** key, which RFC-0979 keeps cold and which cannot rotate without moving the DID; no operational purpose for revocation is allocated, and an operational key derives its own DID, so even an allocated purpose would not satisfy the check. Terminality means a fraudulent revocation cannot be reversed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | none                                                                                 | **a stolen revoker key revokes forever.** No rotation or revocation-of-a-revocation path is specified. **The two options are now stated rather than left open (2026-12-06):** either the attribution path stays a pure function of the row — RFC-0977's class A untouched, a stolen key's revocations permanently valid and permanently attributed, and the only recovery a new identity that forfeits the reputation anchored to the old DID — or the attribution path consults the identity's key history, which reclassifies it out of class A. **The second option needs no new mechanism:** a revocation whose signing key is a retired method becomes `Unattributed { reason: "the signing key is retired" }`, so the revocation stands, no revoker is named, and R19's report fires — terminality preserved, and carried by machinery that already exists. What it would still need is an allocated operational purpose for revocation, a change to the record's binding rule, a key-history source, and an amendment to RFC-0977's determinism table | **No — an open gap**, owned by the §10 missions                                             |
| D9  | **A holder row's provenance is not constrained by this amendment**                                   | an attacker who can get a holder row inserted with a `holder_did` of their choosing                                                | they must get a row written — the writer's authority again | R1 then authorises them to revoke that capability                   | the writer's authority check is the only bound; this amendment does not specify who may create holder rows                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | none                                                                                 | the same writer trust as D1, reached by a different route — and D1's bound is itself open                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Yes, and it is D1 that carries it                                                           |
| D10 | **Attribution is a claim about the row's writer, not about the DID it names** (R20)                  | anyone who can get a row written                                                                                                   | the same as D1                                             | a revocation attributed to a DID that never acted                   | R20: a verifying signature MUST NOT be treated as evidence that the named DID performed the revocation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | a peer cannot use attribution as evidence of an act                                  | attribution is exactly as trustworthy as D1's writer bound, which is open                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | **No — inherits D1's open gap**                                                             |
| D11 | **A node that cannot sync must not answer authoritatively** (R16)                                    | nobody — this rule costs availability, not security                                                                                | n/a                                                        | n/a                                                                 | R16: a node MUST open the registry's file with the sync, and MUST NOT serve authoritative answers without it (RFC-0977's Rule F7)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | **no node can serve an authoritative answer today** — there is no composition root   | every node that answers today violates R16                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Yes as a requirement; the violation is recorded as AC7                                      |
| D12 | **A snapshot-installed revocation row is a second route to the same row** (R18)                      | anyone who can serve a snapshot to a reader                                                                                        | they must get a snapshot accepted                          | a revocation installed without passing the WAL tail's checks        | R18: a snapshot-borne revocation row MUST be verified exactly as a WAL row is, and a snapshot MUST NOT remove or shadow a revocation row the reader already holds. R13a covers `DELETE`, `TRUNCATE` and `DROP` — **not** a snapshot `INSERT`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | none                                                                                 | **the snapshot route is not covered by R13a as first written, and the exposure is now DEMONSTRATED rather than argued (2026-12-06).** The install path checks an **unkeyed CRC32** — corruption detection, not forgery resistance — and `set_integrity_key` does not cover it — **demonstrated, not inferred**: a set produced under a different integrity key installs. A set claiming a `writer_epoch` the reader never established **installs**, and a snapshot produced by a node of an **entirely different mission, under a different integrity key**, installs and its row is held. Under R13a that row can never be removed and under D8 it cannot be revoked, so it is a permanent denial of the capability, and under F5 and D2 the victim is not even named as the revoker                                                                                                                                                                                                                                                                        | **No — an open gap**, owned by the §10 missions                                             |

### What the table says that the list did not

- **D1 is the real defence against forgery, it is not the signature — and it is
  not as strong as round 1 stated.** A record's `revoker_pub` is chosen by
  whoever writes the row, so a self-signed revocation verifies perfectly. What
  bounds forgery is that only the writer writes rows — and round 2 found the
  substrate does not yet guarantee even that, because RFC-0978's R15 permits a
  peer-session-keyed integrity check and chain relay is a supported topology.
  R17 states the requirement; D1 records the gap.
- **D3 is an availability cost this amendment accepts**, and it is the price of
  R4a — but round 2 also connected it to D8: R4a leaves R1 as the only revoke
  path, so a stolen holder key is a permanent registry-wide weapon with no
  compensating issuer path.
- **D1, D6, D8, D10 and D12 are gaps, not defences.** They are recorded as open
  rather than argued away, because a bound nobody has specified is not a bound.
  A document that listed five open gaps and then implied a bound anyway would be
  the defect it was written to prevent.
- **D12's exposure is demonstrated, and it is worse than "not covered by R13a".**
  The snapshot install path has **no origin authentication at all**. Its only
  integrity check is an unkeyed CRC32, which detects corruption and not forgery;
  `set_integrity_key` does not cover it, which is **demonstrated rather than
  inferred** — a set produced under a **different integrity key** installs. A
  set naming a `writer_epoch` the reader never established installs, and a
  snapshot from a node of a **different mission** installs and its row is held —
  so the path is authenticated by neither mission, node, nor key. All pinned by
  `crates/octo-storage-core/tests/snapshot_install_has_no_origin_authentication.rs`
  against the real `revocation_events` DDL.
- **The substrate is not missing the primitive — it does not apply it here.**
  The WAL path on the same engine seals each entry with a **keyed MAC**
  (`mac_entry` under the integrity key), and the reader verifies it against its
  **own** key: the same entry bytes sealed under a foreign key are refused with
  `CorruptedWalEntry` **before** the payload is decoded, while the same bytes
  under the reader's key pass the MAC and fail only at payload decode. **So the
  check is keyed and not merely self-consistent**, which TV-0978-11's
  byte-tampering did not settle. The snapshot install path takes no key, no peer
  and no origin. **That makes this a gap in the install path rather than a
  limitation of the substrate**, and closing it is a question for RFC-0978 and
  not for the engine.
- **The exposure is LATENT, not live, and the severity must be read that way.**
  Every `install_snapshot` call site in the tree is a **test**: the proofs in
  `octo-storage-core` and `octo-ident-storage`, and the `MockAdapter` in
  `octo-sync/src/test_util.rs`, which is gated on
  `#[cfg(any(test, feature = "test-util"))]`. **No code outside tests installs
  a snapshot**, which is consistent with this RFC's own standing record that no
  composition root wires the row channel. So no capability can be denied by this
  route **today**; what is established is that the route, when someone wires
  catch-up, will be unauthenticated unless the install path is changed first.
  **That ordering is the actionable finding: the install path must gain an origin
  check before snapshot catch-up is wired, not after.** **What is not demonstrated is a
  forged segment with a recomputed CRC32**, which needs the fork's segment
  framing; that difference is the whole of the remaining exposure and is stated
  rather than assumed either way. The WAL path is defended against this by R15's
  keyed integrity check and by `apply_wal_entry_from`'s peer binding. **The
  snapshot path has neither, and there is no `install_snapshot_from`.** **The
  consequence half is already pinned separately**: TV-0977-5 proves a revocation
  row whose signature does not verify keeps the capability revoked and withholds
  only the attribution, and it does not care how the row arrived. **So the two
  halves meet** — a party that is not the writer can install a row, and such a row
  revokes the capability and names nobody. The exposure is a route to a permanent,
  unattributable denial, not a route without a consequence.

## 5. Acceptance Criteria

The first three are about propagation and authority, and they are
**one-sided**: a doc-only change does not satisfy them, because the point
of this amendment is that a revocation must reach a peer.

**AC1 and AC6 are not in tension, and an earlier draft made them look as if
they were.** AC6 is not an escape from AC1: it is the criterion that holds
**while AC1 is unmet**, and it is satisfied by saying plainly that no
propagation is claimed. A change that satisfies AC6 and leaves AC1 unchecked
is honest; a change that claims AC1 on the strength of AC6 is not.

- [ ] **AC1 (G1).** **A revocation on node A reaches node B.** After the
      propagation, node B's `lookup_active` refuses the capability, and B
      holds the revocation event row. B's **holder record** carries no
      revocation state at all. Measured against RFC-0957-A1's **G4** metric —
      every peer in the configured peer set within ≤ 30s of the writer's
      commit. **This requires a composition root**, which no deployed path has
      today (R14).
      **The composition root now exists (2026-12-06), and every half but the
      measurement is demonstrated through it.** `octo-network`'s
      `sync::composition::open_replicating_registry` opens the registry's file
      **with** the sync, builds the session over the adapter that open hands
      back, and attaches the session's freshness source;
      `a_revocation_on_one_node_reaches_the_other_through_the_composed_root`
      composes **two** nodes through that root, has A commit a revocation, serves
      A's row channel, applies it at B through B's **session**, and asserts that
      B holds the revocation event row, that B's `lookup_active` refuses the
      capability, that B's holder record is unchanged, and that the elapsed time
      is inside the thirty-second window. **The measurement this criterion names
      is not made, and an unmeasured metric is `null` and never `0`**: what the
      test measures is the mechanism's latency over two nodes in **one process**,
      not a configured peer set reached over a transport. **AC1 stays unchecked
      for that half alone** — the blocker it carried, "no composition root
      exists", is withdrawn.
- [x] **AC2 (G2).** **The revocation is attributable.** Node B can say which
      node revoked the capability, and it can check the claim — the signature
      over the record's **content address** (R6), not over its canonical
      bytes. A peer cannot forge a revocation of a capability it does not
      hold **except by getting a row accepted**, which is D1's open bound.
      **A verifying signature is not evidence that the named DID acted**
      (R20): attribution is a claim about the row's writer.
      **Met 2026-12-06 on the apply path, and the scope is stated rather than
      widened.** `a_peer_attributes_a_revocation_it_received_and_can_check_the_claim`
      writes a genuine revocation at the writer, applies the writer's log at a
      peer on its own file, and reads it back: the peer answers `Attributed`,
      names the revoker the writer named, holds the key the claim is made
      under, holds an `event_id` that **is** the record's content address, and
      `record.check()` verifies — the signature covers the content address and
      the key derives the DID the record names. **The gate is
      mutation-checked**: with the attribution forced to `Unattributed`, it
      fails.
      **What this does not widen.** It is demonstrated over the row channel
      **driven by the test**, because no composition root exists — AC1 stays
      unchecked for exactly that reason, and a property of the apply path is not
      a claim that a revocation reaches a peer. And the criterion's own two
      limits stand unchanged: getting a row accepted is D1's open bound, and a
      verifying signature says the **row's writer** signed it, not that the
      named DID acted (R20). The previous half — a row the same registry wrote
      — was already carried by `a_genuine_row_is_attributed`, whose companion
      test is what proves the attribution path verifies rather than asserting
      that it does.
- [x] **AC3 (G3).** **An unauthorized revoke is refused.** A revoke whose
      signer is not the holder leaves the capability **active**, and the
      registry holds no revocation for it. **Met for the holder branch:**
      `check_authority` refuses with `AuthorityNotEstablished` in
      `crates/octo-ident-storage/src/holder_registry.rs`, and the registry's
      tests cover it: the unit test asserting that refusal, and
      `tv_0977_6_an_unauthorized_revoke_writes_no_row` in
      `crates/octo-ident-storage/tests/revocation_proofs.rs`. **The line numbers
      this criterion cited were all wrong** — the function is not at `:257`, and
      `:733` is inside an unrelated test — so the citations name symbols
      instead. The issuer
      and delegate branches refuse as unevaluable (R4a) rather than accept.
- [x] **AC4 (G4).** **The apply is idempotent, and terminality holds.** The
      same event applied twice leaves one row, the state unchanged, and **no
      error**; a stale holder row does not clear a revocation; a replicated
      `DELETE` against `revocation_events` is refused (R13a). **Met 2026-12-06,
      and each half is carried by a named test over real files.**
      **Idempotence** — `tv_0977_2_the_same_entry_applied_twice_changes_nothing`
      replays the writer's whole log at a peer and asserts one event row, one
      holder row, an unchanged watermark, and no refusal but the reader's own
      tracker rows; `tv_0977_7_the_same_revocation_written_twice_is_one_row`
      does the same at the writer. **Terminality** —
      `tv_0977_3_a_holder_row_applied_after_the_event_row_does_not_clear_it`
      applies the **older** holder row second, and the capability stays revoked.
      **The destructive route** —
      `tv_0977_12_a_delete_on_the_replicated_table_is_refused` carries R13a's
      refusal at the row channel.
      **This criterion said it was unmet "for a reason the tree cannot settle",
      and that is withdrawn.** The substrate question is settled: a unique-index
      collision is reported as a structured `UniqueConstraint`, and `revoke()`
      matches it by variant and by index name, reads the existing row back, and
      returns `Ok(())` when the content address matches.
      **One precision, so the criterion is not read wider than it is:**
      idempotence is a property of the **same** event. A **different** second
      revocation of the same capability is not a replay and is not required to
      be a no-op — it is R11a's key conflict, and the writer now reports
      `RegistryError::RevocationKeyConflict` (R9).
- [x] **AC5 (G5).** A plain holder record from a peer is never applied **as a
      revocation**; a revocation event whose signature does not verify is
      applied as an **unattributed** revocation and is never used to accuse a
      holder. **Met 2026-12-06, and both halves are carried by a named test on
      the apply path.**
      **A holder record is not a revocation** —
      `a_plain_holder_record_from_a_peer_is_never_applied_as_a_revocation`
      applies a writer's log that carries a holder row and no revocation at
      all, and asserts that the peer holds the holder row, holds **no**
      revocation row, and answers the capability active. **The gate is
      mutation-checked**: with `is_revoked` altered to treat a holder record as
      a revocation, it fails on the capability's state.
      **An unverifiable row revokes and names nobody** — `tv_0977_5` replicates
      a forged event row and asserts that the capability stays revoked, that
      `lookup_active` refuses it, and that the attribution comes back
      `Unattributed` with a reason, so the row cannot name a revoker. The pair
      in `read_predicate_and_attribution_are_separate.rs` pins the same
      separation from both sides — presence is the predicate, and a genuine row
      still attributes; without the second test the first would also pass on a
      build that verified nothing.
      **This criterion was unchecked with no reason given, and its first half
      had no test in the tree at all** — the property held structurally, because
      a `HolderRecord` carries no revocation state, which is precisely the kind
      of property that is worth a gate rather than an assumption.
- [x] **AC6 (R14).** No propagation is claimed. **Met:** this amendment states
      that the row channel is implemented and that **no composition root
      exists**, and no path claims to deliver a revocation to a peer.
- [x] **AC7 (R16).** **A node that answers is a node that syncs.** No node
      satisfies this today: there is no composition root, so every node that
      serves an answer violates R16. The criterion is met when a node opens the
      registry's file with the sync and refuses authoritative answers
      otherwise. Until then, **no node may claim its answers are
      authoritative** — which is the state this amendment records rather than
      papers over.
      **Met 2026-12-06, and the scope is stated rather than widened.** The
      composition root has two constructors and no third:
      `open_replicating_registry` opens the file **with** the sync and attaches
      the session's freshness source, and `open_unsynced_registry` builds a
      registry that answers `Unknown` and therefore never yields an
      authoritative record. `a_node_that_cannot_sync_never_answers_authoritatively`
      executes the second. **The exposure that remains is a caller that bypasses
      the root**: `StoolapHolderRegistry::open_file` and `from_database` still
      answer `Authoritative`, because a registry that replicates nothing has no
      writer to be behind — so R16 is enforceable only for nodes composed
      through the root. **No code outside tests constructs a registry today**
      (checked, not assumed: the wallet node's `sample_registry` and the
      wallet's two `open_in_memory` sites are all inside `#[cfg(test)]`, and the
      first is documented as "a test double, not a deployment component"), so
      no node violates R16 through them **now**. The exposure is that a future
      caller could, and the root is the constructor that prevents it.
- [ ] **AC8 (R11a).** **A capability is revoked at most once, by RFC-0977's
      F2.1 mechanism.** The criterion is met when a second revoke of the same
      capability **reuses the first event row's `revoked_at_millis_unix` and
      its signature**, so the second write is byte-identical and carries the
      same content address, and when the insert is **conflict-tolerant**
      (`INSERT … ON CONFLICT DO NOTHING`) rather than a match on the error
      text. A conflicting row that reaches a **peer** is a **key conflict** and
      MUST be reported with that distinguishable cause (RFC-0978's Rule R9).
      **The reuse landed on 2026-12-06, and this criterion still stays unchecked for
      two reasons that are now both named.** `revoke()` reads the row the capability
      already has and writes **that row's bytes** — the first revocation's
      `revoked_at_millis_unix`, its signature and its content address — so a second
      revoke is byte-identical and the duplicate insert is a no-op;
      `a_second_revoke_of_the_same_capability_reuses_the_first_row` proves it on the
      stored row and is mutation-checked. `revoke()` no longer
      pattern-matches the error string — it matches
      `Error::UniqueConstraint { index, .. }` **by variant and by index name**,
      so it can no longer swallow a violation of some other uniqueness
      constraint as a successful no-op — and it no longer reports a conflicting
      second revocation as a success: it reads the existing row's `event_id`
      back, and returns `RegistryError::RevocationKeyConflict` when the content
      address differs. **What is still missing is the conflict-tolerant
      insert F2.1 names**, which cannot be written at all because `ON CONFLICT` does
      not parse on the pinned engine — the reuse plus a variant-matched refusal
      reaches the same outcome — **and the peer-side key conflict**, which the
      substrate does not report: a peer installs a second event row for a capability
      it already holds, in silence.
      **The substrate prerequisite is SETTLED, and its two halves came out
      differently.**
      `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs` runs
      against the real `revocation_events` DDL on the pinned engine
      (`stoolap v0.3.2 @ a8f1fd74`) and establishes three facts: **`execute`
      does NOT report a PRIMARY KEY collision and writes a second row**; it
      **does** report a unique-index collision as a structured
      `UniqueConstraint` naming `idx_unique_revocation_cap`; and **`ON CONFLICT`
      does not parse at all**, so the conflict-tolerant form F2.1 mandates
      cannot be written. **So the per-capability bound D6 relies on IS enforced
      by the substrate at the writer** — the doubt this criterion recorded is
      withdrawn there —
      while **the primary key R11 assumed would enforce its no-op enforces
      nothing**. R11's outcome nevertheless holds: the content address covers
      `cap_root_hash`, so two rows can share an `event_id` only if they also
      share a `cap_root_hash`, which the unique index refuses **at the writer**.
      **AC8 remains unmet, and its two open reasons are the insert form and the
      peer-side cause — not the reuse.**
- [ ] **AC9 (R17).** **A revocation row is accepted only from the writer's
      session.** The criterion is met when a peer refuses a revocation event row
      that arrives on a session not bound to the writer for that epoch, and when
      the entry's integrity check is bound to the **writer's** key rather than
      to the relaying peer's. **This is not met today**, and is D1's open gap:
      RFC-0978's Rule R15 permits a peer-session-keyed check.
- [ ] **AC10 (R18).** **A snapshot row is verified like a WAL row.** The
      criterion is met when a revocation row arriving by snapshot install passes
      exactly the checks a WAL-tail row passes, and when a snapshot can neither
      remove nor shadow a revocation row the reader already holds. **Both halves
      are now demonstrable rather than blocked (2026-12-06).** The substrate
      refuses a snapshot set whose segments carry different cuts, and an older
      snapshot install does **not** remove a row the reader already holds — the
      install is a merge, not a replace. The verification half is met by
      construction, because verification is at read time and does not know how a
      row arrived. **The shadow half is now demonstrated on the real
      `revocation_events` DDL** — `APPEND ONLY` and the unique index included —
      by `an_older_snapshot_install_does_not_remove_a_revocation_row`, so the
      reason this criterion gave for staying unchecked ("demonstrated on a plain
      text-keyed table, not on `revocation_events`") no longer holds and is
      withdrawn.
      **AC10 stays unchecked for a sharper reason: the verification half is not
      met by construction, and "at read time" is not "exactly the checks a
      WAL-tail row passes".** A WAL-tail row passes **apply-time** checks too —
      the writer-epoch and session binding of R17 and R19, and R15's integrity
      check — and nothing demonstrates that a snapshot install is subject to
      them. **The gap is structural, not incidental: the adapter trait has a
      peer-binding form of the WAL apply — `apply_wal_entry_from(peer, entry)`,
      whose default refuses with `PeerBindingUnsupported` — and it has no
      snapshot counterpart at all.** `install_snapshot(set)` takes no peer, so
      nothing binds a snapshot set to the peer that supplied it, and the set's
      `writer_epoch` field is data the caller supplies rather than a fact the
      reader establishes. Every call site in the tree passes a set and nothing
      else. **The exposure is demonstrated, not inferred**: the install path's
      only integrity check is an **unkeyed CRC32**, a set naming an unestablished
      `writer_epoch` installs, and a snapshot from a node of a **different
      mission, under a different integrity key**, installs and its row is held —
      so the path is authenticated by neither mission, node, nor key. Under R13a that row can never be
      removed and under D8 it cannot be revoked, so it is a permanent denial of
      the capability with the victim not even named as the revoker. The same test
      that settles the shadow half shows an install is not refused by
      `APPEND ONLY`, so the snapshot route is open rather than closed, and an
      open route whose rows skip the apply-time checks is precisely the case this
      criterion exists to exclude. **That is D12's substance, and it is a
      question about the install path, not about the table.**
      **RFC-0978 now states the requirement, and its tree limb has landed (2026-12-06).**
      **R31** requires that a snapshot set arriving from a peer be bound to that peer and
      authenticated before any row is installed, that the trait carry a peer-bound install
      whose default **refuses**, that the check be **keyed** rather than a checksum, and
      that a set naming an epoch the reader has not established for that peer be refused.
      `install_snapshot_from(peer, set)` is on the trait with a refusing default, and
      **TV-0978-32** executes that refusal against the pinned adapter while the same set
      installs through the peer-less form — mutation-checked, so a default that delegated
      to the peer-less form fails it. **AC10 stays unchecked, and the reason is now one
      sentence: the pinned adapter does not implement the bound form.** A set from a peer
      is therefore still installable, the apply-time checks a WAL row passes are still
      skipped on this route, and the ordering rule R31 states — catch-up must not be wired
      to the peer-less form before an adapter implements the bound one — is what keeps the
      exposure latent. No capability can be denied by this route today, because no code
      outside tests installs a snapshot.
- [ ] **AC11 (R19).** **An unattributed revocation is reported.** The criterion
      is met when a peer holding a revocation it cannot attribute reports it to
      the operator and does not serve the capability as though the revocation
      were ordinary. **This is not met today, and three things make it larger
      than a missing sink (2026-12-06).** Because a revocation row cannot be
      removed (R13a) and a revocation cannot be revoked (D8), an unattributed
      row is a permanent denial with no evidence — so the reporting obligation is
      the whole of the remaining defence, and the report's sink and its bounded
      cost are part of the criterion, not an implementation detail.
      **The discarded attribution is NOT paid on the serve path, and that claim
      is withdrawn.** `is_revoked` answers from **presence alone**
      (`SELECT 1 FROM revocation_events WHERE cap_root_hash = ?`), which is what
      RFC-0977's Rule F6 requires, and `lookup_active` answers revocation through
      it without calling `revocation_event`. **What replaces the claim is
      sharper: no code outside tests calls `revocation_event` at all.** Every
      call site in the tree is a test, so the attribution is never computed
      outside one, and **R19's report has no possible trigger today — not merely
      no destination.** A sink alone would not discharge this criterion:
      something must call `revocation_event` and act on an `Unattributed`
      answer, and because the read predicate and the attribution path are
      deliberately separate, that is a **new call site chosen for the purpose**
      rather than a place to recover a value the serve path already computed.
      **`LookupAnswer` carries only `record`
      and `staleness`, so a revoked capability and a non-existent one answer the
      same shape** — R19's "MUST NOT serve the capability as though the
      revocation were ordinary" cannot be expressed without changing a Layer B
      type. **And `octo-ident-storage` has no sink of any kind** — no operator
      channel, no event log, no audit trail — so the destination must be built
      and which crate owns it is an architecture decision, not a choice among
      options that exist. The bound is not independent of AC13: a total bound on
      reports is only meaningful alongside a bound on rows.
      **Superseded 2026-12-06 — three of the four claims above are no longer true
      of the tree, and AC11 stays unchecked for a fourth reason.** A path outside
      tests now calls `revocation_event` and acts on an `Unattributed` answer
      (`revoke()`, and the composition root's sweep at open); `LookupAnswer`
      carries `revoked`, so a revocation is distinguishable from an absence; and
      `octo-ident-storage` has a sink — `tracing`, which the crate already
      declared and used nowhere. **The bound no longer waits on AC13**: the report
      channel bounds what a node emits rather than what it admits, so it needs no
      admission trade. **What keeps AC11 unchecked** is narrower: a row that
      arrives over the row channel while a node is **running** is not swept until
      the next open or an explicit `report_unattributed_revocations()` call,
      because the substrate applies those rows and `octo_sync`'s session has no
      post-apply hook for this crate to register against, and no non-test caller
      of `apply_wal_tail` exists. A criterion is checked when the mechanism is
      complete, and a recorded residual is not a mechanism.
      **Superseded again 2026-12-06 — the mid-process residual is closed, and
      what keeps AC11 unchecked is cost.** The composition root registers an
      applied-rows observer on the session (`octo_sync::observer::AppliedRowsObserver`,
      a generic Layer B seam that knows nothing about revocations), so a row that
      arrives while a node is running is classified as soon as the apply that
      carried it returns; an observer that fails makes the apply call fail and
      the rows stay applied. **Every path a composed node comes to hold a row by
      now notifies**: the `revoke()` hook, the sweep at open in both
      constructors, and the session's observer. Two residuals remain, neither a
      coverage gap inside the root's contract: a caller that drives the adapter
      directly bypasses the observer, which is the same shape as the integrity
      key and is outside the root's contract; and **the sweep is `O(rows)` per
      apply**, so a peer sending many small chunks makes a node re-classify its
      whole table each time. That cost cannot be fixed here — the session
      deliberately does not parse an entry's bytes, so it cannot say which rows
      an entry carried — and it is D6's consequence. AC11 names the report's
      bounded cost as part of the criterion, so **AC11 stays unchecked**.
- [x] **AC12 (R9, R10).** **The delegate's caveat exists and its discriminator is
      allocated.** The criterion is met when `RevocationAuthority` is a `Caveat`
      variant carrying the `cap_root_hash` (or the issuer's root) the delegation
      may revoke and an `expires_at_unix_ms` (R9), and when **`0x1A` is recorded
      as allocated to `RevocationAuthority` in RFC-0965's discriminator table**
      (R10). **Met 2026-12-06.** The variant exists in
      `crates/octo-cap-macaroon/src/caveat/mod.rs` with its `hex_id_32` serde
      form, its `canonical_ser` arm, its `CaveatName` mirror, its `time_bounds`
      classification and its `parent_caveat_implies` narrowing rule; and RFC-0965's
      discriminator table records `0x1A`. **Evaluation is deliberately not
      implemented**, which R4a makes safe: no evaluator is registered, so
      `CaveatRefusal::EvaluatorNotFound` refuses the caveat fail-closed. R3's
      evaluation stays with mission
      `r2-and-r3-need-an-issuer-column-and-caveat-evaluation`.
      **The discriminator was contested before it was allocated:** `payment.rs`
      claimed `0x1A` for `PaymentCaveat`, citing RFC-0871 Phase 5, which places
      `PaymentCaveat` in the `0x1A`-`0xCF` **range** and names no byte. The
      normative allocation here governs and the comment is corrected — see
      RFC-0965's v2.1-Discriminator row. An earlier round added acceptance
      criteria for R11a, R17, R18 and R19 on the grounds that a rule no
      criterion covers is a rule nothing checks; R9 and R10 were left uncovered
      by the same standard, and this criterion closes that.
- [ ] **AC13 (D6, D8).** **Revocation growth is bounded, and a stolen revoker key
      is recoverable.** The criterion is met when a stated bound limits
      revocation-row growth **per capability and across capabilities** (D6), and
      when a revoker key that is known to be stolen can be rotated such that
      revocations the stolen key authored are no longer honoured, without
      resurrecting a capability the holder legitimately revoked (D8). **Neither
      half is met today, and D6's reason has changed.** D6's per-capability
      half no longer depends on the substrate question AC8 records: that question
      is settled, and `UNIQUE(cap_root_hash)` **is** enforced through the writer's
      path, so "one row per capability" is a fact and not a requirement. **What
      remains of D6 is the half nothing bounds at all** — the number of
      **distinct** capabilities revoked, the per-peer rate, and the record size.
      D8 is the harder half: R13a makes a revocation row permanent, so recovering from a
      stolen key cannot mean deleting the row — it needs a rule that distinguishes
      a revocation the stolen key authored from one the rightful holder authored,
      and no such rule is written. **This criterion was added after acceptance**,
      when the promotion commit's review found that the Status claimed every open
      gap had a criterion and D6 and D8 had none. The mission
      `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
      owns both halves.
      **Superseded 2026-12-06 — D6's record-size half is met, and the rest of D6
      is now a decision rather than an omission.** The record size is bounded and
      substrate-enforced (D6's row states the measured bound). The per-peer rate
      is an RFC-level change, because a rate needs a clock and RFC-0977's class-A
      apply path has none. **An admission cap on distinct capabilities is
      rejected**, and the reason is that it cannot be un-wound: `APPEND ONLY` plus
      terminality means a reached cap stays reached, so an attacker who can get
      revocations written would turn an unbounded-storage problem into a permanent
      denial-of-revocation — a strictly worse failure, and an irreversible one.
      **AC13 stays unchecked**: the criterion asks for a stated bound on growth
      **across** capabilities, and the decision not to have one is not a bound.

## 6. What must not happen

**Do not make the apply an unconditional upsert.** A write that lets a
stale record clear a revocation would be worse than the present refusal:
the revocation would be undoable by anyone holding an older copy of the
record, and — because a `HolderRecord` carries no signature — by anyone at
all. The apply needs authentication first, and terminality second.

**Do not let a sync clear a revocation.** A start-up sync that pulls a
stale copy of a revoked record must not resurrect it.

**Do not make the empty holder legitimate.** That is RFC-0862's rule, it is
unrelated to this amendment, and it is named here only because both are
about who gets charged and who gets refused.

**Do not allocate a discriminator twice.** R10 allocates the revocation
authority's discriminator from RFC-0965's reserved range, and records it in
RFC-0965's table. A second allocation of the same value is a wire
collision.

**Do not sign the canonical bytes.** The signature covers the record's
**content address** (R6, R8). An implementation that signs or verifies the
canonical bytes instead rejects every genuine revocation, and the rejection
is indistinguishable from a forgery.

**Do not drop the append-only declaration.** `revocation_events` MUST stay
`APPEND ONLY` (R13a). A schema rebuilt without it makes a revocation
deletable, and a deletable revocation is a capability that revives.

## 7. What this amendment changes, and what it leaves alone

> **The heading was wrong.** This section was titled "What this amendment does
> not change" and then listed two things it changes — `revoke` taking a signed
> record, and the `HolderRecord` schema. A heading that states a false model
> is itself the defect; it is corrected here.

**Changes:**

- **`revoke` takes a signed revocation record**, and the authority check is a
  precondition of the write (R1–R4a).
- **The `HolderRecord` schema:** the `revoked_at_millis_unix` field is
  removed, and a revocation is a row in the registry's `revocation_events`
  table (RFC-0977's Amendment 1). The revocation record is a **separate**
  type, because a record that carries a revocation must carry a signature and
  the holder record does not.
- **The caveat vocabulary:** one variant is added (§3.3) and its discriminator
  is allocated in RFC-0965's table (R10).

**Leaves alone:**

- **`lookup_active`'s refusal of a revoked record**, and the terminality of a
  revocation.
- **The caveat vocabulary's other variants**, and the enum's
  `#[non_exhaustive]` standing.
- **The settlement of a revoked capability** — RFC-0959's business.

## 8. Version History

| Version | Date       | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A2.44   | 2026-12-18 | **The D8 decision row is corrected to agree with A2.43 and RFC-0979 v0.23.** D8 now states that `check_key_binding` refuses a revoked method, that the publication route exists through `IDENTITY_PUBLISH_METHOD` and `RegisterHandler::handle_publication`, and that no non-test caller constructs a derived method while the resolver node's `write_coordinator` defaults to `None`, so no running node retains a retired epoch and R3's retention has no carrier today. The row's conclusion that revocation structurally cannot use RFC-0979's rotation is preserved unchanged, and the Status date matches this newest row.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A2.43   | 2026-12-10 | **A2.42's premise is corrected, and D8's second half rests on it.** A2.42 stated as fact that "R3's retired epochs are retained in the identity's DID document as verification methods carrying a `revoked_at`", and D8 reasons from that to "a retired key stops being honoured is not a mechanism this tree lacks". **RFC-0979 v0.7.0 records the opposite, and the correction is measured rather than argued:** no non-test code in the tree publishes a verification method at all, so a retired epoch has nowhere to be retained, and RFC-0979's R3 is stated as not satisfiable today. The dispatcher's `check_key_binding` does refuse a revoked method, and that half of A2.42 stands; what does not stand is the claim that the tree has a rotation mechanism whose retired epochs are retained. **D8's exposure is therefore worse than A2.42 described it**: the revoker's key travels in the record and is never rotated out, and the retention that would have recorded a retirement has no carrier. The structural reason revocation cannot use RFC-0979's operational keys is unchanged and still holds. **This amendment does not resolve it** — a publication path, an allocated revocation purpose and a key-history source are RFC-0979's Q5, Q6 and Q10 and this document's own open items, and no code is to be written against the second option until an RFC decides.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A2.42   | 2026-12-06 | **D8 is scoped against the tree, and the finding is that the rotation mechanism exists and revocation cannot reach it.** RFC-0979's operational keys rotate per `(epoch, purpose)` without moving the DID, R3's retired epochs are retained in the identity's DID document as verification methods carrying a `revoked_at`, and the dispatcher's `check_key_binding` already refuses a revoked method — so a retired key ceasing to be honoured is not a mechanism this tree lacks. Revocation cannot use it, and the reason is structural: `RevocationRecord::check` requires the record's DID to be the one its own key derives, so the revoker is the root key, which RFC-0979 keeps cold and which cannot rotate without moving the DID; no operational purpose for revocation is allocated, and an operational key derives its own DID, so even an allocated purpose would not satisfy the check. A gate proves both halves by execution. **The two options are stated rather than left open.** The attribution path either stays a pure function of the row — class A untouched, a stolen key's revocations permanently valid and permanently attributed, recovery only through a new identity that forfeits the reputation anchored to the old DID — or consults the identity's key history, which reclassifies it out of class A. The second needs no new mechanism: a revocation whose signing key is a retired method becomes `Unattributed` with a reason naming the retirement, so the revocation stands, no revoker is named, and R19's report fires. It would still need an allocated purpose, a change to the record's binding rule, a key-history source and an amendment to RFC-0977's determinism table, so no code is to be written against it until an RFC decides                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A2.41   | 2026-12-06 | **D6's record-size half is met, and the rest of D6 is decided rather than omitted.** Every field a revocation row carries is fixed-size by the Rust types that write it, and the one field that could vary is pinned by `RevocationRecord::check`. A canonical DID is ten characters of prefix and at most 44 of base58; the measured range over 20 000 derived keys is 53..54 characters, and `v002` now declares `CHECK (length(revoked_by_did) <= 54)`, so the bound is enforced by the substrate on every row rather than only on the writer's own. **The BLOB columns are deliberately not constrained, and the reason was measured:** `length()` on a 32-byte BLOB returns 41 and `octet_length()` does not exist, so a `CHECK` there would refuse every legitimate row. `ALTER TABLE ... ADD CONSTRAINT` does not parse in the pinned fork in either the named or the unnamed form, so the constraint had to be declared in `v002`'s `CREATE TABLE`; the tree is pre-production and no database has ever been created from that migration, so this is a clean break, and the two fixtures that copy the DDL verbatim moved with it. **The per-peer rate is an RFC-level change**, because a rate is a quantity per unit of time and RFC-0977 classifies the apply path as determinism class A, with no clock. **An admission cap on distinct capabilities is rejected**, because `APPEND ONLY` plus terminality means a reached cap stays reached, and an attacker who can get revocations written would convert an unbounded-storage problem into a permanent denial-of-revocation. **AC13 stays unchecked**: the criterion asks for a stated bound on growth across capabilities, and a decision not to have one is not a bound. Two gates landed, the refusal gate mutation-checked                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A2.40   | 2026-12-06 | **The mid-process residual is closed; AC11 stays unchecked for cost.** The composition root registers an applied-rows observer on the session, so a row that arrives while a node is running is classified as soon as the apply that carried it returns. The seam is `octo_sync::observer::AppliedRowsObserver` — a generic Layer B trait that knows nothing about revocations, because `octo-sync` must not depend on the Layer C crate that owns the obligation; the composition root, the one place that holds both, supplies the implementation. An observer that fails makes the apply call fail and the rows stay applied, because a node that cannot discharge an obligation about what it holds must not look as though it did. Every path a composed node comes to hold a row by now notifies: the `revoke()` hook, the sweep at open in both constructors, and the session's observer. **AC11 remains unchecked**, and the reason has changed from coverage to cost: the sweep is `O(rows)` per apply, so a peer sending many small chunks makes a node re-classify its whole table each time, and nothing bounds rows while D6 is open. The session deliberately does not parse an entry's bytes, so it cannot say which rows an entry carried, and a verdict cache would have to be unbounded to help. Five further gates landed, each mutation-checked                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.39   | 2026-12-06 | **R19's report has a destination, a trigger and a bound, and AC11 stays unchecked for a narrower reason.** The destination is `tracing` under the fixed target `octo_ident_storage::unattributed_revocation` — already declared by `octo-ident-storage` and used nowhere, so this is a decision to use an edge rather than a new edge. The trigger is once per row at first sight per process, from `revoke()` and from the composition root's sweep at open in both constructors; the sweep exists because rows that arrive over the row channel are applied by the substrate and never pass through `revoke()`. The bound is **by aggregation, not by refusal** — 64 distinct capabilities reported individually, the rest counted, one event announcing the full channel — so it denies evidence and never a revocation, and it does not wait on AC13's admission bound. **The sink is deliberately not a table in the registry's file**: that file is the one the row channel replicates, and a sink that replicates is not a sink. `LookupAnswer` now carries `revoked`, so a revocation is no longer the same shape as an absence, at no signature-verification cost. **AC11 remains unchecked** because a row arriving mid-process is not swept until the next open or an explicit call: the substrate applies it, `octo_sync`'s session exposes no post-apply hook, and no non-test caller of `apply_wal_tail` exists. Eight gates landed, each mutation-checked and observed to fail                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A2.38   | 2026-12-06 | **The composition root exists, and it exposed a defect that would have made revocation delivery impossible.** `octo-network`'s `sync::composition` is the one root both missions name: it opens the registry's file **with** the sync, builds the session over the adapter that open hands back, and attaches `octo_sync::freshness::for_session`, so a caller cannot compose a replicating registry and forget the source. **The data directory is decided there too** — the advertisement record lives at `<octo_home>/network/sync-advertisement-record.bin`, the convention `mon::local_gateway_identity` already uses, and a caller that names its own record is refused, because two locations for a node's memory is two roots. **The fail-open rule is now code**: `open_unsynced_registry` builds a registry that answers `Unknown` and never yields an authoritative record, so R16 is enforceable rather than merely unmet. **The defect**: `SyncSessionManager::apply_wal_tail` treated a permanently inapplicable entry as a batch-stopping failure, so the writer's node-local tracker rows — which R30 requires the reader to consume — blocked every entry behind them, and no revocation could reach a peer through a composed node at all. The session now consumes such an entry and continues. **AC7 is checked**, with the scope stated: the wallet node's injected registry still bypasses the root and answers `Authoritative`. **AC1 stays unchecked for its measurement half alone** — two composed nodes in one process deliver inside the thirty-second window, and that is a mechanism latency, not a configured peer set; an unmeasured metric is `null` and never `0`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.37   | 2026-12-06 | **The snapshot route's missing requirement is now written, and the Status had drifted from the history without the lint being able to see it.** RFC-0978 gains **R31**: a snapshot set arriving from a peer MUST be bound to that peer and authenticated before any row is installed, the trait MUST carry a peer-bound install whose default refuses, the check MUST be keyed rather than a checksum, and a set naming an epoch the reader has not established for that peer MUST be refused. `install_snapshot_from(peer, set)` is on the trait with a refusing default, and **TV-0978-32** executes the refusal against the pinned adapter while the same set installs through the peer-less form — mutation-checked, so a default that delegated to the peer-less form fails it. **AC10 stays unchecked, and its reason is now one sentence**: the pinned adapter does not implement the bound form, so a set from a peer is still installable and the apply-time checks a WAL row passes are still skipped on this route. The ordering rule — catch-up must not be wired to the peer-less form before an adapter implements the bound one — is stated in the requirement itself, because the catch-up work will read that document and not this one. **Three counts elsewhere were stale and are corrected with it**: RFC-0978's §Test Vectors said "all twenty-seven are executed" where the table has held thirty-one rows since v1.1.1; the trait's own doc-comment said twenty methods with six refusals where the trait had twenty-one and seven; and this document's Status still named **A2.35** after the A2.36 row was added. **That last drift is invisible to `lint_status_vh_sync.sh`**, which classifies this file as `NO_STATUS_VERSION` because the version token is prefixed — `A2.35` is not `1.3.0` — so the lint that exists to catch exactly this could not see it. The Status names A2.37                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.36   | 2026-12-06 | **F2.1's reuse is implemented, and the per-capability bound is writer-side only.** `revoke()` now reads the row a capability already has and writes that row's bytes — the first revocation's timestamp, signature and content address — so a second revoke of the same capability is byte-identical and the duplicate insert is a no-op; the gate asserts on the **stored** row and is mutation-checked with the reuse removed. **Implementing it exposed a bound this amendment believed was substrate-enforced everywhere**: the replicated apply enforces a primary-key conflict and not a unique-index one, so a peer installs a second revocation row for a capability it already holds, with no cause reported. No capability is revived — the read predicate is presence-only — but the bound, the attribution read and R11a's peer-side key conflict are all unmet, and the mission `a-peer-can-hold-two-revocation-rows-for-one-capability` owns it. **The assumption block, AC8 and the D-rows are scoped to the writer**, and the two holder insert paths no longer recognise a duplicate by scanning the error's text. AC8 stays unchecked for the insert form and the peer-side cause                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.35   | 2026-12-06 | **§3's wiring paragraph described this tree as deployed, and the Status named a version fourteen rows behind the history.** The paragraph said the staleness gate's wiring function "has no caller in production" and that a revocation reaches a peer "in no deployed path" — both are claims about a fleet, and this tree has none. The claim itself is unchanged and now names the function: `freshness::for_session` has no caller outside tests, so the phrase is "in no non-test path". **The Status line still said A2.14** while the version history reached A2.34; it now says A2.35, and the drift is recorded here rather than papered over                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A2.34   | 2026-12-06 | **R10 quoted a code comment that is no longer in the tree.** The rule's block quoted "RFC-0965 does not mention revocation at all — zero occurrences — and discriminator `0x1A` is in its _reserved_ range, not allocated" and attributed it to `crates/octo-capability-issuer-node/src/handlers/revoke.rs`. **That sentence is in no `.rs` file in the tree**: the issuer node's handler was rewritten when the authority check landed, which §1 already records. The quotation is now marked as withdrawn rather than presented as current, and the point it carried — that `0x1A` was reserved and this amendment allocates it — is stated on its own, with RFC-0965's table recording it and the `payment.rs` comments corrected.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2.33   | 2026-12-06 | **The Status still listed the delegate caveat as owed.** It said this amendment owes "the caveat a delegate needs", which AC12 discharged: the `RevocationAuthority` variant exists with its `hex_id_32` serde form, its `canonical_ser` arm, its `CaveatName` mirror and its narrowing rule, and `0x1A` is recorded in RFC-0965's table. Only its **evaluation** is left, and R4a makes deferring that safe — no evaluator is registered, so `CaveatRefusal::EvaluatorNotFound` refuses the caveat fail-closed. **The same sentence listed "the attribution a peer may withhold" as owed, and that is half wrong**: the withholding is implemented and pinned by `tv_0977_5`; what is owed is the **report** that must follow it, which is AC11's trigger and destination. The Status now says both.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2.32   | 2026-12-06 | **§10's mission table was missing a mission, and its summary of which criteria are met was three criteria out of date.** The table listed the eight missions Conditions 2 and 2a created and said so in prose, but **`the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend` appears nowhere in this RFC** — it was created from AC10's scoping and owns the snapshot mission's items 4 and 5, so a reader of §10 would not find the owner of the live finding. It has a row now, marked as not a Condition item. **The sentence under the table said "every acceptance criterion except AC3, AC6 and AC12 remains unchecked"**, which was true before this round and is now false: AC2, AC4 and AC5 are checked too. It now names the six checked and the seven unchecked, and records that the three that moved were moved by evidence — each has a test carrying every half its criterion names, and two of those tests were written and mutation-checked today.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.31   | 2026-12-06 | **The delegate-caveat mission said it was closed and open in the same breath, and it has been made coherent and archived.** Its Status opened "**Closed (2026-12-06)** — both halves landed and AC12 is checked" and then continued "Open. Created by RFC-0957-A2's Condition 2", with a gap section still saying "the variant does not exist" and "the table does not record it", a "what this mission must do" list with nothing marked done, and a paragraph saying the discriminator half "is blocked" three paragraphs after the RESOLVED paragraph that unblocked it. **All of it is reconciled**, and the mission moves to `missions/archived/completed/` per BLUEPRINT's lifecycle — a completed mission left in `missions/open/` invites an agent to claim finished work. **It is also renamed** from `the-delegate-caveat-and-its-discriminator-are-not-written` to `the-delegate-caveat-and-its-discriminator`, because the old slug asserts the opposite of what is true. **Both renames are recorded in `missions/slug-redirects.md`**, which is the mechanism this tree has for a legacy slug, and §10's mission table carries the new name and the archive location.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.30   | 2026-12-06 | **§10's R11a row still described a closed defect, §10's D1 row still said "under relay", and the F2.1 mission still asserted a settled doubt in its own name.** **§10's R11a row** said the mission must fix that `revoke()` "matches error text where the substrate offers a variant" — closed since A2.19; it now says so and names the reuse as what remains. **§10's D1 row** said the establishing peer is not the writer "under relay", which is imprecise now that R24's binding is executed: the peer that first delivers a writer's entries is the one that establishes the epoch, and a relay is bounded to content the reader already applied. **The mission is renamed** from `revoke-does-not-follow-f2-1-and-the-substrate-may-not-enforce-uniqueness` to `revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse`, because the old slug's second clause is false of the tree; its frontmatter description, its superseded "which comes first" section, its moot item 2 and two of its acceptance bullets are corrected with it, and §10's mission table carries the new name. **§1's citation of the trait's module documentation was off by one** (`:28-33` for bullets that run `:29-34`), and now names the two bullets instead of a range that drifts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A2.29   | 2026-12-06 | **D1 and §13 overstated the relay exposure, and the AC9 mission's supporting quote was misattributed.** Both said a peer able to **relay** for a writer may install a row as that writer's fact. **R24's binding is implemented and executed**, not merely required: `tv_0978_30_an_entry_from_another_peer_is_refused` refuses an entry from a peer that did not establish the writer, and `tv_0978_31_a_relay_of_the_same_entry_is_allowed` shows a relay of the same content is not a forgery. **So a relay can only re-send what the reader already applied, and the exposure is the other half**: the peer that first delivers a writer's entries establishes that epoch, and nothing reserves that to the writer, so a mission member that **reaches the reader first** may forge a revocation. D1's mechanism cell, D1's consequence cell and §13's row are sharpened to that. **The mission's finding was right in substance and wrong in its citation**: it attributed "the peer that first delivers a writer's entries is the one that establishes it" to RFC-0978's closure note at `:2318`, and that line holds no such sentence — it is inside the R6 row of the landed-requirements table. The sentence is `octo-sync/src/session.rs`'s, and the claim now stands on it and on the two executed vectors.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A2.28   | 2026-12-06 | **Three stale code citations are corrected, and §13's row still described a defect that is closed.** **§1** cited `check_authority` at `holder_registry.rs:257` with its three refusal branches at `:258`, `:272` and `:278`; the function is at `:266` and the branches are at `:268`, `:281` and `:287`. It also cited `holder_registry.rs:733` and `revocation_proofs.rs:961` as the tests that refuse a stranger's revoke — **`:733` is inside an unrelated unit test**, the same one A2.23 identified in §15, and TV-0977-6 has since moved. **AC3** carried the same three wrong citations. **§13's row** said the writer "scans a string instead" of matching the variant, citing `holder_registry.rs:490-506` — both halves are false since `revoke()` matches `Error::UniqueConstraint` by variant and by index name, which A2.23 already recorded for §15. **The citations now name symbols rather than lines**, because a line number in a file that changes is a claim that silently rots: the three sites had all drifted, and one named a test that has nothing to do with the claim.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.27   | 2026-12-06 | **AC11's stated cost is withdrawn, and the reason it is unmet is sharper than a missing sink.** AC11 said the discarded attribution is paid on the serve path — that `lookup_active` answers revocation through `is_revoked`, which calls `revocation_event`, so every lookup of a revoked capability rebuilds the record, verifies the signature and drops the result. **That is false of the tree**: `is_revoked` answers from presence alone, which is what RFC-0977's Rule F6 requires, and `lookup_active` never calls `revocation_event`. **What replaces it is sharper**: every call site of `revocation_event` in the tree is a test, so the attribution is never computed outside one, and R19's report has **no possible trigger today, not merely no destination**. A sink alone would not discharge AC11 — something must call `revocation_event` and act on an `Unattributed` answer, and because the read predicate and the attribution path are deliberately separate, that is a new call site chosen for the purpose rather than a value recovered from the serve path. **The rest of AC11 stands**: `LookupAnswer` carries only `record` and `staleness`, so a revoked capability and a non-existent one answer the same shape; `octo-ident-storage` has no sink of any kind; and the report bound is not independent of AC13's row bound.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| A2.26   | 2026-12-06 | **AC2 is met on the apply path, and its scope is stated rather than widened.** `a_peer_attributes_a_revocation_it_received_and_can_check_the_claim` writes a genuine revocation at the writer, applies the writer's log at a peer on its own file, and reads it back: the peer answers `Attributed`, names the revoker the writer named, holds the key the claim is made under, holds an `event_id` that **is** the record's content address, and `record.check()` verifies. **The gate is mutation-checked** — with the attribution forced to `Unattributed`, it fails. **What it does not widen**: the demonstration drives the row channel from the test, because no composition root exists, so AC1 stays unchecked; and the criterion's own limits stand — getting a row accepted is D1's open bound, and a verifying signature says the row's writer signed it, not that the named DID acted (R20). **No test in the tree had attributed a row that travelled**: `a_genuine_row_is_attributed` attributes a row the same registry wrote, so the apply path's attribution was asserted nowhere. `octo-ident-storage` now runs 89 tests, 25 of them in `revocation_proofs`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A2.25   | 2026-12-06 | **AC5 is met, and its first half needed a gate that did not exist.** The criterion was unchecked and gave no reason. **A plain holder record from a peer is now pinned as never being applied as a revocation**, by `a_plain_holder_record_from_a_peer_is_never_applied_as_a_revocation` in `crates/octo-ident-storage/tests/revocation_proofs.rs`: a writer's log carrying a holder row and no revocation is applied at a peer, which then holds the holder row, holds no revocation row, and answers the capability active. **The gate is mutation-checked** — with `is_revoked` altered to treat a holder record as a revocation, it fails. The second half was already carried by `tv_0977_5`, which replicates a forged event row and shows the revocation standing with the attribution withheld, and by the pair in `read_predicate_and_attribution_are_separate.rs`, whose second test is what proves the attribution path verifies rather than asserting that it does. **The property was true before the test was written**, because a `HolderRecord` carries no revocation state — which is the reason to pin it: a structural property nobody asserts is a property a later change can break silently. `octo-ident-storage` now runs 88 tests, 24 of them in `revocation_proofs`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A2.24   | 2026-12-06 | **The withdrawn substrate doubt is removed from the seven places that still carried it, and AC4 is met.** A2.20 restated R11 and R11a and corrected D4 and D5, but the same doubt survived in the **Status** line, **§1**, **Design Goals' G5 metric and its note**, **AC4**, **AC13**, **D6's decision row**, and **§14's replay and denial-of-service bullets** — each still saying that the substrate's `execute` may never return `Err` on a collision, that the per-capability bound was a requirement rather than a fact, or that the idempotence no-op was unverified at runtime. All are corrected against what `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs` establishes on the pinned engine. **AC4 is now checked**, each half carried by a named test over real files: `tv_0977_2` and `tv_0977_7` for idempotence (one row, unchanged state and watermark, no error), `tv_0977_3` for terminality (the **older** holder row applied second does not clear the revocation), and `tv_0977_12` for R13a's refusal of a replicated delete. **The criterion is read no wider than it is**: idempotence is a property of the **same** event — a different second revocation of the same capability is R11a's key conflict, which the writer now reports as `RegistryError::RevocationKeyConflict` (R9). **AC13 stays unchecked, for a reason that has changed**: D6's per-capability half is settled, and what remains is growth **across** capabilities, the per-peer rate and the record size, with D8 untouched.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A2.23   | 2026-12-06 | **§15's test vectors are corrected against what the tests actually demonstrate, and three of its statements were false of the tree.** **TV-0957-A2-2** cited `holder_registry.rs:733`, which is inside an unrelated unit test (`"TV1: Lookup Hit must return inserted record"`); the authority check is `check_authority` and the refusal is `AuthorityNotEstablished`, carried by `tv_0977_6_an_unauthorized_revoke_writes_no_row`. **TV-0957-A2-3** said it was unverified and that the code recognised a duplicate "by matching the error text" at `holder_registry.rs:490-506` — both halves are now false. The vector is executed, by `tv_0977_7` at the writer and `tv_0977_2` on the apply path: one row, state unchanged, no error. **Its mechanism is `UNIQUE(cap_root_hash)` plus the writer's read-back, not the primary key** — the PK is not enforced, and the outcome holds because the content address covers `cap_root_hash`. **The two vectors listed as "not yet written" are written**, under RFC-0977's numbering: `tv_0977_12` carries the append-only refusal of a replicated delete (R13a) and `tv_0977_5` carries attribution withheld on a non-verifying signature (R7). They are not renumbered, because they are RFC-0977's vectors; the correction is that "not yet written" was false.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A2.22   | 2026-12-06 | **D12's exposure is DEMONSTRATED, and it is worse than "not covered by R13a": the snapshot install path has no origin authentication at all.** Established by executing against the pinned engine on the real `revocation_events` DDL, in `crates/octo-storage-core/tests/snapshot_install_has_no_origin_authentication.rs`. **The only integrity check is an unkeyed CRC32** — the refusal for an altered payload names it — which detects corruption and not forgery. **That `set_integrity_key` does not cover the snapshot path is demonstrated, not inferred: a set produced under a different integrity key installs.** **A set naming a `writer_epoch` the reader never established installs**, and **a snapshot produced by a node of an entirely different mission installs and its row is held**. Under R13a a revocation row is never removed and under D8 a revocation cannot be revoked, so such a row is a permanent denial of the capability; under F5 and D2 the victim is not even named as the revoker. **What is NOT demonstrated is a forged segment with a recomputed CRC32**, which needs the fork's segment framing — that difference is the whole of the remaining exposure, and it is stated rather than assumed either way. **The positive half is recorded too**: an altered payload, a truncated payload and an inflated cut are all refused, so the path is unguarded in origin and not unguarded entirely. The WAL path is defended by R15's keyed integrity check and by `apply_wal_entry_from`'s peer binding; the snapshot path has neither, and there is no `install_snapshot_from`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A2.21   | 2026-12-06 | **AC8 and AC10 no longer describe the code or the evidence accurately, and both are corrected.** **AC8** still said `revoke()` pattern-matches the error string and returns `Ok(())` for every collision; both halves are closed, so the criterion now records the two closed halves and states the one reason it stays unchecked — F2.1's reuse. It also said R11's duplicate-`event_id` no-op "is not enforced by anything", which is now sharpened: the **primary key** enforces nothing, but the content address covers `cap_root_hash`, so the unique index is what refuses the duplicate and R11's outcome holds. **AC10** gave a reason for staying unchecked that is now false — "both halves are demonstrated on a plain text-keyed table, not on `revocation_events`" — because `an_older_snapshot_install_does_not_remove_a_revocation_row` demonstrates the shadow half on the real DDL, `APPEND ONLY` and unique index included. **The reason is replaced by a sharper one: the verification half is not met by construction.** "Verification is at read time" is not "exactly the checks a WAL-tail row passes" — a WAL-tail row also passes the **apply-time** checks of R17, R19 and R15, and nothing shows a snapshot install is subject to them. The same test that settles the shadow half shows `APPEND ONLY` does not refuse an install, so the route is open and its rows may skip the apply-time checks. **That is D12's substance: a question about the install path, not about the table.** **And the gap is structural**: the adapter trait has `apply_wal_entry_from(peer, entry)` — whose default refuses with `PeerBindingUnsupported` — and **no snapshot counterpart**, so `install_snapshot(set)` takes no peer and nothing binds a set to the peer that supplied it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2.20   | 2026-12-06 | **R11 and R11a are restated against the settled substrate answer, and five places that still said the question was open no longer do.** The answer was reached by **executing** against the pinned engine, not by reading it: a primary-key collision is **not** reported and writes a second row, a unique-index collision **is** reported as a structured `UniqueConstraint` naming `idx_unique_revocation_cap`, and `ON CONFLICT` does not parse. **R11's stated mechanism is withdrawn and its requirement is not**: R11 was written as though a duplicate `event_id` insert returns a recognisable error, and it does not — but the content address covers `cap_root_hash`, so two rows can share an `event_id` only if they also share a `cap_root_hash`, which the unique index refuses. **R11's outcome therefore holds through a different constraint than R11 names, and is now demonstrated.** **R11a's doubt is withdrawn**: the per-capability bound IS substrate-enforced, so the failure mode the rule feared — a second revoke writing a second row — cannot occur. **AC8 stays unchecked**: the substrate half is settled and two of the writer's three halves are closed, but F2.1's reuse is not implemented and the conflict-tolerant insert it mandates still cannot be written. Corrected in R11's paragraph, R11a's closing paragraph, the `cap_root_hash` field doc, and the D4 and D5 rows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A2.19   | 2026-12-06 | **R11a's reporting half is now implemented at the writer, and R11a's paragraph no longer describes the code it used to.** The writer's `revoke()` read the existing row's `event_id` back on a unique-index collision and told the two collisions apart: **equal** is the byte-identical replay F2.1's reuse produces and is a no-op with no error (R11), **different** is a second revocation with a different content address and is returned as the new `RegistryError::RevocationKeyConflict` rather than reported as a success. **This is what R11a already required** — "R11a's no-op applies to the byte-identical replay that F2.1's reuse produces; it does not license silence about a conflicting row" — so the change implements the Accepted text rather than amending it. **The stale claim is corrected**: R11a's paragraph said the code pattern-matched the error text and returned `Ok(())`, which the earlier variant-match fix had already made false; it now records both closed halves and the one still open. **The reuse half remains open**, and the conflict-tolerant insert F2.1 mandates still cannot be written because `ON CONFLICT` does not parse on the pinned engine. **A forward-looking consequence is recorded**: if the reuse is implemented, a second revoke becomes byte-identical and reaches the no-op arm, so the conflict cause must then be carried by the **peer apply path**, which is where R11a locates it — otherwise the writer's conflict arm becomes a gate that cannot fail.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| A2.18   | 2026-12-06 | **AC11's gap is larger than a missing sink, and one part of it is a Layer B type change.** **The discarded attribution is paid on the serve path, not only on a check.** `lookup_active` answers revocation by calling `is_revoked`, which calls `revocation_event` — so every capability lookup that hits a revoked capability rebuilds the record, checks the row's key against its content address and verifies the Ed25519 signature, then discards all of it. The cost sits on the path that decides whether a capability is live. **`LookupAnswer` cannot express R19's serve obligation.** It carries exactly `record` and `staleness`, so a revoked capability answers the same shape as a non-existent one, and a caller cannot tell "revoked and attributable" from "revoked and not" from "no such capability". Meeting R19's "MUST NOT serve the capability as though the revocation were ordinary" therefore requires changing a Layer B type, not tweaking a serve path. **No sink exists to name.** `octo-ident-storage` has no operator channel, no event log and no audit trail, so R19's destination must be built and which crate owns it is an architecture decision. **The bound is not independent of AC13.** With rows unbounded, a per-row report fires without limit and a total bound means dropping reports, so AC11's report bound and AC13's admission bound are one decision with two consumers. **The cost finding points at the cheapest correct shape**: if the report fires once per row rather than per read, the attribution is computed once when the row is first seen and the per-read path reads a stored verdict — which removes the signature verification from the hot path and makes the trigger self-enforcing, at the price of a cached verdict that needs an invalidation rule.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A2.17   | 2026-12-06 | **D12's snapshot route is not blocked, and R18 may not need implementing.** The blocked reason carried under `TODO(mission 0977b)` says the reader has no public path that installs a snapshot segment into a live reader and advances its watermark to the snapshot's cut. **That is false of the tree as it stands**: `octo_sync::adapter::DatabaseSyncAdapter` exposes `regenerate_snapshot`, `read_snapshot_segment` and `install_snapshot`, and `replicated_apply_compliance.rs`'s TV-0978-12 installs a snapshot into a live reader and asserts the watermark becomes the snapshot's cut — and passes. **Three facts follow, each pinned by a test.** (1) **A snapshot set shares one cut**: segments generated at different cuts are refused with `SchemaDrift`, so a partial or stitched set cannot assemble a state the writer never published. (2) **An older snapshot install does not remove a row the reader already holds** — the install is a **merge, not a replace**, so R18's shadow half is already satisfied by the substrate and a revocation row a snapshot could remove is not reachable by this route. (3) **R18's verification half adds nothing**, because verification is at read time (R7, R8) and does not know how a row arrived. **So R18 may need restating rather than implementing**, which is what this amendment's own note on R18's two halves anticipated. **A separate anomaly surfaced and is pinned rather than passed over**: after an older install the reader holds a row from a later cut while advertising the earlier one. No row is lost, but the reader under-reports its own position. **AC10 stays unchecked**, because both halves are demonstrated on a plain text-keyed table and not on `revocation_events`, which is `APPEND ONLY` — a property that should only make the shadow half safer, but "should" is not a proof.                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A2.16   | 2026-12-06 | **The substrate question D6, R11a, AC8 and R11 all rested on is settled, and the two halves came out differently.** `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs` runs against the real `revocation_events` DDL on the pinned engine (`stoolap v0.3.2`, `CipherOcto/stoolap@feat/blockchain-sql#a8f1fd74`) and pins three facts. **A PRIMARY KEY collision is not reported**: `execute` returns `Ok(1)` and a second row carrying the same `event_id` is written. **So R11's duplicate-`event_id` no-op is not what the code does**, and neither is AC4's idempotence half nor TV-0957-A2-3. **A UNIQUE INDEX collision IS reported**, as a structured `UniqueConstraint` naming `idx_unique_revocation_cap` and the `cap_root_hash` column. **So R11a's one-row-per-capability bound is substrate-enforced**, and the doubt D6, R11a and AC8 recorded is withdrawn. **`ON CONFLICT` does not parse** (`expected DUPLICATE after ON, got 'CONFLICT'`), so the conflict-tolerant form RFC-0977's F2.1 mandates cannot be written at all; MySQL's `ON DUPLICATE KEY UPDATE` does parse. **The mission that carried this question recorded it as unanswerable in this tree, and that was wrong**: the fork's source is absent but the engine is a pinned dependency, so it is compiled and run here and the answer comes from executing rather than reading. **The guarantee holds through a different constraint than R11 names.** A genuine duplicate revocation — same record, so same `event_id` AND same `cap_root_hash` — is refused by the unique index, so the outcome R11a wants holds; but a row whose `event_id` is not its record's content address is _unattributed_ by `attribution()`'s `address_matches()` check, and such rows are deduplicated by neither constraint. AC8 stays unchecked for the writer's reasons: `revoke()` still reuses nothing and still matches error text where the substrate offers a variant.                                                                                                                                                                                                                                                                                                                                                                                            |
| A2.15   | 2026-12-06 | **AC12 is met: the `RevocationAuthority` caveat exists and `0x1A` is allocated to it.** The variant half landed in `crates/octo-cap-macaroon/src/caveat/mod.rs` with its `hex_id_32` serde form, its `canonical_ser` arm, its `CaveatName` mirror, its `time_bounds` classification and its `parent_caveat_implies` narrowing rule, and RFC-0965's table records the byte. **No evaluator is registered, so `CaveatRefusal::EvaluatorNotFound` refuses the caveat fail-closed** — which is what makes it safe to land the variant without R3's evaluation. **The discriminator was contested, and resolving it corrected a claim that had no basis.** `payment.rs` asserted that `PaymentCaveat` held "the first slot in the `0x1A`-`0xCF` reserved range per RFC-0871 §Implementation Phases Phase 5". RFC-0871 Phase 5 places `PaymentCaveat` in that **range** and names no byte, so the byte was the comment's inference rather than an allocation. This amendment's R10 is the normative allocation and it stands; the comment is corrected in the same change, and RFC-0965 records the reasoning in its v2.1-Discriminator row. **Two live variants remain without an allocated byte** — `Payment` and `AssetBinding` — and RFC-0965 records that as a gap rather than closing it, because allocating them is a decision that document does not make. Nothing depends on it today: `canonical_ser` emits string type tags and RFC-0965's caveat envelope has no implementation in the tree.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| A2.14   | 2026-12-06 | **A post-acceptance review of the promotion commit found two sentences that were not true of this document, and both are corrected here.** (1) The Status said every open gap "is named in §10's Conditions 2 and 2a, and each has an acceptance criterion that is **unchecked**". **D6 and D8 had no acceptance criterion** — the mission table recorded an em dash for their row, and D8 appeared only as context inside AC11. The claim was false of an Accepted document. **AC13 is added** to cover both, on the standard rounds 3 and 4 already applied to R11a, R17, R18, R19, R9 and R10: a gap no criterion covers is a gap nothing checks. (2) The Status said the propagation model is "proven in its missions". No propagation is claimed (AC6), AC1 is unchecked, and no composition root wires the row channel, so the missions **own** that work rather than evidence it. **This is a correction of the record, not a change of design.** No rule changes: AC13 states as a criterion what D6, D8 and their mission already stated as open gaps, and the second fix withdraws a claim rather than asserting around it. The A2.13 row's phrase "Every open gap keeps an unchecked acceptance criterion" is superseded by this row.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A2.13   | 2026-12-06 | **Promoted to Accepted, and the file moved to `rfcs/accepted/economics/`.** Condition 1 is met: round 8 of the adversarial review returned zero CRITICAL and zero HIGH with no edits, so the loop closed on the terms §10 sets. **The review loop did not accept this document and could not** — it establishes only that the amendment no longer claims a bound the substrate may not provide, and that its open gaps are recorded rather than argued away. Acceptance is a separate maintainer decision, and §Status states plainly what it does and does not mean: the rules are settled enough to build against, **not** that the gaps are closed. Every open gap keeps an **unchecked** acceptance criterion — D1 with D10 and R17 (AC9), D6 (AC8's prerequisite), D8, D12 (AC10), R19's missing sink (AC11), and R9 and R10 (AC12) — and each is owned by a mission in Conditions 2 and 2a. **Promoting A2 made RFC-0977's Amendment 2 live**, because that RFC declared the whole amendment void unless A2 reached Accepted; RFC-0977's v0.15 re-cuts three of its rows, one of which mandated verification over the canonical bytes and would have rejected every genuine revocation.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A2.12   | 2026-12-05 | **Round 8 of the adversarial review returned PASS — zero CRITICAL, zero HIGH, no edits — and the loop closes.** One exhaustive lens asked a third time whether any sentence still asserts, implies, or depends on a withdrawn claim, and audited every section by **mood** rather than by keyword. Round 7's full sweep held at every named location, and no surviving sentence was found. The lens also checked the one schema claim against the migration — `CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash)` — so "the schema declares" is a true statement about the DDL and not a false one about enforcement. Six borderline sentences were read and adjudicated as **not** findings, each because requirement framing sits within its own paragraph or row: R11's title defined by the MUST in its body, AC4's title, D5's decision cell whose own defence column says the bound is stated and not enforced, §3.2's field comment conditioned two lines later, R11's necessary-condition statement, and §9's prose describing the amendment's specified apply path rather than substrate behaviour. **The only text added after round 8 is the round-8 record, this row, and the review-state sentences in the Status header and Condition 1 — none of which asserts, implies, or depends on any claim round 8 audited.** A round that verifies a document, and the record of that verification, are different things; the loop closes on the former. **Acceptance remains a maintainer decision and nothing in this loop performs it.** What the loop establishes is narrower: the amendment no longer claims a bound the substrate may not provide, and its open gaps — D1 with D10 and R17, D6, D8, D12, and the R11 and R11a enforcement question — are recorded as open rather than argued away.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A2.11   | 2026-12-05 | **Round 7 of the adversarial review is complete and its findings are applied.** One exhaustive lens asked the same question round 6 asked, after round 6's fixes, and audited every section by **mood** rather than by keyword — an indicative assertion and a requirement can share every word. It returned **FAIL** on one HIGH: **AC8 still asserted the withdrawn claim**, "so it swallows a violation of any uniqueness constraint the same way" — the identical wording and mood round 6 graded HIGH as F-R6-1, two sections away from R11a, which now says the opposite. AC8 says the code is **written to** swallow, and that whether the branch ever runs is R11a's open question. Two MEDIUM fixes: §9's answer table says the apply is **required** to be idempotent, and §14's replay bullet says both no-ops are **required to be**, closing by saying whether either holds at runtime is unverified. **The pattern is now the finding:** rounds 4 to 7 each found a surviving instance, and each round's fix reached the places the previous round had named and missed one more. Fixing instances is the wrong method for a defect that is a property of the document's mood, so round 7's fixes were applied as a **full sweep** of every carrier phrase rather than as a response to the reported line — including two the lens did not report: G5's metric cell now reads **must be** a no-op and **required, not demonstrated**, and TV-0957-A2-3's title no longer asserts the no-op it exists to test. Every remaining occurrence was read and adjudicated: R11's rule body is a MUST and stands, D5, D6, §13's row, AC4 and §3.2's field comment carry the conditional, and §8 and §11 quote the old wording as history. **Round 8 must return no CRITICAL or HIGH, and must make no edits, before the loop closes.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| A2.10   | 2026-12-05 | **Round 6 of the adversarial review is complete and its findings are applied.** One exhaustive lens asked whether any sentence still asserts, implies, or depends on a claim rounds 4 and 5 withdrew, and answered section by section across the whole document — the first round to state a verdict for **every** section rather than only the ones a fix had touched. The lens returned **FAIL** on one HIGH: **R11a's own body still asserted the withdrawn claim** in the indicative, "That makes a second revoke a silent no-op by swallowing", two paragraphs above the same rule's "the swallow this rule describes never fires, and a second revoke writes a second row". The sentence now says the code is **written to** make a second revoke a silent no-op, and that whether it ever runs is the open question the next paragraph records. Two LOW fixes: §13's row says the no-op **would** hide a violation **if it fires at all**, and Design Goals says the **required** behaviour rather than the observable one. **Two further findings were raised in review rather than by the lens, completing round 5's F-R5-X-1** — that finding named G5, AC4 **and** TV-3, and only R11 and TV-3 were fixed. **G5's metric and AC4 now state that the idempotence half is a requirement and not a demonstrated property**, and that AC4 is unmet for a reason the tree cannot settle; §1 no longer says `revoke` "is idempotent" as a runtime fact but that it is **written to be** idempotent. **Round 7 must return no CRITICAL or HIGH, and must make no edits, before the loop closes.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2.9    | 2026-12-05 | **Round 5 of the adversarial review is complete and its findings are applied.** Both lenses returned **FAIL**, and both independently confirmed that the two in-tree citations round 4 added are **accurate and not overstated**. What did not hold was the withdrawal's **reach**: round 4 withdrew the per-capability bound in D6, R11a and AC8 and left it asserted as fact in three other places — a withdrawal applied to four locations out of seven is not a withdrawal. **Fixed:** §14's "Denial of service" bullet no longer says "at most one row per capability" as present fact and now says unbounded across capabilities **and possibly within one**; §4's **D4** row no longer claims growth is "bounded per capability by R11a", which had put it one row above the D6 that denies it — the same D4/D6 contradiction round 2 raised as F-R2-5; §13's assumptions row now says **neither half is established**. **A fourth HIGH was raised here rather than by either lens:** R11's duplicate-`event_id` no-op rests on the **same** substrate behaviour R11a doubts, and TV-0957-A2-3 asserted it as "Implemented at" — so if `execute` never returns `Err` on a collision, a duplicate `event_id` is written as a second row and G5, AC4 and TV-3 all describe behaviour the code does not have. **R11 now records the shared dependency and states that what is withdrawn is the claim that it is demonstrated, not the requirement; TV-3 no longer claims implementation.** §3.2's R5 field comment says R11a _requires_ one row per capability rather than stating it in the indicative, and D5 and §14's replay bullet say the swallow _would_ hide violations _if it fires at all_. **Round 6 must return no CRITICAL or HIGH, and must make no edits, before the loop closes.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A2.8    | 2026-12-05 | **Round 4 of the adversarial review is complete and its findings are applied.** Two lenses verified the round-3 fixes and attacked the material round 3 changed, and **both returned PASS — zero CRITICAL and zero HIGH**: R11a no longer contradicts RFC-0977's F2.1, and its peer-side report does not contradict RFC-0978's R4, R5, R6 or R9, because R4's no-op exception is narrow (unless its content is already installed) and a re-dated second revoke has different content, so R4 requires refusal and report. **The round is nevertheless recorded as FAIL, on two findings raised in review of those results.** (1) **R9 and R10 had no acceptance criterion** — round 3 raised exactly that defect to HIGH for R11a, R17, R18 and R19 and left the two oldest rules uncovered by the same standard; **AC12** now covers them and records that it is not blocked by any substrate gap. (2) **The per-capability bound may not be a bound:** in-tree comments record that `execute` returns `Ok(1)` on a successful INSERT and never `Err` even when the PK collides, and that the parser rejects the `ON CONFLICT` form F2.1 mandates — so if the first holds for `revocation_events`, the swallow never fires, a second revoke writes a second row, `UNIQUE(cap_root_hash)` is not enforced through this path, and D6's "one row per capability" is false. **The claim is withdrawn rather than asserted around:** R11a records both facts and withdraws any assertion that the constraint is enforced, D6 states the per-capability half is unconfirmed, AC8 gains the test that must exist first, and the Condition 2a mission must settle the substrate's behaviour before choosing a fix. **Fixes:** the Status header no longer says "Rounds 1 and 2"; RFC-0978's R9 and R19, which round 3 made load-bearing, are named in Dependencies and in the Related RFCs; Condition 2a's D1/R17 mission names **RFC-0862 as well as RFC-0978**, because D1 claims ownership against both and the key-scope ambiguity is RFC-0862's; R11a says the key-conflict cause is named for the surface R9 requires rather than claimed to be RFC-0978's own case. **Round 5 must return no CRITICAL or HIGH, and must make no edits, before the loop closes** — a round that edits cannot also be the round that verifies, and round 3 is the reason. |
| A2.7    | 2026-12-05 | **Round 3 of the adversarial review is complete and its findings are applied.** Two lenses verified the round-2 fixes and attacked the five rules round 2 added; the round returned **FAIL** with two HIGH from the fix-verification lens and three HIGH from the new-issue lens. **The round-2 fix for F-R2-6 was itself wrong:** round 2 closed "the apply swallows any uniqueness violation" by writing R11a, and R11a as written blessed the swallow instead of forbidding it. R11a contradicted RFC-0977's **Rule F2.1**, which requires the second revoke to **reuse** the first row's `revoked_at_millis_unix` and signature so the write is byte-identical, with a conflict-tolerant insert, and which calls a colliding second revoke "a **violation** rather than a no-op"; R11a's blanket "no error" also contradicted RFC-0978's **Rule R9**, which requires **key conflict** among the distinguishable causes the error surface MUST carry. **R11a is restated to F2.1's mechanism**, the writer's divergence from it is recorded as an open gap (AC8), and a conflicting row reaching a peer MUST be reported as a key conflict. **R17 is scoped to what it actually is:** meeting it requires an **amendment to RFC-0978**, because RFC-0978 states that "No new secret material is minted" and its Rule R19 binds an epoch to the **establishing peer**, which under relay is not the writer. **Three gaps claimed mission ownership §10 never granted** — D1/R17, D12 and the R11a divergence — so **Condition 2a** now creates the four missions, including R19's missing sink, trigger and bound. **§3.2 still asserted the bound round 2's CRITICAL withdrew**, and is rewritten to state the partial bound and name the relay exposure. **AC8 (R11a), AC9 (R17), AC10 (R18) and AC11 (R19) are added**, each recording that it is unmet today; previously the four rules had no acceptance criterion at all. §13 gains the four assumptions D2, D3, D5 and D11 rely on, so the A2.6 claim that it audits every decision is now true, and its unbounded-growth row is marked **not** currently guaranteed. §10 records rounds 1–3 complete and all FAIL. **Round 4 must return no CRITICAL or HIGH before the round closes.**                                                                                                      |
| A2.6    | 2026-12-05 | **Round 2 of the adversarial review is complete and its findings are applied.** Two lenses verified the round-1 fixes and attacked the rewrite; the round returned FAIL with one CRITICAL and seven HIGH. **The CRITICAL is a bound this amendment claimed and the substrate does not provide:** RFC-0978's Rule R15 permits an entry integrity check "bound to the peer's session key", chain relay is a supported topology, and RFC-0862 describes the transport key as per-mission in one place and per-peer in another — so D1's claim that only the writer writes rows is partial, and any mission member able to relay may be able to forge a revocation. R17 states the requirement; D1 and D10 record the gap rather than arguing it away. **Corrections carried from round 1 that this row makes explicit:** the record carries **no content address field** — the row's key is the address — and R6 **excludes** the signature rather than zeroing two slots, which is what the A2.1 row describes and what the code does not do. **New rules:** R11a (one revocation per capability), R17 (a row is accepted only from the writer's session), R18 (a snapshot row is verified like a WAL row), R19 (an unattributed revocation is reported), R20 (a verified attribution is not evidence of an act). **Fixes:** R8 verifies at read time and forbids dropping the row; G4's stale "and is refused" is struck; D7 no longer cites an R3 check that R4a means is never evaluated; R16 keeps its MUST and states that every node violates it (D11, AC7); D3 names the party that would benefit from breaking R4a and connects to D8; the diagram shows R2/R3 refused; §12 names the domain separator rather than a kind id that does not exist; §13 audits every decision; §14 no longer overstates replay recognition. **Round 3 must return no CRITICAL or HIGH before the round closes.**                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A2.5    | 2026-12-05 | **Round 1 of the adversarial review is complete and its findings are applied.** Three independent lenses reviewed this amendment against the tree; the round's record is §11. **Two findings withdrew text rather than amending it.** (1) The Motivation quoted a `sync_peers` stub, an `apply_gossip_record` method and four passages from the issuer node's revoke handler; none of that code is in the tree — RFC-0977's Amendment 1 removed the first two and the handler was rewritten when the authority check landed — so §1–§4 were rewritten against the code as it is. (2) The "divergence" with the substrate's gate was withdrawn: RFC-0978 records that its Rule R18 "does not reach" these rows, because they carry no `authority` column, so the path this amendment described as stricter was never reachable. **Fixes:** R2/R3 no longer say MUST accept while being unevaluable — R4a makes an unevaluable branch refuse, and the availability cost is stated; R8 verifies the signature over the **content address**, not the canonical bytes, which is what the shared crate signs; R7 says the check runs when the row is **read**, not at apply; R11's title matches its no-op and G5's metric was restated to match it; R12's self-contradicting parenthetical is replaced; R13a states the append-only requirement; R14/R16 are reworded around the missing composition root; §4 became the five-question decision table BLUEPRINT requires, and its two wrong entries (A1, A7) are gone; §7's heading no longer contradicts its contents; §Dependencies lists the RFCs the body cites, makes RFC-0965 required and amended, and names the data-sync 0862 rather than the writer-election one; §5 separates AC1 from AC6 and records AC3 and AC6 as met; the Status header and this table are brought into line. **Two gaps are recorded as open rather than argued away:** nothing bounds revocation-row growth (D6), and a stolen revoker key revokes forever (D8).                                                                                                                                                                                                                                                                                                                                                          |
| A2.4    | 2026-12-02 | **RFC-0977's Amendment 5 is applied: the divergence is resolved.** Rule R7's two answers — the registry's "apply it unattributed" and the substrate's "refuse the row" — meet at one place. The registry's rows carry the record's **own fields** rather than the substrate's `authority` column, and the registry verifies them **when it reads the row**: the record is rebuilt from the row, the row's key is checked against the record's content address, and the signature and the DID binding are checked. A row that fails the check keeps the capability revoked and is reported as **unattributed** — which is R7. The substrate's gate is unchanged and is still stricter: a row refused there never reaches the registry, so the capability would not be revoked at the peer at all. The trade-off is stated in the amendment rather than hidden: a writer that is not the registry can install a row the peer cannot attribute, and the peer refuses the capability rather than serve it — and the writer is the authority (RFC-0977 Rule F4), so such a writer is outside the model.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| A2.3    | 2026-12-01 | **RFC-0977's Amendment 2 is applied.** The record carries the revoker's **canonical** DID and its **public key** — the signature form of the DID is not stored (RFC-0873 Rule F2) — and its identity is its **content address**: `event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))`. The signature covers the content address, and `record_unsigned` is the record's canonical encoding with the `signature` field **excluded** — not zeroed — so the address is not circular. The canonical encoding is the tree's canonical scheme (RFC-0126 Part 3), and the record no longer derives from borsh. R7 becomes "verify under `revoker_pub`, and an unverifiable record is applied as an **unattributed** revocation; the peer does not re-derive the authority". R8 says the authority check runs **at the writer**, and says why the peer does not re-derive it: a delegation's caveats may live in a row the peer does not hold, and the check would otherwise need a wall clock. R11 makes a duplicate `event_id` a no-op rather than a refusal. R14–R16 name the row channel as the fan-out. **One divergence is recorded**: the substrate's own gate (RFC-0978 Rule R18) refuses a row whose authority does not verify, so through the substrate the unattributed-apply path is unreachable; the substrate is stricter, and the divergence is recorded in `missions/archived/completed/0977a-the-authority.md`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A2.2    | 2026-11-29 | **The bytes are pinned by a fixture both trees check.** One signed revocation record is committed as bytes (`tests/fixtures/revocation_tv_0957a2.hex`), and both sides check it: the tree asserts that these bytes are what a signed record encodes to, and the substrate asserts that its copy of the fixture is the bytes the shared crate publishes, that a row carrying them is accepted, and that a row carrying a tampered copy is refused. A change to the encoding now breaks both trees at once, and the fixture has to be regenerated on both sides deliberately. This is what makes "one home" a checkable claim rather than an assertion: two encodings would make the substrate refuse a genuine revocation, and the refusal would look exactly like a forgery. No design change to the authority rules.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2.1    | 2026-11-29 | **The revocation record's canonical encoding gets one home, and the substrate reaches it.** The record moves from `crates/octo-cap-macaroon/src/revocation.rs` to `crates/octo-protocol/src/revocation.rs`, because the **substrate verifies these bytes**: a peer that computed them differently would compute a different content address for the same revocation and refuse it, and that failure looks exactly like a forgery. The holder registry's crate was not an option (it depends on the storage substrate, so a substrate depending on it would close a cycle), and the capability crate was not an option either (it carries the ZK library, and a database has no business inheriting it to check a signature). The substrate depends on `octo-protocol` by git, the way it depends on everything else the two trees share. The record gains a **content address** field, and Rule R6 now zeroes **two** derived slots — the signature and the address — because a derived value cannot live inside its own preimage. Rule R7 gains the second clause (the carried address must match the derived one) and says why the two clauses are not the same check: the carried address is not covered by the signature, it is covered by being derived from the bytes the signature does cover. No design change to the authority rules.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A2      | 2026-11-27 | Initial draft of this amendment: the authority rules (R1–R4), the revocation record (R5–R8), the delegation caveat (R9–R10), the apply and terminality rules (R11–R13), and the fan-out rules (R14–R16).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

## 9. The ask this answers

The wallet's specification `a-revocation-must-reach-the-peers` (version
3.0, itself corrected by an adversarial review) made three asks and one
warning:

| the wallet's ask                                                                                   | this amendment                                                                                                                                                                                                         |
| -------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| implement the peer sync, or say that it is unowned                                                 | **Rule R14** — the row channel is the route, and no propagation is claimed until a composition root exists                                                                                                             |
| say who may invoke a revoke                                                                        | **Rules R1–R4a** — the holder, the issuer, or a delegate; nobody else, and an unevaluable branch refuses                                                                                                               |
| make a revocation travel as an authenticated fact                                                  | **Rules R5–R8** — a signed `RevocationRecord`, attributable and checkable                                                                                                                                              |
| _warning:_ do not make the apply an unconditional upsert, and do not let a sync clear a revocation | **Rules R11–R13a** — the apply is **required** to be idempotent, terminality holds in both directions, and the table is append-only. R11 records that the idempotence is a requirement and not a demonstrated property |

The wallet's review had found that "gossip must carry an update" would be
an **unauthenticated write**, because a `HolderRecord` carries no
signature. This amendment does not make the apply an update: it adds a
**separate, signed type** for the revocation (Rule R5), and the apply path
accepts that type and refuses everything else (Rule R11).

## 10. Promotion Path

**Condition 1 — the RFC review.** This amendment changes a security
boundary in the direction of _more_ restriction (R4a refuses what would
otherwise be accepted), and it adds a wire type. It needs a multi-round
adversarial review of its own before acceptance.

> **Rounds 1 to 8 are complete** and their findings are applied (§11).
> **Rounds 1 to 7 are recorded as FAIL; round 8 returned PASS — zero CRITICAL,
> zero HIGH, no edits — and the loop closes.** Rounds 1–3 failed on their lenses'
> findings; round 4's two lenses both returned PASS with zero CRITICAL and zero
> HIGH, and the round is recorded as FAIL on two findings raised in review of
> those results. The round is not closed until a round returns no CRITICAL or
> HIGH finding **and makes no edits**, and **round 8 met both** —
> round 3 is the reason, since round 2's fix looked right to round 2.
>
> **Condition 1 is met, and the document is Accepted.** The review loop closed
> without accepting anything: what it establishes is that the amendment no
> longer claims a bound the substrate may not provide, and that its open gaps
> are recorded rather than argued away. Acceptance is a separate decision, made
> by the maintainer, and it means the rules are settled enough to build
> against — **not** that the gaps are closed.

**Condition 2 — the missions.** Acceptance creates missions for: the issuer
column and the delegation-caveat evaluation that R2 and R3 need (D3); the
composition root that AC1 requires; the growth bound and the revoker-key
rotation path that D6 and D8 record as open; and the discriminator
allocation in RFC-0965's table.

**Condition 2a — the missions round 3 found were claimed but never created.**
Three gaps were described elsewhere in this document as "owned by a mission"
that Condition 2 did not name. An unowned gap is the same defect as a bound
nobody has specified, so the claims are now backed by missions here:

| Gap                                                              | The mission it creates                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **D1, D10, R17** — a row is not bound to the writer's session    | **An amendment to RFC-0978 and to RFC-0862.** RFC-0978 must change because meeting R17 needs key material it forbids minting (its no-new-secret-material constraint) and a binding its Rule R19 does not reach (epoch names the _establishing peer_, and the peer that first delivers a writer's entries is the one that establishes it — which need not be the writer; a relay is bounded to content the reader already applied). **RFC-0862 must change too**, because D1 records the transport key's scope as unsettled — `0862-stoolap-data-sync.md:408` derives it "per-peer per-mission" while the roots are per-mission — and a writer-bound check has to say which. **Neither is a change to this amendment**                                                                                              |
| **D12, R18** — the snapshot route to the same row                | A mission to settle what the snapshot route actually does. **The route is NOT missing**: `DatabaseSyncAdapter::install_snapshot` is public and TV-0978-12 proves a snapshot installs into a live reader and sets its watermark to the cut, so the `TODO(mission 0977b)` blocked reason is stale. **Probes establish that an older snapshot install does not remove a row the reader holds** (the install is a merge, not a replace), that a snapshot set shares one cut so a stitched set is refused, and that R18's verification half adds nothing because verification is at read time. **R18 may therefore need restating rather than implementing**                                                                                                                                                            |
| **R11a** — the writer's `revoke()` diverges from RFC-0977's F2.1 | A mission to make the second revoke **reuse** the first row's timestamp and signature, and to insert in a way that cannot produce a second row. **The substrate question is settled (2026-12-06)**: the parser does reject `ON CONFLICT`, and `execute` does NOT report a PK collision — but it DOES report the unique-index collision as a structured `UniqueConstraint`. **So the index IS enforced and a select-then-write is not needed for correctness**, and **the error-text match is closed** — `revoke()` matches the variant and the index name, and reports a conflicting row as `RevocationKeyConflict` instead of swallowing any uniqueness violation. **What the mission must still fix is that `revoke()` reuses nothing**, and the conflict-tolerant insert F2.1 mandates cannot be written at all |
| **R19** — no sink, trigger or bound for the report               | A mission to specify the report's destination, whether it fires per read or once per row, and its bound — AC11 is unmet until all three exist                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **R9, R10** — the delegate's caveat and its discriminator        | A mission to add the `RevocationAuthority` caveat variant and to record `0x1A` in RFC-0965's discriminator table — AC12. **Not blocked by any substrate gap**: unlike AC9–AC11, both halves are implementable now, independently of R3 being unevaluable                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

**Condition 3 — the wallet.** The wallet revokes in the registry and keeps
no list of its own, so nothing changes on the wallet's side. What changes
is that the wallet's revocation becomes a fact the wallet's peers can see.

### The missions Conditions 2 and 2a created

Created on acceptance, 2026-12-06, in `missions/open/`. The nine items the two
conditions name resolve to **eight missions**, because Condition 2's
"discriminator allocation in RFC-0965's table" and Condition 2a's R9/R10 row are
the same work. **A ninth was created later the same day, from AC10's scoping**,
and **one of the eight is now closed and archived** — so the table below lists
nine rows and only seven of them are open.

| Mission                                                                     | Covers                                                                                                | Criterion it unblocks                                                                                                                                                                                                                |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `r2-and-r3-need-an-issuer-column-and-caveat-evaluation`                     | Condition 2 (D3), and D7's clock question                                                             | AC3's issuer and delegate branches                                                                                                                                                                                                   |
| `the-revocation-row-channel-has-no-composition-root`                        | Condition 2 (AC1), and D11                                                                            | AC1, AC7                                                                                                                                                                                                                             |
| `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever` | Condition 2 (D6, D8)                                                                                  | AC13                                                                                                                                                                                                                                 |
| `the-delegate-caveat-and-its-discriminator`                                 | Condition 2's discriminator item **and** Condition 2a's R9/R10 row                                    | AC12 — **closed**, and archived to `missions/archived/completed/`                                                                                                                                                                    |
| `a-revocation-row-is-not-bound-to-the-writers-session`                      | Condition 2a (D1, D10, R17)                                                                           | AC9                                                                                                                                                                                                                                  |
| `the-snapshot-route-to-a-revocation-row-is-uncovered`                       | Condition 2a (D12, R18)                                                                               | AC10                                                                                                                                                                                                                                 |
| `revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse`                | Condition 2a (R11a), and R11's shared dependency                                                      | AC8, TV-0957-A2-3                                                                                                                                                                                                                    |
| `an-unattributed-revocation-has-no-report-sink`                             | Condition 2a (R19)                                                                                    | AC11                                                                                                                                                                                                                                 |
| `the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend`     | **Not a Condition item** — created from AC10's scoping, and owns the snapshot mission's items 4 and 5 | AC10's verification half, with the ordering rule. **Its item 4 is done**: RFC-0978 states R31 and the trait carries the peer-bound install with a refusing default. What remains is the substrate's implementation of the bound form |

**Six criteria are checked — AC2, AC3, AC4, AC5, AC6 and AC12 — and seven remain
unchecked: AC1, AC7, AC8, AC9, AC10, AC11 and AC13. Each unchecked one names
the mission that unblocks it.** That is the state this amendment records: the
rules are settled, the work is not done, and the document says which is which.

**The three that moved this round were moved by evidence, not by argument.**
AC2, AC4 and AC5 each had a test in the tree that carries every half the
criterion names, and AC5's first half and AC2's whole had no test at all until
two were written and mutation-checked. **Nothing about the substrate changed** —
what changed is that the criteria stopped describing a doubt the pinned engine
had already answered.

## 11. Adversarial Review Record

**Round 1 — 2026-12-05 — three independent lenses** against this document
and the tree: internal consistency, code fidelity, and security/authority.
The round's verdict was **FAIL**. Findings and dispositions:

| ID               | Severity | Finding                                                                                               | Disposition                                                                                                                                                 |
| ---------------- | -------- | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R1-code-1      | CRITICAL | The quoted `sync_peers` stub is not in the tree; it survives only in unmerged worktrees               | **Withdrawn.** §1–§4 rewritten against the code as it is                                                                                                    |
| F-R1-code-2      | CRITICAL | The quoted `apply_gossip_record` / `serialize_for_gossip` are gone (RFC-0977's Amendment 1)           | **Withdrawn.** Replaced by the trait's own record of the removal                                                                                            |
| F-R1-code-3      | HIGH     | The four revoke-handler quotations are absent; the handler now says the boundary is closed            | **Withdrawn.** The premise "revocation works, and it is not gated" is no longer true                                                                        |
| F-R1-code-5      | HIGH     | The authority rule **is** written down and implemented — `check_authority`, `AuthorityNotEstablished` | **Fixed.** Status, Summary and §1 corrected                                                                                                                 |
| F-R1-1 / code-8  | CRITICAL | R6 signs the content address; R8 said "over the record's canonical bytes"                             | **Fixed.** R8 and §6 state the signed message; an implementer following the old wording would reject every genuine revocation                               |
| F-R1-2           | CRITICAL | R2/R3 say MUST accept while being unevaluable                                                         | **Fixed.** R4a: an unevaluable branch refuses; the availability cost is D3                                                                                  |
| F-R1-3           | CRITICAL | The A2.1 row describes a carried address field and two zeroed slots the record does not have          | **Recorded.** The record carries no address field; the row's **key** is the address. A2.5 states the correction rather than rewriting the A2.1 row          |
| F-R1-6 / code-6  | HIGH     | The "divergence" with RFC-0978's R18 describes an unreachable path                                    | **Withdrawn.** RFC-0978 records that R18 does not reach these rows                                                                                          |
| F-R1-4 / code-9  | HIGH     | §Dependencies said no discriminator is allocated; R10 allocates `0x1A`                                | **Fixed.** RFC-0965 is required and amended                                                                                                                 |
| F-R1-5           | HIGH     | G5's metric said "refused"; R11 says no-op                                                            | **Fixed.** G5 restated to R11's behaviour                                                                                                                   |
| F-R1-7 / F-R1-8  | HIGH     | Dependencies named the writer-election 0862 and omitted RFCs the body cites                           | **Fixed.** Titles named; RFC-0977, RFC-0978, RFC-0873, RFC-0126 and RFC-0965 listed                                                                         |
| F-R1-9 / sec-7   | HIGH     | §4 was prose, not the five-question decision table; A8 preceded A7                                    | **Fixed.** §4 is a decision table; the list is gone                                                                                                         |
| F-R1-10          | HIGH     | Required sections missing                                                                             | **Fixed** for Compatibility, Implicit Assumptions Audit, Security Considerations, Test Vectors and Related RFCs; the rest are named as not applicable below |
| F-R1-11          | HIGH     | AC1 and AC6 appeared to contradict each other                                                         | **Fixed.** AC6 is the criterion that holds while AC1 is unmet                                                                                               |
| F-R1-12          | MEDIUM   | Version History non-monotonic; Status said A2.3 while A2.4 existed                                    | **Fixed.** Reordered; Status and the table agree at A2.5                                                                                                    |
| F-R1-13          | MEDIUM   | §7's heading contradicted its own contents                                                            | **Fixed.** Retitled, and split into changes and what is left alone                                                                                          |
| F-R1-14 / code-7 | MEDIUM   | R12's parenthetical contradicted itself                                                               | **Fixed.** R12 restated                                                                                                                                     |
| F-R1-15          | MEDIUM   | R11's title promised an exception it never stated                                                     | **Fixed.** Retitled                                                                                                                                         |
| F-R1-16          | MEDIUM   | This document's G4/G5 collide with RFC-0957-A1's G4/G5; G2's metric contradicted R6                   | **Fixed.** A1's goals are always written out; G2's metric names the content address                                                                         |
| F-R1-sec-1       | CRITICAL | A self-signed revocation verifies, so A1's stated mitigation was false                                | **Fixed as a correction, not a defense.** D1 states the real bound — only the writer writes rows — and records the residual risk                            |
| F-R1-sec-2       | HIGH     | The divergence could be a silent-loss switch                                                          | **Withdrawn** with the divergence itself                                                                                                                    |
| F-R1-sec-3       | HIGH     | No adversary entry for the unevaluable-authority writer                                               | **Fixed.** D3                                                                                                                                               |
| F-R1-sec-4       | HIGH     | A replicated delete could resurrect a capability                                                      | **Fixed.** The table is `APPEND ONLY` and R13a states the requirement; the enforcement is the substrate's, not the writer's                                 |
| F-R1-sec-5       | MEDIUM   | Nothing bounds revocation-row growth                                                                  | **Recorded as an open gap.** D6                                                                                                                             |
| F-R1-sec-6       | MEDIUM   | The writer's clock is trusted for delegation expiry, with no skew tolerance                           | **Recorded as an open gap.** D7                                                                                                                             |
| F-R1-sec-8       | LOW      | A stolen revoker key revokes forever                                                                  | **Recorded as an open gap.** D8                                                                                                                             |
| F-R1-sec-9       | LOW      | Holder-row provenance is unconstrained by this amendment                                              | **Recorded.** D9 — it is the writer's authority that carries it                                                                                             |

**Two findings were verified as already defended in code** and were closed by
naming the defense rather than by changing it: a replicated delete against
`revocation_events` is refused because the table is declared `APPEND ONLY`
(`crates/octo-ident-storage/migrations/v002__create_revocation_events.sql`),
and the authority check this amendment specifies is already implemented for
the holder branch.

**Not verified:** the **fork's** own assertions about the fixture and its
behaviour. RFC-0978 itself **is** in this tree — only the Stoolap fork is not,
and an earlier wording of this line said RFC-0978 was absent, which was wrong.

### Round 2 — 2026-12-05 — two lenses

Round 2 verified the round-1 fixes and attacked the rewrite. **Verdict: FAIL** —
one CRITICAL and seven HIGH, all live contradictions in the rewritten text or
in the bound it claimed. Findings and dispositions:

| ID           | Severity | Finding                                                                                                                                                                                                                   | Disposition                                                                                                                                   |
| ------------ | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R2-sec-1   | CRITICAL | D1's sole anti-forgery bound does not hold: RFC-0978's R15 permits a peer-session-keyed integrity check, R24 allows a relay, and RFC-0862 describes the transport key as per-mission in one place and per-peer in another | **Restated, not defended.** D1 now says the bound is partial; R17 states the requirement the substrate does not meet; recorded as an open gap |
| F-R2-sec-2   | HIGH     | Snapshot install is a second route to a revocation row; R13a covered `DELETE`/`TRUNCATE`/`DROP` only                                                                                                                      | **Fixed.** R18                                                                                                                                |
| F-R2-sec-3   | HIGH     | Read-time verification plus an unremovable row makes a detectable forgery permanent                                                                                                                                       | **Fixed.** R19 — an unattributed revocation MUST be reported, and MUST NOT be served as ordinary                                              |
| F-R2-sec-4   | HIGH     | Attribution is forgeable, and the document sold it as a checkable claim                                                                                                                                                   | **Fixed.** R20; G2 and AC2 restated                                                                                                           |
| F-R2-1       | HIGH     | R7 said read-time, R8 said "applies the event", the diagram said "verifies it, applies it"                                                                                                                                | **Fixed.** R8 states the check is at read time and forbids dropping the row; the diagram is redrawn                                           |
| F-R2-2       | HIGH     | G4's metric still said a stale record "is refused" after R12 was corrected                                                                                                                                                | **Fixed.** Struck from G4                                                                                                                     |
| F-R2-3       | HIGH     | D7's defence cited an R3 expiry check that R4a means is never evaluated                                                                                                                                                   | **Fixed.** D7 now says there is no defence today because R3 refuses outright                                                                  |
| F-R2-4       | HIGH     | R16 is an unconditional MUST that every node violates                                                                                                                                                                     | **Fixed.** R16 keeps the requirement and states the violation; D11 and AC7 record it                                                          |
| F-R2-5       | MEDIUM   | D4 claimed a bound D6 denied; D6 was also wrong, because `UNIQUE(cap_root_hash)` bounds rows per capability                                                                                                               | **Fixed.** D6 restated; R11a states the one-per-capability rule                                                                               |
| F-R2-6       | MEDIUM   | The apply's no-op swallows **any** uniqueness violation, including a second revocation of the same capability                                                                                                             | **Fixed.** R11a                                                                                                                               |
| F-R2-7       | MEDIUM   | §11 said A2.5 corrects the A2.1 address-field claim, and the A2.5 row did not                                                                                                                                             | **Fixed.** The A2.6 row carries the correction; the A2.1 row stands as the history it is                                                      |
| F-R2-8       | MEDIUM   | R5 called `cap_root_hash` the primary key; `event_id` is                                                                                                                                                                  | **Fixed.**                                                                                                                                    |
| F-R2-9       | MEDIUM   | The diagram collapsed R1/R2/R3 into one accept branch                                                                                                                                                                     | **Fixed.** The diagram shows R2/R3 refused as unevaluable                                                                                     |
| F-R2-10      | MEDIUM   | §12 promised a "new kind id"; the record has no kind field                                                                                                                                                                | **Fixed.** The domain separator is named as the versioning mechanism                                                                          |
| F-R2-11      | LOW      | Citation drift: `:259` is the no-record refusal, and the trait's note is at `:28-33`                                                                                                                                      | **Fixed.**                                                                                                                                    |
| F-R2-12      | LOW      | §16 omitted RFC-0871; §11 said RFC-0978 is not in this tree                                                                                                                                                               | **Fixed.**                                                                                                                                    |
| F-R2-sec-5/6 | MEDIUM   | D7 repeated the A7 error; D3's five-question columns named the wrong party                                                                                                                                                | **Fixed.** D3 names a compromised issuer key or a forged delegation, and connects to D8                                                       |
| F-R2-sec-7   | MEDIUM   | R13a is a declaration with no fail-closed behaviour                                                                                                                                                                       | **Recorded.** §13 lists append-only as an assumption; the open-time verification belongs to the §10 missions                                  |
| F-R2-sec-8   | LOW      | §13 audited 6 of 9 decisions                                                                                                                                                                                              | **Fixed.** Rows added for D6, D8, D9, D10 and D12                                                                                             |
| F-R2-sec-9   | LOW      | §14 overstated replay recognition                                                                                                                                                                                         | **Fixed.** The timestamp is inside the preimage, so a re-dated revocation is a new address; only R11a bounds it                               |

### Round 3 — 2026-12-05 — two lenses

Round 3 verified the round-2 fixes and attacked the five rules round 2 added.
**Verdict: FAIL** — two HIGH from the fix-verification lens and three HIGH from
the new-issue lens. **The round-2 fix for F-R2-6 was itself wrong**, which is
the finding that matters most: round 2 closed "the apply swallows any
uniqueness violation" by writing R11a, and R11a as written blessed the swallow
instead of forbidding it. Findings and dispositions:

| ID       | Severity | Finding                                                                                                                                                                                                                                                                                                                                                         | Disposition                                                                                                                                                       |
| -------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R3-B-1 | HIGH     | **R11a contradicts RFC-0977's Rule F2.1.** F2.1 requires the second revoke to **reuse** the first row's `revoked_at_millis_unix` and signature so the write is byte-identical, with a conflict-tolerant insert; it calls a colliding second revoke "a **violation** rather than a no-op". R11a instead mandated "no error" and described the error-text swallow | **Restated to F2.1.** R11a now follows the Accepted RFC's mechanism and records the code's divergence from it as an open gap; AC8 and a §10 mission carry the fix |
| F-R3-B-2 | HIGH     | R11a's blanket "no error" contradicts RFC-0978's Rule R9 at a peer, which requires **key conflict** among the distinguishable causes the error surface MUST carry                                                                                                                                                                                               | **Fixed.** R11a states that a conflicting row reaching a peer is a key conflict and MUST be reported; the no-op applies only to F2.1's byte-identical replay      |
| F-R3-B-3 | HIGH     | **Three gaps claimed mission ownership §10 never granted** — D1/R17, D12 and the R11a divergence were each described as "owned by a mission", and Condition 2 named none of them                                                                                                                                                                                | **Fixed.** Condition 2a now creates the four missions, including that D1/R17 requires an **amendment to RFC-0978**, not a change here                             |
| F-R3-A-1 | HIGH     | §3.2's normative body still asserted the bound round 2's CRITICAL withdrew — "only the writer writes rows", capped at "a compromised or malicious writer" — directly contradicting D1 and R17                                                                                                                                                                   | **Fixed.** The paragraph is rewritten to state the partial bound, name the relay exposure, and record the withdrawal of the old claim                             |
| F-R3-A-2 | HIGH     | R11a, R17, R18 and R19 were covered by **no acceptance criterion**; AC7 is scoped to R16 alone                                                                                                                                                                                                                                                                  | **Fixed.** AC8 (R11a), AC9 (R17), AC10 (R18) and AC11 (R19) are added, each recording that it is unmet today                                                      |
| F-R3-B-4 | MEDIUM   | R19 names no sink, no trigger and no bound, and "MUST NOT serve the capability as though the revocation were ordinary" is undefined; with D6's unbounded distinct capabilities the obligation is unbounded                                                                                                                                                      | **Recorded as an open gap**, not assumed away: R19 says so, AC11 is unmet until the sink, trigger and bound exist, and Condition 2a creates the mission           |
| F-R3-A-3 | LOW      | The A2.6 row claimed "§13 audits every decision" while D2, D3, D5 and D11 had no row                                                                                                                                                                                                                                                                            | **Fixed** by adding the four missing assumptions, rather than by weakening the claim                                                                              |
| F-R3-A-4 | LOW      | §10 still said "Round 1 is complete"                                                                                                                                                                                                                                                                                                                            | **Fixed.** §10 states rounds 1–3 complete, all FAIL, and that a round 4 is required                                                                               |
| F-R3-A-5 | INFO     | §16 wrote an unprefixed `R18`, colliding with this document's own R18                                                                                                                                                                                                                                                                                           | **Fixed.** RFC-0978's rules are prefixed, and R15 and R24 are named because D1 and R17 turn on them                                                               |
| F-R3-B-5 | LOW      | §13 listed unbounded growth as an assumption without marking it, while D6 records it as an open gap                                                                                                                                                                                                                                                             | **Fixed.** The row now states the assumption is **not** currently guaranteed                                                                                      |
| F-R3-B-6 | INFO     | R18's verification half is vacuous — read-time verification is arrival-agnostic — and its shadow half duplicates RFC-0978's R13                                                                                                                                                                                                                                 | **Recorded.** R18 is retained as the requirement; the note that its verification half adds nothing beyond R7/R8 is left for the §10 mission to resolve            |
| F-R3-B-7 | LOW      | R11a called the writer's `revoke()` "the apply"; the peer apply is the substrate's and is uncomposed (R14)                                                                                                                                                                                                                                                      | **Fixed.** R11a names the writer's `revoke()`                                                                                                                     |

**Not verified, and stated as such:** whether Stoolap's error text for a
violation of `idx_unique_revocation_cap` actually contains `UNIQUE`/`unique`/
`PRIMARY`. If it does not, `revoke()` returns `Err` for R11a's case and the
"no error" half of the old wording was never true of the code either. The fork
is not in this tree, so this is left to the mission rather than asserted.

### Round 4 — 2026-12-05 — two lenses

Round 4 verified the round-3 fixes and attacked the material round 3 changed.
**Both lenses returned PASS — zero CRITICAL and zero HIGH in the round-3
material.** R11a no longer contradicts RFC-0977's F2.1, and its peer-side
report does not contradict RFC-0978's R4, R5, R6 or R9: R4's no-op exception is
narrow ("unless its content is already installed"), and a re-dated second revoke
has different content, so R4 requires refusal **and report** — the exact case
R11a now reports. **Round 3 did not repeat round 2's error.**

**The round is nevertheless recorded as FAIL, on two findings raised here rather
than by the lenses**, and the loop stays open:

| ID       | Severity | Finding                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Disposition                                                                                                                                                                                                                                                                                                  |
| -------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F-R4-X-1 | HIGH     | **R9 and R10 had no acceptance criterion.** Round 3 raised exactly this defect to HIGH for R11a, R17, R18 and R19, and left the two oldest rules uncovered by the same standard. A rule no criterion covers is a rule nothing checks                                                                                                                                                                                                                                                                                                                                                | **Fixed.** AC12 covers R9 and R10, and records that — unlike AC9–AC11 — it is **not** blocked by a substrate gap, so it is implementable now                                                                                                                                                                 |
| F-R4-X-2 | HIGH     | **The per-capability bound may not be a bound.** In-tree comments record that `execute` "returns `Ok(1)` on a successful INSERT — never `Err`, even when the PK collides" (`crates/octo-reputation/src/store/stoolap.rs:380-384`) and that the parser **rejects** the `ON CONFLICT` form F2.1 mandates (`crates/octo-adapter-whatsapp/src/store.rs:1431-1434`). If the first holds for `revocation_events`, the swallow never fires, a second revoke writes a **second row**, `UNIQUE(cap_root_hash)` is not enforced through this path, and D6's "one row per capability" is false | **Recorded, and the claim withdrawn.** R11a records both facts and withdraws any assertion that the constraint is enforced; D6 states the per-capability half is unconfirmed; AC8 gains the test that must exist first; the Condition 2a mission must settle the substrate's behaviour before choosing a fix |
| F-R4-A-1 | LOW      | The Status header still said "Rounds 1 and 2 … are complete" while its own first line read A2.7 — the same stale-header class rounds 3 and 4 each caught                                                                                                                                                                                                                                                                                                                                                                                                                            | **Fixed.** The header now records rounds 1–3 complete, all FAIL, and that round 4 has not returned a clean result                                                                                                                                                                                            |
| F-R4-A-2 | LOW      | RFC-0978's **R9** and **R19** became load-bearing in round 3 and were named in neither Dependencies nor §16                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | **Fixed.** Both are listed, with what turns on them                                                                                                                                                                                                                                                          |
| F-R4-B-1 | MEDIUM   | Condition 2a's D1/R17 mission named only RFC-0978, while D1 claims ownership "against RFC-0862 **and** RFC-0978" — the key-scope ambiguity is RFC-0862's (`0862-stoolap-data-sync.md:408` derives the transport key "per-peer per-mission")                                                                                                                                                                                                                                                                                                                                         | **Fixed.** The mission names both, and says what each must change                                                                                                                                                                                                                                            |
| F-R4-B-2 | LOW      | R11a reused RFC-0978's "key conflict" cause name for a case its algorithm does not reach: RFC-0978's key conflict is same row-key **and** same ordering key with different content, while a second revoke differs in `event_id` and collides only on the unique index                                                                                                                                                                                                                                                                                                               | **Fixed.** R11a now says the cause is **named** for the surface R9 requires, rather than claimed to be RFC-0978's own case                                                                                                                                                                                   |
| F-R4-B-3 | INFO     | §13 cited `holder_registry.rs:488-506` where R11a, AC8 and TV-3 cite `:490-506`; the match block ends at 507                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | **Immaterial** — two lines of slack, left as read                                                                                                                                                                                                                                                            |

**Not verified, and stated as such:** the fork is not in this tree, so neither
the `ON CONFLICT` parse nor the unique-index violation could be executed. The
two in-tree comments are evidence about **other** tables, not proof about
`revocation_events`. F-R4-X-2 is therefore recorded as an open question with the
claim withdrawn — not as an established defect.

**Round 5 must return no CRITICAL or HIGH before the round closes**, because
this round applied fixes and a round that edits cannot also be the round that
verifies. Round 3 is the reason: round 2's fix looked right to round 2.

### Round 5 — 2026-12-05 — two lenses

Round 5 verified the round-4 fixes and asked one question of the whole document:
**is the claim round 4 withdrew fully withdrawn?** Both lenses returned **FAIL**,
and both independently confirmed that the two in-tree citations round 4 added are
**accurate and not overstated** — the RFC quotes them verbatim, says they describe
other tables, and says the fork is not in this tree. The citation work of round 4
held. What did not hold was the withdrawal's **reach**: round 4 withdrew the
per-capability bound in D6, R11a and AC8, and left it asserted as fact in three
other places. A withdrawal applied to four locations out of seven is not a
withdrawal.

| ID       | Severity | Finding                                                                                                                                                                                                                                                                                                         | Disposition                                                                                                                                                               |
| -------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R5-A-1 | HIGH     | **§14's "Denial of service" bullet** still read "**unbounded across capabilities** — at most one row per capability (R11a)", asserting the withdrawn bound as present fact and framing the exposure as per-capability-bounded                                                                                   | **Fixed.** The bullet now says unbounded across capabilities **and possibly within one**, and that the per-capability half is a requirement, not an established bound     |
| F-R5-B-2 | HIGH     | **§4's D4 row** still read "growth — bounded **per capability** by R11a, unbounded **across** capabilities (D6)", one row above D6 which denies it — the same D4/D6 contradiction round 2 raised as F-R2-5                                                                                                      | **Fixed.** D4's residual risk no longer claims the per-capability bound                                                                                                   |
| F-R5-B-3 | HIGH     | **§13's assumptions row** still read "only the per-capability half is bounded (R11a)" — the row that records uniqueness as a working assumption                                                                                                                                                                 | **Fixed.** The row now says **neither half is established**, and that the per-capability half is R11a's requirement rather than a known bound                             |
| F-R5-X-1 | HIGH     | **R11's duplicate-`event_id` no-op rests on the same substrate behaviour R11a doubts**, and TV-0957-A2-3 asserted it as "Implemented at". If `execute` never returns `Err` on a collision, a duplicate `event_id` is written as a second row and G5, AC4 and TV-3 all describe behaviour the code does not have | **Fixed.** R11 records the shared dependency and says what is withdrawn is the claim that it is _demonstrated_, not the requirement; TV-3 no longer says "Implemented at" |
| F-R5-B-4 | MEDIUM   | §3.2's R5 field doc comment said "one capability holds at most one revocation row (R11a)" in the indicative                                                                                                                                                                                                     | **Fixed.** It now says R11a **requires** it, and that this is not an established property of the schema                                                                   |
| F-R5-A-2 | MEDIUM   | D5's residual risk and §14's replay bullet both said the swallow "hides" violations / "does swallow", stating that it fires where R11a records that as open                                                                                                                                                     | **Fixed.** Both now say the swallow **would** hide them **if it fires at all**                                                                                            |
| F-R5-A-3 | LOW      | §11's F-R4-A-1 disposition still described the header as recording "rounds 1–3 complete", stale against the header it describes                                                                                                                                                                                 | **Fixed.**                                                                                                                                                                |

**Not verified, and stated as such:** whether the fork's `execute` returns `Err`
on a `revocation_events` uniqueness violation, and whether its parser accepts
`ON CONFLICT DO NOTHING`. The fork is not in this tree; both cited comments
describe other tables. F-R4-X-2 and F-R5-X-1 are therefore recorded as open
questions with the claims withdrawn — not as established defects.

**Round 6 must return no CRITICAL or HIGH, and must make no edits, before the
round closes.**

### Round 6 — 2026-12-05 — one exhaustive lens

Round 6 asked one question and answered it section by section across all 1266
lines: **does any sentence still assert, imply, or depend on a claim that
rounds 4 and 5 withdrew?** The lens returned **FAIL** on one HIGH, and its
audit table is the useful artefact — it is the first round to state a verdict
for every section rather than only the ones a fix had touched.

| ID     | Severity | Finding                                                                                                                                                                                                                                                                                                                                          | Disposition                                                                                                                                                                        |
| ------ | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R6-1 | HIGH     | **R11a's own body still asserted the withdrawn claim.** "That makes a second revoke a silent no-op by swallowing, and it swallows a violation of **any other** uniqueness constraint the same way" — the indicative, two paragraphs above the same rule's "the swallow this rule describes never fires, and a second revoke writes a second row" | **Fixed.** The sentence now says the code is **written to** make a second revoke a silent no-op, and that **whether it ever runs is the open question the next paragraph records** |
| F-R6-2 | LOW      | §13's row still read "the no-op **hides** a violation of some **other** constraint the same way" — the wording round 5 corrected in D5 and §14 and did not reach here                                                                                                                                                                            | **Fixed.** It now says **would** hide, **if it fires at all**                                                                                                                      |
| F-R6-3 | LOW      | Design Goals still read "The **observable behaviour** is R11's — a duplicate `event_id` leaves one row, changes nothing and returns no error"                                                                                                                                                                                                    | **Fixed.** It now says the **required** behaviour, and points at R11 for whether the tree exhibits it                                                                              |

**Three further findings were raised here rather than by the lens**, completing
round 5's F-R5-X-1, which named G5, AC4 **and** TV-3 but fixed only R11 and
TV-3:

| ID       | Severity | Finding                                                                                                                                                                 | Disposition                                                                                                                                                                                   |
| -------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R6-X-1 | HIGH     | **G5's metric and AC4 still stated the no-op as the behaviour**, with no acknowledgement of the doubt round 5 recorded — the two halves of F-R5-X-1 that were left open | **Fixed.** AC4 now states the idempotence half is a requirement, not a demonstrated property, and that it is unmet for a reason the tree cannot settle; G5's metric is annotated the same way |
| F-R6-X-2 | MEDIUM   | §1 still read "`revoke` marks the record revoked and **is idempotent**", asserting at runtime what R11 records as open                                                  | **Fixed.** It now says `revoke` is **written to be** idempotent, and that whether it holds at runtime is R11's open question                                                                  |

**Round 7 must return no CRITICAL or HIGH, and must make no edits, before the
round closes.**

### Round 7 — 2026-12-05 — one exhaustive lens

Round 7 asked the same question round 6 asked, after round 6's fixes, and
audited every section by **mood** rather than by keyword — an indicative
assertion and a requirement can share every word. It returned **FAIL** on one
HIGH, and the finding is the same wording round 6 graded HIGH, in the one place
round 6 had not reached.

**The pattern is now the finding.** Rounds 4, 5, 6 and 7 each found a surviving
instance of the withdrawn claim, and each round's fix reached the places the
previous round had named and missed one more. Fixing instances is the wrong
method for this defect: it is a property of the document's mood, and it has to
be swept. Round 7's fixes were therefore applied as a **full sweep** of every
carrier phrase in the document, not as a response to the reported line.

| ID     | Severity | Finding                                                                                                                                                                                                                                                                                               | Disposition                                                                                                                                                     |
| ------ | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-R7-1 | HIGH     | **AC8 still asserted the withdrawn claim.** "…reuses nothing and pattern-matches the error string, **so it swallows a violation of any uniqueness constraint the same way**" — the identical wording and mood round 6 graded HIGH as F-R6-1, two sections away from R11a, which now says the opposite | **Fixed.** AC8 says the code is **written to** swallow, and that whether the branch ever runs is R11a's open question, not a behaviour the criterion may assume |
| F-R7-2 | MEDIUM   | §9's answer table read "**Rules R11–R13a** — the apply **is idempotent**", with no caveat                                                                                                                                                                                                             | **Fixed.** It says **required** to be idempotent, and points at R11                                                                                             |
| F-R7-3 | MEDIUM   | §14's replay bullet opened "a replayed revocation **is** a no-op (R11), and a second revoke … **is** a no-op too"                                                                                                                                                                                     | **Fixed.** Both are now **required to be**, and the bullet closes by saying whether either holds at runtime is unverified                                       |

**Swept in the same pass, beyond what the lens reported:** G5's metric cell
(:the same event applied twice **must be** a no-op, **required, not
demonstrated**), and TV-0957-A2-3's title, which asserted the no-op it exists
to test. Every remaining occurrence of the carrier phrases was read and
adjudicated: R11's rule body is a MUST and stands; D5, D6, §13's row, AC4 and
§3.2's field comment all carry the conditional; §8 and §11 quote the old
wording as history and are exempt.

**Round 8 must return no CRITICAL or HIGH, and must make no edits, before the
round closes.**

### Round 8 — 2026-12-05 — one exhaustive lens — **the loop closes**

Round 8 asked the same question a third time, after round 7's full sweep, and
audited every section by **mood** rather than by keyword. It returned **PASS:
zero CRITICAL, zero HIGH, and it made no edits.**

The sweep held at every named location, and the lens found no sentence anywhere
in the document that asserts, implies, or depends on a withdrawn claim. It also
checked the one schema claim against the migration — `CREATE UNIQUE INDEX
idx_unique_revocation_cap ON revocation_events(cap_root_hash)` — so "the schema
declares" is a true statement about the DDL and not a false one about
enforcement.

Six borderline sentences were read and adjudicated as **not** findings, each
because requirement framing sits within its own paragraph or row: R11's title,
defined by the MUST in its body; AC4's title, an unchecked criterion whose body
states the requirement and the doubt; D5's decision cell, whose own defence
column says the bound is stated and not enforced; §3.2's field comment, a
schema declaration conditioned two lines later; R11's "is reached only because",
a necessary-condition statement whose next sentence says the cited evidence
would defeat it; and §9's prose, which describes the amendment's specified apply
path rather than substrate behaviour.

**The loop closes here, on the terms §10 sets.** The only text added after round
8 is this record, the A2.12 version-history row, and the review-state sentences
in the Status header and Condition 1 — **none of which asserts, implies, or
depends on any claim round 8 audited**. A round that verifies a document, and the
record of that verification, are different things; the loop closes on the former.

**Acceptance is still a maintainer decision, and nothing here performs it.** This
document does not accept itself. What the loop establishes is narrower and worth
stating plainly: the amendment no longer claims a bound the substrate may not
provide, and the six open gaps it does record — D1 with D10 and R17, D6, D8,
D10, D12, and the R11 and R11a enforcement question — are recorded as open
rather than argued away.

## 12. Compatibility

The tree is **pre-production**: there is no deployment, no testnet, no
generated or stored DID, and nothing in the tree holds an identity a
deployment depends on. Nothing is owed a compatibility guarantee.

- **Break cleanly.** `revoke` takes a signed revocation record, and the
  `HolderRecord`'s `revoked_at_millis_unix` field is **removed** in the same
  change that adds `revocation_events`. There is no window, no dual-write
  period and no deprecation schedule for a fleet that does not exist.
- **Keep the wire discipline.** The revocation is a row whose key is a content
  address, so a peer that has never seen a revocation and one that has agree
  on its key without talking to each other. A change to the canonical encoding
  changes every address, which is why the encoding is pinned by a fixture both
  trees check — a change breaks both deliberately rather than silently.
- **Forward-engineering, not obligation.** When a deployment exists and the
  record's shape must change under a fleet, the change is versioned by the
  **domain separator** the content address is computed under — a new
  `BLAKE3_REVOCATION_EVENT_DOMAIN` value is a new address space, and the
  rollout is chosen then, by the RFC that introduces it. This amendment
  specifies no window because there is nothing to roll out to. An earlier
  wording said the change "gets a **new kind id**"; the record carries no kind
  field, so that named a mechanism that does not exist.

## 13. Implicit Assumptions Audit

| Assumption                                                                                             | Where it is relied on                       | If it is false                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The writer is authenticated to the peer by the mission key                                             | D1, D9, R8                                  | any peer can write a revocation row and revoke anything                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Only the writer writes rows in the registry's synced file                                              | D1, D9                                      | the signature is no defence at all: a self-signed record verifies. **This assumption is not currently guaranteed** — D1 records the bound as partial, and R17 states the requirement the substrate does not meet                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `revocation_events` stays `APPEND ONLY`                                                                | R13a, D4                                    | a replicated delete resurrects a revoked capability                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `identity_dids_equal_checked` can compare the two DIDs it is given                                     | R1                                          | the comparison refuses rather than answering `false` — which is the intent                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| The record's canonical encoding is the one both trees compute                                          | R6, the fixture                             | a peer computes a different address and refuses a genuine revocation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| The peer's clock is not needed for any apply or read decision                                          | R7, R8, RFC-0977's determinism requirements | the apply stops being deterministic across peers                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| The writer's clock is good enough to evaluate a delegation's expiry                                    | R3, D7                                      | an expired delegation is accepted, or a live one refused — **not reachable today**, because R3 refuses outright (R4a)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| A revocation row is accepted only from the writer's session                                            | R17, D1, D10                                | **a mission member that reaches the reader first may forge a revocation**, because the peer that first delivers a writer's entries is the one that establishes that epoch. A relay is bounded to content the reader already applied — R24's binding is enforced, and `tv_0978_30` and `tv_0978_31` execute it — so the exposure is epoch establishment, not relay. RFC-0978's R15 permits a peer-session-keyed check, so this assumption is **not** currently guaranteed                                                                                                                                                                                                         |
| A snapshot cannot install a row the WAL tail would have refused                                        | R18, D12                                    | a revocation is installed without the checks the WAL path applies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A holder row cannot be created with an attacker-chosen `holder_did`                                    | D9, and R1 through it                       | R1 then authorises the attacker to revoke that capability                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A stolen revoker key is recoverable                                                                    | D8                                          | a fraudulent revocation is permanent and cannot be undone                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Revocation rows cannot be grown without bound                                                          | D6, and G1's convergence metric             | a peer's registry grows without limit, and G1's ≤ 30s metric stops being falsifiable. **This assumption is not currently guaranteed** — D6 records it as an open gap. **The per-capability half is now established**: the unique index on `cap_root_hash` refuses a second row with a structured error, so one row per capability IS substrate-enforced. The growth half — distinct capabilities — remains unbounded (AC13)                                                                                                                                                                                                                                                      |
| A peer can tell an unattributed row from an ordinary one                                               | D2, R7, R19                                 | the reporting obligation has nothing to report on, and a forged revocation is served as an ordinary one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The registry can tell an unevaluable authority branch from an authorized one                           | D3, R4a                                     | R4a refuses an authorized revoke, or accepts an unauthorized one — the refusal is the design, so the distinction carries the whole rule                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The apply's no-op is reached through `UNIQUE(cap_root_hash)`, not by swallowing an unrelated violation | D5, R11, R11a, AC8                          | the no-op **would** hide a violation of some **other** constraint the same way. **Settled 2026-12-06, and the defect is now CLOSED:** the branch does fire — the unique index reports a structured `UniqueConstraint` naming `idx_unique_revocation_cap` — and `revoke()` no longer matches the error **text**: it matches `Error::UniqueConstraint` **by variant and by index name**, so it cannot swallow a violation of some other uniqueness constraint as a successful no-op. **An earlier version of this cell said the writer scanned a string instead, and cited `holder_registry.rs:490-506`; both are false of the tree.** What remains open is F2.1's reuse, not this |
| A node can tell whether it opened the registry's file with the sync                                    | D11, R16, AC7                               | a node that cannot tell serves authoritative answers without the sync, and R16 is unenforceable rather than merely unmet                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

## 14. Security Considerations

- **Consensus attacks:** none — no operation here is consensus-critical.
- **Economic exploits:** a revocation denies a capability, and the settlement
  of a revoked capability is RFC-0959's business, not this amendment's.
- **Proof forgery:** the revocation record's signature covers its content
  address; forging one requires writing a row, which is the writer's authority
  (D1).
- **Replay attacks:** a replayed revocation **is required to be** a no-op (R11),
  and a **second revoke of the same capability** is required to be a no-op too —
  but only because RFC-0977's Rule F2.1 makes the writer **reuse** the first
  row's timestamp and signature, so the second write is byte-identical and
  hashes to the same content address (R11a). A second revoke that carries a
  **new** timestamp is not a replay and not a no-op: `revoked_at_millis_unix`
  is inside the preimage, so it is a different address colliding with
  `UNIQUE(cap_root_hash)`. F2.1 forbids that write at the writer; if it reaches a
  **peer** anyway it is a **key conflict** and MUST be reported with that cause
  (RFC-0978's Rule R9), not swallowed. The writer's code still does not reuse —
  that half of F2.1 is missing, and AC8 stays unchecked for it — but **the
  replay no-op is verified at runtime**: the writer matches
  `Error::UniqueConstraint` by variant and by index name, reads the existing
  row's `event_id` back, and returns `Ok(())` when the content address matches
  (`tv_0977_7`) and `RegistryError::RevocationKeyConflict` when it does not.
  The same entry replayed at a peer is likewise a no-op (`tv_0977_2`).
- **Determinism violations:** no wall clock enters the apply path or the read
  predicate. `revoked_at_millis_unix` is informational and orders nothing.
- **Denial of service:** **unbounded across capabilities, and bounded within
  one.** R11a requires at most one row per capability, and that bound is
  **enforced**: on the pinned engine a unique-index collision is reported as a
  structured `UniqueConstraint` naming `idx_unique_revocation_cap`, so
  `UNIQUE(cap_root_hash)` holds through the writer's path and **a single
  capability cannot be flooded** (settled 2026-12-06 by
  `substrate_uniqueness_behaviour.rs`; the doubt round 4 recorded is
  withdrawn). Nothing bounds the number of distinct capabilities revoked, the
  per-peer rate, or the record size (D6). Stated as an open gap rather than
  assumed away — and the half that is settled was settled by execution, not by
  reading.

## 15. Test Vectors

- **TV-0957-A2-1 — the fixture.** One signed revocation record is committed as
  bytes at `tests/fixtures/revocation_tv_0957a2.hex`, and both trees check it:
  this tree asserts the bytes are what a signed record encodes to, and the
  substrate asserts its copy is the bytes the shared crate publishes, that a
  row carrying them is accepted, and that a tampered copy is refused.
- **TV-0957-A2-2 — a stranger's revoke is refused.** Carried by
  `tv_0977_6_an_unauthorized_revoke_writes_no_row` in
  `crates/octo-ident-storage/tests/revocation_proofs.rs`, against
  `StoolapHolderRegistry::check_authority`. **An earlier version of this line
  cited `holder_registry.rs:733`, which is inside an unrelated unit test**
  (`"TV1: Lookup Hit must return inserted record"`); the authority check is
  `check_authority`, and the refusal it returns is `AuthorityNotEstablished`.
- **TV-0957-A2-3 — a duplicate apply must be a no-op. Verified as an outcome
  (2026-12-06), through a different constraint than R11 names.** Carried by
  `tv_0977_7_the_same_revocation_written_twice_is_one_row` at the writer and
  `tv_0977_2_the_same_entry_applied_twice_changes_nothing` on the apply path:
  one row, state unchanged, **no error**.
  **The mechanism is `UNIQUE(cap_root_hash)` plus the writer's read-back, not
  the primary key.** The substrate question this vector was written against is
  settled: a primary-key collision is **not** reported and writes a second row,
  while a unique-index collision **is** reported as a structured
  `UniqueConstraint`. R11's outcome holds anyway, because the content address
  covers `cap_root_hash` — two rows can share an `event_id` only if they also
  share a `cap_root_hash`, which the index refuses.
  **An earlier version of this line said the vector was unverified and that the
  code recognised a duplicate "by matching the error text" at
  `holder_registry.rs:490-506`.** Both halves of that are now false: `revoke()`
  matches the error **by variant and by index name**, and the vector is
  executed. What remains open is F2.1's **reuse**, not this vector.
- **Two vectors this section listed as "not yet written" are written**, under
  RFC-0977's numbering rather than this amendment's:
  - the append-only refusal of a replicated delete (R13a) is carried by
    `tv_0977_12_a_delete_on_the_replicated_table_is_refused`;
  - attribution withheld on a non-verifying signature (R7) is carried by
    `tv_0977_5_a_forged_signature_keeps_the_capability_revoked_and_withholds_the_attribution`.
    **They are RFC-0977's vectors, so this amendment does not renumber them** — the
    correction is that "not yet written" was false of the tree.
- **Two gates carry acceptance criteria and are deliberately not TV-numbered**
  (added 2026-12-06), because each was written to close a criterion that had no
  test at all rather than to execute a vector:
  `a_plain_holder_record_from_a_peer_is_never_applied_as_a_revocation` (AC5's
  first half) and
  `a_peer_attributes_a_revocation_it_received_and_can_check_the_claim` (AC2).
  **Both are mutation-checked** — each fails when the property it pins is
  broken — and both live in
  `crates/octo-ident-storage/tests/revocation_proofs.rs`.

## 16. Related RFCs

- RFC-0957-A1 — the holder registry this amends.
- RFC-0871 — the specialized node protocol envelope; the authorization vector a revocation is carried in.
- RFC-0977 — the propagation model; this amendment is one side of its
  Amendments 1, 2 and 5.
- RFC-0978 — the replicated apply contract; its Rules R18 and R12, its R15 and
  R24, which D1 and R17 turn on, its **R9**, whose key-conflict cause R11a and
  D5 turn on, and its **R19**, whose establishing-peer session binding R17
  turns on.
- RFC-0862 — Stoolap Data Sync Protocol; the row channel.
- RFC-0873 — DID string forms; F2 and F4.
- RFC-0965 — the capability extension format; amended by R10.
- RFC-0126 — the canonical encoding scheme.
- RFC-0959 — the settlement of a revoked capability, out of scope here.

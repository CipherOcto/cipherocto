# RFC-0977 — Adversarial Review, Round 2

> **Date:** 2026-11-29. **Subject:** `rfcs/draft/networking/0977-the-propagation-model.md`
> at **Draft v0.3** — the rewrite that followed round 1. **Reviewers:** two lenses, plus
> the round-1 report as input.
> **Outcome:** the model's core **verified sound**; the **amendment sets and several rule
> citations were not**. The RFC was revised to **v0.4**.

## 1. What round 2 was for

Round 1 withdrew the two-channel model. Round 2 had two jobs: confirm that the rewrite
actually fixed what round 1 found, and hunt for defects the rewrite introduced. The
rewrite changed the model, so it introduced new claims — and new claims can be wrong.

## 2. The round-1 findings, verified

| #   | Round-1 finding                                              | Verdict          | Note                                                                                                                                                                                                                                                                |
| --- | ------------------------------------------------------------ | ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Row-id addressing aliases two channels' writes               | **fixed**        | one channel; the content address now carries a uniqueness constraint and the substrate's key-addressed apply (Rule S1) is a stated prerequisite                                                                                                                     |
| 2   | The LSN watermark was a local counter                        | **partly fixed** | the protocol carries the writer's LSN, but **no code path in `octo-sync` tracks it**; the reader dedupes by a byte hash and never reads the chunk's LSN range. Rule P4 was aspirational and unlabelled — now **Rule S10**, an explicit cipherocto-side prerequisite |
| 3   | The notice's rules contradicted each other (N3 vs N5)        | **fixed**        | the notice channel is gone; no rule assumes a peer-local write or a second path                                                                                                                                                                                     |
| 4   | Rule W6 contradicted RFC-0957-A2's Rule R8                   | **partly fixed** | the replacement is right in substance and in MUST form, but it was filed under **§3.3**, while R8 lives in **§3.2** — and **R7 survived**, requiring the peer to _refuse_ a record whose signature does not verify, the opposite of Rule F5                         |
| 5   | The tier rule was violated by the registry's own store       | **partly fixed** | the rules and the split are stated; the split was not specified precisely enough to implement (which catalog moves where, and the outbox's same-transaction note)                                                                                                   |
| 6   | The peer's authority check was unperformable and clock-bound | **fixed**        | the check moved to the writer; the peer verifies the signature — pure, lookup-free, clock-free                                                                                                                                                                      |
| 7   | The substrate's requirements were missing                    | **fixed**        | Rules S1–S8 verified accurate against the fork at `527e8eb` — every one                                                                                                                                                                                             |

**Totals for round 2: 2 CRITICAL, 18 HIGH, 14 MEDIUM, 3 LOW.**

## 3. The findings that decided v0.4

### 3.1 CRITICAL — RFC-0957-A2's Rule R7 survived and contradicts the model

R7 requires the peer to **refuse** a record whose signature does not verify, and to
re-derive the revoker's authority. Rule F5 requires the peer to **keep the capability
revoked** and withhold only the attribution, and Rule F4 says the peer does **not**
re-derive the authority. Two MUSTs in the same rule set, for the same event, pointing
opposite ways: an implementer following R7 never records the revocation; one following
F5 does.

**Fixed in v0.4.** Amendment 2 replaces R7, in MUST form:

> _A peer MUST verify the record's signature under `revoker_pub` before it attributes
> the revocation. A record whose signature does not verify MUST be applied as an
> **unattributed** revocation — the capability is revoked, and the revoker is not
> reported — and MUST NOT be used to attribute a revocation to any holder or issuer. A
> peer MUST NOT re-derive the revoker's authority: Rules R1–R3 are evaluated by the
> writer._

### 3.2 CRITICAL — the amendments were filed under sections that do not contain them

R8 lives in **§3.2**, not §3.3. A replacement filed under §3.3 would sit beside R9 and
R10 and would not replace anything.

**Fixed in v0.4.** Every amended section is now named as it exists in the target
document, and the round-2 lens verified each one.

### 3.3 HIGH — the amendment sets were one third complete

RFC-0957-A1 kept standing text that contradicts the insert-only registry:

- §Time Bounds — "GC removes Revoked/Expired rows after 30 days";
- the state table's `Revoked / Expired | (deleted)` row, and the `Expired --> [*]`
  transition;
- §Summary and §Scope — the field list with `revoked_at_millis_unix`, and the trait's
  "6 methods" with `revoke(cap_root_hash, &dyn Clock)`;
- IA-7, which exists precisely because the separate field was an ambiguity;
- G4, §Performance Targets and §Security Considerations, which all say "gossip" and
  cite RFC-0862's non-existent Gossip Envelope;
- §Roles and Authorities — "gossip holder_registry deltas", "gossip-replicated";
- §Adversary Analysis findings A6 and A7, whose defense is the opposite of Rule F7;
- §Recovery Semantics, which describes a gossip partition and a delta replay that
  RFC-0862 does not have.

RFC-0862 kept its own contradictions: the trait surface's eight-method code block and
its "8 methods total" prose, the "MUST advance `current_lsn()`" clause, the per-table
watermark, the per-table snapshot model, and six statements that `octo-sync` is a leaf
workspace excluded from the main one.

**Fixed in v0.4.** Amendment 1 grows to sixteen rows and Amendment 3 to eight, each
naming a section that exists.

### 3.4 HIGH — the content address was not an address

`event_id = BLAKE3(canonical_bytes)` had no domain separator, no named encoding, and
no uniqueness constraint — and `revoked_at_millis_unix` is _inside_ the signed record,
so a second revoke a millisecond later is a **different** address and a **second row**
for the same capability. RFC-0968's convention is the tree's: a domain constant, the
canonical scheme, and the signature excluded rather than zeroed.

**Fixed in v0.4.** Rule F2 now states the domain separator, the named encoding, the
exclusion of the signature, and `UNIQUE (cap_root_hash)`; the writer's algorithm keeps
the first revocation's timestamp so a re-revoke is byte-identical.

### 3.5 HIGH — RFC-0873's Rule F2 forbids the signature form in a stored record

The revocation row stored the revoker's **signature-form** DID. RFC-0873's Rule F2
forbids the signature form "in a stored record" — and the amendment set did not touch
RFC-0873.

**Fixed in v0.4.** The row carries the revoker's **canonical** DID and its **public
key**; the signature is verified against the key. Amendment 2's R5 row makes the same
change to the record itself.

### 3.6 HIGH — Rule T3 contradicted the RFC's own tier table

T3 required the audit chain and the slash evidence to be **replicated**; the tier table
placed both in **local** files. Under the RFC's own rules, T3 could never be satisfied.

**Fixed in v0.4.** T3 now covers the registry's rows — the ones this RFC governs — and
says plainly that the audit chain's and the slash ledger's tier is declared by their own
RFCs, and is local in this tree.

### 3.7 HIGH — the peer-side watermark had no home

Rule F7 and Appendix A both require a peer to know whether it is behind, and nothing in
the tree answers that: the reader never records the writer's LSN, and nothing advertises
a watermark to compare against.

**Fixed in v0.4.** Rule S10 states the requirement, names the protocol fields that carry
it (the WAL tail chunk's `to_lsn` and the summary's `lsn_watermark`), states that it is
cipherocto-side rather than fork-side, and says plainly that `octo-sync` does not
maintain it today.

### 3.8 MEDIUM — the rest of the residue

- **"Refuse" versus "no-op."** Amendment 2's R11 row said a duplicate `event_id` is
  refused — an error — while Rule F2 and the tree's own RFC-0968 convention make it a
  **no-op**. Now a no-op, explicitly.
- **One type, one fact.** The RFC defined `RevocationEvent` _and_ cited A2's
  `RevocationRecord`, with the same fields, in two crates. Now one record, amended, and
  one type — the content address.
- **§Key Files.** Seven files the change actually touches were missing; they are listed.
- **The missions.** `0977a`'s `depends_on` named a mission that does not exist; the
  amendments were claimed by two missions; one RFC test vector had no mission criterion;
  the missions counted two blocked proofs where there are three; and they pinned the
  RFC's status and version in prose, against the house rule that a reference carries
  the number only. All fixed.
- **The outbox's atomicity.** The outbox's migration notes say it is written **in the
  same transaction** as the registry's inserts. Splitting the registry into its own file
  ends that atomicity — and the RFC now says so, in the phase that does it, rather than
  leaving the implementer to discover it.

## 4. What v0.3 got right, and v0.4 kept

1. **The single-channel insight.** The row channel is byte-agnostic and the post-image
   is opaque: a signed revocation stored as row content travels the row channel with its
   signature intact. The second channel bought nothing.
2. **The insert-only direction.** The mutable column is the registry's only UPDATE;
   deleting it removes the "a stale row clears a revocation" class outright.
3. **Rules S1–S9 are accurate.** Every one was verified against the fork at `527e8eb`.
   The requirement is stated as a requirement, and the fork's non-compliance is a stated
   prerequisite rather than an assumption.
4. **The authority at the writer**, with the right reason: the delegation's caveats may
   live in a row the peer does not hold, and the check would need a wall clock.
5. **"No new envelope payload kind — resolved by removal rather than by an
   allocation."**
6. **The clean break**, the wire discipline, and the forward-engineering guidance.
7. **"The timestamp orders nothing."**
8. **The failure conditions are stated**, not papered over.

## 5. What round 3 must check

- That the amendment texts, as written, leave each target document coherent — no
  half-standing sentence, no row that still says "gossip".
- That the record's shape is now consistent across the RFC, RFC-0957-A2's amendments and
  the code the missions will write.
- That the missions' acceptance criteria and the RFC's test vectors still agree, and
  that the amendment's ownership is unambiguous.
- That nothing in v0.4 asserts what the substrate does not yet do.

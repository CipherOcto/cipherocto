# Adversarial review: RFC-0975 — the derived identity (round 2)

**Review date:** 2026-11-27
**Branch:** `next`
**Status:** **CLOSED for two lenses** — 19 findings from the protocols lens, four
alternatives from the devil's advocate, and five findings from the parent pass that
neither lens raised. The RFC was at **v0.4** when this record closed; it is now v0.6, after the
split and the promotion. The gate is at the state its own rule describes.

> **Amendment, after the record was written.** The RFC's compatibility **window is
> withdrawn** (v0.4): the tree is pre-production — no deployment, no testnet, no
> generated DID, no stored DID — so nothing is owed a compatibility guarantee, and a
> dated retirement, a dual-write period and a rollback analysis are the right answers
> to a deployment question asked before the deployment exists. The findings below
> stand as findings; the dispositions for R2-2 and R2-3 are **superseded by §7**, and
> the window's mechanics live on as forward-engineering guidance rather than as
> obligations.

**Scope.** This repository — the CipherOcto substrate on branch `next` — and the RFC
under review is `rfcs/draft/networking/0975-derived-identity-and-key-holder-proof.md`.
It was promoted to Accepted on 2026-11-28 and now lives at
`rfcs/accepted/networking/0975-derived-identity-and-key-holder-proof.md`; the substrate
half it later split into is RFC-0976. Nothing outside this repository was read or
changed.

**Method.** Two independent read-only lenses with no shared context, plus a parent
pass over the design and a verification pass over the tree:

| lens                           | scope                                                                                                      | report                                            |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| protocol changes, window, gate | the mint and paid-query paths, the compatibility window, the ledger's API, the gate and its exemption list | `docs/review/2026-11-27-rfc-0975-r2-protocols.md` |
| devil's advocate               | the design itself — four alternatives, each argued for and against, and the premises underneath            | `docs/review/2026-11-27-rfc-0975-r2-advocate.md`  |

Round 1's protocols lens did not complete and was carried here; its scope is the
first column above. Every finding was checked against the RFC **and the tree** before
a fix was written, and nothing was taken on the lens's word: the lens's claim that the
ledger's migration is a one-shot flag with no re-run was **wrong** (the flag is
guarded by a row count, and the RFC's window-policing paragraph was already correct),
and the lens's proposed minimum-protocol-version rule would have added a version field
to every envelope to solve a problem the artifact's own count guard already solves.
Those are recorded in §5 rather than quietly dropped.

---

## 1. What the round changed about the RFC's shape

Three findings were not defects in a paragraph. They changed the design.

### 1.1 The compatibility window was not implementable on this tree's codec (R2-1, CRITICAL)

The RFC said the new fields are "additive" — the holder's key and proof travel
**beside** the old `holder_did` for one release. That is false on borsh.
`BorshDeserialize::try_from_slice` rejects a buffer it has not fully consumed
("Not all bytes read"), so an old node decoding a payload with an extra field fails
the **whole decode** rather than ignoring the new field, and a new node decoding an
old payload fails on the missing field, because borsh has no default for a missing
field. The RFC was specifying a rollout that cannot happen.

**Fixed.** The window is a **new payload kind**. `WALLET_MINT_CAPABILITY_V2`
(`0x0009:0002:0000:0000:0000:0000:0000:000a`) and `PAID_QUERY_VERIFY_V2`
(`0x0009:0006:0000:0000:0000:0000:0000:0003`) carry the key and the proof; the
dispatcher routes on the kind, so an old node refuses the new kind cleanly and a new
node serves both. The old kinds retire **no later than 2027-03-01** — a named date,
an acceptance criterion of the phases that open the window, and a gate criterion.
The §Implicit Assumptions Audit row that still said "additively" was corrected with
it.

### 1.2 The gate could not see a tuple struct, and what it found was a live defect (parent pass)

A wire input whose only content is an asserted identity is often a **tuple struct** —
`pub struct RevokeRequest(pub String)` — and the scanner read named fields only. The
resolver node's revocation request was therefore invisible to the gate, and the RFC's
claim that the gate "names the sites the missions migrate, and it names nothing else"
was false.

Checking whether that field was a subject — the way the lookup requests are — found
something worse. **No caller identity reaches the revoke path at all.** The handler
parses the DID, the write coordinator submits the hash, and the registry revokes the
hash; neither call takes a caller identity, and the registry's key-pair consistency
check lives on the **registration** path, not the revocation one. Any envelope the
dispatcher admits can revoke **any** DID. The tree has no other authority that may
revoke an identity, so there is no legitimate caller to lose.

**Fixed.** Two new rules.

- **Rule G9 — a subject is not an actor.** Rule G1 governs the party that _acts_. A
  DID carried as a **subject** — the target of a lookup, the subject of a query — is
  not an assertion of the caller's identity, provided the caller's identity is
  derived from the envelope's signature and the subject is never used as the actor's.
  This is what exempts the three lookup and query requests, and it is a rule with
  conditions rather than a blanket exemption.
- **Rule G10 — a revocation names its actor.** The revocation request carries the
  revoking party's key and a key-holder proof, and the boundary refuses a revocation
  whose target is not the derived identity. Only the holder revokes its own identity.

The site is a migration site, admitted with an amnesty record, and the phase
`0975g` carries it.

### 1.3 The mint request had no requester, and the proof had no signer (R2-7, HIGH)

The RFC required a key-holder proof on the mint request and never said who signs it.
Today the mint request carries no key and no signature, the handler checks the DID's
**shape** only, and — decisively — `CapabilityToken::mint` takes the **issuer** as
its `holder: &dyn CapabilitySigner` parameter, so the token's `holder_pub` is the
issuer's key and its "holder signature" is the issuer's signature. There is no
holder-signed artifact anywhere on the mint path.

**Fixed, and the regression is named.** The requester is the holder, or carries a
holder-signed proof made for the mint context. The consequence is stated in the
obligations table, in §Adversary Analysis Decision 8, and in §Future Work: **the
holder can no longer be acted for.** A third party minting for a named holder is a
legitimate pattern — a market maker, a relay, an onboarding service — and requiring
possession ends it. This is a _functional_ loss, not a security one, and the fix is a
**delegation** design that belongs in its own RFC; this RFC names the gap rather than
filling it.

---

## 2. The devil's advocate: four alternatives, and what each cost

The advocate's lens was asked to argue that the design itself is wrong, and to try
four alternatives. Each is stated with its case for, its case against, and a verdict.
This section records the verdicts, the RFC's disposition, and the honest pros and
cons — because a design recorded without its counter-arguments is a design nobody has
argued with.

### 2.1 Alternative 1 — the wire-format tag (RFC-0873 FW-1)

**The advocate's verdict: better, or at minimum materially cheaper for a strictly
larger class of boundaries.** The tag pays one bounded, mechanical migration and buys
permanent byte-level classifiability at _every_ boundary, including the ones this RFC
declares out of scope. The migration-avoidance argument does not discriminate, the
advocate says: RFC-0975 itself introduces a wire change (the key and the proof in two
payloads) and a new type, and its own window creates a dual-spelling hazard in the
meantime. Both designs migrate; only the tag buys classifiability everywhere.

**The RFC's strongest counter, and it is not a matter of taste.** A tag changes the
canonical form's **bytes**, and the canonical DID is inside every **signed artifact**
in the tree — the agent manifests, the role bindings, the ZK roots. Those artifacts
cannot be re-signed without re-signing the tree, so the tag's cost is not one
migration but every signature in it. The RFC's §Alternatives Considered now says so
in those words.

**Pros of the tag:** byte-level classifiability at every boundary, including the
residual this RFC concedes (the peer table, the vault's owner, the node record, the
market counterparties) — the class the derivation design **cannot** serve, because
those boundaries never receive a key. **Cons:** a second canonical spelling in
flight, every stored DID moves, and every signed artifact that embeds a DID breaks.

**Disposition: declined as a design change, kept as a live question.** The closure of
RFC-0873 FW-1 is stated as a statement about the design's _shape_ — "it holds while
every boundary that must classify holds the key" — and §Future Work says it is
revisited the moment a boundary must classify a spelling from the bytes alone. That
is the advocate's strongest objection, and it is now a written condition rather than
a claim of permanent victory.

### 2.2 Alternative 2 — the signature form becomes the canonical form

**The advocate's verdict: worse for this tree**, and better on one axis (no protocol
change) and worse on another (privacy). It is the cleanest single-form answer in the
abstract and the wrong one here: RFC-0873 Rule F5 forbids treating a DID as
key-bearing, RFC-0010's hash-based form is a privacy feature, and the signature form
leaks the key through every identity string in the tree.

**Disposition: agreed, declined.** Already rejected in §Alternatives; the row now
carries the privacy argument the advocate made explicit.

### 2.3 Alternative 3 — do nothing structural; fix the detection, and remove the key

**The advocate's verdict: better on cost-effectiveness, worse on structural closure —
but a wash if its two best pieces are taken:** re-key the spend ledger by capability
id (or derive the holder column from the wallet's own signed mint record rather than
from the request), and have the ZK prover derive the holder DID locally. Those two
changes remove both economically material instances of the defect at a fraction of the
RFC's cost, and leave Rule F8 as a rule the code follows rather than a rule the type
system enforces.

**This is the round's sharpest technical objection, and it changed the RFC.** The
ledger's key is `(holder_did, macaroon_id)` with a per-mint macaroon id, so the
"two budgets" framing was never a spelling phenomenon — two capabilities produce two
budgets under any spelling or any key. The RFC's own §Security Considerations now
says exactly that: the exploit is **one allowance counted twice**, not two budgets
for one holder.

**Disposition: adopted in part, and the adoption is a gate on the migration.** The
re-key-by-capability-id is now in §Alternatives Considered as a **serious competing
design**, not a dismissal, and the spend ledger's obligations row says the phase
**evaluates it before migrating**. If the balance's key is the capability rather than
the identity, the split cannot happen and the migration is not needed. The ZK half of
the argument was already the RFC's obligation: the ZK mint derives the holder's
canonical DID from the holder's key.

The advocate's remaining point — that RFC-0873 Rule F8's obligation survives as a rule
the code follows, and that "a convention did not stop this once" does not imply every
protocol in the tree must change — is recorded in §Future Work as the **split** the
maintainer may take at Accept: the type discipline and the gate are cheap and land
first, the key-travel design is the expensive half.

### 2.4 Alternative 4 — assert the identity and make the assertion authoritative

**The advocate's verdict: worse, and dominated — with one structural observation that
stands.** The RFC's "derived identity" is not meaningfully different from "a signed
assertion over the key". The RFC's added value is not the proof mechanism; it is
(i) the **type discipline** — a DID that cannot be constructed from a string, so it
cannot contradict its key — and (ii) the **gate** that keeps new protocols from
re-introducing the pattern.

**Disposition: agreed, and stated in the RFC.** §Rationale now says it plainly: "the
proof is not the contribution; the type discipline and the gate are." Strip the proof
and this document is a type discipline plus a lint; strip the type discipline and it
is a proof, which checks possession and does not stop a string from being an
identity.

### 2.5 The advocate's surviving objection

> The RFC pays a tree-wide price to fix a hazard whose cheapest structural fix is to
> stop keying money by an unverifiable identity — a fix the RFC never lists — and
> whose stated economic justification is not actually a spelling phenomenon.

It survived scrutiny, and the RFC now answers it in three places rather than one: the
re-key alternative is listed and made a precondition of the ledger phase, the
economic claim is corrected to "one allowance counted twice", and the split is
available to the maintainer at Accept. What the advocate did **not** sustain is that
the type discipline and the gate are worth nothing — they are the half of the RFC
that costs least and protects the tree longest.

---

## 3. The findings, and where each one landed

| #     | finding                                                                   | severity | disposition                                                                                                                                          |
| ----- | ------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| R2-1  | the window is not implementable on borsh                                  | CRITICAL | **applied** — a new payload kind, not an additive field                                                                                              |
| R2-2  | "a named date" is named nowhere                                           | HIGH     | **applied** — 2027-03-01, an acceptance criterion and a gate criterion                                                                               |
| R2-3  | the one-shot migration cannot police the window; rollback is unbounded    | HIGH     | **partially applied** — the count guard is verified in the code and stated; the rollback's blast radius is stated; the version field is §Future Work |
| R2-4  | the RFC contradicts itself on whether the new node accepts an old payload | HIGH     | **applied** — a per-boundary table, and Rule G1 reconciled with the relaxation                                                                       |
| R2-5  | only the write API changes; the drain still takes a string                | HIGH     | **applied** — both APIs take the identity, and the drain's read-modify-write is named                                                                |
| R2-6  | the ledger API's cost, and what the storage layer receives                | MEDIUM   | **partially applied** — the error mapping is specified; the call-site budget is the phase's estimate                                                 |
| R2-7  | the mint path has no holder-signed artifact, and no requester             | HIGH     | **applied** — the requester is named, and the regression is recorded (Decision 8)                                                                    |
| R2-8  | `holder_pub` would leave the token internally inconsistent                | HIGH     | **applied as a rename** — `issuer_pub`/`issuer_sig`, with the consequence stated; the holder-signed alternative is in §Alternatives                  |
| R2-9  | the paid-query drain is not wired                                         | MEDIUM   | **applied** — the drain must be wired before TV-0975-5 can be claimed                                                                                |
| R2-10 | the gate misses a live asserted identity; one exemption is false          | HIGH     | **applied** — tuple structs are scanned, and the reason was corrected                                                                                |
| R2-11 | the `ask.rs` exemption's reasoning is false on both counts                | HIGH     | **applied** — the reason is corrected and the site became a migration site                                                                           |
| R2-12 | the baseline is an amnesty with no shrink enforcement                     | MEDIUM   | **applied** — append-restriction, amnesty records, stale entries fail                                                                                |
| R2-13 | the gate's heuristic is narrow in three ways                              | MEDIUM   | **partially applied** — names and wrappers widened, scope derived; the byte-representation gap is stated as a residual                               |
| R2-14 | the exemption key is (file, field)                                        | LOW      | **applied** — the key is (file, `Struct::field`)                                                                                                     |
| R2-15 | the obligations table omits a baseline entry                              | MEDIUM   | **applied** — the issuer node's issue request is added                                                                                               |
| R2-16 | the proof binds an epoch that neither protocol has                        | MEDIUM   | **applied** — the epoch is removed; the context is the request's digest                                                                              |
| R2-17 | the performance table was not updated for the possession precondition     | MEDIUM   | **applied** — the possession row, and the price stated in prose                                                                                      |
| R2-18 | no migration for capabilities minted under the signature spelling         | LOW      | **applied** — the token is one of the artifacts B5 classifies                                                                                        |
| R2-19 | the "only other identity type" claim is unverified                        | LOW      | **applied** — the claim was false; it is corrected to four types                                                                                     |
| P-1   | the revoke path has no caller check (parent pass)                         | HIGH     | **applied** — Rule G10, and the site became a migration site                                                                                         |
| P-2   | the exemption reasons were factually false (parent pass)                  | HIGH     | **applied** — both corrected against the code                                                                                                        |
| P-3   | the boundary table and the window's per-boundary behaviour (parent pass)  | HIGH     | **applied**                                                                                                                                          |
| P-4   | the tag alternative's re-signing cost (parent pass)                       | MEDIUM   | **applied**                                                                                                                                          |
| P-5   | the RFC's "one identity type" claim vs. the tree (parent pass)            | MEDIUM   | **applied**                                                                                                                                          |

**Nothing was declined outright.** Two findings were **corrected against the lens**:
R2-3's account of the migration (the code's guard is a row count, not a bare flag) and
R2-7's framing of the mint request (the issue is not only the missing requester but
that the token's "holder signature" is the issuer's). One finding was **declined on
the evidence**: R2-4's reconciliation demand is met by a table rather than by the
lens's proposed wording, and R2-3's proposed minimum-protocol-version rule was
declined, because it adds a field to every envelope to solve a problem the artifact's
count guard already solves.

---

## 4. The gate, after this round

The gate is the RFC's enforcement, so a gate that lies is worse than no gate. Three
of its claims were wrong and are now true:

- **It could not see a tuple struct.** Fixed — and the first thing it saw was a live
  asserted identity on the revocation request.
- **The exemption list said things the code does not do.** The registration
  exemption claimed the handler "derives the identity from that key and refuses a
  disagreement"; the handler derives nothing and compares nothing — the binding is
  the registry's write path, one layer down (`DidRegistry::register` refuses with
  `HashMismatch`). The settlement-envelope exemption claimed the envelope was "a
  signed artifact that cannot be re-signed"; the envelope carries **no signature
  field**, and its settlement hash **excludes** `holder_did` from the preimage, so
  nothing binds the holder to the settlement it names. Both reasons are corrected
  against the code.
- **The baseline could only grow.** `--write-baseline` absorbed any new finding
  silently, and a stale entry only printed a message. Now the baseline may only
  **shrink**: a new finding needs an **amnesty record** — file, finding, reason,
  reviewer, date — in the same file and the same discipline as an exemption, and a
  **stale** entry **fails** the build.

The gate's scope is now **derived from the workspace manifest** — its member globs and
its path dependencies — so a new member is scanned the day it lands. Its detection
widens: the tree's own string-carrying wrappers (`WireDid`, `Did`, `HolderDid`,
`OwnerDid`) are flagged, and the field-name set names an identity by the names a DID
takes when the field is not called one. A name that fits two meanings is **not** on
the list: `subject` is a claim's subject in the reputation anchor and a group title
in the WhatsApp adapter, and a name that cannot discriminate cannot be a signal.

**Verified, not asserted.** Three probes, each removed after it fired:

| probe                                                | expected | observed                                                             |
| ---------------------------------------------------- | -------- | -------------------------------------------------------------------- |
| a new `holder_did: String` on an input type          | exit 1   | exit 1, the finding named                                            |
| `--write-baseline` with a new finding and no amnesty | exit 1   | exit 1, **"REFUSING to widen the baseline"**, the baseline unchanged |
| a stale baseline entry                               | exit 1   | exit 1, the stale entry named                                        |

The gate's exemption list now carries **eight permanent exemptions** (two sanctioned
by an RFC rule — Rule G6's envelope, Rule G9's subjects — and six by a reviewed
reason) and **two amnesty records** for the migration sites. The baseline holds six
sites.

---

## 5. What is still open

- **The split.** Whether the type discipline and the gate become one RFC and the
  key-travel design another is a maintainer's call at Accept. The phase order already
  lands the cheap half first.
- **The delegation.** The holder can no longer be acted for. A delegation design —
  the holder signs once, the issuer mints under that grant — is its own RFC, and this
  one names the gap.
- **The wire's version field.** The window is policed by the payload kind and by
  deployment discipline, because a rollback is invisible to the wire. A version field
  would make the rollback the code's decision rather than the operator's; it costs a
  field in every envelope, and the tree has none.
- **The ledger's re-key.** The phase must evaluate it before migrating.
- **The gate's residual.** An identity held in bytes, in a map, or in a JSON value is
  invisible to the gate. The RFC states the residual instead of claiming the gate is
  complete.

---

## 6. What the round did not change

The round did not touch RFC-0873's two-form model, RFC-0874's discrimination
mechanism, or RFC-0009's algorithm registry. The amendment set is still stated once,
in one table, with replacement text, and it grew by one row's worth of content — the
RFC-0862 convention's abort-on-any-row rule, which is replaced by the same text the
RFC-0873 row states, so the two documents cannot drift apart.

---

## 7. Addendum — the window is withdrawn (RFC v0.4)

The record was written against a window: a one-release dual-shape period, a dated
retirement of the old payload kinds, a per-boundary relaxation table, a dual-write
risk with a named end, and a rollback analysis. **All of it is withdrawn**, on a fact
this round did not have in front of it: **the tree is pre-production.** There is no
deployment, no testnet, no generated DID, no stored DID, and no artifact holding an
identity. Nothing is owed a compatibility guarantee.

The correction is not that the round's findings were wrong. They were right, and most
of them are still right. What changed is the question they were answering.

**What the findings actually established, and what survives them.**

- The borsh constraint (R2-1) is a fact about the codec and it survives untouched:
  borsh cannot extend a struct in place. It was the premise of the window — the
  reason a new payload kind seemed necessary — and with no fleet there is no old node
  to fail the decode, so the lesson becomes a **forward-engineering note** rather than
  a mechanism: when a deployment exists, a shape change under a fleet gets a **new
  kind id**, and the kind is the version.
- The named date (R2-2) was the right instinct applied to a fleet that does not
  exist. It is withdrawn with the window. §Compatibility now carries the four things
  an RFC does instead: break cleanly, keep the wire discipline, record the guidance,
  and do not answer a deployment question early.
- The rollback analysis (R2-3) was the round's most careful piece of work, and it is
  now a **guidance paragraph**: a rollback is invisible to the wire, so the production
  answer will be a minimum version rule or a shape-version field, and the RFC that
  faces it will say which.
- The per-boundary relaxation table (R2-4) is withdrawn with the relaxation. Rule G1
  now holds on **every** path, including the ledger's write path: a request with no
  key is refused, and Rule G7's marking applies to a **stored row** the migration
  cannot canonicalize — a doubt about a stored row's spelling must not cost a holder
  a balance, and a doubt about a request is a request that is refused.
- The ledger's drain API (R2-5), the mint requester (R2-7), the token's rename
  (R2-8), the drain wiring (R2-9), the gate's blindness (R2-10, P-1), the false
  exemption reasons (R2-11, P-2), the baseline's append-restriction (R2-12), the
  gate's heuristic (R2-13), the exemption key (R2-14), the obligations table (R2-15),
  the epoch (R2-16), the performance table (R2-17), the token migration (R2-18) and
  the identity-type claim (R2-19) are **unaffected**. They were never about
  compatibility.

**The rule that came out of it.** `docs/BLUEPRINT.md` §Compatibility and §Consistency
Checklist now carry a **"Clean breaks"** row, and `CLAUDE.md` carries §The Tree Is
Pre-Production — No Backwards Compatibility, so the next RFC author meets the fact
before they design the window. The tree's own precedent was already there: the
capability bundle's V2 envelope was introduced and its V1 was deleted in the same
effort. The round reviewed a window that the tree's practice had never needed.

**What this round should have caught.** The lens was asked to review the RFC's
protocols and its window, and it reviewed the window as a **mechanism to be
corrected** — a missing date, a missing detection, a missing boundary rule — rather
than as a **question to be asked**. The finding that mattered most in this round was
not in either lens report: it came from the parent pass, and it was a _live defect_
the gate could not see. A review that had opened with "does this fleet exist?" would
have found it earlier and would not have spent its best effort on a retirement date.
That is the lesson the pre-production period is for, and it is written down where the
next round will meet it.

---

## 8. Addendum — the split (RFC-0976)

The devil's advocate's §7 asked for one change above all others: **split the RFC, and
land the cheap structural fix before the key-travel design.** The maintainer took that
decision after the second round closed, and the split is now made.

**RFC-0976 (Networking) — The Derived Identity — a DID that cannot be built from a
string** is the **substrate half**: the derived identity, the authenticated identity,
the key-holder proof over its DCS body, the canonical body, the unverified marker, the
`Option<WireDid>` amendment of `CapabilitySigner::did()` that retires the fallback DID,
and the **gate** with its exception list and its shrinking baseline. It changes no wire
payload.

**RFC-0975 (Networking) — The Key Travels — the protocols that carry the holder's
key** is the **protocol half**: the mint request, the paid-query payload, the
revocation request, the settlement envelope, the ledger's write and drain APIs, the
capability token's rename, the ZK public inputs, the vault's owner and the node
record's holder, plus the artifacts and the amendments. It requires RFC-0976.

**What moved where.**

| item                                                                                                                                                   | now lives in |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------ |
| The derived identity, the authenticated identity, the proof, the body, the marker                                                                      | RFC-0976     |
| The gate, its exception list, its baseline, the append-restriction                                                                                     | RFC-0976     |
| RFC-0873 §A1.1 (the fallback DID) and the non-32-byte-key audit row                                                                                    | RFC-0976     |
| Rules G1 to G9 (the identity substrate's rules)                                                                                                        | RFC-0976     |
| TV-0975-1 to -3, -6, -7, -8, -9 (now TV-0976-1 to -7)                                                                                                  | RFC-0976     |
| Phases `0976a` (the primitive), `0976b` (the gate), `0976c` (the marker)                                                                               | RFC-0976     |
| The obligations table, the protocol rules P1 to P3, the artifacts, the amendments to RFC-0873 F5/F8 and the migration mechanism, RFC-0862 and RFC-0957 | RFC-0975     |
| TV-0975-4 and -5 (now TV-0975-1 and -2)                                                                                                                | RFC-0975     |
| Phases `0975a` to `0975f`                                                                                                                              | RFC-0975     |

**Why this is not a retreat from the findings.** Nothing in the design changed: the
split moved text between two documents. Every finding in this record and in round 1
still stands, and the rules, amendments, vectors and phases it produced are all still
present — in one document or the other. What the split changes is the **price of the
first step**: RFC-0976's phases are a library and a lint, and they can be claimed,
scheduled and re-scoped without dragging the protocol migrations with them.

**And the window stays withdrawn.** The split does not reopen the compatibility
question: RFC-0976 §Compatibility and RFC-0975 §Compatibility both state the clean
break, and the forward-engineering guidance is written down in both.

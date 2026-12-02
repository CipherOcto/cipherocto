# RFC-0957-A2 — Revocation Authority and Revocation Convergence

## Status

**Draft (2026-12-01, A2.3).** Amendment to RFC-0957-A1 (the holder registry). The revocation record's canonical encoding has one home, in `crates/octo-protocol`, and the substrate reaches it. RFC-0977's Amendment 2 is applied: the record carries the revoker's canonical DID and public key, its identity is its content address, and the signature covers that address.

**Why it is a draft and not a mission:** the mechanism is implemented and
correct; the **authority** rule and the **propagation** rule are not written
down anywhere, and the substrate's own code says so. A revocation that no
peer can check is not a ledger fact, and a revoke that any caller may
invoke is not an authority. Both are specification gaps, and this document
is the specification.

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

This amendment gives a revocation two things it does not have today.

1. **An authority.** It states **who may revoke** a capability, and it
   makes the registry check it. Today the substrate's issuer node says so
   in its own documentation: "**Any caller that reaches this payload kind
   can revoke any capability this node knows** … **No RFC specifies who may
   invoke a revoke.**" (§3)
2. **A route.** It states that a revocation MUST travel to the peers that
   hold the record, as an **attributable** fact — signed by the revoker, and
   **terminal** in both directions of the sync. Today the peer sync is a
   stub that returns `Ok` and names an archived mission as its owner, and
   the gossip path cannot carry a _changed_ record at all. (§4, §5)

It also amends RFC-0957-A1's own goals **G4** (sync convergence) and **G5**
(cross-node verifiability), which are stated and unmet.

## Dependencies

**Requires:**

- RFC-0957-A1: Holder Registry + Catalog Storage (the `HolderRegistry`
  trait, the `HolderRecord`, and the revocation mechanism this amendment
  keeps)
- RFC-0871: Specialized Node Protocol Envelope (the envelope, and the
  authorization vector a revocation is carried in)
- RFC-0862: Writer Election + Bootstrap Integration (the peer set, and the
  sync the fan-out runs against)

**Optional:**

- RFC-0965: Capability Extension Format (the caveat vocabulary; this
  amendment allocates **no** caveat discriminator — see §3.3)

## Design Goals

| Goal                      | Target                                                                                       | Metric                                                                                   |
| ------------------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| **G1: Convergence**       | a revocation on node A is refused by node B's `lookup_active` within RFC-0957-A1 G4's window | N peers converge in ≤ 30s                                                                |
| **G2: Attribution**       | node B can say which node revoked the capability, and can check the claim                    | a revocation record carries the revoker's DID and a signature over it                    |
| **G3: Authority**         | a caller that is not the holder (and holds no revocation authority) cannot revoke            | a revoke request from an unauthorized signer is refused, and the capability stays active |
| **G4: Terminality**       | a revocation is never undone by a later record, in either direction of the sync              | a stale active record applied after a revocation does not clear it, and is refused       |
| **G5: Fail-closed apply** | a record a peer already holds is refused, unless it is an authenticated revocation           | the same record applied twice is refused the second time                                 |

## Motivation

### 1. The mechanism is right

RFC-0957-A1 specifies it and the substrate implements it: `revoke(cap_root_hash,
clock)` marks the record revoked and is idempotent; `lookup_active` refuses
a revoked record; the revocation is **terminal** — there is no un-revoke.
The issuer node's own handler says so:

> "**That is implemented and correct.**"

That part is not in question, and this amendment does not change it.

### 2. The propagation is not there

The registry's peer sync is a stub:

```rust
// crates/octo-ident-storage/src/holder_registry.rs
fn sync_peers(&self) -> Result<(), RegistryError> {
    // RFC-0862 sync. CipherOcto-side fan-out is owned by 0959-c / 0862 integration.
    // 0957-c ships the trait method; concrete impl is a stub that returns Ok.
    Ok(())
}
```

The comment names "0959-c / 0862 integration" as the owner. **0959-c is
archived and completed**, and there is no open mission named "the 0862
integration". So the stub points at a finished mission, and the fan-out it
describes has no live owner.

The consequence is not a missing convenience. RFC-0957-A1's own design
goals are unmet:

| goal                                  | what it says                                                             | today                                                         |
| ------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------- |
| **G4: Sync convergence**              | "Holder registry gossip converges across N peers in ≤ 30s"               | nothing converges: `sync_peers` returns `Ok` and does nothing |
| **G5: Cross-node mint verifiability** | "A capability token minted by node A is verifiable by node B after sync" | there is no sync to verify against                            |

### 3. The gossip path cannot carry a _changed_ record — and nothing runs it anyway

The trait's gossip methods apply a record by inserting it:

```rust
// crates/octo-cap-macaroon/src/holder_registry.rs
fn apply_gossip_record(&self, bytes: &[u8]) -> Result<(), RegistryError> {
    let record = HolderRecord::canonical_de(bytes)
        .map_err(|e| RegistryError::Storage(format!("canonical_de: {e}")))?;
    self.insert(record)
}
```

and `insert` is an insert — it fails on a primary-key collision. A
revocation is an **update** of the row that is already there, so it is
exactly the record the apply cannot carry: the peer holds the record, the
insert collides, and the update is dropped.

Two things about that, and the second is the important one:

- **No production code runs this path.** `apply_gossip_record` and
  `serialize_for_gossip` are called from the substrate's own cross-node
  gossip **test**, and from nowhere else. So "the gossip drops the
  revocation" describes a path that does not run: the live fact is that
  **no path propagates a revocation at all**.
- **An update path would be an unauthenticated write.** A `HolderRecord`
  carries no signature, no issuer and no authority field. If the apply
  became an update, **any peer could forge a revocation of any capability**
  and deny it everywhere. The apply needs _authentication_, not merely a
  narrower shape.

### 4. Nobody has said who may ask for a revocation

The substrate's issuer node has a `CAPABILITY_REVOKE` handler over the
mesh, and its own documentation is careful about what is missing:

> "**Authorization for the revoke itself is unspecified, not unimplemented.**
> … **Any caller that reaches this payload kind can revoke any capability
> this node knows.** The envelope's own signature and TTL are checked
> upstream in the dispatcher, but nothing ties the signer to the capability
> being revoked."
>
> "**No RFC specifies who may invoke a revoke.** There is no `Revocation`
> variant in `Caveat` (the enum is `#[non_exhaustive]` and has none), and no
> discriminator allocated for one."
>
> "So this is an unspecified security boundary rather than a missing
> feature, and closing it needs an RFC that allocates the caveat and states
> the rule. … Until it lands, the honest state is what this doc says:
> **revocation works, and it is not gated.**"

That last sentence is the whole of the problem. Revocation works, and it is
not gated.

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
> that minted it, as recorded in the holder record's `ask_id` chain. The
> registry MUST accept it.
>
> **Rule R3 (a delegate may revoke).** A revoke request MAY carry an
> authorization under a capability that carries a **revocation authority**
> (§3.3) naming the `cap_root_hash` being revoked. The registry MUST accept
> it, and MUST check that the authority's own caveats have not expired.
>
> **Rule R4 (nobody else).** A revoke request that satisfies none of R1, R2
> or R3 MUST be refused, and the capability MUST remain active. This is the
> rule that closes the boundary the issuer node's handler documents.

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
>     /// The capability being revoked — the registry's primary key.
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
> The record's identity is its **content address**:
>
> ```text
> event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))
> ```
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
> signature does not verify MUST be applied as an **unattributed**
> revocation — the capability is revoked, and the revoker is not reported —
> and MUST NOT be used to attribute a revocation to any holder or issuer. A
> peer MUST NOT re-derive the revoker's authority: Rules R1–R3 are evaluated
> by the writer.
>
> **The substrate's gate, and how the two answers meet.** RFC-0978's Rule
> R18 puts the signature check in the substrate's apply path, and the
> substrate **refuses** a row whose authority does not verify. A row refused
> there never reaches the registry, so through that gate the capability is
> not revoked at all — stricter than R7, and the opposite of what the
> wallet's own specification asks for.
>
> **The registry's rows therefore do not carry the substrate's `authority`
> column**, and the registry verifies the record **when it reads the row**:
> the record is rebuilt from the row, the row's key is checked against the
> record's content address, and the signature and the DID binding are
> checked. A row that fails the check keeps the capability revoked and is
> reported as unattributed — which is R7, exactly.
>
> The trade-off is stated rather than hidden: a writer that is not the
> registry can install a row the peer cannot attribute, and the peer refuses
> the capability rather than serve it. The writer is the authority
> (RFC-0977 Rule F4), so such a writer is outside the model; and the
> alternative — a substrate that refuses the row — is worse inside it,
> because it turns a revocation into a capability that is still active.
>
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
> event that fails R1, R2 or R3. A peer that applies the event MUST verify
> the signature over the record's canonical bytes, and MUST report the event
> as unattributed if the signature does not verify.
>
> The authority check is **not** re-derived by the peer, for two reasons the
> review found: the delegation's caveats may live in a row the peer does not
> hold, and the check would otherwise require a wall clock — and a wall
> clock in the apply path breaks the tree's determinism requirements
> (RFC-0977 §Determinism Requirements).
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
> `0x1A` is named in the substrate's own code as a _reserved_ value that
> some documents have treated as if it were allocated:
>
> > "**RFC-0965 does not mention revocation at all** — zero occurrences —
> > and discriminator `0x1A` is in its _reserved_ range, not allocated."
> > — `crates/octo-capability-issuer-node/src/handlers/revoke.rs`
>
> It is reserved, and this amendment allocates it — **here**, where the
> caveat is specified, and not in a code comment. An allocation that lives
> in a comment is an allocation two documents can make.

The caveat is **not** required for revocation to work: R1 and R2 carry the
common cases. It is required for a third party to revoke on a holder's
behalf, and it is the shape the issuer node's handler already gestures at.

### 3.4 The apply path

> **Rule R11 (the apply is fail-closed, with one authenticated exception).**
> The registry MUST treat a duplicate `event_id` as a **no-op**: the row is
> not written twice, the state is unchanged, and no error is returned. The
> paths that may add a revocation are the writer's `revoke`, and the
> application of a revocation event row.
>
> **Rule R12 (terminality, both directions).** A revocation is terminal.
> Applying a record that says a capability is **active** to a peer that
> holds it as **revoked** MUST be refused, and MUST NOT clear the
> revocation. Applying an active record to a peer that holds **no** record
> is refused as today (the primary key collides only if the record is
> present; a peer without the record does not accept an insert of a record
> it cannot authenticate).
>
> **Rule R13 (a sync never clears a revocation).** A start-up sync that
> pulls a stale copy of a revoked record MUST NOT resurrect it. R12 covers
> it: the stale record is an active record, and an active record cannot
> clear a revocation.

### 3.5 The fan-out

> **Rule R14 (the sync is implemented, or it says it is unowned).**
> The fan-out is the registry's own **row channel**: a revocation is a row,
> and the writer's WAL carries it to the peer set. While the row channel is
> not implemented for the registry's file, the stub MUST say so in a way that
> cannot be read as done, and **no propagation is claimed**.
>
> **Rule R15 (the fan-out carries revocations).** The channel carries
> revocation event rows — signed and attributable — and never bare holder
> records, which carry neither a signature nor an authority.
>
> **Rule R16 (the wallet node calls the sync it owns).** A node that holds
> the registry and serves requests against it MUST open the registry's file
> with the sync **when the row channel is implemented** (R14). Until then it
> MUST NOT serve authoritative answers (RFC-0977 Rule F7). This rule remains
> conditional on R14.

### 3.6 System architecture

```mermaid
graph TB
    A[CAPABILITY_REVOKE request] --> B[Rule R1/R2/R3: is the signer the holder, the issuer, or a delegate?]
    B -->|no| X[Refused - the capability stays active]
    B -->|yes| C[revoke: the record is marked revoked]
    C --> D[Rule R5/R6/R7: a signed RevocationRecord is produced]
    D --> E[Rule R14/R15: the sync fans it out to the peer set]
    E --> F[Rule R11/R12: the peer verifies it, applies it, and never lets it be cleared]
```

## 4. Adversary Analysis

**A1 — Forging a revocation.** A peer that holds no capability sends a
revocation event row revoking someone else's. R7 refuses to attribute it:
the signature does not verify under `revoker_pub`, and the peer cannot be
made to assert it.

**A2 — Revoking a capability you do not hold.** An attacker sends a
`CAPABILITY_REVOKE` request for a capability it does not hold. R1 and R8
refuse it, and the capability stays active — which is the point: the request
now carries a signed record, and the writer's authority check is a
precondition of the write.

**A3 — Clearing a revocation with a stale copy.** The attacker holds an
older, active copy of the holder record and replicates it. The holder row
carries no revocation state, so a stale holder row **cannot** clear a
revocation: the revocation is a row of its own, and it is never updated or
deleted.

**A4 — A start-up sync that resurrects a capability.** A node restarts and
syncs, pulling a stale active copy over its own revoked record. R13
covers it, and R16's conditional ordering means the sync is only called
once it is the real one.

**A5 — The same record applied twice.** The peer applies a revocation event
row it already holds. R11 makes it a no-op — the row is not written twice,
the state is unchanged, and no error is returned — so the apply stays
idempotent.

**A6 — A revocation that is authoritative but not attributable.** The
registry marks a capability revoked on a request whose signer is the
holder, and the record is not signed. Locally this is fine, but the record
cannot be propagated: R5 requires the signature, so the channel has nothing
to send, and the revocation stays local — the exact state this amendment
exists to end. The record is therefore produced at revoke time, not at sync
time.

**A8 — A plain holder record arriving from a peer.** The peer receives a
holder row that carries no signature and no authority. It is refused
outright: a holder row carries neither a signature nor an authority, so
there is nothing to attribute and nothing to apply.

**A7 — A delegate whose authority has expired.** A delegation's caveat
expires; a revoke signed under it arrives late. R3 requires the
authority's caveats to be checked, so an expired delegation refuses.

## 5. Acceptance Criteria

The first three are about propagation and authority, and they are
**one-sided**: a doc-only change does not satisfy them, because the point
of this amendment is that a revocation must reach a peer.

- [ ] **AC1 (G1).** **A revocation on node A reaches node B.** After the
      propagation, node B's `lookup_active` refuses the capability, and B
      holds the revocation event row. B's **holder record** no longer carries
      the revocation. Measured against RFC-0957-A1 §Design Goals **G4**'s
      metric — convergence across N peers in ≤ 30s.
- [ ] **AC2 (G2).** **The revocation is attributable.** Node B can say which
      node revoked the capability, and it can check the claim; a peer cannot
      forge a revocation of a capability it does not hold.
- [ ] **AC3 (G3).** **An unauthorized revoke is refused.** A revoke whose
      signer is neither the holder, nor the issuer, nor a delegate, leaves
      the capability **active**, and the registry holds no revocation for
      it.
- [ ] **AC4 (G4).** **The apply is idempotent, and terminality holds.** The
      same event applied twice leaves one row, the state unchanged, and no
      error; a stale holder row does not clear a revocation.
- [ ] **AC5 (G5).** A plain holder record from a peer is refused; a
      revocation event whose signature does not verify is applied as an
      unattributed revocation.
- [ ] **AC6 (R14, conditional).** _If the fan-out is not implemented in this
      change:_ the stub says so in a way that cannot be read as done — it
      names a live owner, or says it is unowned — and **no propagation is
      claimed**.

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

## 7. What this amendment does not change

- **The revocation mechanism.** `revoke` now takes a **signed revocation
  record**, and the authority check is a precondition of the write.
  `lookup_active` keeps refusing a revoked record.
- **The `HolderRecord` schema changes:** the `revoked_at_millis_unix` field
  is removed, and a revocation is a row in the registry's `revocation_events`
  table (RFC-0977 Amendment 1). The revocation record is a **separate**
  type, because a record that carries a revocation must carry a signature,
  and the holder record does not.
- **The caveat vocabulary's other variants.** Only one variant is added
  (§3.3), and the enum stays `#[non_exhaustive]`.
- **The settlement of a revoked capability.** RFC-0959's business.

## 8. Version History

| Version | Date       | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A2.3    | 2026-12-01 | **RFC-0977's Amendment 2 is applied.** The record carries the revoker's **canonical** DID and its **public key** — the signature form of the DID is not stored (RFC-0873 Rule F2) — and its identity is its **content address**: `event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))`. The signature covers the content address, and `record_unsigned` is the record's canonical encoding with the `signature` field **excluded** — not zeroed — so the address is not circular. The canonical encoding is the tree's canonical scheme (RFC-0126 Part 3), and the record no longer derives from borsh. R7 becomes "verify under `revoker_pub`, and an unverifiable record is applied as an **unattributed** revocation; the peer does not re-derive the authority". R8 says the authority check runs **at the writer**, and says why the peer does not re-derive it: a delegation's caveats may live in a row the peer does not hold, and the check would otherwise need a wall clock. R11 makes a duplicate `event_id` a no-op rather than a refusal. R14–R16 name the row channel as the fan-out. **One divergence is recorded**: the substrate's own gate (RFC-0978 Rule R18) refuses a row whose authority does not verify, so through the substrate the unattributed-apply path is unreachable; the substrate is stricter, and the divergence is recorded in `missions/archived/completed/0977a-the-authority.md`. |
| A2.2    | 2026-11-29 | **The bytes are pinned by a fixture both trees check.** One signed revocation record is committed as bytes (`tests/fixtures/revocation_tv_0957a2.hex`), and both sides check it: the tree asserts that these bytes are what a signed record encodes to, and the substrate asserts that its copy of the fixture is the bytes the shared crate publishes, that a row carrying them is accepted, and that a row carrying a tampered copy is refused. A change to the encoding now breaks both trees at once, and the fixture has to be regenerated on both sides deliberately. This is what makes "one home" a checkable claim rather than an assertion: two encodings would make the substrate refuse a genuine revocation, and the refusal would look exactly like a forgery. No design change to the authority rules.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A2.4    | 2026-12-02 | **RFC-0977's Amendment 5 is applied: the divergence is resolved.** Rule R7's two answers — the registry's "apply it unattributed" and the substrate's "refuse the row" — meet at one place. The registry's rows carry the record's **own fields** rather than the substrate's `authority` column, and the registry verifies them **when it reads the row**: the record is rebuilt from the row, the row's key is checked against the record's content address, and the signature and the DID binding are checked. A row that fails the check keeps the capability revoked and is reported as **unattributed** — which is R7. The substrate's gate is unchanged and is still stricter: a row refused there never reaches the registry, so the capability would not be revoked at the peer at all. The trade-off is stated in the amendment rather than hidden: a writer that is not the registry can install a row the peer cannot attribute, and the peer refuses the capability rather than serve it — and the writer is the authority (RFC-0977 Rule F4), so such a writer is outside the model.                                                                                                                                                                                                                                                                                                                                                      |
| A2.1    | 2026-11-29 | **The revocation record's canonical encoding gets one home, and the substrate reaches it.** The record moves from `crates/octo-cap-macaroon/src/revocation.rs` to `crates/octo-protocol/src/revocation.rs`, because the **substrate verifies these bytes**: a peer that computed them differently would compute a different content address for the same revocation and refuse it, and that failure looks exactly like a forgery. The holder registry's crate was not an option (it depends on the storage substrate, so a substrate depending on it would close a cycle), and the capability crate was not an option either (it carries the ZK library, and a database has no business inheriting it to check a signature). The substrate depends on `octo-protocol` by git, the way it depends on everything else the two trees share. The record gains a **content address** field, and Rule R6 now zeroes **two** derived slots — the signature and the address — because a derived value cannot live inside its own preimage. Rule R7 gains the second clause (the carried address must match the derived one) and says why the two clauses are not the same check: the carried address is not covered by the signature, it is covered by being derived from the bytes the signature does cover. No design change to the authority rules.                                                                                                          |
| A2      | 2026-11-27 | Initial draft of this amendment: the authority rules (R1–R4), the revocation record (R5–R8), the delegation caveat (R9–R10), the apply and terminality rules (R11–R13), and the fan-out rules (R14–R16).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

## 9. The ask this answers

The wallet's specification `a-revocation-must-reach-the-peers` (version
3.0, itself corrected by an adversarial review) made three asks and one
warning:

| the wallet's ask                                                                                   | this amendment                                                                                                                    |
| -------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| implement the peer sync, or say that it is unowned                                                 | **Rule R14** — implemented and measured against G4, or the stub says plainly that it is unowned and **no propagation is claimed** |
| say who may invoke a revoke                                                                        | **Rules R1–R4** — the holder, the issuer, or a delegate; nobody else                                                              |
| make a revocation travel as an authenticated fact                                                  | **Rules R5–R8** — a signed `RevocationRecord`, attributable and checkable                                                         |
| _warning:_ do not make the apply an unconditional upsert, and do not let a sync clear a revocation | **Rules R11–R13** — the apply stays fail-closed, and terminality holds in both directions of the sync                             |

The wallet's review had found that "gossip must carry an update" would be
an **unauthenticated write**, because a `HolderRecord` carries no
signature. This amendment does not make the apply an update: it adds a
**separate, signed type** for the revocation (Rule R5), and the apply path
accepts that type and refuses everything else (Rule R11).

## 10. Promotion Path

**Condition 1 — the RFC review.** This amendment changes a security
boundary in the direction of _more_ restriction (R4 refuses what is
accepted today), and it adds a wire type. It needs a multi-round
adversarial review of its own before acceptance.

**Condition 2 — the missions.** Acceptance creates missions for: the
authority check in the revoke handler and the registry; the
`RevocationRecord` type and its canonical encoding; the apply path with
terminality; the fan-out against RFC-0957-A1 G4's metric; and the
discriminator allocation in RFC-0965.

**Condition 3 — the wallet.** The wallet revokes in the registry and keeps
no list of its own, so nothing changes on the wallet's side. What changes
is that the wallet's revocation becomes a fact the wallet's peers can see.

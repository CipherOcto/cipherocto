# Key Travel Implementation Guide

How to carry the holder's key to the boundary that needs it: the mint request, the
paid-query payload, the revocation request, the settlement envelope, the artifacts'
write paths, and the amendments that go with them.

**The RFC:** `rfcs/draft/networking/0975-derived-identity-and-key-holder-proof.md` — The
Key Travels — the protocols that carry the holder's key.

**The missions:** `missions/deferred/0975a-mint-request-carries-the-holder-key.md`,
`missions/deferred/0975b-paid-query-payload-derives-the-ledger-holder.md`,
`missions/deferred/0975c-revocation-request-names-its-actor.md`,
`missions/deferred/0975d-settlement-envelope-binds-its-holder.md`,
`missions/deferred/0975e-artifacts-take-the-key.md` and
`missions/deferred/0975f-rfc-amendments.md`.

**Prerequisites:** RFC-0976's substrate — the derived identity, the proof and the gate.
See `docs/07-developers/derived-identity-implementation-guide.md`.

---

## The shape of the change

One sentence: **the key travels, and the identity is derived where it can be
verified.**

A protocol that acts for a party carries that party's public key and a key-holder
proof. The boundary derives the canonical DID from the key, verifies the proof for the
request's purpose and context, and stores the **derived** value. The asserted string, if
the protocol keeps one, becomes a display echo.

```rust
/// Resolve the actor from the key it carries, and prove possession.
fn resolve_actor(
    public_key: [u8; 32],
    purpose: ProofPurpose,
    context: &ProofContext,
    proof: &IdentityProof,
) -> Result<AuthenticatedIdentity, IdentityError> {
    // RFC-0976 B1 derives, RFC-0976 B3 verifies. The boundary does
    // neither step itself and cannot skip either.
    let identity = DerivedIdentity::from_public_key(public_key);
    identity.authenticate(purpose, context, proof)
}
```

The context is the digest of the request the proof authorizes, computed over that
request's fields **excluding the proof itself**. The proof therefore verifies against
exactly one request, and it expires when that request does.

---

## The wire shapes

### The mint request

**Today** (`crates/octo-wallet-node/src/handlers/mint.rs`):

```rust
pub struct MintRequest {
    /// Canonical DID of the holder (`did:octo:z<base58btc>`).
    pub holder_did: String,
    /// 32-byte capability root secret (random nonce per mint).
    pub capability: [u8; 32],
    pub payment_caveat: Option<octo_cap_macaroon::PaymentCaveat>,
}
```

**After**:

```rust
pub struct MintRequest {
    /// The holder's public key. The identity is derived from it.
    pub holder_public_key: [u8; 32],
    /// The holder's proof of possession, for this request.
    pub holder_proof: octo_ident::IdentityProof,
    /// Non-authoritative echo of the holder's DID (RFC-0976 Rule G5).
    pub holder_did: String,
    pub capability: [u8; 32],
    pub payment_caveat: Option<octo_cap_macaroon::PaymentCaveat>,
}
```

The handler derives, verifies, and writes the derived DID. It never stores the
asserted `holder_did`, and it refuses a request whose echo does not name the key — **by
key**, so the canonical form and the signature form are both accepted.

**There is no window.** The tree is pre-production: no deployment, no testnet, no
generated DID, no stored DID. The old shape is deleted with the change. See §The
window, which does not exist.

### The capability issue request

The same change in `crates/octo-capability-issuer-node/src/handlers/issue.rs`. The
issuer derives the holder's canonical DID from the request's key and **binds it in the
caveat chain** it mints the token with, so the token's chain commits to the holder's
identity.

### The capability token's rename

`crates/octo-cap-macaroon/src/token.rs` has a field named `holder_pub` that **holds the
issuer's key**: `CapabilityToken::mint` takes the issuer as its signer. The name is a
lie the type currently tells.

```rust
pub struct CapabilityToken {
    /// The ISSUER's public key. Renamed from `holder_pub`, which held
    /// the issuer's key all along.
    pub issuer_pub: Vec<u8>,
    /// The issuer's signature over the token's message.
    pub issuer_sig: Vec<u8>,
    /// The holder's canonical DID, bound in the caveat chain.
    pub holder_did: String,
}
```

The rename is **source-level**: borsh serializes positionally, so the bytes do not
move. The **contents** do change, because the issuer now derives the holder's DID and
binds it in the caveat chain.

**The consequence, stated rather than hidden: the token carries no holder key.** A
later path that needs the holder — the drain — carries the key itself. Do not go
looking for a holder key in the token.

### The paid-query payload

**Today** the paid-query handler takes the holder as an **out-of-band hint** rather
than from the payload, and it has **no production caller**:

```rust
// crates/octo-wallet-node/src/handlers/paid_query.rs
pub async fn handle_with_holder(
    &self,
    envelope: &NodeEnvelope,
    payload: &[u8],
    holder_did_hint: Option<&WireDid>,
) -> Result<...>
```

**After**, the payload carries the key and the proof, and the hint is gone. The handler
derives the holder from the key.

**The drain must be wired.** The live path that seeds a balance is the mint-time
`ledger.seed`; the drain has no production caller. A vector that asserts a property of
a path nobody calls asserts nothing, so the phase that changes the payload wires the
drain before `TV-0975-2` can be claimed.

### The revocation request

**Today** (`crates/octo-identity-resolver-node/src/handlers/registration.rs`):

```rust
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RevokeRequest(pub String);
```

No caller identity reaches the check. The handler parses the DID, the write coordinator
submits the hash, and the registry revokes the hash — so **any envelope the dispatcher
admits can revoke any DID the registry knows**.

**After**, the request carries the revoking party's key and a proof, and the boundary
refuses a revocation whose target is not the derived identity:

```rust
pub struct RevokeRequest {
    /// The revoking party's public key.
    pub revoker_public_key: [u8; 32],
    /// The revoking party's proof of possession, for this request.
    pub revoker_proof: octo_ident::IdentityProof,
    /// The identity to revoke — the subject, which must equal the derived one.
    pub target_did: String,
}
```

**Only the holder revokes its own identity.** The tree has no other revocation
authority, and RFC-0975 Rule P3 says so. A revocation of an identity the revoker does
not hold is an assertion, and the gate reports it.

This is the one site where the **subject and the actor are the same party**, and
confusing the two is how an assertion becomes a permission.

### The settlement envelope

`crates/quota-router-storage/src/ask.rs` names the holder it settles for, and **nothing
binds that name**: the envelope carries no signature field, and the settlement hash
**excludes** `holder_did` from the preimage. The field is an unbound asserted string on
a record the tree reads and writes.

**After**, the holder is written from a derived identity and **bound in the hash** — so
a record that names a holder it cannot derive is detectable rather than merely present.

A preimage change is a wire change for everything that computes it, and the tree has
more than one implementation of settlement hashing. **Find them all before the
change.**

---

## The ledger

`crates/quota-router-storage/src/stoolap_spend_ledger.rs` keys a prepaid balance by
`holder_did`, and **both** the write API and the drain API take that value as a
caller-supplied string. The drain is a read-modify-write, so it decides **which row is
charged** — changing only the write path would leave the charge decided by spelling.

```rust
pub fn upsert_holder_row(
    &self,
    authenticated: &AuthenticatedIdentity,   // the DERIVED identity
    capability: &[u8; 32],
    balance: u64,
) -> Result<(), SpendLedgerError>;

pub fn try_deduct(
    &self,
    authenticated: &AuthenticatedIdentity,   // the same identity the write path takes
    capability: &[u8; 32],
    cost: u64,
) -> Result<(), SpendLedgerError>;
```

A request with no key is refused with `IdentityError::NoKeySupplied`, and the refusal
is **not** reported as an unknown holder.

**The error mapping is a security property.** A proof failure on the ledger path is
`SpendLedgerError::ProofInvalid` and is **never** an unknown holder. The two are
different failures, and a mapping that turns every storage error into a lookup miss
hides the attack behind a miss.

### Evaluate the re-key first

Before writing any migration, evaluate the competing design: **re-key the ledger by the
capability id** (`macaroon_id`), keeping the holder DID as a label.

If the balance's key is the capability rather than the identity, the split cannot
happen and the migration is not needed. That is a legitimate outcome of the phase, not
a failure of it.

The economic claim, stated precisely, because it is easy to overstate: the exploit is
**one allowance counted twice**. Two capabilities produce two balances under any
spelling and under any key.

---

## The artifacts

| Artifact                                             | What changes                                                                                    |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `crates/octo-ident-storage/src/did_registry.rs`      | the write path takes the key, and binds the document to the derived identity                    |
| `crates/octo-vault/src/lib.rs`                       | the vault's owner is derived at the boundary; the primary key is written from the derived value |
| `crates/octo-network/src/specialized/node_record.rs` | the record's `holder_did` is the derived value                                                  |
| `crates/octo-cap-zk/src/lib.rs`                      | the public inputs carry the derived DID; the ZK mint derives it locally                         |

The vault's owner is a **subject of the record and the actor that created it**, so
Rule G1 applies to it — the record names the owner and the owner created it.

### The migration classification

There is no stored identity today, so the migration is inert. The classification is
decided now, so that the first data is handled by a rule:

| The stored row                             | The migration does                                    |
| ------------------------------------------ | ----------------------------------------------------- |
| the identity derives from an available key | **rewrite** it under the derived value                |
| the identity does not derive               | **mark** it, keep it, and report the balance it holds |
| the row cannot be **read**                 | **abort** the migration as a whole                    |

A doubt about a spelling must not strand every other row's migration, and it must not
cost a holder a balance. A migration that aborts leaves the artifact **unmigrated and
readable** in its pre-migration state, and the abort is reported.

---

## The amendments

The amendment set is stated **once**, in RFC-0975's §Status, with replacement text.

| amended                                    | what changes                                                        |
| ------------------------------------------ | ------------------------------------------------------------------- |
| RFC-0873 Rule F5                           | the deferral of the paid-query holder derivation is removed         |
| RFC-0873 Rule F8                           | the instruction gains the mechanism that now exists                 |
| RFC-0873 §Future Work FW-4                 | closed by this RFC                                                  |
| RFC-0873 §Data Migration Mechanism, item 5 | a row that cannot canonicalize is marked, not fatal                 |
| RFC-0862 §No-DID-validation convention     | the holder column is derived; the abort-on-any-row rule is replaced |
| RFC-0957 §Mint                             | the mint request carries the key and the proof                      |

**RFC-0873 §A1.1 is not amended here.** The fallback DID is the substrate's business,
and **RFC-0976 amends it** with the `CapabilitySigner::did()` change. RFC-0874 and
RFC-0009 are not amended at all.

The RFC-0862 row **refers** to the RFC-0873 row's replacement text rather than
repeating it, so the two documents cannot drift apart. Do not repeat it in the applied
amendment either: state it once.

---

## The window, which does not exist

The tree is **pre-production**: no deployment, no testnet, no generated DID, no stored
DID, and no artifact holding an identity. Nothing is owed a compatibility guarantee.

So:

- **Break cleanly.** The shape changes and the old shape is deleted in the same change.
- **No window, no dual-write period, no dated retirement, no rollback analysis.** Those
  are the right answers to a deployment question, asked before the deployment exists.
- **Keep the wire discipline.** A payload kind identifies a message type. When a
  deployment exists and a shape must change under a fleet, the shape change gets a
  **new kind id** — the kind is the version — and the rollout is chosen then, by the
  RFC that introduces it.

What the production scenario will need is written down as **guidance** in RFC-0975's
§Compatibility, and it is implemented by the RFC that faces the deployment.

---

## The test vectors

| Vector      | What it pins                                                                                   |
| ----------- | ---------------------------------------------------------------------------------------------- |
| `TV-0975-1` | a request whose asserted identity disagrees is refused, and the asserted value is never stored |
| `TV-0975-2` | the paid-query payload derives the ledger's holder, and the row's balance is spendable         |

`TV-0975-2`'s second half **cannot be claimed until the drain path is wired**.

---

## What must not happen

**Do not make the proof optional.** Possession is a **precondition**. An optional proof
proves nothing, and the thing this family exists to remove is a boundary that stores an
identity it cannot check.

**Do not keep the holder's key out of the request and call the derivation a
derivation.** A boundary cannot derive an identity it has no key for.

**Do not change only the write path.** The drain decides which row is charged.

**Do not destroy a row that does not derive.** Mark it, keep it, report the balance.

**Do not treat a subject as an actor.** A lookup's target is a subject. The identity
that revokes itself is the actor, and the two are not interchangeable.

**Do not quietly skip the third-party-mint problem.** Requiring possession means a
holder can no longer be acted for. That regression is real, it is recorded in RFC-0975
§Adversary Analysis, and its fix — a delegation — is another RFC. Do not paper over it
by making the proof optional on that path.

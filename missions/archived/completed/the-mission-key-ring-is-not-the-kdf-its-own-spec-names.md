---
name: the-mission-key-ring-is-not-the-kdf-its-own-spec-names
description: "CLOSED — the fix landed and nothing remains open. The RFC-0853 §1.1 primitive now lives in crates/cipherocto-hkdf-blake3, a Layer A crate below octo-ident, octo-sync and octo-network; octo_network::ocrypt::hkdf_blake3 delegates to it, MissionKeyRing::derive calls it, and pinned vectors reproduce with an independent implementation. RFC-0979's R5 was amended to name the primitive's Layer A home and the derivation's home separately. The §Correction section records the verification. Original finding: octo-sync's MissionKeyRing derived its two keys with a hand-rolled two-stage BLAKE3 chain rather than the RFC-0853 §1.1 HKDF-BLAKE3 primitive its doc comment, RFC-0862 and its own archived mission 0862d all named; for mission_root_key = 0x42×32 and mission_id = 0x11×32 the ring's transport_key was 76b5a1ff…937d while the normative derivation gave e44831c5…2fd0. The fix was structural: octo-sync is a leaf workspace that cannot depend on octo-network, and no crate existed that octo-ident, octo-sync and octo-network could all depend on to host the primitive."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0853
    - RFC-0862
    - RFC-0858
---

# Mission `the-mission-key-ring-is-not-the-kdf-its-own-spec-names` v1.0

## Status

**Closed 2026-12-18.** The fix landed and RFC-0979's R5 amendment landed with
it; §Correction is the current account and records that nothing in this mission
remains open. The historical paragraphs below are retained as the record of
what was open when the mission was filed.

> **Read §Correction before this section.** The paragraph below was true when
> it was written and its one open item has since landed; §Correction records
> that and is the current account.

**Landed, except the RFC-0979 amendment.** The primitive now lives in
`crates/cipherocto-hkdf-blake3` — a Layer A crate, below `octo-ident`,
`octo-sync` and `octo-network` alike. `octo_network::ocrypt::hkdf_blake3`
delegates to it and keeps its signature, so none of that crate's callers
changed. `MissionKeyRing::derive` calls it, and both are pinned by vectors
computed with an independent implementation (the Python `blake3` package)
rather than by the code against itself.

The measured values above are the ones the fixed code now produces, and the
key ring's own test asserts them.

Still open: RFC-0979's R5 names "the identity substrate" as the derivation's
home, which the dependency graph can now reach — so R5 needs amending to say
where the primitive lives rather than where the derivation lives.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `octo-sync/src/keyring.rs`, the new Layer A crate, and
RFC-0979 at `8bd26ef43`.

**Claims that no longer hold.**

- "`MissionKeyRing::derive` does not call HKDF-BLAKE3. It runs a hand-rolled
  two-stage BLAKE3 chain." It now makes one call into the RFC-0853 §1.1
  primitive: `octo-sync/src/keyring.rs:106-123`,
  `cipherocto_hkdf_blake3::hkdf_blake3(b"sync:v1", mission_root_key, &mission_id, &mut okm)`,
  splitting the 64-byte OKM into `transport_key` and `execution_key`.
- "no crate exists that `octo-ident`, `octo-sync` and `octo-network` can all
  depend on." `crates/cipherocto-hkdf-blake3` exists; `octo-sync/Cargo.toml:57`
  depends on it, and `octo_network::ocrypt::hkdf_blake3` delegates to it while
  keeping its signature (`crates/octo-network/src/ocrypt/mod.rs:56-62`).
- "the ring's `transport_key` is `76b5a1ff…937d`, while the normative derivation
  gives `e44831c5…2fd0`." The normative value is now the one produced and
  asserted: `octo-sync/src/keyring.rs:288-293`.

**The Status's one open item has also landed, which the Status does not record.**
"Still open: RFC-0979's R5 names 'the identity substrate' as the derivation's
home." RFC-0979's R5 has been amended (the revision has moved well past v0.3.0 since):
§Requirements R5 now names the primitive's Layer A home and the derivation's
home **separately**, and the v0.3.0 version-history row records the amendment
and its reason. (This correction cited both by line number when it was written;
line numbers drift, so they are named by section and by version row here.)

**What remains open.** Nothing I can find in the tree. If something else is
still owed, it is not recorded in this file.

**Not verified.** I did not recompute the vectors with an independent
implementation, so "pinned by vectors computed with the Python `blake3` package"
is read from the file.

**That item is now closed (2026-12-09).** The construction was re-implemented
from RFC-0853 §1.1's text — salt padded with `0x00` to 32 bytes, `prk =
BLAKE3-keyed(salt_key, ikm)`, `T(i) = BLAKE3-keyed(prk, info || byte(i))`
concatenated and truncated — over the Python `blake3` package, which shares no
code with the tree. All three pinned vectors reproduce byte for byte:

| Vector                                                    | Recomputed      | Matches the pin |
| --------------------------------------------------------- | --------------- | --------------- |
| `transport_key` for `("sync:v1", 0x42×32, 0x11×32)`       | `e44831c5…2fd0` | yes             |
| `execution_key` for the same inputs                       | `7f19c968…ff8d` | yes             |
| `("cipherocto/test/salt", 0x42×32, "vector-1", 32 bytes)` | `76a5ab54…d7ce` | yes             |

So the claim that the derivation is pinned by an independent implementation is
now measured rather than read from a doc comment, and the two keys the key ring
publishes are the normative RFC-0853 §1.1 output. Nothing in this mission
remains open.

## The finding

`octo_sync::keyring::MissionKeyRing::derive` does not call HKDF-BLAKE3. It runs
a hand-rolled two-stage BLAKE3 chain:

```rust
// Extract: PRK = BLAKE3(salt="sync:v1", ikm=mission_id, 0x00)
// (The 0x00 byte is the HKDF "info" prefix; in our simple
// implementation we omit it for clarity.)
let mut prk_hasher = Hasher::new();          // <- unkeyed
prk_hasher.update(b"sync:v1");
prk_hasher.update(&mission_id);
let prk = *prk_hasher.finalize().as_bytes();

// Expand: OKM = BLAKE3-keyed(PRK, mission_root_key || 0x01) || ...
```

RFC-0853 §1.1, as amended in v1.2.0, pins the normative construction:

```text
salt_key = salt padded with 0x00 to 32 bytes (truncated to 32 if longer)
prk      = BLAKE3-keyed(salt_key, ikm)                  -- 32 bytes
T(1)     = BLAKE3-keyed(prk, info || 0x01)              -- XOF stream
output   = first `length` bytes of T(1) || T(2) || ...  -- truncated
```

Three differences, each of which changes every derived byte:

1. **The extract is unkeyed.** The normative extract is BLAKE3's **keyed** mode
   over `ikm` with the salt as the key. The code hashes salt ‖ mission_id with
   an ordinary hasher, so the salt is not a key and `mission_root_key` does not
   enter the extract at all.
2. **The roles are swapped.** The normative call is
   `hkdf_blake3(salt="sync:v1", ikm=mission_root_key, info=mission_id)`. The
   code feeds `mission_id` where `ikm` belongs and `mission_root_key` where
   `info` belongs.
3. **The salt is not padded or truncated.** The code concatenates a 7-byte salt;
   the normative rule pads to 32 bytes.

The doc comment on `derive` states the normative call —
`HKDF-BLAKE3(salt="sync:v1", ikm=mission_root_key, info=mission_id)` — and the
code implements something else. The inline comment says "This matches the
cipherocto convention"; it does not.

### Measured

A probe re-implemented the normative construction in a test and compared. For
`mission_root_key = [0x42; 32]` and `mission_id = [0x11; 32]`:

| Derivation                             | `transport_key`                                                    |
| -------------------------------------- | ------------------------------------------------------------------ |
| RFC-0853 §1.1 (`octo_network::ocrypt`) | `e44831c527e5f8668bc2fa53a46922cc299d7ee483ca6868f35a2b35da442fd0` |
| `MissionKeyRing::derive`               | `76b5a1ffb18a67b02c0abaeb9fc75fbfd7ab4523af39abc6073aa4de3992937d` |

The probe was removed after it ran; it was a measurement, not a second
implementation.

### This deviates from its own mission, not from a design choice

Archived mission `0862d-ocrypt-mission-key-ring` states the acceptance
criterion:

> The HKDF call uses `octo_network::ocrypt::hkdf_blake3(salt="sync:v1",
ikm=mission_root_key, info=mission_id)` (the cipherocto convention; salt is
> `"sync:v1"`, info is `mission_id`)

and its design sketch calls exactly that. The shipped code calls neither the
sketch nor the criterion. The same mission is marked archived, so nothing is
still tracking the gap.

## Why it matters

`transport_key` is not a local detail:

- `SyncSessionManager::new` installs it as the adapter's **entry-integrity key**
  (`adapter.set_integrity_key(*keyring.transport_key())`), which authenticates
  the WAL entries a node serves and applies.
- `KeyRing::summary_hmac` uses it to authenticate `SyncSummary.hmac`.

Two nodes running this same code agree with each other, so the tree's own tests
pass. A peer implementing RFC-0853 §1.1 — or RFC-0858, which pins the same
primitive and whose labels are derived through it — derives a **different** key
and cannot verify anything this node serves, and this node cannot verify
anything it serves. RFC-0853 §1.1 says of the substituted construction that
"every onion layer fails to open"; the same reasoning applies here.

It also means RFC-0979's R5 cannot be satisfied by copying the primitive into
the identity substrate, because `octo-ident` is below both `octo-network` and
`octo-sync` and cannot depend on either.

## The structural fact underneath

`octo_network::ocrypt::hkdf_blake3` is the one correct implementation, and it
sits in `octo-network` — a Layer C crate that depends on `octo-ident`.

- `octo-sync` **cannot** depend on `octo-network`: it is a leaf workspace whose
  whole purpose is to break the cycle between the cipherocto workspace and the
  Stoolap fork.
- `octo-ident` **cannot** depend on `octo-network` either — the arrow points the
  other way, and `octo-protocol` re-exports `octo_ident::WireDid`.
- No crate in the tree sits below all three. `octo-algo-ed25519` and
  `octo-algo-stark-schnorr` are per-algorithm Layer E extensions depending on
  Layer B, not a Layer A crypto home, and `octo-protocol` is above `octo-ident`.

So the primitive has no legal home that all three callers can reach, and the
hand-rolled chain in `octo-sync` is what a developer reaches for when the real
one is unreachable. That is the root cause; the key ring is its symptom.

## Scope

1. Decide where the RFC-0853 §1.1 primitive lives, so `octo-network`,
   `octo-sync` and `octo-ident` can all reach **one** implementation. The layer
   model says Layer A owns crypto primitives; whether that is a new crate or an
   existing one is the decision.
2. Move the implementation there, and leave `octo_network::ocrypt::hkdf_blake3`
   as a re-export so the crate's existing callers do not change.
3. Replace `MissionKeyRing::derive`'s chain with a call to it, and correct the
   doc comment and the inline comment that describe the call.
4. Pin the derivation with a byte-exact vector, so a second divergence cannot
   land silently. A derivation whose only evidence is a determinism test is one
   that passes while disagreeing with the spec — which is what happened here.
5. Amend RFC-0979's R5, which requires the derivation to live "in the identity
   substrate" and therefore cannot be satisfied while the primitive has no home
   below `octo-ident`.

## Acceptance criteria

- `MissionKeyRing::derive` produces exactly the RFC-0853 §1.1 output for the
  same `(salt, ikm, info, length)`, asserted against a pinned vector.
- One implementation of HKDF-BLAKE3 exists in the tree, and `octo-sync` reaches
  it rather than carrying its own.
- `octo_network::ocrypt::hkdf_blake3` still resolves for its existing callers.
- The doc comment on `derive` and the code agree, and no comment claims a
  convention the code does not follow.
- RFC-0979's R5 names a home the dependency graph can actually reach.

## Why this is filed rather than fixed in passing

The fix is a change to a live key-derivation path, and it moves a crypto
primitive between crates. Step 1 is a structural decision about where Layer A
crypto lives in a tree with ninety-seven crates, and step 2 touches every
`octo-network` caller of the primitive. Doing that as a side effect of an
identity-derivation mission would bury a key-derivation change inside an
unrelated commit, which is exactly how the divergence landed in the first
place: `0862d` shipped a simplification its own acceptance criteria forbade,
and nothing caught it because the tests assert determinism rather than
agreement with the spec.

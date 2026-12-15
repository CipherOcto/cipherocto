---
name: 0137-a-the-registry-accepts-a-placeholder-pair-no-write-path-produces
description: RFC-0873 Rule F7 / A5 required a registry write to verify mint(public_key).hash == canonical_hash and, as a second accepted pair, public_key == canonical_hash, RFC-0010's cutover placeholder. RFC-0137's in-place amendment (2026-12-15) removed the second pair from RFC-0873, so the rule now requires only the mint pair. The predicate that implements the rule before that removal, hash_key_pair_is_consistent, still accepts both, and its own comment and the deleted RFC-0873 text said the identity resolver node's registration path still produced the placeholder shape. The registration path derives the row's key from the key and refuses a document whose key derives a different hash, and the predicate has no caller in the tree, so the second pair is accepted for a shape no write path produces.
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-15T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0137
    - RFC-0873
---

# Mission: 0137-a — The Registry Accepts a Placeholder Pair No Write Path Produces

## Status

Open. Filed from the site RFC-0137 §Conformance names and leaves to a mission.

## RFC

RFC-0873 (Networking): DID String Forms — **Rule F7 and §A5**, which specifies the
registry write check. RFC-0137 (Process): The Canonical OctoID DID Wire Form
(Amendment) — §Conformance names the site. RFC-0975 Rule G1 — the write path
takes the key and derives the row's key from it.

## Dependencies

- RFC-0137 (Draft): §Conformance names the acceptance site, §Statements corrected in
  place records RFC-0873 among the eleven documents that stated the payload.
- RFC-0873 (Accepted): §A5 is the rule this predicate implements; its amended
  text (v1.14, 2026-12-15) requires only the mint pair, so the code changes next.
- RFC-0975 Rule G1: the write path derives the row's key from the key, which is
  why the placeholder shape is no longer produced.

## Summary

### The predicate

`crates/octo-ident/src/registry.rs:141-144`:

```rust
pub fn hash_key_pair_is_consistent(canonical_hash: &[u8; 32], public_key: &[u8; 32]) -> bool {
    use crate::DidCodec;
    canonical_hash == public_key || crate::CanonicalCodec::mint(public_key).hash == *canonical_hash
}
```

It accepts two pairs: the mint of the key, and the key field carrying the hash
itself — RFC-0010's cutover placeholder.

### Four measurements

**1. The second pair was required by an Accepted RFC, and the RFC amendment
landed on 2026-12-15.** RFC-0873 §A5 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:508-515`)
now requires only:

```text
a registry that stores both a canonical hash and a public key MUST verify:
    mint(public_key).hash == stored_hash
```

and Rule F7 (`:610-613`) states the same check. RFC-0137 §Statements corrected
in place removed the second accepted pair — `public_key == stored_hash`, RFC-0010's
cutover placeholder — and the sentences that said the identity resolver node's
registration path still produced it (RFC-0873 v1.14). The code predicate below
still accepts it.

**2. The registration path does not produce that shape.**
`crates/octo-identity-resolver-node/src/handlers/registration.rs:288-297` derives
the hash from the document's key and refuses the request when `derived_hash !=
raw.hash`. The write paths go further and take the key only:
`crates/octo-ident-storage/src/did_registry.rs` and
`crates/octo-ident/src/in_memory_did_registry.rs` each refuse a document whose
key differs from the key passed, then derive the row's key with
`canonical_hash_for_key`.

**3. The predicate has no caller.** A search of `crates/` for
`hash_key_pair_is_consistent` returns only its definition, and no test in the
tree calls it.

**4. Its comments repeat the same stale claim.** `crates/octo-ident/src/registry.rs`
says "The other accepted shape is RFC-0010's cutover placeholder" at `:122-124`,
"which the identity resolver node's registration path still produces" at
`:133-139`, and "**The placeholder exception.** … it stays accepted" in the
trait's `register` doc at `:196-202`.

So the tree accepts a second spelling for a shape no write path produces, in the
one predicate RFC-0873 A5 says implements the rule. RFC-0137 §Conformance states
the consequence: the tree "is conformant in what it mints and not yet conformant
in what it accepts."

## Acceptance Criteria

- [x] RFC-0873 §A5 no longer accepts `public_key == stored_hash`, and the two sentences that say a registration path still produces that shape are gone (RFC-0137 in-place amendment, 2026-12-15).
- [ ] `hash_key_pair_is_consistent` accepts exactly `mint(public_key).hash == canonical_hash`; the placeholder branch is gone.
- [ ] No comment in `crates/octo-ident/src/registry.rs` still says the placeholder is accepted or produced.
- [ ] A test accepts the mint pair and a test refuses the placeholder pair, mutation-verified: restoring the `canonical_hash == public_key` branch turns the refusal test red.
- [ ] `cargo test -p octo-ident` and `cargo test -p octo-ident-storage` pass.

## Must Not Happen

Keeping the placeholder branch because a stored row written before the cutover
may carry the shape. RFC-0873 A5 is the **write** check, stored rows are rewritten
by the migration, and the predicate has no caller to protect.

## Notes

The RFC-0873 amendment is the rule half and landed in place on 2026-12-15 with
RFC-0137's correction of the eleven documents §Statements corrected in place
names, RFC-0873 among them (v1.14). The code half is this mission. RFC-0137
§Conformance names this mission as the one that closes the acceptance site.

# Mission: 0851 Endpoint Hash Is Not Derived From The Domain

> RFC-0851 §14 specifies that an endpoint's `endpoint_hash` is derived from that
> domain's `BroadcastDomainId`. The implementation hashes the **adapter name**
> instead, so every node running the same adapter emits a byte-identical value.

## Status

Open

## RFC

RFC-0851 (Networking): Gateway Discovery Protocol — **§14** (the endpoint
retention rule that reads `endpoint_hash` as a per-domain value), and RFC-0850
(Networking): Deterministic Overlay Transport — the `OverlayEndpoint` type.

## Dependencies

None blocking. Independent of the addressing decision it is often discussed
beside; that decision is owned elsewhere.

## Summary

### What the spec says

RFC-0851 §14 retains an endpoint entry by comparing its `endpoint_hash` against
a domain's hash:

> whose `endpoint_hash` was derived from that domain's `BroadcastDomainId`

`rfcs/accepted/networking/0851-gateway-discovery-protocol.md:458`, with the
retention rule at `:463`:

```rust
entry.endpoints.retain(|ep| ep.endpoint_hash != domain_hash(domain));
```

Both lines only make sense if `endpoint_hash` is a **per-domain** value: a
retention rule that compares it to `domain_hash(domain)` is comparing a value to
itself otherwise.

### What the code does

The only derivation in the tree is over the sender's name:

```rust
for name in transport.healthy_transports() {
    let transport_type = name_to_transport_type(&name);
    let endpoint_hash = blake3::hash(name.as_bytes()).into();
```

`octo-transport/src/discovery.rs:83-87`. The hashed input is
`NetworkSender::name()` (`octo-transport/src/node_transport.rs:462-468`), which
is a literal such as `"telegram"` or `"tcp"` — the same string on every node that
runs that adapter.

Measured properties of the value as implemented:

- **No node identity is an input.** No peer id, no DID, no public key, no
  per-node secret. `self.identity` is in scope in the same function and is used
  for `gateway_id` at `:127`, but not here.
- **No salt and no key.** `blake3::hash` is unkeyed.
- **Time-invariant.** `current_epoch` is a parameter of `build_advertisement`
  and is used for `logical_timestamp`, but is not an input to the hash.
- **Therefore collisions are total, not probabilistic.** Two nodes advertising
  the same adapter set produce byte-identical `endpoint_hash` vectors. The value
  is a label, not a discriminator, and it is invertible by brute force over the
  adapter-name literals.

`git log -L 83,92:octo-transport/src/discovery.rs` returns a single commit
(`a689a9b33`), so the derivation has never been changed. A later fix
(`3d2ca59f7`, TCP and UDP advertisements carrying a real transport type) touched
only `name_to_transport_type`, never this line.

### Why this matters beyond the divergence

The value as implemented cannot serve as a lookup key and hides nothing, which
is the measured basis for rejecting one of the candidate addressing schemes. That
rejection stands on its own — this mission does not reopen it.

What this mission records is the *other* direction: the RFC already specifies a
per-domain derivation, and the code does something else. Deriving `endpoint_hash`
from `BroadcastDomainId.domain_hash` — which is
`BLAKE3-256(normalized_platform_id)` with a platform-type prefix
(`crates/octo-network/src/dot/domain.rs:127-140`) — would satisfy RFC-0851 §14 as
written **and** make the field per-endpoint rather than per-adapter.

### What is not established

Whether a domain's normalized platform id is in practice **node-identifying** —
for example whether a Telegram chat id belongs to one node — was not measured.
That determines whether the spec-conformant derivation would actually be a usable
lookup key or merely a different constant, and it is the decisive question this
mission exists to answer.

## Acceptance Criteria

- [ ] `BroadcastDomainId`'s platform-id semantics are measured per carrier: is a
      domain's id node-identifying, node-shared, or global? The answer decides
      whether the spec-conformant derivation is useful or merely conformant.
- [ ] Either `endpoint_hash` is derived from the domain's `BroadcastDomainId` as
      RFC-0851 §14 specifies, or the RFC is amended to describe what the field
      actually is. A retention rule comparing a field to a value it was never
      derived from is a defect whichever side moves.
- [ ] A test pins the derivation's input, so a future change to it is visible
      rather than silent.
- [ ] If the derivation changes, RFC-0851 §14's retention rule is re-read against
      the new value: a rule that assumed per-domain identity may not survive a
      per-adapter one, or vice versa.

## Must Not Happen

- **Do not change the derivation without measuring the domain-id semantics
  first.** A field that is a per-adapter constant today could become a
  per-domain constant, which would satisfy the spec and still be unusable as a
  lookup key.
- **Do not treat this as a reason to reopen the addressing decision.** That
  decision's rejection of resolving `endpoint_hash` out of band rests on the
  measured absence of per-node information, which is true of the current
  derivation and is not this mission's subject.
- **Do not add a resolver.** Nothing in the tree reads `endpoint_hash` and
  produces an address; a resolver built against an unimplemented derivation would
  be unreachable code.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Every occurrence of `endpoint_hash` in the tree was swept (29 across 12 files,
excluding build artifacts and worktrees). The definition site
(`crates/octo-network/src/gdp/overlay_endpoint.rs:11-25`) takes the value as a
constructor parameter and derives nothing; `octo-transport/src/discovery.rs:85`
is the only derivation; the remaining occurrences are consumption, zero-filled
test literals, or spec text. RFC-0851 §14's two lines were read directly.

### Relationship to the addressing decision

The addressing question — cleartext address, resolved `endpoint_hash`, or route —
is a human decision recorded in the plan, and this mission does not pre-empt it.
The two meet at one point: if the derivation is corrected to be per-domain and a
domain id turns out to be node-identifying, the field's measured properties
change, and whoever owns that decision should be told.

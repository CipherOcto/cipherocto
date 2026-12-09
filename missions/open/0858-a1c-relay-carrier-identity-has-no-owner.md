# Mission: 0858 A1c, the Relay's Outgoing Carrier Frame, Has No Owner

> A relay forwarding a peeled hop builds a `SendContext` that **claims the
> next hop's identity** and zeroes `origin_gateway`. Every adapter refuses a
> frame whose `source_peer` it cannot verify against the frame's own key, so
> the only implementable shape is a per-route ephemeral key — and the design
> plan that reached that conclusion states plainly that **`0858c` does not own
> it**, that **RFC-0858 never mentions `source_peer`**, and that **"A1c needs
> a new owner and is a human decision."** It is latent today because
> `forward_hop` has no non-test caller.

## Status

Open

## RFC

RFC-0858 (Networking): Onion Relay Routing — **§3.2** (the relay's
forwarding procedure, which the bridge implements) and §2.7.1/§2.3 (what a
relay may learn). RFC-0850 (Networking): Deterministic Overlay Transport —
**§3.3** (`DeterministicEnvelope`, whose `source_peer` field is what the
relay is claiming).

## Dependencies

Blocks the forward half of the relay path. The plan records it as a
prerequisite: "**E1b — the forward half.** Blocked on **A1c**, because every
adapter refuses a frame whose `source_peer` it cannot verify against the
frame's own key"
(`docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:547-549`).

## Summary

### The defect

`OrrTransportBridge::forward_hop` builds its send context as:

```rust
let ctx = SendContext {
    mission_id: *mission_id,
    priority: 1,
    source_peer: peeled.next_gateway,
    origin_gateway: [0u8; 32],
};
```

`octo-transport/src/orr_bridge.rs:146-151`, dispatched at `:152-154`.
`SendContext.source_peer` is documented as "Source peer public key
(identifies the sending node)" (`octo-transport/src/sender.rs:10-11`). So a
relay emits a frame asserting that **the next hop** sent it, and that no
gateway originated it.

The plan records this as a live defect:

> **F13** — `forward_hop` builds `SendContext { source_peer: peeled.next_gateway, origin_gateway: [0u8; 32] }` — **live, and a defect**
>
> `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:67`

### Why it is latent, and why that is not a defence

`forward_hop` has **no non-test caller**. Every reference in the tree is in
`sync-e2e-tests/tests/l4_bridge_integration.rs` (`:443`, `:467`, `:482`,
`:554`), and the plan records the same: "**F12** — `OrrTransportBridge::forward_hop` has no non-test caller"
(`plan:66`), and "**The relay path is unwired** (F12)" (`plan:537`).

The plan also records that wiring it is not a one-line change: "**Wiring
`forward_hop` is much larger than one call.** It needs an inbound peel
pipeline, **relay key management — and there is no relay key store in the
tree at all**, so that is unspecified work rather than wiring — and
replay-state ownership" (`plan:540-543`). So the defect is latent because the
whole relay half is unbuilt, and it will be built with this shape unless
something owns it first.

### The only implementable shape

> **A1c — the relay's outgoing carrier frame.** `forward_hop` claims the next
> hop's identity and zeroes `origin_gateway`. The **only implementable
> shape** is a **per-route ephemeral Ed25519 key whose signature verifies
> against `env.source_peer`** — "or nothing" is refused by every adapter.
> This is a wire question, and **`0858c` does not own it**: that mission
> carries F9–F13 (relay ephemeral, length hiding, destination-layer source
> auth, cover recognition, domain enforcement), none of which is the
> identity a forwarded hop's carrier envelope carries. RFC-0858 never
> mentions `source_peer`; it requires only that the onion occupy the whole
> carrier payload and be forwarded verbatim. **A1c needs a new owner and is a
> human decision.**
>
> `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:228-237`

Three claims in that paragraph were checked:

- **`0858c` does not own it — confirmed.** `missions/deferred/0858c-orr-hop-agreement-and-wire-amendments.md`
  describes its five items as F9–F13 (`:3`), and its F13 row is "A
  relay-enforced mission domain … `domain_key`, `min_trust_score`,
  `min_transport_diversity` and `cover_policy` fields of `OnionDomain` were
  consumed by nothing" (`:67`). None of the five is the identity a forwarded
  hop's carrier envelope carries. `0858c` is also **deferred**, not open.
- **"RFC-0858 never mentions `source_peer`" — literally false, substantively
  true.** RFC-0858 mentions `source_peer` exactly once, at
  `rfcs/accepted/networking/0858-onion-relay-routing.md:11745`, and only to
  enumerate RFC-0850's 282-byte envelope fields when explaining why a
  forwarding proof has no slot. **It states no requirement on what a relay's
  forwarded carrier envelope must carry**, which is the claim that matters.
  The mission should not repeat the plan's wording as written.
- **Every adapter refuses a frame whose `source_peer` it cannot verify —
  partially confirmed, and narrower than the plan says.** The plan's own
  round-2 table records that this is not universal: `two-adapters-canonicalize-without-verifying-and-the-guard-cannot-see-them`
  "falsifies §3 A2's premise that every adapter refuses every bridge frame
  today" (`plan:677-679`). The design must not rest on a universal that two
  adapters violate.

### The cleartext metadata the shape must account for

> A1c must also enumerate the **whole carrier envelope's cleartext metadata**,
> not two fields: `mission_id`, `source_peer`, `origin_gateway`,
> `logical_timestamp`, `ttl_hops`, `route_trace_root`, `envelope_id`,
> `payload_hash`. `envelope_id = BLAKE3(network_id ‖ message_type ‖
source_peer ‖ origin_gateway ‖ logical_timestamp ‖ payload_hash)`.
> `mission_id` and `logical_timestamp` alone make two routes from one source
> comparable, and `payload_hash` is a cleartext digest of that hop's onion
> bytes, so an observer who later learns a candidate payload can confirm
> which route carried it.
>
> `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:239-246`

`derive_envelope_id`'s inputs are verified in the tree:

```rust
hasher.update(&self.network_id.to_be_bytes());
hasher.update(&self.message_type.to_be_bytes());
hasher.update(&self.source_peer);
hasher.update(&self.origin_gateway);
hasher.update(&self.logical_timestamp.to_be_bytes());
hasher.update(&self.payload_hash);
```

`crates/octo-network/src/dot/envelope.rs:119-128`, with the doc comment at
`:110-118` stating the same six inputs and that `version` is deliberately
excluded.

Two observations the plan's list does not draw out:

1. **The enumeration is over the envelope struct, and `derive_envelope_id`'s
   inputs are a strict subset of it.** `DeterministicEnvelope` also carries
   `version`, `network_id`, `message_type`, `flags` and `signature`
   (`envelope.rs:91-105`), and all of them are on the wire. `mission_id`,
   `ttl_hops`, `route_trace_root` and `envelope_id` are cleartext but are
   **not** inputs to `envelope_id` — so the enumeration and the derivation
   are two different lists and both must be reviewed.
2. **Changing `source_peer` changes `envelope_id`**, because `source_peer` is
   a derivation input. So the fix is not a local substitution: an ephemeral
   per-route key produces a different `envelope_id` than the next hop's
   identity would. The plan states this consequence for a sibling item
   ("overriding `source_peer` changes `envelope_id`, which binds it — that is
   a consequence to state, not a detail", `plan:206-207`).

### Real-world grounding

Tor separates keys by role and lifetime, and requires the separation:

> For security reasons, **all keys MUST be distinct**: the same key or
> keypair should never be used for separate roles within the Tor protocol
> suite, unless specifically stated. For example, a relay's identity key
> `KP_relayid_ed` MUST NOT also be used as its medium-term signing key
> `KP_relaysign_ed`.
>
> <https://spec.torproject.org/tor-spec/relay-keys.html>

The same page keeps the long-lived identity key offline and delegates
through a certified chain: the Ed25519 identity key "never expires. It is
used for only one purpose: signing the `KP_relaysign_ed` key, which is used
to sign other important keys and objects"; the medium-term signing key "is
signed by the identity key `KP_relayid_ed`, and must be kept online … It
signs nearly everything else, including directory objects, and certificates
for other keys"; and short-term keys such as `KP_link_ed` are "signed by the
'signing' key, and should be regenerated frequently".

That is the shape the criterion below asks for: a short-lived per-route key
**certified by** a route identity, not a long-term relay identity reused for
a new role.

## Acceptance Criteria

- [ ] **An RFC or a mission owns the shape.** The plan states it does not
      exist: "**A1c needs a new owner and is a human decision**"
      (`plan:236-237`), and lists it among the human-gated items ("**A1c —
      the relay carrier-identity decision** (human). Must precede **E1b**",
      `plan:689`). Until something owns it, `forward_hop`'s
      `SendContext` stays a live defect.
- [ ] The owned shape states **what identity a forwarded hop's carrier
      envelope carries**, and it is not `peeled.next_gateway`
      (`orr_bridge.rs:149`) and not a zeroed `origin_gateway`
      (`orr_bridge.rs:150`).
- [ ] The **cleartext-metadata enumeration is complete and reviewed
      adversarially**. It must cover the whole `DeterministicEnvelope`
      struct as it stands (`envelope.rs:91-105`), not the plan's eight
      fields, and it must distinguish the fields that are cleartext from the
      six that feed `derive_envelope_id` (`envelope.rs:119-128`). The
      `payload_hash` confirmation oracle and the `mission_id` +
      `logical_timestamp` comparability must be answered, not restated.
- [ ] The **ephemeral key is certified by a route identity** rather than
      reusing a long-term relay identity. Tor's rule is the precedent:
      "all keys MUST be distinct … the same key or keypair should never be
      used for separate roles"
      (<https://spec.torproject.org/tor-spec/relay-keys.html>).
- [ ] The **consequence is stated**: because `source_peer` is an input to
      `derive_envelope_id` (`envelope.rs:123`), an ephemeral key yields a
      different `envelope_id` than the next hop's identity would, and
      anything that recorded the old id is wrong.
- [ ] The claim "every adapter refuses a frame whose `source_peer` it cannot
      verify" is **restated at its true strength**. Two adapters do not
      refuse every bridge frame, and the plan already records the mission
      that falsifies the universal (`plan:677-679`). A design resting on a
      universal two adapters violate is a design resting on nothing.
- [ ] A **test** covers the shape once it exists. `forward_hop` today is
      exercised only from `sync-e2e-tests/tests/l4_bridge_integration.rs`,
      including `orr_forward_hop_sets_next_gateway_as_source`
      (`:457-470`), which asserts the defect: "The next hop is the send's
      source peer" / `assert_eq!(records[0].last_source_peer(), Some([0xAA; 32]))`
      (`:468-469`).

## Must Not Happen

- **Do not wire `forward_hop` and leave the `SendContext` as it is.** The
  latent defect becomes a live one the moment a relay inbound half lands,
  and the plan gates E1b on A1c precisely to prevent that
  (`plan:547-549`).
- **Do not "fix" this by signing with the relay's long-term identity.** That
  makes the relay's identity a per-hop carrier-envelope identifier on every
  route it forwards — the role separation Tor forbids — and it links the
  relay's routes to each other for any observer who can read the envelope.
- **Do not resolve it by setting `source_peer` to the relay's own key and
  calling it done.** The plan records that the bridge "cannot make a
  caller-supplied context agree with its key, so 'the signing key and
  `source_peer` must be the same key' is unenforceable as v2 wrote it"
  (`plan:203-205`).
- **Do not fold this into `0858c`.** That mission is deferred and its five
  items are F9–F13, none of which is the carrier envelope's identity.
- **Do not treat the absence of a non-test caller as a reason to leave the
  shape unspecified.** The plan's sequencing note is the opposite: it is
  latent _now_ and live the moment a relay is wired, "so it belongs in scope
  **before** any such work lands".

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### The plan is gitignored, and it is the only record of this decision

`docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
is excluded by `.gitignore:50` (`/docs/plans/`) but present in the working
tree. Its A1c analysis is the only place in the repository that states the
implementable shape, and the only place that says nothing owns it. **A
decision recorded only in a gitignored file is not a decision the tree
carries**, which is one reading of "A1c needs a new owner".

### What the relay does and does not put on the wire

`outgoing_wire_form` returns `peeled.plaintext.clone()`
(`orr_bridge.rs:67-69`) — the relay emits the decrypted inner layer verbatim
and its own header is consumed. That is RFC-0858's F19 remedy and it is
correct for the **onion**. It says nothing about the **carrier envelope**
that `SendContext` describes, which is a different object with a different
field set (`envelope.rs:91-105`). The two must not be conflated: F19 fixed
the onion's hop-invariance, not the carrier envelope's identity claim.

### Verified

Read against the tree at `2be618a4d` on `next`: `forward_hop`'s `SendContext`
construction and its dispatch; `SendContext`'s field docs; every reference to
`forward_hop` and `OrrTransportBridge` in the workspace; `derive_envelope_id`
and the full `DeterministicEnvelope` field list; `missions/deferred/0858c-orr-hop-agreement-and-wire-amendments.md`'s
scope and F13 row; RFC-0858's single `source_peer` mention and its context;
the plan's F12, F13, A1c, E1b, E0 and round-2 passages quoted above; and the
Tor relay-keys specification, fetched directly.

**Not verified:** the plan's assertion that a per-route ephemeral Ed25519 key
is the _only_ implementable shape. It is a design conclusion from a gitignored
plan, and this mission records it as the plan's conclusion rather than as an
independently re-derived one. The acceptance criteria require that the owned
shape be decided, not that it be this one.

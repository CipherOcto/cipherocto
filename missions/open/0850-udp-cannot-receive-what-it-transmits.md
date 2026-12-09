# Mission: 0850 UDP Cannot Receive What It Transmits

> **Resolved in `831fdd2b4`.** `canonicalize` now slices the leading
> `ENVELOPE_WIRE_LEN` bytes, as TCP's does, and a new `message_payload`
> accessor states how the trailing bytes are recovered. A datagram shorter than
> an envelope is refused with an error naming the cause. Three tests cover the
> payload round trip through a real loopback socket pair, the no-payload path,
> and the truncated case.
>
> **Two criteria remain open, and one is deliberately not done.** The
> `payload_hash` check is _not_ implemented: `DotGateway::process` passes
> `b"test"` while the envelope's `payload_hash` is zeroed, so verifying it
> would reject every message the gateway currently sends. That is the same
> blocker as the `b"test"` criterion — the payload's real source is a
> human-gated decision, and the check must land with it rather than before it.

> UDP appends the mesh payload to the envelope before sending, then hands the whole datagram to `from_wire_bytes`, which rejects any length other than 282. Every datagram carrying a payload is refused on receive — and the only caller in the tree always passes one.

## Status

Open.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-adapter-udp/src/lib.rs` and
`crates/octo-network/src/dot/` at `8bd26ef43`. Every criterion has landed —
**including the two the banner says are deliberately not done.**

**Claims that no longer hold.**

- "Every datagram carrying a payload is refused on receive."
  `canonicalize` (`crates/octo-adapter-udp/src/lib.rs:186`) now calls
  `DeterministicEnvelope::from_wire_prefix` (`:204`, defined at
  `crates/octo-network/src/dot/envelope.rs:265`) instead of handing the whole
  datagram to `from_wire_bytes`, and `message_payload` (`:80`) recovers the
  trailing bytes. Three tests cover it: `a_datagram_carrying_a_payload_round_trips`
  (`:380`), `a_datagram_with_no_payload_still_round_trips` (`:397`),
  `a_datagram_shorter_than_an_envelope_is_refused` (`:409`).
- The banner's "the `payload_hash` check is _not_ implemented: `DotGateway::process`
  passes `b"test"` while the envelope's `payload_hash` is zeroed". `process` no
  longer exists as the entry point: `DotGateway::process_envelope`
  (`crates/octo-network/src/dot/mod.rs:179`) takes a `payload: &[u8]` parameter,
  documents step 3 as the payload-hash check (`:164`), and constructs
  `DotError::PayloadHashMismatch` at `:222`. The `b"test"` literals that remain
  in that file are inside `#[cfg(test)]` fixtures (`:302`, `:334`, `:369`).

**What remains open.** Nothing in the acceptance criteria. If the `b"test"`
criterion in the original file meant "the payload's real source is a
human-gated decision", that decision is not visible in the tree and I did not
find a record of it.

**Not verified.** I did not run the tests, and I did not check whether a
non-test caller of `process_envelope` passes a real payload.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.6 Payload
Encoding** ("a DOT message is `envelope_wire || payload`"), **§3.3 Deterministic
Envelope**.

## Dependencies

None blocking. Related to
`missions/open/0850-adapters-drop-the-mesh-payload.md`, which owns the wider
question; this mission owns the concrete self-inconsistency.

## Summary

### The two halves disagree

Send concatenates envelope and payload:

```rust
// crates/octo-adapter-udp/src/lib.rs:113-135
let envelope_bytes = envelope.to_wire_bytes();
let total = envelope_bytes.len() + payload.len();
if total > MAX_DATAGRAM_SIZE { return Err(...) }
let mut datagram = Vec::with_capacity(total);
datagram.extend_from_slice(&envelope_bytes);
datagram.extend_from_slice(payload);
```

Receive does not slice the payload back off:

```rust
// crates/octo-adapter-udp/src/lib.rs:185
DeterministicEnvelope::from_wire_bytes(&raw.payload)
```

and `from_wire_bytes` rejects anything that is not exactly 282 bytes:

```rust
// crates/octo-network/src/dot/envelope.rs:164
if data.len() != WIRE_LEN {
    return Err(DotError::Serialization(format!(
        "Invalid wire envelope length: expected {}, got {}", WIRE_LEN, data.len()
    )));
}
```

So a 282-byte datagram parses and a 286-byte datagram is refused. UDP's guard is
also the **only** one in the tree that counts the payload
(`total = envelope + payload`), which makes UDP the one adapter whose send and
receive paths cannot both be right.

### The only caller always triggers it

`DotGateway::process` is the sole in-tree caller of `PlatformAdapter::send_message`,
and it passes a literal payload:

```rust
// crates/octo-network/src/dot/mod.rs:224
match adapter.send_message(&domain, envelope, b"test").await {
```

Every datagram the gateway sends through UDP is therefore 286 bytes, and every
one is refused on receive. **UDP has never received a message from the
gateway.** An empty payload is the only case that works.

### TCP shows the correct shape

`octo-adapter-tcp` frames the same concatenation and slices on receive:

```rust
// crates/octo-adapter-tcp/src/lib.rs:242
DeterministicEnvelope::from_wire_bytes(&raw.payload[..ENVELOPE_WIRE_LEN])
```

TCP's `canonicalize` is right; UDP's is missing the slice. This is a one-line
divergence between two adapters that otherwise implement the same convention.

## Acceptance Criteria

- [ ] UDP's `canonicalize` slices the leading `ENVELOPE_WIRE_LEN` bytes, as
      TCP's does, so a datagram carrying a payload verifies.
- [ ] A **round-trip test through the real send and receive paths** with a
      non-empty payload, asserting the envelope verifies and the payload bytes
      are recoverable from `raw.payload[ENVELOPE_WIRE_LEN..]`.
- [ ] The recoverable payload is checked against the envelope's `payload_hash`,
      so `payload_hash` is a commitment a receiver can actually verify rather
      than an unverifiable field. This is the reason RFC-0850 v2.0.0 §8.6
      states that a message is `envelope_wire || payload`.
- [ ] `DotGateway::process` no longer passes `b"test"`. Either a real payload
      source is wired, or the parameter's meaning is settled — but a literal
      test string is not a payload, and it is the reason this defect was
      invisible.

## Must Not Happen

- **Do not fix this by making `from_wire_bytes` accept a trailing payload.**
  Its exact-length rejection is what makes the fixed 282-byte envelope a
  checkable invariant, and every constrained carrier's frame count depends on
  it. Slice at the boundary instead.
- **Do not fix this by dropping the payload from UDP's send path.** That would
  make UDP's guard agree with the other twenty-three adapters by removing the
  only adapter that carries the payload, which resolves the inconsistency by
  deleting the capability.
- **Do not leave `canonicalize` returning only the envelope while the payload
  is recoverable only by a caller that knows the convention.** RFC-0850 v2.0.0
  §8.6 makes `envelope_wire || payload` the message; the convention must be
  stated where a reader will find it.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Read before filing: UDP `send_message` (`:107-161`), `canonicalize`
(`:175-202`), `capabilities()` (`:204-216`), `MAX_DATAGRAM_SIZE` (`:22`); TCP
`send_message` (`:151-170`) and `canonicalize` (`:218-250`); `from_wire_bytes`
(`envelope.rs:158-170`); `DotGateway::process` (`dot/mod.rs:204-232`).

# Mission: 0850 IRC Fragment Mode Is Not RFC-0850 Conformant

> IRC declares `supports_fragmentation: true` and implements a fragment wire format that diverges from RFC-0850 §9 in six ways, with no reassembly at all. Every fragmented envelope is therefore undeliverable.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§9 Envelope
Fragmentation** (§9.1 Fragment Structure, §9.2 Fragmentation Rules, §9.3
Deterministic Reassembly) and **§8.6 Payload Encoding** (the `DOT/F/` mode).

## Dependencies

None blocking. `missions/open/0850-adapters-drop-the-mesh-payload.md` depends on
this mission rather than duplicating it.

## Summary

RFC-0850 §9 is specific. §9.1 defines the fragment structure:

```rust
#[repr(C)]
struct EnvelopeFragment {
    /// Original envelope ID
    envelope_id: [u8; 32],
    /// Fragment index (0-based)
    fragment_index: u16,
    /// Total fragment count
    fragment_total: u16,
    /// BLAKE3-256 of complete envelope
    envelope_hash: [u8; 32],
    /// Fragment payload bytes
    payload: Vec<u8>,
}
```

§9.2 requires that fragments **MUST be self-describing** (include
`envelope_id`, `fragment_index`, `fragment_total`), that reassembly **MUST wait
for all fragments within a configurable timeout** (default 30s, min 5s, max
300s), that partial reassembly **MUST be discarded on timeout**, and that order
is deterministic by `fragment_index`. §9.3 requires concatenation in
`fragment_index` order. §8.6 names the wire mode `DOT/F/{base64_frag}`.

### The six divergences

| # | RFC-0850 requires | IRC does | Evidence |
| --- | --- | --- | --- |
| 1 | Wire mode `DOT/F/{base64_frag}` (§8.6) | `DOT/1/F:{i}/{n}:{base64}` | `src/lib.rs:236`, `:572-579` |
| 2 | `envelope_id` in every fragment (§9.1, §9.2 rule 1) | header is `i/n` only, and is **discarded** | `src/lib.rs:589` binds it to `_header` |
| 3 | `envelope_hash` — BLAKE3-256 of the complete envelope (§9.1) | absent | no field anywhere in `src/` |
| 4 | Reassembly in `fragment_index` order (§9.2 rule 5, §9.3) | no reassembly; each fragment is its own `RawPlatformMessage` | `src/lib.rs:1003-1004`, `:1026-1030` |
| 5 | Timeout with partial-discard (§9.2 rules 3-4) | absent | no buffer, no timeout, no per-sender map in `src/` |
| 6 | Fragment payloads are envelope bytes | **double base64** | `src/lib.rs:1170`, `:1207`, `:1217` |

### Divergence 6 in detail, because it is the one that would survive a naive fix

The send path encodes the envelope **first**:

```rust
let encoded = Self::encode_envelope(&wire_bytes);   // "DOT/1/<base64>"
let chunks  = Self::split_message(&encoded, max_bytes);
```

`split_message` (`:520-561`) splits that **string**, prefix included, at UTF-8
boundaries. Each chunk is then base64-encoded **again** by `encode_fragment`
(`:1217`). So fragment 0's payload is `base64("DOT/1/<first part of base64>")` —
the mode prefix is inside the fragment payload.

The receive path base64-decodes once (`:591-593`), which yields the original
chunk **as text**, not envelope bytes. **Even a correct reassembly would
concatenate to the string `"DOT/1/<base64>"`**, which
`DeterministicEnvelope::from_wire_bytes` (`:1258`) cannot parse.

So reassembly alone does not fix IRC. The encode side must be corrected too:
fragments must carry envelope bytes (or base64 of envelope bytes), not base64 of
an already-base64 string.

### The consequence

`canonicalize` (`:1245`) calls `from_wire_bytes` on whatever a fragment decoded
to. For a single fragment that is base64 text; for a multi-fragment envelope the
fragments never arrive together at all. **Fragmented envelopes are undeliverable
on IRC today.**

And IRC advertises the capability it does not implement —
`supports_fragmentation: true` at `src/lib.rs:1277`.

### For contrast

`octo-adapter-lora` — which RFC-0850's own §8.5 table lists as "Mandatory
fragmentation" — declares `supports_fragmentation: false`
(`crates/octo-adapter-lora/src/lib.rs:324`) and its `decode_message` handles only
`DOT/1/` (`:119-127`), with no fragment branch at all. LoRa does not attempt
fragmentation and does not claim to. That is an honest gap; IRC is the outlier,
because it claims the capability and implements a different format.

## Acceptance Criteria

- [ ] IRC emits and parses RFC-0850 §9.1's `EnvelopeFragment`, carrying
      `envelope_id`, `fragment_index`, `fragment_total` and `envelope_hash`, in
      the `DOT/F/` wire mode §8.6 names.
- [ ] Reassembly waits for all fragments within a **configurable** timeout
      (default 30s, min 5s, max 300s) and discards partial state on timeout
      (§9.2 rules 3-4).
- [ ] Reassembly concatenates in `fragment_index` order and is deterministic
      (§9.2 rule 5, §9.3).
- [ ] Concurrent fragmented envelopes from the **same sender** are kept apart —
      which requires `envelope_id`, and is the reason §9.2 rule 1 exists. A
      reassembly buffer keyed only by sender cannot satisfy this.
- [ ] A **round-trip test**: an envelope large enough to fragment is sent,
      reassembled, and `canonicalize` accepts it; the reassembled bytes equal the
      original.
- [ ] A **multi-message interleave test**: two fragmented envelopes from one
      sender arriving interleaved reassemble to the correct two envelopes.
- [ ] `envelope_hash` is verified on reassembly, so a fragment set that
      reassembles to the wrong bytes is refused rather than dispatched.
- [ ] `supports_fragmentation` is **not** set to `true` until the above hold.

### Why the interleave test is not optional

An implementation that reassembles by sender alone would pass a single-message
round-trip and still corrupt traffic whenever two fragmented envelopes overlap —
and the corruption would surface as an envelope that parses but carries the
wrong bytes, or as a hash mismatch at the poller. The `envelope_id` field exists
in §9.1 precisely to make that testable.

## Must Not Happen

- **Do not fix this by reassembling fragments that still carry base64 text.**
  Divergence 6 means the decoded fragments are not envelope bytes; reassembling
  them yields a string that cannot be parsed.
- **Do not key the reassembly buffer by sender alone.** §9.2 rule 1 requires
  `envelope_id`, and two concurrent fragmented envelopes from one sender would
  interleave.
- **Do not keep `supports_fragmentation: true` while any divergence above
  stands.** A capability flag that overstates what the adapter does is what let
  this ship.
- **Do not relax the poller's payload-hash check or `canonicalize`'s parse** to
  accommodate the current format.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Relationship to the payload mission

`missions/open/0850-adapters-drop-the-mesh-payload.md` named IRC's missing
reassembly as an in-scope prerequisite. That was correct but understated it: IRC
does not merely lack reassembly, its fragment format diverges from RFC-0850 §9
in six ways including a double base64 that reassembly alone cannot fix. This
mission owns that; the payload mission should depend on it rather than
duplicate it.

### Not an RFC change

RFC-0850 §9 is not ambiguous and does not need amending — it specifies the
structure, the self-describing requirement, the ordering, and the timeout. The
defect is in the adapter.

### Verified

Every line citation above was checked against the tree before filing: the
constants, both encoders, `decode_message`, `split_message`, the send loop, the
listener, `canonicalize`, and both adapters' `supports_fragmentation`
declarations.
